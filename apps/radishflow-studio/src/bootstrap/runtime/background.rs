//! Owner-thread actions for the shared Studio calculation slot.
use super::BootstrapSession;
use crate::StudioAppAuthCacheContext;
use rf_types::{RfError, RfResult};
use std::time::SystemTime;

impl BootstrapSession {
    fn start_controlled_flow(
        &mut self,
        expected: crate::flow_actions::FlowEditContext,
        access: crate::run_actions::StudioRunAccess,
        condition: Option<crate::outlet_temperature::TemperatureCondition>,
    ) -> RfResult<crate::StudioBackgroundRunReply> {
        if condition
            .as_ref()
            .is_some_and(|condition| !condition.is_current(&self.app_state.workspace))
        {
            return Err(RfError::invalid_input(
                "请重新选择当前流程的物料出口 / Reselect a connected material outlet for the current inputs",
            ));
        }
        let Some(background) = self.facade.background.as_ref() else {
            return Ok(crate::StudioBackgroundRunReply {
                unit_control: Some(crate::UnitControlReply::Unsupported),
                ..Default::default()
            });
        };
        if self.app_state.workspace.flow_plan.current()
            != &rf_ui::flow_plan::FlowPlanConfiguration::Acyclic
        {
            return Ok(crate::StudioBackgroundRunReply {
                unit_control: Some(crate::UnitControlReply::Unsupported),
                ..Default::default()
            });
        }
        let context =
            StudioAppAuthCacheContext::new(self.cache_root.path(), &self.auth_cache_index);
        let submission = self.facade.execute_run_action(
            &mut self.app_state,
            &context,
            access,
            crate::run_actions::StudioRunRequest::Flow {
                expected,
                command: crate::WorkspaceRunCommand::new(
                    crate::WorkspaceSolveTrigger::Manual,
                    crate::WorkspaceRunPackageSelection::Preferred,
                ),
            },
        );
        // Only this UI thread can grant Ready. Arm the new run before returning
        // to the event loop; duplicate submissions never change the active run.
        let unit_control = if let crate::run_actions::StudioRunReply::Accepted(id) = &submission {
            if let Some(condition) = condition {
                background
                    .owner
                    .borrow()
                    .arm_new_temperature_condition(id, condition);
                Some(crate::UnitControlReply::Accepted)
            } else {
                Some(background.owner.borrow_mut().control_units(
                    &mut self.app_state,
                    id,
                    crate::UnitRunCommand::Pause { last_released: 0 },
                    SystemTime::now(),
                ))
            }
        } else {
            None
        };
        Ok(crate::StudioBackgroundRunReply {
            changed: true,
            submission: Some(submission),
            unit_control,
            ..Default::default()
        })
    }
    pub(crate) fn background_run_action(
        &mut self,
        action: crate::StudioBackgroundRunAction,
    ) -> RfResult<crate::StudioBackgroundRunReply> {
        use crate::StudioBackgroundRunAction;
        match action {
            StudioBackgroundRunAction::Design(request) => {
                let background = self.facade.background.as_ref().ok_or_else(|| {
                    RfError::invalid_input("design task requires the Studio run owner")
                })?;
                let changed = request.execute(
                    &mut self.app_state,
                    &mut background.owner.borrow_mut(),
                    &self.cache_root,
                    &self.auth_cache_index,
                )?;
                return Ok(crate::StudioBackgroundRunReply {
                    changed,
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::StartAtFirstUnit { expected, access } => {
                return self.start_controlled_flow(expected, access, None);
            }
            StudioBackgroundRunAction::StartWithTemperatureCondition {
                expected,
                access,
                condition,
            } => {
                return self.start_controlled_flow(expected, access, Some(condition));
            }
            StudioBackgroundRunAction::AdoptEquationCandidate { access, preview } => {
                let busy = self
                    .facade
                    .background
                    .as_ref()
                    .is_some_and(|b| !b.owner.borrow().is_idle());
                let receipt = crate::equation_actions::adopt_equation_candidate(
                    &mut self.app_state,
                    access,
                    busy,
                    &preview,
                    SystemTime::now(),
                )?;
                return Ok(crate::StudioBackgroundRunReply {
                    changed: receipt.invalidates_flow_results(),
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::ConfigureFlowPlan {
                expected,
                access,
                command,
            } => {
                let discard_draft = matches!(
                    command,
                    rf_ui::flow_plan::FlowPlanCommand::Apply(_)
                        | rf_ui::flow_plan::FlowPlanCommand::RestoreSaved
                );
                let had_draft = self.app_state.workspace.flow_plan.draft().is_some();
                let receipt = crate::flow_plan_actions::execute_flow_plan_action(
                    &mut self.app_state,
                    access,
                    &expected,
                    command,
                )?;
                if receipt.changed || discard_draft {
                    self.app_state.workspace.flow_plan.discard_draft();
                }
                return Ok(crate::StudioBackgroundRunReply {
                    changed: receipt.changed || (discard_draft && had_draft),
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::FlowPlanDraft { access, draft } => {
                if access != crate::flow_actions::FlowEditAccess::Editable {
                    return Err(RfError::invalid_input("project is read-only"));
                }
                if let Some(draft) = draft {
                    if !draft.context().is_current(&self.app_state.workspace) {
                        return Err(RfError::invalid_input("plan draft context changed"));
                    }
                    self.app_state.workspace.flow_plan.set_draft(draft);
                } else {
                    self.app_state.workspace.flow_plan.discard_draft();
                }
                return Ok(crate::StudioBackgroundRunReply {
                    changed: true,
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::EditFlow { access, request } => {
                let receipt = self.execute_flow_edit(access, &request)?;
                return Ok(crate::StudioBackgroundRunReply {
                    changed: receipt.invalidates_flow_results(),
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::EditPr76Specification {
                access,
                expected,
                unit,
                spec,
            } => {
                if access != crate::flow_actions::FlowEditAccess::Editable {
                    return Err(rf_types::RfError::invalid_input(
                        "Cannot change a read-only project",
                    )
                    .with_diagnostic_code("studio.pr76.not_editable"));
                }
                let changed = self.app_state.apply_pr76_specification(
                    &expected,
                    &unit,
                    *spec,
                    SystemTime::now(),
                )?;
                if changed {
                    self.refresh_local_canvas_suggestions();
                }
                return Ok(crate::StudioBackgroundRunReply {
                    changed,
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::EditPr76Basis { access, edit } => {
                let changed = edit.commit(&mut self.app_state, access, SystemTime::now())?;
                if changed {
                    self.refresh_local_canvas_suggestions();
                }
                return Ok(crate::StudioBackgroundRunReply {
                    changed,
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::ConfigureMaterial {
                expected,
                access,
                plan,
            } => {
                let changed = self
                    .facade
                    .configure_material_balance(&mut self.app_state, access, &expected, *plan)
                    .map_err(|e| e.diagnostic())?;
                return Ok(crate::StudioBackgroundRunReply {
                    changed,
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::RunMaterial { expected, access } => {
                let submission = self
                    .facade
                    .execute_material_balance(&mut self.app_state, access, &expected)
                    .map_err(|e| e.diagnostic())?;
                return Ok(crate::StudioBackgroundRunReply {
                    changed: true,
                    submission: Some(submission),
                    ..Default::default()
                });
            }
            _ => {}
        }
        if let StudioBackgroundRunAction::Install(owner) = action {
            if let Some(existing) = &self.facade.background
                && !std::rc::Rc::ptr_eq(&existing.owner, &owner)
                && !existing.owner.borrow().is_idle()
            {
                return Err(RfError::invalid_input(
                    "drain the existing run owner before replacing it",
                ));
            }
            self.facade.background = Some(crate::studio_run_owner::BackgroundRunSession {
                owner,
                root: self.cache_root.clone(),
            });
            return Ok(crate::StudioBackgroundRunReply::default());
        }
        let Some(background) = &self.facade.background else {
            return Ok(crate::StudioBackgroundRunReply {
                unit_control: matches!(action, StudioBackgroundRunAction::ControlUnits { .. })
                    .then_some(crate::UnitControlReply::UnknownRun),
                cancellation: matches!(action, StudioBackgroundRunAction::Cancel(_))
                    .then_some(crate::WorkspaceRunCancelReply::UnknownRun),
                ..Default::default()
            });
        };
        let mut owner = background.owner.borrow_mut();
        let mut reply = crate::StudioBackgroundRunReply::default();
        let changed = match action {
            StudioBackgroundRunAction::ControlUnits { id, command } => {
                let result =
                    owner.control_units(&mut self.app_state, &id, command, SystemTime::now());
                reply.unit_control = Some(result);
                matches!(
                    result,
                    crate::UnitControlReply::Accepted | crate::UnitControlReply::Cancelling
                )
            }
            StudioBackgroundRunAction::Poll { attached } => {
                let changed = owner.poll(
                    if attached {
                        Some(&mut self.app_state)
                    } else {
                        None
                    },
                    SystemTime::now(),
                );
                if attached && owner.should_attempt_automatic(&self.app_state) {
                    drop(owner);
                    let context = StudioAppAuthCacheContext::new(
                        self.cache_root.path(),
                        &self.auth_cache_index,
                    );
                    let expected =
                        crate::flow_actions::FlowEditContext::capture(&self.app_state.workspace);
                    reply.submission = Some(self.facade.execute_run_action(
                        &mut self.app_state,
                        &context,
                        crate::run_actions::StudioRunAccess::Allowed,
                        crate::run_actions::StudioRunRequest::Flow {
                            expected,
                            command: crate::WorkspaceRunCommand::automatic_preferred(),
                        },
                    ));
                    reply.changed = true;
                    return Ok(reply);
                } else {
                    changed
                }
            }
            StudioBackgroundRunAction::Cancel(id) => {
                let cancellation = owner.cancel(&mut self.app_state, &id);
                reply.cancellation = Some(cancellation);
                matches!(
                    cancellation,
                    crate::WorkspaceRunCancelReply::Requested
                        | crate::WorkspaceRunCancelReply::AlreadyRequested
                )
            }
            StudioBackgroundRunAction::Detach => {
                owner.detach(&mut self.app_state);
                true
            }
            StudioBackgroundRunAction::BeginShutdown => {
                owner.begin_shutdown(&mut self.app_state);
                true
            }
            StudioBackgroundRunAction::ResumeSubmissions => {
                owner.resume_submissions();
                false
            }
            StudioBackgroundRunAction::Design(_)
            | StudioBackgroundRunAction::AdoptEquationCandidate { .. }
            | StudioBackgroundRunAction::StartWithTemperatureCondition { .. }
            | StudioBackgroundRunAction::StartAtFirstUnit { .. }
            | StudioBackgroundRunAction::ConfigureFlowPlan { .. }
            | StudioBackgroundRunAction::FlowPlanDraft { .. }
            | StudioBackgroundRunAction::EditFlow { .. }
            | StudioBackgroundRunAction::EditPr76Specification { .. }
            | StudioBackgroundRunAction::EditPr76Basis { .. }
            | StudioBackgroundRunAction::Install(_)
            | StudioBackgroundRunAction::ConfigureMaterial { .. }
            | StudioBackgroundRunAction::RunMaterial { .. } => unreachable!(),
        };
        reply.changed = changed;
        Ok(reply)
    }
}
