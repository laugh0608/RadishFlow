use std::{collections::VecDeque, ptr, time::UNIX_EPOCH};

use rf_app::{
    DocumentMetadata, FlowPlanGeneration, FlowRunAcceptance, FlowRunDisposition, FlowsheetDocument,
    RunStatus, SolveSessionState, SolveSnapshotMetadata,
    result_query::{
        FlowFailureRef, FlowResultMetadata, FlowResultOrigin, FlowResultUnavailable as Reason,
        FlowResultView::{Failed, Missing, Stale},
    },
};
use rf_model::Flowsheet;

// A host may own a non-Clone payload and reuse its local snapshot numbers.
struct Header {
    id: u32,
    revision: u64,
    summary: String,
    origin: Option<FlowResultOrigin>,
}

impl SolveSnapshotMetadata for Header {
    type Id = u32;
    type Diagnostic = String;

    fn id(&self) -> &u32 {
        &self.id
    }
    fn document_revision(&self) -> u64 {
        self.revision
    }
    fn status(&self) -> RunStatus {
        RunStatus::Converged
    }
    fn summary(&self) -> &String {
        &self.summary
    }
}

impl FlowResultMetadata for Header {
    fn origin(&self) -> Option<&FlowResultOrigin> {
        self.origin.as_ref()
    }
}

fn document(revision: u64) -> FlowsheetDocument {
    FlowsheetDocument::from_revision(
        Flowsheet::new("Flow"),
        DocumentMetadata::new("doc", "Project", UNIX_EPOCH),
        revision,
    )
}

fn entry(origin: Option<FlowResultOrigin>, summary: &str) -> Box<Header> {
    Box::new(Header {
        id: 1,
        revision: 7,
        summary: summary.into(),
        origin,
    })
}

#[test]
fn newest_publication_borrows_its_own_evidence_and_survives_revocation_of_pending_work() {
    let mut owner = FlowRunAcceptance::new_session();
    let plan = FlowPlanGeneration::fresh();
    let doc = document(7);
    let mut ticket = owner.prepare(&doc, &plan);
    let origin = ticket.result_origin("solver", None);
    assert_eq!(origin.execution().unwrap().run_id, *ticket.run_id());
    assert_eq!(
        owner.accept(&mut ticket, &doc, &plan),
        FlowRunDisposition::Applied
    );
    let local = FlowResultOrigin::local(owner.execution_qualification(&doc, &plan));
    assert!(local.execution().is_none());
    let history = VecDeque::from([entry(Some(local), "old"), entry(Some(origin), "published")]);
    let mut session = SolveSessionState::<Header>::new(7);
    session.complete_with_snapshot(&history[1]);
    let _pending = owner.prepare(&doc, &plan);
    owner.revoke();
    let current = owner.execution_qualification(&doc, &plan);
    let result = session.flow_result(&current, &history, None, |_| true);
    assert!(ptr::eq(result.current_snapshot().unwrap(), &history[1]));
    assert!(ptr::eq(result.diagnostic().unwrap(), &history[1].summary));
    let incompatible = session.flow_result(&current, &history, None, |_| false);
    assert!(matches!(
        incompatible,
        Stale {
            reason: Reason::InputChanged,
            ..
        }
    ));
    assert!(incompatible.current_snapshot().is_none());
    assert!(incompatible.diagnostic().is_none());
}

#[test]
fn equal_revision_does_not_override_changed_input_or_reopened_session() {
    let mut owner = FlowRunAcceptance::new_session();
    let plan = FlowPlanGeneration::fresh();
    let doc = document(7);
    let origin = FlowResultOrigin::local(owner.execution_qualification(&doc, &plan));
    let history = VecDeque::from([entry(Some(origin), "old")]);
    let mut session = SolveSessionState::<Header>::new(7);
    session.complete_with_snapshot(&history[0]);
    owner.input_changed();
    let changed = owner.execution_qualification(&doc, &plan);
    let reopened = FlowRunAcceptance::new_session().execution_qualification(&doc, &plan);
    let query = |current| session.flow_result(current, &history, None, |_| unreachable!());
    assert!(matches!(
        query(&changed),
        Stale {
            reason: Reason::InputChanged,
            origin: Some(_)
        }
    ));
    assert!(matches!(
        query(&reopened),
        Missing {
            reason: Reason::DifferentSession
        }
    ));
}

#[test]
fn rerun_preserves_stale_plan_until_its_history_entry_is_evicted() {
    let owner = FlowRunAcceptance::new_session();
    let doc = document(7);
    let old = owner.execution_qualification(&doc, &FlowPlanGeneration::fresh());
    let current = owner.execution_qualification(&doc, &FlowPlanGeneration::fresh());
    let mut history = VecDeque::from([entry(Some(FlowResultOrigin::local(old)), "old plan")]);
    let mut session = SolveSessionState::<Header>::new(7);
    session.complete_with_snapshot(&history[0]);
    session.mark_plan_changed();
    session.request_manual_run();
    assert!(matches!(
        session.flow_result(&current, &history, None, |_| unreachable!()),
        Stale { reason: Reason::PlanChanged, origin: Some(origin) }
            if ptr::eq(origin, history[0].origin().unwrap())
    ));
    history.pop_front();
    assert!(matches!(
        session.flow_result(&current, &history, None, |_| unreachable!()),
        Missing {
            reason: Reason::NoResult
        }
    ));
}

#[test]
fn missing_origin_never_grants_access_even_before_a_revision_change() {
    let owner = FlowRunAcceptance::new_session();
    let plan = FlowPlanGeneration::fresh();
    let history = VecDeque::from([entry(None, "legacy")]);
    let mut session = SolveSessionState::<Header>::new(7);
    session.complete_with_snapshot(&history[0]);
    let current = owner.execution_qualification(&document(7), &plan);
    assert!(matches!(
        session.flow_result(&current, &history, None, |_| unreachable!()),
        Missing {
            reason: Reason::UnqualifiedSnapshot
        }
    ));
    session.mark_document_revision_advanced(8);
    session.request_manual_run();
    let next = owner.execution_qualification(&document(8), &plan);
    assert!(matches!(
        session.flow_result(&next, &history, None, |_| unreachable!()),
        Stale {
            reason: Reason::UnqualifiedSnapshot,
            origin: None
        }
    ));
}

#[test]
fn failure_requires_matching_origin_revision_and_summary_without_history_fallback() {
    let owner = FlowRunAcceptance::new_session();
    let plan = FlowPlanGeneration::fresh();
    let current = owner.execution_qualification(&document(8), &plan);
    let origin = FlowResultOrigin::local(current.clone());
    let older = FlowResultOrigin::local(owner.execution_qualification(&document(7), &plan));
    let history = VecDeque::from([entry(Some(older.clone()), "old")]);
    let mut session = SolveSessionState::<Header>::new(7);
    session.complete_with_snapshot(&history[0]);
    let summary = String::from("failure");
    let unrelated = String::from("unrelated");
    session.hold_with_failure(8, RunStatus::Error, summary.clone());
    let query = |origin, diagnostic, document_revision| {
        let failure = FlowFailureRef {
            origin,
            diagnostic,
            document_revision,
        };
        session.flow_result(&current, &history, Some(failure), |_| unreachable!())
    };
    let accepted = query(&origin, &summary, 8);
    assert!(matches!(accepted, Failed { .. }));
    assert!(ptr::eq(accepted.diagnostic().unwrap(), &summary));
    for result in [
        query(&older, &summary, 8),
        query(&origin, &summary, 7),
        query(&origin, &unrelated, 8),
    ] {
        assert!(matches!(
            result,
            Missing {
                reason: Reason::NoResult
            }
        ));
        assert!(result.diagnostic().is_none());
    }
}
