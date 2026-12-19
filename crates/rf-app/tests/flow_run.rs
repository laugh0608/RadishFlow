use std::time::UNIX_EPOCH;

use rf_app::{
    DocumentMetadata, FlowPlanGeneration, FlowRunAcceptance, FlowRunDiscardReason as Reason,
    FlowRunDisposition::{Applied, Discarded},
    FlowRunTicket, FlowsheetDocument,
};
use rf_model::Flowsheet;

fn document(id: &str, revision: u64) -> FlowsheetDocument {
    FlowsheetDocument::from_revision(
        Flowsheet::new("Flow"),
        DocumentMetadata::new(id, "Project", UNIX_EPOCH),
        revision,
    )
}

fn assert_rejected_once(
    session: &mut FlowRunAcceptance,
    ticket: &mut FlowRunTicket,
    document: &FlowsheetDocument,
    plan: &FlowPlanGeneration,
    reason: Reason,
) {
    let before = session.clone();
    assert_eq!(session.accept(ticket, document, plan), Discarded(reason));
    assert_eq!(*session, before);
    assert_eq!(
        session.accept(ticket, document, plan),
        Discarded(Reason::AlreadySettled)
    );
    assert_eq!(*session, before);
}

#[test]
fn transaction_clone_shares_identity_but_cannot_consume_a_ticket_twice() {
    let doc = document("same", 2);
    let plan = FlowPlanGeneration::fresh();
    let mut original = FlowRunAcceptance::new_session();
    let mut ticket = original.prepare(&doc, &plan);
    let mut candidate = original.clone();
    assert_eq!(candidate.accept(&mut ticket, &doc, &plan), Applied);
    assert_eq!(candidate.pending(), None);
    assert_eq!(
        original.accept(&mut ticket, &doc, &plan),
        Discarded(Reason::AlreadySettled)
    );
    assert_eq!(original.pending(), Some(ticket.run_id()));
}

#[test]
fn reopen_rejects_old_ticket_even_for_identical_document_revision_and_plan() {
    let doc = document("same", 2);
    let plan = FlowPlanGeneration::fresh();
    let mut old = FlowRunAcceptance::new_session();
    let mut late = old.prepare(&doc, &plan);
    let mut reopened = FlowRunAcceptance::new_session();
    let mut current = reopened.prepare(&doc, &plan);
    assert!(
        !old.qualification(&doc)
            .same_session(&reopened.qualification(&doc))
    );
    assert_rejected_once(
        &mut reopened,
        &mut late,
        &doc,
        &plan,
        Reason::DifferentSession,
    );
    assert_eq!(reopened.accept(&mut current, &doc, &plan), Applied);
}

#[test]
fn document_id_and_revision_are_checked_even_when_session_tokens_match() {
    let doc = document("saved", 7);
    let plan = FlowPlanGeneration::fresh();
    for (changed, reason) in [
        (document("other", 7), Reason::DifferentSession),
        (document("saved", 8), Reason::InputChanged),
    ] {
        let mut session = FlowRunAcceptance::new_session();
        let mut ticket = session.prepare(&doc, &plan);
        assert_rejected_once(&mut session, &mut ticket, &changed, &plan, reason);
    }
}

#[test]
fn divergent_edits_at_equal_revisions_take_precedence_over_plan_changes() {
    let doc = document("same", 3);
    let mut left = FlowRunAcceptance::new_session();
    let mut right = left.clone();
    left.input_changed();
    right.input_changed();
    let mut ticket = left.prepare(&doc, &FlowPlanGeneration::fresh());
    let a = left.qualification(&doc);
    let b = right.qualification(&doc);
    assert!(a.same_session(&b));
    assert!(!a.same_input(&b));
    assert_rejected_once(
        &mut right,
        &mut ticket,
        &doc,
        &FlowPlanGeneration::fresh(),
        Reason::InputChanged,
    );
}

#[test]
fn plan_change_precedes_epoch_revocation_without_changing_physical_inputs() {
    let doc = document("same", 3);
    let mut session = FlowRunAcceptance::new_session();
    let mut ticket = session.prepare(&doc, &FlowPlanGeneration::fresh());
    let restored = FlowPlanGeneration::fresh();
    session.revoke();
    let current = session.execution_qualification(&doc, &restored);
    assert!(
        current
            .input
            .same_input(&ticket.execution_qualification().input)
    );
    assert!(!current.same_input(ticket.execution_qualification()));
    assert_rejected_once(
        &mut session,
        &mut ticket,
        &doc,
        &restored,
        Reason::PlanChanged,
    );
}

#[test]
fn targeted_revocation_keeps_input_identity_and_rejects_only_the_old_attempt() {
    let doc = document("same", 3);
    let plan = FlowPlanGeneration::fresh();
    let mut session = FlowRunAcceptance::new_session();
    let mut old = session.prepare(&doc, &plan);
    assert!(session.revoke_run(old.run_id()));
    assert!(session.pending().is_none());
    let mut next = session.prepare(&doc, &plan);
    assert_ne!(
        next.execution_qualification(),
        old.execution_qualification()
    );
    assert!(
        next.execution_qualification()
            .same_input(old.execution_qualification())
    );
    assert_rejected_once(
        &mut session,
        &mut old,
        &doc,
        &plan,
        Reason::AcceptanceRevoked,
    );
    assert_eq!(session.accept(&mut next, &doc, &plan), Applied);
}

#[test]
fn superseded_cancellation_and_completion_leave_the_new_attempt_pending() {
    let doc = document("same", 3);
    let plan = FlowPlanGeneration::fresh();
    let mut session = FlowRunAcceptance::new_session();
    let mut first = session.prepare(&doc, &plan);
    let mut second = session.prepare(&doc, &plan);
    assert_eq!(
        first.execution_qualification(),
        second.execution_qualification()
    );
    assert_ne!(first.run_id(), second.run_id());
    assert!(!session.revoke_run(first.run_id()));
    assert_eq!(session.pending(), Some(second.run_id()));
    assert_rejected_once(&mut session, &mut first, &doc, &plan, Reason::Superseded);
    assert_eq!(session.accept(&mut second, &doc, &plan), Applied);
}
