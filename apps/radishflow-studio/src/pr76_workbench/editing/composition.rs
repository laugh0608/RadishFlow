//! Only the owner of the current review may choose a row. Candidate fields
//! never cross IPC and a local revert never touches the other specifications.
use super::super::{
    Project,
    paste::{self, Fractions, PasteTable},
};
use super::{Diagnostic, DraftId, EditSession, Editing, Fields, Reviewed, UnitId, stale, token};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PasteEdit {
    Preview {
        anchor: String,
        component_ids: Vec<String>,
        source_unit: String,
        text: String,
    },
    Accept {
        preview_id: String,
        index: usize,
    },
    Cancel {
        preview_id: String,
    },
    Revert,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastePreview {
    pub preview_id: String,
    #[serde(flatten)]
    pub table: PasteTable,
}

pub(super) struct Revert {
    pub id: DraftId,
    previous: Fractions,
}

impl Reviewed {
    // T, P and F edits retain only the composition undo.
    pub(super) fn preserve_composition(&mut self, new: DraftId) {
        if let Some(revert) = &mut self.revert
            && revert.id == self.id
        {
            revert.id = new;
        }
    }

    // Applying a different unit renews the project checkpoint for all drafts.
    // Carry only the undo of an unchanged column, never its preview or token.
    pub(super) fn inherit_revert(&mut self, old: Self) {
        if let (Some(feed), Some(before), Some(mut undo)) =
            (&mut self.view.feed, old.view.feed, old.revert)
            && feed.stream_id == before.stream_id
            && feed.matches_components(undo.previous.keys())
            && (undo.id == self.id || feed.fractions == before.fractions)
        {
            undo.id = self.id;
            self.revert = Some(undo);
            feed.can_revert_paste = true;
        }
    }
}

impl Editing {
    pub(in crate::pr76_workbench) fn reviewing_paste(&self) -> bool {
        self.controls
            .values()
            .any(|c| c.view.feed.as_ref().is_some_and(|f| f.paste.is_some()))
    }

    pub(in crate::pr76_workbench) fn dismiss_paste(&mut self) {
        for control in self.controls.values_mut() {
            if let Some(feed) = &mut control.view.feed {
                feed.paste = None;
            }
        }
    }

    pub(in crate::pr76_workbench) fn paste_feed(
        &mut self,
        project: &Project,
        session: &mut EditSession,
        draft_id: &str,
        unit_id: &str,
        stream_id: &str,
        edit: PasteEdit,
    ) -> Result<(), Diagnostic> {
        let unit = UnitId::from(unit_id.to_owned());
        let control = self
            .controls
            .get_mut(&unit)
            .filter(|c| c.view.draft_id == draft_id && c.view.can_edit)
            .ok_or_else(stale)?;
        let feed = control
            .view
            .feed
            .as_mut()
            .filter(|f| {
                project.managed.is_some() && f.unit_id == unit_id && f.stream_id == stream_id
            })
            .ok_or_else(stale)?;
        let draft = session
            .drafts
            .reviewed_mut(&unit, control.id)
            .map_err(Diagnostic::input)?;
        let w = &project.app.workspace;
        let Fields::Feed { fractions, .. } = &draft.form().fields else {
            return Err(stale());
        };
        if !draft.review_is_current(w, project.binding.as_ref())
            || !fractions.keys().eq(w.document.flowsheet.components.keys())
            || !feed.matches_components(fractions.keys())
        {
            return Err(stale());
        }
        let restoring = matches!(edit, PasteEdit::Revert);
        let next = match edit {
            PasteEdit::Preview {
                anchor,
                component_ids,
                source_unit,
                text,
            } => {
                // Even an unsuccessful replacement revokes the previous choice.
                feed.paste = None;
                if !component_ids
                    .iter()
                    .eq(feed.fractions.iter().map(|f| &f.component_id))
                {
                    return Err(stale());
                }
                let table = paste::preview(fractions, &anchor, &source_unit, &text)?;
                feed.paste = Some(Box::new(PastePreview {
                    preview_id: token(),
                    table,
                }));
                return Ok(());
            }
            PasteEdit::Cancel { preview_id } => {
                if feed
                    .paste
                    .as_ref()
                    .is_none_or(|p| p.preview_id != preview_id)
                {
                    return Err(stale());
                }
                feed.paste = None;
                return Ok(());
            }
            PasteEdit::Accept { preview_id, index } => {
                let preview = feed
                    .paste
                    .as_ref()
                    .filter(|p| p.preview_id == preview_id)
                    .ok_or_else(stale)?;
                paste::candidate(fractions, &preview.table, index)?
            }
            PasteEdit::Revert => {
                if feed.paste.is_some()
                    || control.revert.as_ref().is_none_or(|r| r.id != draft.id())
                {
                    return Err(stale());
                }
                control.revert.take().ok_or_else(stale)?.previous
            }
        };

        feed.paste = None;
        if *fractions != next {
            // No fallible work after this point. Swap all components together.
            let previous = draft.edit(|form| {
                let Fields::Feed { fractions, .. } = &mut form.fields else {
                    unreachable!("reviewed Feed")
                };
                std::mem::replace(fractions, next)
            });
            control.revert = (!restoring).then_some(Revert {
                id: draft.id(),
                previous,
            });
        }
        Ok(())
    }
}
