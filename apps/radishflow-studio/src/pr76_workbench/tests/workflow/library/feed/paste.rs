//! Exercise the serialized commands, including the boundaries between
//! preview, a composition draft and the single formal Feed submission.
use super::*;
use PasteEdit::{Accept, Cancel, Preview, Revert};

fn paste(c: &Client, edit: PasteEdit) -> Command {
    PasteFeed {
        draft_id: c.draft(Feed).draft_id.clone(),
        unit_id: form(c).unit_id.clone(),
        stream_id: form(c).stream_id.clone(),
        edit,
    }
}

fn preview_command(c: &Client, anchor: &str, source_unit: &str, text: &str) -> Command {
    paste(
        c,
        Preview {
            anchor: anchor.into(),
            component_ids: form(c)
                .fractions
                .iter()
                .map(|row| row.component_id.clone())
                .collect(),
            source_unit: source_unit.into(),
            text: text.into(),
        },
    )
}

fn preview(c: &mut Client, anchor: &str, source_unit: &str, text: &str) -> String {
    c.ok(preview_command(c, anchor, source_unit, text));
    form(c).paste.as_ref().unwrap().preview_id.clone()
}

fn fill(c: &mut Client, text: &str) {
    let preview_id = preview(c, "comp-a", "mol%", text);
    c.ok(paste(
        c,
        Accept {
            preview_id,
            index: 0,
        },
    ));
}

fn reject_edit(c: &mut Client, edit: PasteEdit) {
    let action = paste(c, edit);
    denied(c, action);
}

#[test]
fn sixty_four_recipes_validate_together_but_only_the_selected_row_is_applied_and_saved() {
    let mut c = running();
    let initial = c.view.clone();
    let rows = (200..264)
        .map(|x| format!("0.{x}\t0.{}\t0.25\t0.35", 400 - x))
        .collect::<Vec<_>>()
        .join("\r\n");
    let broken = format!("{}bad", rows.strip_suffix("0.35").unwrap());
    let preview_id = preview(&mut c, "comp-a", "mol/mol", &broken);
    let table = &form(&c).paste.as_ref().unwrap().table;
    assert_eq!(table.rows.len(), 64);
    assert!(!table.valid);
    assert!(table.rows[..63].iter().all(|r| r.normalized));
    let last = &table.rows[63].cells[3];
    assert_eq!(last.component_id, "comp-d");
    assert_eq!((last.source_row, last.source_column), (Some(64), Some(4)));
    assert!(last.error.is_some());
    assert_eq!(c.view.controls, initial.controls);
    assert_eq!(c.view.graph, initial.graph);
    assert_eq!(c.view.result, initial.result);
    assert_eq!(c.view.library, initial.library);
    assert!(c.w.poll().is_none());
    reject_edit(
        &mut c,
        Accept {
            preview_id: preview_id.clone(),
            index: 0,
        },
    );
    c.ok(paste(&c, Cancel { preview_id }));
    assert_eq!(c.view, initial);

    let preview_id = preview(&mut c, "comp-a", "mol/mol", &rows);
    let table = &form(&c).paste.as_ref().unwrap().table;
    assert!(table.valid);
    assert_eq!(table.rows.len(), 64);
    assert_eq!(c.view.controls, initial.controls);
    assert_eq!(c.view.result, initial.result);
    reject_edit(
        &mut c,
        Accept {
            preview_id: preview_id.clone(),
            index: 64,
        },
    );
    let choose = paste(
        &c,
        Accept {
            preview_id,
            index: 30,
        },
    );
    c.ok(choose.clone());
    denied(&mut c, choose);
    assert!(form(&c).paste.is_none() && form(&c).can_revert_paste);
    assert!(form(&c).fractions.iter().all(|f| f.cell.unit == "mol%"));
    assert_eq!(c.view.graph, initial.graph);
    assert_eq!(c.view.result, initial.result);
    assert_eq!(c.view.library, initial.library);
    assert_eq!(c.view.controls.pending_drafts, 1);
    assert_eq!(c.view.controls.phase, Phase::Idle);

    let revision = initial.graph.as_ref().unwrap().revision;
    let original = history(&c).current.clone();
    c.apply(Feed);
    assert!(!form(&c).can_revert_paste);
    assert_eq!(c.view.graph.as_ref().unwrap().revision, revision + 1);
    let mut expected = original.clone();
    expected
        .overall_mole_fractions
        .insert("comp-a".into(), 0.23);
    expected
        .overall_mole_fractions
        .insert("comp-b".into(), 0.17);
    assert_eq!(history(&c).current, expected);
    c.settle();
    c.save_managed();
    replay::check(&c);
    c.ok(Undo {
        history_id: c.view.controls.history_id.clone().unwrap(),
    });
    assert_eq!(history(&c).current, original);
    assert_eq!(c.view.graph.as_ref().unwrap().revision, revision + 2);
    c.settle();
    c.leave(CloseChoice::Discard);
    c.list();
    c.open_entry();
    assert_eq!(history(&c).current, expected);
    assert!(form(&c).paste.is_none() && !form(&c).can_revert_paste);
}

#[test]
fn identical_display_values_are_a_no_op_and_a_broken_replacement_revokes_the_previous_table() {
    let mut c = created();
    let initial = c.view.clone();
    fill(&mut c, "22\t18\t25\t35");
    assert_eq!(c.view, initial);
    let preview_id = preview(&mut c, "comp-a", "mol%", "23\t17");
    let mut wire = serde_json::to_value(paste(
        &c,
        Accept {
            preview_id: preview_id.clone(),
            index: 0,
        },
    ))
    .unwrap();
    let choice = wire["payload"]["edit"].as_object_mut().unwrap();
    assert_eq!(choice.remove("index"), Some(json!(0)));
    assert!(serde_json::from_value::<Command>(wire).is_err());
    let malformed = preview_command(&c, "comp-a", "mol%", "23\t17\t25\t35\n23\t17");
    assert!(!c.reject(malformed).is_empty());
    assert_eq!(c.view, initial);
    reject_edit(
        &mut c,
        Accept {
            preview_id,
            index: 0,
        },
    );
}

#[test]
fn partial_column_uses_live_drafts_and_revert_restores_only_the_composition() {
    let mut c = created();
    c.update(Heat, "1e-");
    replace(&mut c, fraction("comp-a"), "23.00");
    replace(&mut c, fraction("comp-b"), "1e-");
    let before = form(&c).fractions.clone();
    assert!(before[1].cell.error.is_some());
    let preview_id = preview(&mut c, "comp-b", "mol%", "16\n26\n");
    let cells = &form(&c).paste.as_ref().unwrap().table.rows[0].cells;
    assert_eq!(cells[0].source_row, None);
    assert_eq!(cells[1].source_row, Some(1));
    assert_eq!(cells[2].source_row, Some(2));
    assert_eq!(cells[3].source_row, None);
    c.ok(paste(
        &c,
        Accept {
            preview_id,
            index: 0,
        },
    ));
    assert!(form(&c).normalized);
    assert_eq!(form(&c).fractions[0], before[0]);
    let stale = paste(&c, Revert);
    replace(&mut c, Temperature, "331");
    replace(&mut c, Pressure, "4.9");
    replace(&mut c, Flow, "11");
    denied(&mut c, stale);
    assert!(form(&c).can_revert_paste);
    c.ok(paste(&c, Revert));
    let f = form(&c);
    assert_eq!(f.fractions, before);
    assert!(!f.normalized && !f.can_revert_paste);
    assert_eq!(f.temperature.text, "331");
    assert_eq!(f.pressure.text, "4.9");
    assert_eq!(f.flow.text, "11");
    assert_eq!(c.draft(Heat).text, "1e-");
    assert!(c.draft(Feed).submission_id.is_none());
    reject_edit(&mut c, Revert);
}

#[test]
fn reverting_the_latest_fill_keeps_exact_si_and_conflicting_edits_expire_revert() {
    let mut c = created();
    let exact = 0.202_f64;
    assert_ne!(exact * 100. / 100., exact);
    let preview_id = preview(&mut c, "comp-a", "mol/mol", "0.202\t0.198");
    c.ok(paste(
        &c,
        Accept {
            preview_id,
            index: 0,
        },
    ));
    let first = form(&c).fractions.clone();
    fill(&mut c, "24\t16");
    c.ok(paste(&c, Revert));
    assert_eq!(form(&c).fractions, first);
    reject_edit(&mut c, Revert);
    c.apply(Feed);
    assert_eq!(history(&c).current.overall_mole_fractions["comp-a"], exact);

    fill(&mut c, "24\t16");
    replace(&mut c, fraction("comp-a"), "21");
    assert!(!form(&c).can_revert_paste);
    reject_edit(&mut c, Revert);
    fill(&mut c, "23\t17");
    switch(&mut c, fraction("comp-b"), "mol/mol");
    assert!(!form(&c).can_revert_paste);
    reject_edit(&mut c, Revert);
}

#[test]
fn preview_is_bound_to_the_explicit_source_unit_current_draft_and_attached_page() {
    let mut c = created();
    let text = "0.23\t0.17\t0.25\t0.35";
    let old = preview(&mut c, "comp-a", "mol%", text);
    assert!(!form(&c).paste.as_ref().unwrap().table.valid);
    let current = preview(&mut c, "comp-a", "mol/mol", text);
    assert_ne!(old, current);
    assert!(form(&c).paste.as_ref().unwrap().table.valid);
    reject_edit(
        &mut c,
        Cancel {
            preview_id: old.clone(),
        },
    );
    reject_edit(
        &mut c,
        Accept {
            preview_id: old,
            index: 0,
        },
    );
    replace(&mut c, Flow, "11");
    assert!(form(&c).paste.is_none());
    reject_edit(
        &mut c,
        Accept {
            preview_id: current,
            index: 0,
        },
    );

    let preview_id = preview(&mut c, "comp-a", "mol/mol", text);
    switch(&mut c, fraction("comp-a"), "mol/mol");
    assert!(form(&c).paste.is_none());
    reject_edit(
        &mut c,
        Accept {
            preview_id,
            index: 0,
        },
    );
    let preview_id = preview(&mut c, "comp-a", "mol/mol", text);
    c.reattach();
    assert!(form(&c).paste.is_none());
    reject_edit(
        &mut c,
        Accept {
            preview_id,
            index: 0,
        },
    );
    assert_eq!(form(&c).flow.text, "11");
}

#[test]
fn closing_revokes_the_open_table_but_return_keeps_the_previous_draft_and_revert() {
    let mut c = created();
    fill(&mut c, "23\t17");
    let preview_id = preview(&mut c, "comp-a", "mol%", "24\t16");
    let close_id = c.close();
    assert!(form(&c).paste.is_none());
    c.send(
        ResolveClose {
            close_id,
            choice: CloseChoice::Return,
        },
        Outcome::Cancelled,
    );
    reject_edit(
        &mut c,
        Accept {
            preview_id,
            index: 0,
        },
    );
    assert_eq!(form(&c).fractions[0].cell.text, "23");
    c.ok(paste(&c, Revert));
    assert!(!c.draft(Feed).dirty);
}

#[test]
fn wrong_target_order_and_legacy_copies_cannot_receive_the_table() {
    let mut c = created();
    let command = preview_command(&c, "comp-a", "mol%", "23\t17");
    for key in ["unitId", "streamId", "draftId"] {
        let mut wire = serde_json::to_value(&command).unwrap();
        wire["payload"][key] = json!("wrong");
        denied(&mut c, serde_json::from_value(wire).unwrap());
    }
    let mut wire = serde_json::to_value(&command).unwrap();
    let ids = wire["payload"]["edit"]["componentIds"]
        .as_array_mut()
        .unwrap();
    ids.swap(0, 1);
    denied(&mut c, serde_json::from_value(wire).unwrap());
    let mut legacy = Client::open();
    let mut wire = serde_json::to_value(&command).unwrap();
    wire["payload"]["draftId"] = json!(legacy.draft(Feed).draft_id);
    denied(&mut legacy, serde_json::from_value(wire).unwrap());
}
