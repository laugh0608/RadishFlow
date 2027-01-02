//! Native dialogs are scoped to one view and one purpose. The page receives neither
//! the token nor the selected paths. Cancellation must still release the dialog slot.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Package,
    SavedCopy,
    Inspection,
    Export,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    id: String,
    purpose: Purpose,
    export_name: Option<String>,
}

impl Picker {
    pub fn is_inspection(&self) -> bool {
        self.purpose == Purpose::Inspection
    }

    pub fn export_name(&self) -> Option<&str> {
        self.export_name.as_deref()
    }

    pub fn is_saved_copy(&self) -> bool {
        self.purpose == Purpose::SavedCopy
    }
}

pub(super) struct Picking {
    ticket: Picker,
    pub(super) view: String,
    request: String,
    pub(super) issued: bool,
}

impl Picking {
    fn new(view: &str, request: &str, purpose: Purpose) -> Self {
        Self {
            ticket: Picker {
                id: token(),
                purpose,
                export_name: None,
            },
            view: view.into(),
            request: request.into(),
            issued: false,
        }
    }

    pub(super) fn delivery(view: &str, request: &str, name: Option<String>) -> Self {
        let purpose = if name.is_some() {
            Purpose::Export
        } else {
            Purpose::Inspection
        };
        let mut picker = Self::new(view, request, purpose);
        picker.ticket.export_name = name;
        picker
    }

    pub(super) fn package(view: &str, request: &str) -> Self {
        Self::new(view, request, Purpose::Package)
    }

    pub(super) fn saved(view: &str, request: &str) -> Self {
        Self::new(view, request, Purpose::SavedCopy)
    }
}

impl Workbench {
    pub fn take_picker(&mut self) -> Option<Picker> {
        let picker = self.picker.as_mut()?;
        if picker.issued {
            return None;
        }
        picker.issued = true;
        Some(picker.ticket.clone())
    }

    pub fn finish_picker(&mut self, ticket: Picker, files: Option<Files>) -> Option<Reply> {
        self.finish_selection(ticket, Purpose::Package, |w, request| match files {
            Some(files) => w
                .start_check(files, false, request)
                .map(|_| Outcome::Accepted),
            None => Ok(Outcome::Cancelled),
        })
    }

    pub fn finish_saved_picker(
        &mut self,
        ticket: Picker,
        selection: Result<Option<PathBuf>, &'static str>,
    ) -> Option<Reply> {
        self.finish_selection(ticket, Purpose::SavedCopy, |w, request| match selection {
            Ok(Some(path)) if w.can_open() => {
                w.start_saved_open(path, request).map(|_| Outcome::Accepted)
            }
            Ok(Some(_)) => Err(busy()),
            Ok(None) => Ok(Outcome::Cancelled),
            Err(message) => Err(Diagnostic::new("studio.pr76.sample_access", message)),
        })
    }

    pub fn finish_delivery_picker(
        &mut self,
        ticket: Picker,
        selection: Result<Option<PathBuf>, &'static str>,
    ) -> Option<Reply> {
        let purpose = ticket.purpose;
        if !matches!(purpose, Purpose::Export | Purpose::Inspection) {
            return None;
        }
        self.finish_selection(ticket, purpose, |w, request| {
            w.delivery_picked(request, selection, purpose == Purpose::Inspection)
        })
    }

    fn finish_selection(
        &mut self,
        ticket: Picker,
        purpose: Purpose,
        finish: impl FnOnce(&mut Self, &str) -> Result<Outcome, Diagnostic>,
    ) -> Option<Reply> {
        if self.picker.as_ref()?.ticket != ticket {
            return None;
        }
        let picker = self.picker.take()?;
        let current = !picker.view.is_empty() && picker.view == self.view_id;
        let result = if !current || self.close.is_some() {
            Ok(Outcome::Cancelled)
        } else if ticket.purpose != purpose {
            Err(stale())
        } else {
            finish(self, &picker.request)
        };
        let result = self.advance_close(result);
        Some(self.reply(current.then_some(picker.request), result, false))
    }
}
