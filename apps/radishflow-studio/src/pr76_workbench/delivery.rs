//! Page grants end at dismissal, departure or disconnect. The worker can
//! prepare a file, but only the still-attached owner may publish it.
use super::*;
use files::library::{
    ForkGrant, Prepared, Selection,
    export::{self, Plan, Staged},
    import::Review,
};

pub(super) enum State {
    Waiting,
    Picking {
        importing: bool,
    },
    Incoming(Box<Review>),
    Preview {
        grant: ForkGrant,
        name: String,
        chosen: Option<(Box<Selection>, bool)>,
    },
    Destination(Box<Plan>),
    Display(Box<DeliveryView>),
}

impl State {
    pub(super) fn view(&self) -> Option<Box<DeliveryView>> {
        match self {
            Self::Waiting | Self::Picking { .. } => None,
            Self::Incoming(review) => Some(review.view.clone()),
            Self::Preview { grant, .. } => Some(Box::new(DeliveryView::Preview {
                case_id: grant.view.case_id.clone(),
                export_id: grant.view.fork_id.clone(),
                history: Box::new(grant.view.history.clone()),
            })),
            Self::Destination(plan) => Some(plan.view.clone()),
            Self::Display(view) => Some(view.clone()),
        }
    }
}

pub(super) enum Completed {
    Ready(State),
    Write(Box<Staged>),
    Import(Box<Prepared>),
}

impl Workbench {
    pub(super) fn delivery_action(
        &mut self,
        action: Command,
        request: &str,
    ) -> Result<Outcome, Diagnostic> {
        if matches!(action, Command::DismissDelivery) {
            self.delivery.take().ok_or_else(stale)?;
            return Ok(Outcome::Accepted);
        }
        if self.worker.is_some() || self.picker.is_some() {
            return Err(busy());
        }
        let library = self.library.clone().ok_or_else(stale)?;
        match action {
            Command::PreviewExport {
                case_id,
                preview_id,
            } => {
                let active = self.project.as_ref().and_then(|p| p.managed.clone());
                let entry = if self.project.is_some() {
                    &active.as_ref().ok_or_else(stale)?.entry
                } else {
                    self.entries
                        .iter()
                        .flatten()
                        .find(|e| e.case_id == case_id)
                        .ok_or_else(stale)?
                };
                if entry.authoring
                    || entry.case_id != case_id
                    || entry.preview_id.as_ref() != Some(&preview_id)
                {
                    return Err(stale());
                }
                let name = entry.name.clone();
                self.fork = None;
                self.start_delivery(request, move || {
                    let grant = library.preview_export(&case_id, &preview_id, active.as_ref())?;
                    Ok(Completed::Ready(State::Preview {
                        grant,
                        name,
                        chosen: None,
                    }))
                })?;
            }
            Command::ChooseExport {
                export_id,
                snapshot_id,
                disclose,
            } => {
                let Some(State::Preview {
                    grant,
                    name,
                    chosen,
                }) = &mut self.delivery
                else {
                    return Err(stale());
                };
                let selected = grant.select(&export_id, &snapshot_id)?;
                let suggested = selected.suggestion(name, disclose);
                *chosen = Some((Box::new(selected), disclose));
                self.picker = Some(picker::Picking::delivery(
                    &self.view_id,
                    request,
                    Some(suggested),
                ));
            }
            Command::ConfirmExport { confirmation_id } => {
                let Some(State::Destination(plan)) = &self.delivery else {
                    return Err(stale());
                };
                if !plan.matches(&confirmation_id) {
                    return Err(stale());
                }
                let Some(State::Destination(plan)) = self.delivery.take() else {
                    unreachable!()
                };
                self.start_delivery(request, move || plan.stage().map(Completed::Write))?;
            }
            Command::PrepareImport {
                inspection_id,
                name,
                another,
            } => {
                let Some(State::Incoming(review)) = &mut self.delivery else {
                    return Err(stale());
                };
                review.prepare(&inspection_id, &name, another)?;
            }
            Command::ConfirmImport { confirmation_id } => {
                if !matches!(&self.delivery, Some(State::Incoming(review)) if review.matches(&confirmation_id))
                {
                    return Err(stale());
                }
                let Some(State::Incoming(review)) = self.delivery.take() else {
                    unreachable!()
                };
                self.start_delivery(request, move || {
                    review.stage(library).map(Completed::Import)
                })?;
            }
            Command::InspectDelivery | Command::InspectImport => {
                if self.project.is_some() {
                    return Err(busy());
                }
                self.fork = None;
                self.delivery = Some(State::Picking {
                    importing: matches!(action, Command::InspectImport),
                });
                self.picker = Some(picker::Picking::delivery(&self.view_id, request, None));
            }
            _ => unreachable!(),
        }
        Ok(Outcome::Accepted)
    }

    pub(super) fn delivery_picked(
        &mut self,
        request: &str,
        selected: Result<Option<PathBuf>, &'static str>,
        inspect: bool,
    ) -> Result<Outcome, Diagnostic> {
        if self.delivery.is_none() {
            return Ok(Outcome::Cancelled);
        }
        let library = self.library.clone().ok_or_else(stale)?;
        if inspect {
            let Some(State::Picking { importing }) = self.delivery.take() else {
                return Err(stale());
            };
            let Some(path) = selected.map_err(|_| export::access())? else {
                return Ok(Outcome::Cancelled);
            };
            self.start_delivery(request, move || {
                let (original, report) = export::Original::inspect(&path, &library.software)?;
                // The independent inspection never needs a readable local
                // catalog and cannot be upgraded into a write grant.
                let state = if importing && report.compatible {
                    State::Incoming(Review::new(&library, original, report)?)
                } else {
                    State::Display(Box::new(DeliveryView::Inspection {
                        report: Box::new(report),
                        import: None,
                    }))
                };
                Ok(Completed::Ready(state))
            })?;
        } else {
            let Some(State::Preview { chosen, .. }) = &mut self.delivery else {
                return Err(stale());
            };
            let (selection, disclose) = chosen.take().ok_or_else(stale)?;
            let Some(path) = selected.map_err(|_| export::access())? else {
                return Ok(Outcome::Cancelled);
            };
            let protected = self.package_directory().to_owned();
            self.start_delivery(request, move || {
                let plan = Plan::new(library, *selection, disclose, &path, &protected)?;
                Ok(Completed::Ready(State::Destination(Box::new(plan))))
            })?;
        }
        Ok(Outcome::Accepted)
    }

    pub(super) fn finish_delivery(
        &mut self,
        done: Result<Completed, Diagnostic>,
        consent: bool,
        full: &mut bool,
    ) -> Result<Outcome, Diagnostic> {
        if !matches!(self.delivery.take(), Some(State::Waiting)) || !consent {
            return Ok(Outcome::Cancelled);
        }
        self.delivery = Some(match done? {
            Completed::Ready(state) => state,
            Completed::Import(prepared) => return self.activate_managed(*prepared, full),
            Completed::Write(staged) => State::Display(Box::new(staged.publish()?)),
        });
        Ok(Outcome::Accepted)
    }
}
