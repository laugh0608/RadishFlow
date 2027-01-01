//! Managed F-101 edits through serialized workbench commands. The graph,
//! historical versions and v17 replay must all describe the same formal inputs.
use super::*;
use FeedEdit::{Replace, Restore, Switch};
use FeedTarget::{Flow, Fraction, Pressure, Temperature};

mod paste;
mod replay;

fn created() -> Client {
    let mut c = fresh();
    c.create("进料");
    c
}

fn running() -> Client {
    let mut c = created();
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    c.settle();
    c.readings(4.878461);
    c
}

fn history(c: &Client) -> &HistoryView {
    c.library_view().history.as_deref().unwrap()
}

fn form(c: &Client) -> &FeedDraftView {
    c.draft(Feed).feed.as_deref().unwrap()
}

fn fraction(id: &str) -> FeedTarget {
    Fraction {
        component_id: id.into(),
    }
}

fn command(c: &Client, target: FeedTarget, edit: FeedEdit) -> Command {
    EditFeed {
        draft_id: c.draft(Feed).draft_id.clone(),
        unit_id: "u-feed".into(),
        target,
        edit,
    }
}

fn replace(c: &mut Client, target: FeedTarget, text: &str) {
    c.ok(command(c, target, Replace { text: text.into() }));
}

fn switch(c: &mut Client, target: FeedTarget, unit: &str) {
    c.ok(command(c, target, Switch { unit: unit.into() }));
}

fn denied(c: &mut Client, action: Command) {
    let before = c.view.clone();
    assert!(!c.reject(action).is_empty());
    assert_eq!(c.view, before);
}

fn freeze(c: &mut Client) {
    let current = history(c).current.clone();
    c.ok(SaveVersion {
        save_id: c.view.controls.save_id.clone().unwrap(),
        name: "进料方案".into(),
        note: String::new(),
    });
    c.finish(Outcome::Accepted);
    let h = history(c);
    assert_eq!(h.saved, current);
    assert_eq!(h.versions.last().unwrap().inputs, current);
}

#[test]
fn one_feed_group_one_revision_and_one_undo_including_temperature_and_pressure_sources() {
    let mut c = running();
    let before = c.view.clone();
    let initial = history(&c).current.clone();
    assert!(!initial.temperature_specified && !initial.pressure_specified);
    let f = form(&c);
    assert_eq!(f.unit_id, "u-feed");
    assert_eq!(f.stream_id, "s-feed");
    assert_eq!(f.temperature.unit, "K");
    assert_eq!(f.pressure.unit, "MPa");
    assert_eq!(f.flow.unit, "mol/s");
    assert_eq!(f.fractions.len(), 4);
    assert!(f.fractions.iter().all(|row| row.cell.unit == "mol%"));
    assert!(f.normalized);
    let revision = c.view.graph.as_ref().unwrap().revision;
    replace(&mut c, Temperature, "331");
    replace(&mut c, Pressure, "4.8");
    replace(&mut c, Flow, "11");
    replace(&mut c, fraction("comp-b"), "17");
    assert!(!form(&c).normalized && c.draft(Feed).submission_id.is_none());
    replace(&mut c, fraction("comp-a"), "23");
    assert!(form(&c).normalized && !c.draft(Feed).can_duty_enter);
    assert_eq!(c.view.controls.pending_drafts, 1);
    assert_eq!(c.view.controls.phase, Phase::Idle);
    assert_eq!(c.view.graph, before.graph);
    assert_eq!(c.view.result, before.result);
    assert_eq!(history(&c).current, initial);
    let enter = ApplyDraft {
        submission_id: c.draft(Feed).submission_id.clone().unwrap(),
        intent: ApplyIntent::DutyEnter,
    };
    denied(&mut c, enter);
    c.apply(Feed);
    assert!(c.view.result.is_none());
    assert_eq!(c.view.controls.pending_drafts, 0);
    assert_eq!(c.view.graph.as_ref().unwrap().revision, revision + 1);
    let current = &history(&c).current;
    assert!(current.temperature_specified && current.pressure_specified);
    assert_eq!(current.feed_temperature_k, 331.);
    assert_eq!(current.feed_pressure_pa, 4_800_000.);
    assert_eq!(current.total_molar_flow_mol_s, 11.);
    assert_eq!(current.overall_mole_fractions["comp-a"], 0.23);
    assert_eq!(current.overall_mole_fractions["comp-b"], 0.17);
    c.settle();
    c.save_managed();
    replay::check(&c);
    c.ok(Undo {
        history_id: c.view.controls.history_id.clone().unwrap(),
    });
    assert!(c.view.result.is_none());
    assert_eq!(history(&c).current, initial);
    assert_ne!(history(&c).saved, initial);
    assert_eq!(c.view.graph.as_ref().unwrap().revision, revision + 2);
    c.settle();
    assert_ne!(c.readings(4.878461), before.result.unwrap().result_id);
}

#[test]
fn unit_switches_preserve_canonical_inputs_and_invalid_text_cannot_be_relabelled() {
    let mut c = running();
    let before = c.view.clone();
    switch(&mut c, Temperature, "°C");
    switch(&mut c, Pressure, "kPa");
    switch(&mut c, Flow, "kmol/h");
    switch(&mut c, fraction("comp-a"), "mol/mol");
    assert_eq!(form(&c).temperature.unit, "°C");
    assert_eq!(form(&c).pressure.text, "5000");
    assert_eq!(form(&c).flow.text, "36");
    let a = form(&c)
        .fractions
        .iter()
        .find(|r| r.component_id == "comp-a")
        .unwrap();
    assert_eq!(a.cell.text, "0.22");
    assert!(!c.draft(Feed).dirty && c.draft(Feed).submission_id.is_none());
    replace(&mut c, Flow, "1e-");
    let switch_flow = command(
        &c,
        Flow,
        Switch {
            unit: "mol/s".into(),
        },
    );
    denied(&mut c, switch_flow);
    assert_eq!(form(&c).flow.text, "1e-");
    assert_eq!(form(&c).flow.unit, "kmol/h");
    assert!(form(&c).flow.error.is_some());
    replace(&mut c, Flow, "39.6");
    replace(&mut c, Pressure, "4 MPa");
    assert!(form(&c).pressure.error.is_some());
    c.ok(command(&c, Pressure, Restore));
    assert!(!form(&c).pressure.dirty && form(&c).flow.dirty);
    assert_eq!(c.view.result, before.result);
    assert_eq!(c.view.graph, before.graph);
    c.apply(Feed);
    c.settle();
    let current = &history(&c).current;
    assert_eq!(current.total_molar_flow_mol_s, 11.);
    assert!(!current.pressure_specified && !current.temperature_specified);
    assert_eq!(
        current.overall_mole_fractions,
        history(&c).versions[0].inputs.overall_mole_fractions
    );
}

#[test]
fn missing_component_differs_from_explicit_zero_and_invalid_inputs_never_replace_a_result() {
    let mut c = running();
    let before = c.view.clone();
    for (target, text) in [
        (Pressure, "0"),
        (Flow, "-1"),
        (Temperature, "NaN"),
        (fraction("comp-a"), "-0.01"),
        (fraction("comp-b"), "101"),
    ] {
        replace(&mut c, target.clone(), text);
        assert!(c.draft(Feed).submission_id.is_none());
        assert!(c.draft(Feed).diagnostic.is_some());
        c.ok(command(&c, target, Restore));
        assert!(!c.draft(Feed).dirty);
    }
    replace(&mut c, fraction("comp-a"), "40");
    replace(&mut c, fraction("comp-b"), "");
    assert!(form(&c).total.is_none());
    assert!(c.draft(Feed).submission_id.is_none());
    assert_eq!(c.view.controls.pending_drafts, 1);
    assert_eq!(c.view.graph, before.graph);
    assert_eq!(c.view.result, before.result);
    assert_eq!(c.view.controls.phase, Phase::Idle);
    c.ok(PauseAuto);
    replace(&mut c, fraction("comp-b"), "0");
    assert!(form(&c).normalized);
    assert_eq!(form(&c).total, Some(1.0));
    c.apply(Feed);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(c.view.result.is_none() && c.view.controls.run_id.is_none());
    c.save_managed();
    let saved = history(&c).saved.clone();
    assert_eq!(saved.overall_mole_fractions.len(), 4);
    assert_eq!(saved.overall_mole_fractions["comp-b"], 0.);
    assert!(!saved.temperature_specified && !saved.pressure_specified);
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert_eq!(history(&c).current, saved);
}

#[test]
fn unknown_ids_wrong_quantity_and_stale_actions_leave_the_review_intact() {
    let mut c = created();
    let initial = c.draft(Feed).draft_id.clone();
    for (draft_id, unit_id, target, edit) in [
        (
            initial.clone(),
            "u-heater",
            Pressure,
            Replace { text: "3".into() },
        ),
        (c.draft(Heat).draft_id.clone(), "u-feed", Flow, Restore),
        (
            initial.clone(),
            "u-feed",
            fraction("comp-e"),
            Replace { text: "0".into() },
        ),
        (
            initial.clone(),
            "u-feed",
            Temperature,
            Switch { unit: "kW".into() },
        ),
        (
            initial.clone(),
            "u-feed",
            Flow,
            Replace {
                text: "1".repeat(1025),
            },
        ),
    ] {
        denied(
            &mut c,
            EditFeed {
                draft_id,
                unit_id: unit_id.into(),
                target,
                edit,
            },
        );
    }
    let old_change = command(&c, Flow, Replace { text: "9".into() });
    replace(&mut c, Pressure, "4.9");
    let old_apply = ApplyDraft {
        submission_id: c.draft(Feed).submission_id.clone().unwrap(),
        intent: ApplyIntent::Apply,
    };
    replace(&mut c, fraction("comp-d"), "34");
    c.ok(command(&c, fraction("comp-d"), Restore));
    denied(&mut c, old_change);
    denied(&mut c, old_apply.clone());
    let prior_page = ApplyDraft {
        submission_id: c.draft(Feed).submission_id.clone().unwrap(),
        intent: ApplyIntent::Apply,
    };
    c.reattach();
    denied(&mut c, old_apply);
    denied(&mut c, prior_page);
    assert_eq!(form(&c).pressure.text, "4.9");
    assert_eq!(c.view.controls.pending_drafts, 1);
    c.ok(DiscardDraft {
        draft_id: c.draft(Feed).draft_id.clone(),
    });
    assert_eq!(c.view.controls.pending_drafts, 0);
    assert!(!c.view.controls.dirty);
}

#[test]
fn fraction_switch_is_atomic_and_the_sum_uses_unrounded_mole_fractions() {
    let mut c = created();
    replace(&mut c, fraction("comp-d"), "1e-");
    let change = command(
        &c,
        fraction("comp-a"),
        Switch {
            unit: "mol/mol".into(),
        },
    );
    denied(&mut c, change);
    assert!(form(&c).fractions.iter().all(|f| f.cell.unit == "mol%"));
    replace(&mut c, fraction("comp-d"), "35");
    switch(&mut c, fraction("comp-b"), "mol/mol");
    assert!(form(&c).fractions.iter().all(|f| f.cell.unit == "mol/mol"));
    replace(&mut c, fraction("comp-c"), "0.250000002");
    assert!(!form(&c).normalized);
    assert!(c.draft(Feed).submission_id.is_none());
    replace(&mut c, fraction("comp-c"), "0.2500000005");
    assert!(form(&c).normalized && form(&c).total.unwrap() > 1.);
    assert!(c.draft(Feed).submission_id.is_some());
    c.apply(Feed);
    assert_eq!(
        history(&c).current.overall_mole_fractions["comp-c"],
        0.2500000005
    );
    assert_eq!(c.view.controls.phase, Phase::Idle);
    assert_eq!(
        c.view.issue.as_ref().unwrap().code,
        "studio.pr76.basis_required"
    );
    assert!(c.view.result.is_none());
}

#[test]
fn another_draft_defers_the_run_and_failed_pressure_repair_requires_manual_resume() {
    let mut c = running();
    c.update(Heat, "1e-");
    replace(&mut c, Pressure, "1.9");
    c.apply(Feed);
    assert!(c.view.result.is_none());
    assert_eq!(c.draft(Heat).text, "1e-");
    assert_eq!(c.view.controls.pending_drafts, 1);
    assert_eq!(c.view.controls.phase, Phase::Idle);
    c.ok(DiscardDraft {
        draft_id: c.draft(Heat).draft_id.clone(),
    });
    c.settle();
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(c.view.result.is_none());
    let issue = c.view.issue.as_ref().unwrap();
    // The step parameter check sees the actual heater outlet at execution.
    assert_eq!(issue.code, "solver.step.parameter");
    assert_eq!(issue.unit_ids, ["u-valve"]);
    assert_eq!(issue.stream_ids, ["s-heated", "s-throttled"]);
    replace(&mut c, Pressure, "5");
    c.apply(Feed);
    assert!(c.view.result.is_none() && c.view.controls.can_resume);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(history(&c).current.pressure_specified);
    c.ok(ResumeAuto);
    c.settle();
    c.readings(4.878461);
}

#[test]
fn feed_wire_requires_a_named_component_and_legacy_copies_have_no_extended_controls() {
    let mut c = Client::open();
    assert!(c.draft(Feed).feed.is_none());
    let mut wire = json!({
        "command": "edit_feed",
        "payload": {
            "draftId": c.draft(Feed).draft_id,
            "unitId": "u-feed",
            "target": { "kind": "fraction", "componentId": "comp-a" },
            "edit": { "kind": "replace", "text": "24" }
        }
    });
    let action: Command = serde_json::from_value(wire.clone()).unwrap();
    denied(&mut c, action);
    wire["payload"]["target"]["row"] = json!(1);
    assert!(serde_json::from_value::<Command>(wire.clone()).is_err());
    wire["payload"]["target"] = json!({ "kind": "fraction" });
    assert!(serde_json::from_value::<Command>(wire).is_err());
}

#[test]
fn freeze_reopen_branch_and_fork_keep_exact_inputs_and_only_eligible_versions_can_export() {
    let mut c = created();
    replace(&mut c, Pressure, "4.9");
    c.apply(Feed);
    freeze(&mut c);
    let v1 = history(&c).versions[1].clone();
    assert!(!v1.can_export_v1 && v1.inputs.pressure_specified);
    assert!(!v1.inputs.temperature_specified);
    // Same effective pressure as V0, now explicitly specified.
    replace(&mut c, Pressure, "5");
    c.apply(Feed);
    freeze(&mut c);
    let v2 = history(&c).versions[2].clone();
    let mut explicitly_specified = history(&c).versions[0].inputs.clone();
    explicitly_specified.pressure_specified = true;
    assert_eq!(v2.inputs, explicitly_specified);
    assert!(!v2.can_export_v1);
    let tree = history(&c).clone();
    let root = c.root.clone();
    drop(c);
    let mut c = Client::library(root, "27.1.1");
    c.open_entry();
    assert_eq!(history(&c), &tree);
    c.ok(ContinueVersion {
        save_id: c.view.controls.save_id.clone().unwrap(),
        snapshot_id: history(&c).versions[0].snapshot_id.clone(),
        choice: BranchChoice::Continue,
    });
    c.finish(Outcome::Accepted);
    assert_eq!(history(&c).current, tree.versions[0].inputs);
    assert!(c.view.controls.history_id.is_none());
    replace(&mut c, fraction("comp-a"), "24");
    replace(&mut c, fraction("comp-b"), "16");
    c.apply(Feed);
    freeze(&mut c);
    let branch = history(&c).versions[3].clone();
    assert_eq!(
        branch.parent_snapshot_id.as_ref(),
        Some(&tree.versions[0].snapshot_id)
    );
    assert!(!branch.can_export_v1 && !branch.inputs.pressure_specified);
    assert_eq!(branch.inputs.overall_mole_fractions["comp-a"], 0.24);
    assert_eq!(branch.inputs.overall_mole_fractions["comp-b"], 0.16);
    c.ok(CloseCase);
    c.list();
    let source = &c.library_view().entries[0];
    let case_id = source.case_id.clone();
    let preview_id = source.preview_id.clone().unwrap();
    let manifest = index(&c.root, &case_id);
    let before = fs::read(&manifest).unwrap();
    c.ok(PreviewExport {
        case_id: case_id.clone(),
        preview_id: preview_id.clone(),
    });
    c.finish(Outcome::Accepted);
    let Some(DeliveryView::Preview {
        history: overview,
        export_id,
        ..
    }) = c.library_view().delivery.as_deref()
    else {
        panic!("export preview missing")
    };
    assert!(overview.versions[0].can_export_v1);
    assert_eq!(overview.versions[3], branch);
    let export_id = export_id.clone();
    for v in [&v1, &v2, &branch] {
        let choose = ChooseExport {
            export_id: export_id.clone(),
            snapshot_id: v.snapshot_id.clone(),
            disclose: false,
        };
        assert_eq!(c.reject(choose), "studio.delivery.feed_outside_v1");
        assert!(c.w.take_picker().is_none());
    }
    c.ok(DismissDelivery);
    c.ok(PreviewFork {
        case_id: case_id.clone(),
        preview_id,
    });
    c.finish(Outcome::Accepted);
    let fork_id = c.library_view().fork.as_ref().unwrap().fork_id.clone();
    c.ok(ForkCase {
        fork_id,
        snapshot_id: branch.snapshot_id.clone(),
        name: "复刻进料".into(),
    });
    c.finish(Outcome::Accepted);
    let fork = c.library_view().active.as_ref().unwrap();
    assert_ne!(fork.case_id, case_id);
    assert_eq!(
        fork.origin.as_ref().unwrap().snapshot_id,
        branch.snapshot_id
    );
    assert_eq!(fs::read(manifest).unwrap(), before);
    let h = history(&c);
    assert_eq!(h.versions.len(), 1);
    assert_eq!(h.current, branch.inputs);
    assert_eq!(h.versions[0].sha256, branch.sha256);
    assert!(!h.versions[0].can_export_v1);
}
