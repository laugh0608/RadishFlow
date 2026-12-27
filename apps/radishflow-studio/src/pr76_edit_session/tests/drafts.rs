//! Hold prepared submissions across intervening edits and host actions.
use super::*;
use crate::{
    StudioDocumentLifecycleCommand, dispatch_document_lifecycle,
    pr76_edit_session::specs::{Draft, Fields, Intent, Submission},
};
use rf_types::{
    RfResult,
    units::MeasurementUnit::{Kilowatt, Watt},
};

impl Editor {
    fn review(&mut self, unit: &str) -> &mut Draft {
        self.session
            .drafts
            .review(
                &self.app.workspace,
                &UnitId::from(unit),
                None,
                Some(&self.binding),
            )
            .unwrap()
    }

    fn draft_duty(&mut self, text: &str) -> &mut Draft {
        let draft = self.review("u-heater");
        draft.edit(|form| {
            let Fields::Heater { duty, .. } = &mut form.fields else {
                panic!("expected Heater")
            };
            duty.replace(text);
        });
        draft
    }

    fn submit(&mut self, submission: Submission) -> RfResult<bool> {
        self.session.apply_specification(
            &mut self.app,
            FlowEditAccess::Editable,
            Some(&self.binding),
            submission,
            UNIX_EPOCH,
        )
    }

    fn assert_stale(&mut self, submission: Submission) {
        let before = self.app.clone();
        let pending = self.session.drafts.pending_count();
        let error = self.submit(submission).unwrap_err();
        assert_eq!(
            error.context().diagnostic_code(),
            Some("studio.pr76.stale_specification")
        );
        assert_eq!(self.app, before);
        assert_eq!(self.session.drafts.pending_count(), pending);
    }
}

#[test]
fn equal_text_after_an_edit_or_discard_does_not_restore_submission_authority() {
    for discard in [false, true] {
        let mut e = Editor::open();
        let old = e.draft_duty("40 kW").prepare(Intent::DutyEnter).unwrap();
        e.session.drafts.remember_departure();
        assert!(e.session.drafts.departure_matches());
        if discard {
            e.session.drafts.discard(&"u-heater".into());
        } else {
            e.draft_duty("42 kW");
        }
        assert!(!e.session.drafts.departure_matches());
        let fresh = e.draft_duty("40 kW").prepare(Intent::DutyEnter).unwrap();
        assert!(!e.session.drafts.departure_matches());
        e.assert_stale(old);
        assert!(e.submit(fresh).unwrap());
        assert_eq!(e.session.drafts.pending_count(), 0);
        e.run();
        e.result(40_000.0);
    }
}

#[test]
fn reopening_the_same_saved_project_rejects_a_submission_from_its_first_session() {
    let mut e = Editor::open();
    dispatch_document_lifecycle(&mut e.app, StudioDocumentLifecycleCommand::Save).unwrap();
    let path = e.root.path().join("acyclic.rfproj.json");
    let old = e.draft_duty("40 kW").prepare(Intent::Apply).unwrap();
    let StudioProjectOpen::Editable(reopened) = read_studio_project_for_editing(&path).unwrap()
    else {
        panic!("expected the same editable project");
    };
    assert_eq!(
        reopened.workspace.document.revision,
        e.app.workspace.document.revision
    );
    assert_eq!(
        reopened.workspace.document.metadata.document_id,
        e.app.workspace.document.metadata.document_id
    );
    e.app = *reopened;
    assert!(e.session.sync(&e.app.workspace, Some(&e.binding)));
    assert_eq!(e.session.drafts.pending_count(), 0);
    let fresh = e.draft_duty("40 kW").prepare(Intent::Apply).unwrap();
    e.assert_stale(old);
    assert!(e.submit(fresh).unwrap());
}

#[test]
fn undoing_a_plan_only_edit_does_not_revalidate_the_old_checkpoint() {
    let mut e = Editor::open();
    let old = e.draft_duty("40 kW").prepare(Intent::Apply).unwrap();
    let document = e.app.workspace.document.clone();
    let plan = e.app.workspace.flow_plan.current().clone();
    let generation = e.app.workspace.flow_plan.generation().clone();
    e.heat(42_000.0);
    assert!(e.app.undo_document_command(UNIX_EPOCH).unwrap().is_some());
    assert_eq!(e.app.workspace.document, document);
    assert_eq!(e.app.workspace.flow_plan.current(), &plan);
    assert_ne!(e.app.workspace.flow_plan.generation(), &generation);
    e.assert_stale(old);
}

#[test]
fn read_only_attempt_preserves_draft_and_a_successful_submission_cannot_be_reused() {
    let mut e = Editor::open();
    let submission = e.draft_duty("40 kW").prepare(Intent::DutyEnter).unwrap();
    let before = e.app.clone();
    let error = e
        .session
        .apply_specification(
            &mut e.app,
            FlowEditAccess::ReadOnly,
            Some(&e.binding),
            submission.clone(),
            UNIX_EPOCH,
        )
        .unwrap_err();
    assert_eq!(
        error.context().diagnostic_code(),
        Some("studio.pr76.not_editable")
    );
    assert_eq!(e.app, before);
    assert_eq!(e.session.drafts.pending_count(), 1);
    assert!(e.submit(submission.clone()).unwrap());
    e.assert_stale(submission);
    assert_eq!(
        e.app.workspace.command_history.len(),
        before.workspace.command_history.len() + 1
    );
    e.run();
    e.result(40_000.0);
}

#[test]
fn temporary_power_units_and_incomplete_input_never_change_the_applied_result() {
    let mut e = Editor::open();
    e.run();
    let initial = e.result(35_000.0);
    let before = e.app.clone();
    let draft = e.draft_duty("40 kW");
    draft.edit(|f| {
        let Fields::Heater { duty, .. } = &mut f.fields else {
            panic!("expected Heater")
        };
        duty.select(Watt).unwrap();
        assert_eq!(duty.text(), "40000");
        duty.select(Kilowatt).unwrap();
        assert_eq!(duty.text(), "40");
        assert_eq!(duty.required().unwrap(), 40_000.0);
    });
    for raw in ["1e-", "40 W"] {
        let draft = e.draft_duty(raw);
        draft.edit(|f| {
            let Fields::Heater { duty, .. } = &mut f.fields else {
                panic!("expected Heater")
            };
            assert!(duty.select(Watt).is_err());
            assert_eq!(duty.input_unit(), Kilowatt);
            assert_eq!(duty.text(), raw);
        });
        assert!(draft.prepare(Intent::DutyEnter).is_err());
        assert!(draft.prepare(Intent::Apply).is_err());
        assert_eq!(e.app, before);
        assert_eq!(e.result(35_000.0), initial);
    }
    let draft = e.draft_duty("40");
    draft.edit(|f| f.pressure.replace("4.8 MPa"));
    let Err(error) = draft.prepare(Intent::DutyEnter) else {
        panic!("Enter must not commit both pressure and heat duty");
    };
    assert_eq!(
        error.context().diagnostic_code(),
        Some("studio.pr76.group_required")
    );
    assert!(draft.prepare(Intent::Apply).is_ok());
    assert_eq!(e.app, before);
    let draft = e.review("u-heater");
    draft.edit(|f| f.pressure.restore().unwrap());
    let submission = draft.prepare(Intent::DutyEnter).unwrap();
    assert!(e.submit(submission).unwrap());
    e.run();
    assert_ne!(e.result(40_000.0), initial);
}

#[test]
fn applying_one_unit_keeps_another_units_draft_and_defers_automatic_solving() {
    let mut e = Editor::open();
    e.run();
    e.review("u-feed").edit(|f| f.temperature.replace("1e-"));
    let duty = e.draft_duty("40 kW").prepare(Intent::DutyEnter).unwrap();
    assert_eq!(e.session.drafts.pending_count(), 2);
    assert!(e.submit(duty).unwrap());
    assert_eq!(e.session.drafts.pending_count(), 1);
    assert!(e.prepare().is_none());
    assert!(!e.session.busy());
    e.assert_empty();
    assert_eq!(e.review("u-feed").form().temperature.text(), "1e-");
    e.session.drafts.discard(&"u-feed".into());
    e.run();
    e.result(40_000.0);
}

#[test]
fn feed_repair_is_atomic_and_requires_explicit_resume_after_a_cp_failure() {
    let mut e = Editor::open();
    e.run();
    let initial = e.result(35_000.0);
    let feed = e.review("u-feed");
    feed.edit(|f| f.temperature.replace("299 K"));
    let invalid = feed.prepare(Intent::Apply).unwrap();
    assert!(e.submit(invalid).unwrap());
    e.run();
    let Some(Failure::Run(Pr76RunFailure::Solve(error))) = &e.session.state().failure else {
        panic!("expected Cp domain failure");
    };
    assert_eq!(
        error.error().context().diagnostic_code(),
        Some("thermo.pr76.temperature_outside_cp_domain")
    );
    let before = e.app.clone();
    let feed = e.review("u-feed");
    feed.edit(|f| {
        f.temperature.replace("330 K");
        f.pressure.replace("1e-");
    });
    assert!(feed.prepare(Intent::Apply).is_err());
    assert_eq!(e.app, before);
    let feed = e.review("u-feed");
    assert_eq!(feed.form().temperature.required().unwrap(), 330.0);
    feed.edit(|f| f.pressure.replace("5 MPa"));
    let repair = feed.prepare(Intent::Apply).unwrap();
    assert!(e.submit(repair).unwrap());
    assert!(e.prepare().is_none());
    e.assert_empty();
    assert_eq!(e.session.state().mode, Mode::Paused);
    e.session.resume();
    e.run();
    assert_ne!(e.result(35_000.0), initial);
}

#[test]
fn preview_is_read_only_and_pending_plan_edits_block_the_whole_submission() {
    use crate::pr76_edit_session::specs::Preview;
    use rf_ui::flow_plan::FlowPlanDraft;

    let mut e = Editor::open();
    e.run();
    let current = e.result(35_000.);
    let plan = FlowPlanConfiguration::Pr76 {
        heat_duties_w: Default::default(),
    };
    let pending = FlowPlanDraft::new(&e.app.workspace, plan);
    e.app.workspace.flow_plan.set_draft(pending);
    let before = e.app.clone();
    let draft = e.draft_duty("40 kW");
    draft.edit(|f| f.pressure.replace("4.8 MPa"));
    assert_eq!(draft.preview(&before).unwrap(), Preview::PendingEdits);
    let blocked = draft.prepare(Intent::Apply).unwrap();
    let error = e.submit(blocked.clone()).unwrap_err();
    assert_eq!(
        error.context().diagnostic_code(),
        Some("studio.pr76.pending_edits")
    );
    assert_eq!(e.app, before);
    assert_eq!(e.result(35_000.), current);
    e.app.workspace.flow_plan.discard_draft();
    e.assert_stale(blocked);
    let before = e.app.clone();
    let retry = e.review("u-heater");
    assert_eq!(retry.form().pressure.text(), "4.8 MPa");
    for _ in 0..2 {
        assert_eq!(retry.preview(&before).unwrap(), Preview::Ready);
    }
    let request = retry.prepare(Intent::Apply).unwrap();
    assert_eq!(e.app, before);
    assert_eq!(e.result(35_000.), current);
    assert!(e.submit(request).unwrap());
    assert_eq!(
        e.app.workspace.command_history.len(),
        before.workspace.command_history.len() + 1
    );
    assert!(e.app.undo_document_command(UNIX_EPOCH).unwrap().is_some());
    assert_eq!(
        e.app.workspace.document.flowsheet,
        before.workspace.document.flowsheet
    );
    assert_eq!(
        e.app.workspace.flow_plan.current(),
        before.workspace.flow_plan.current()
    );
}

#[test]
fn saving_or_reconfirming_the_package_keeps_text_but_invalidates_prepared_actions() {
    let mut e = Editor::open();
    e.heat(38_000.);
    let old = e.draft_duty("40 kW").prepare(Intent::Apply).unwrap();
    let checkpoint = e.app.workspace.project_departure_checkpoint();
    dispatch_document_lifecycle(&mut e.app, StudioDocumentLifecycleCommand::Save).unwrap();
    assert_ne!(checkpoint, e.app.workspace.project_departure_checkpoint());
    e.assert_stale(old);
    let second = e.review("u-heater").prepare(Intent::Apply).unwrap();
    e.binding = open_package(e.root.path());
    e.assert_stale(second);
    let current = e.review("u-heater");
    let Fields::Heater { duty, .. } = &current.form().fields else {
        panic!("expected Heater")
    };
    assert_eq!(duty.text(), "40 kW");
    let pending = current.prepare(Intent::Apply).unwrap();
    assert!(e.submit(pending).unwrap());
    e.run();
    e.result(40_000.);
}

#[test]
fn changed_target_cannot_be_rebased_over_a_dirty_form() {
    let mut e = Editor::open();
    let old = e.draft_duty("40 kW").prepare(Intent::Apply).unwrap();
    e.heat(37_000.);
    let stale = e.review("u-heater");
    assert!(stale.stale());
    assert!(stale.prepare(Intent::Apply).is_err());
    e.assert_stale(old);
    assert_eq!(e.session.drafts.pending_count(), 1);
    e.session.drafts.discard(&"u-heater".into());
    assert!(!e.review("u-heater").form().dirty());
    e.heat(35_000.);
    e.run();
    e.result(35_000.);
}

#[test]
fn outlet_and_unit_guard_the_same_feed_and_reject_a_field_of_another_quantity() {
    use rf_ui::{InputDiscardScope, InspectorTarget};
    let mut e = Editor::open();
    let outlet = InspectorTarget::Stream("s-feed".into());
    let owner = e.app.workspace.pr76_spec_owner(&outlet).unwrap();
    assert_eq!(owner, UnitId::from("u-feed"));
    e.review("u-feed").edit(|f| f.temperature.replace("333 K"));
    for target in [outlet, InspectorTarget::Unit(owner.clone())] {
        assert_eq!(
            e.session
                .drafts
                .affected(&e.app.workspace, &InputDiscardScope::Object(target)),
            vec![&owner]
        );
    }
    let before = e.app.clone();
    let feed = e.review(owner.as_str());
    feed.edit(|f| f.pressure = f.temperature.clone());
    let Err(error) = feed.prepare(Intent::Apply) else {
        panic!("temperature cannot specify pressure")
    };
    assert_eq!(
        error.context().diagnostic_code(),
        Some("studio.pr76.field_quantity")
    );
    assert_eq!(e.app, before);
}
