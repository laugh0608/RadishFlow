use std::{collections::VecDeque, ptr, time::UNIX_EPOCH};

use rf_app::{
    DocumentMetadata, FlowPlanGeneration, FlowRunAcceptance, FlowRunDisposition, FlowsheetDocument,
    RunStatus, SolveSessionState, SolveSnapshotMetadata,
    result_query::{
        FlowActionSnapshot, FlowFailureRef, FlowResultGuard, FlowResultMetadata, FlowResultOrigin,
        FlowResultUnavailable as Reason,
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Acyclic,
    Recycle,
}

struct Record {
    header: Header,
    sequence: u64,
    kind: Kind,
}

impl std::ops::Deref for Record {
    type Target = Header;

    fn deref(&self) -> &Header {
        &self.header
    }
}

impl FlowActionSnapshot for Record {
    type Kind = Kind;

    fn sequence(&self) -> u64 {
        self.sequence
    }

    fn payload_kind(&self) -> Kind {
        self.kind
    }
}

fn entry(origin: Option<FlowResultOrigin>, summary: &str) -> Record {
    Record {
        header: Header {
            id: 1,
            revision: 7,
            summary: summary.into(),
            origin,
        },
        sequence: 1,
        kind: Kind::Acyclic,
    }
}

#[test]
fn action_guard_rechecks_id_sequence_kind_and_owner_without_cloning_the_record() {
    let mut owner = FlowRunAcceptance::new_session();
    let plan = FlowPlanGeneration::fresh();
    let doc = document(7);
    let current = owner.execution_qualification(&doc, &plan);
    let origin = owner.prepare(&doc, &plan).result_origin("solver", None);
    let mut history = VecDeque::from([entry(Some(origin), "ok")]);
    let mut session = SolveSessionState::<Header>::new(7);
    session.complete_with_snapshot(&history[0]);
    let guard =
        FlowResultGuard::capture(&session.flow_result(&current, &history, None, |_| true)).unwrap();
    assert_eq!(
        Some(guard.clone()),
        FlowResultGuard::from_snapshot(&history[0])
    );
    session.request_manual_run();
    assert!(guard.is_current(&session.flow_result(&current, &history, None, |_| true)));
    assert!(!guard.is_current_failure(&session.flow_result(&current, &history, None, |_| true)));

    // Keep the origin fixed and change only one part of the snapshot key at a time.
    for (id, sequence, kind) in [
        (2, 1, Kind::Acyclic),
        (1, 2, Kind::Acyclic),
        (1, 1, Kind::Recycle),
    ] {
        history[0].header.id = id;
        history[0].sequence = sequence;
        history[0].kind = kind;
        session.complete_with_snapshot(&history[0]);
        let replaced = session.flow_result(&current, &history, None, |_| true);
        assert!(replaced.current_snapshot().is_some());
        assert!(!guard.is_current(&replaced));
    }
    history[0].kind = Kind::Acyclic;
    let reopened = FlowRunAcceptance::new_session().execution_qualification(&doc, &plan);
    let foreign = session.flow_result(&reopened, &history, None, |_| true);
    let stale = session.flow_result(&current, &history, None, |_| false);
    for result in [foreign, stale] {
        assert!(FlowResultGuard::capture(&result).is_none());
        assert!(!guard.is_current(&result));
    }
}

#[test]
fn repair_guard_rechecks_the_failure_summary_and_publication() {
    let owner = FlowRunAcceptance::new_session();
    let current = owner.execution_qualification(&document(7), &FlowPlanGeneration::fresh());
    let origin = FlowResultOrigin::local(current.clone());
    let mut history = VecDeque::from([entry(Some(origin.clone()), "ok")]);
    let mut session = SolveSessionState::<Header>::new(7);
    let failure = String::from("failed");
    let other = String::from("different failure");
    let query = |session: &SolveSessionState<Header>, origin, diagnostic| {
        session.flow_result(
            &current,
            &history,
            Some(FlowFailureRef {
                origin,
                diagnostic,
                document_revision: 7,
            }),
            |_| true,
        )
    };
    session.hold_with_failure(7, RunStatus::Error, failure.clone());
    let guard = FlowResultGuard::capture(&query(&session, &origin, &failure)).unwrap();
    assert!(guard.is_current_failure(&query(&session, &origin, &failure)));
    session.hold_with_failure(7, RunStatus::Error, other.clone());
    assert!(!guard.is_current(&query(&session, &origin, &other)));
    session.hold_with_failure(7, RunStatus::Error, failure.clone());
    let repeated = FlowResultOrigin::local(current.clone());
    assert!(!guard.is_current(&query(&session, &repeated, &failure)));
    session.complete_with_snapshot(&history[0]);
    assert!(!guard.is_current(&session.flow_result(&current, &history, None, |_| true)));
    history[0].header.origin = None;
    assert!(FlowResultGuard::from_snapshot(&history[0]).is_none());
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

mod stream_variables {
    use super::*;
    use rf_app::stream_query::{
        PhaseResultRef, StreamField, StreamResultRef, StreamResults, StreamSnapshot, StreamValue,
        ValueSource,
    };
    use rf_model::{Component, MaterialStreamState, StreamId};

    impl StreamSnapshot for Header {
        fn sequence(&self) -> u64 {
            3
        }
        fn stream(
            &self,
            id: &StreamId,
        ) -> Option<StreamResultRef<'_, impl Iterator<Item = PhaseResultRef<'_>>>> {
            (id.as_str() == "s").then(|| StreamResultRef {
                temperature_k: 315.0,
                pressure_pa: 210_000.0,
                total_molar_flow_mol_s: 0.0,
                overall_mole_fractions: &[],
                phases: std::iter::once(PhaseResultRef {
                    label: "vapor",
                    phase_fraction: 1.0,
                    composition: &[],
                    molar_enthalpy_j_per_mol: None,
                }),
            })
        }
    }

    fn assert_catalog_matches_values(doc: &FlowsheetDocument, results: &StreamResults<'_, Header>) {
        use rf_app::variable_reference::{VariableField, VariableSection};
        for stream in ["s", "absent"] {
            let id = StreamId::new(stream);
            let mut keys = Vec::new();
            doc.visit_stream_field_keys(&id, results, |section, field| {
                keys.push((section, VariableField::from(field)));
            });
            let mut values = Vec::new();
            doc.visit_stream_variables(&id, results, |field, _, source| {
                let section = match source {
                    ValueSource::DocumentInput | ValueSource::StreamTemplate => {
                        VariableSection::Inputs
                    }
                    ValueSource::SolveResult { .. } | ValueSource::NoResult => {
                        VariableSection::Results
                    }
                };
                values.push((section, VariableField::from(field)));
            });
            assert_eq!(keys, values);
        }
    }

    #[test]
    fn inputs_keep_project_order_extra_components_and_the_difference_between_missing_and_zero() {
        let mut doc = document(7);
        let flow = &mut doc.flowsheet;
        for id in ["b", "c"] {
            flow.insert_component(Component::new(id, id)).unwrap();
        }
        let mut stream = MaterialStreamState::new("s", "feed");
        stream.overall_mole_fractions = [("a".into(), 1.0), ("c".into(), 0.0)].into();
        flow.insert_stream(stream).unwrap();
        let mut fractions = vec![];
        let results = StreamResults::<Header>::from_snapshots(7, None, None);
        assert_catalog_matches_values(&doc, &results);
        doc.visit_stream_variables(&"s".into(), &results, |field, value, source| {
            if let StreamField::MoleFraction(component) = field {
                fractions.push((component.to_owned(), value, source));
            }
        });
        assert_eq!(
            fractions,
            [
                (
                    "b".into(),
                    StreamValue::Unspecified,
                    ValueSource::DocumentInput
                ),
                (
                    "c".into(),
                    StreamValue::Number(0.),
                    ValueSource::DocumentInput
                ),
                (
                    "a".into(),
                    StreamValue::Number(1.),
                    ValueSource::DocumentInput
                ),
                ("b".into(), StreamValue::Missing, ValueSource::NoResult),
                ("c".into(), StreamValue::Missing, ValueSource::NoResult),
            ]
        );
        doc.visit_stream_variables(&"absent".into(), &results, |_, _, _| {
            panic!("absent stream")
        });
    }

    #[test]
    fn stale_numbers_are_withheld_while_missing_phase_enthalpy_stays_missing() {
        let mut doc = document(7);
        doc.flowsheet
            .insert_stream(MaterialStreamState::new("s", "feed"))
            .unwrap();
        let mut owner = FlowRunAcceptance::new_session();
        let plan = FlowPlanGeneration::fresh();
        let current = owner.execution_qualification(&doc, &plan);
        let history = VecDeque::from([entry(Some(FlowResultOrigin::local(current.clone())), "ok")]);
        let mut session = SolveSessionState::<Header>::new(7);
        session.complete_with_snapshot(&history[0]);
        let query = |input| session.flow_result(input, &history, None, |_| true);
        let read = |results| {
            assert_catalog_matches_values(&doc, &results);
            let mut values = Vec::new();
            doc.visit_stream_variables(&"s".into(), &results, |_, value, source| {
                if !matches!(source, ValueSource::DocumentInput) {
                    values.push((value, source));
                }
            });
            values
        };
        let source = ValueSource::SolveResult {
            snapshot: 1,
            revision: 7,
            sequence: 3,
        };
        let live = read(StreamResults::from_view(query(&current), || unreachable!()));
        assert_eq!(live[2], (StreamValue::Number(0.), source.clone()));
        assert_eq!(live[3], (StreamValue::Number(1.), source.clone()));
        assert_eq!(live[4], (StreamValue::Missing, source.clone()));
        owner.input_changed();
        let changed = owner.execution_qualification(&doc, &plan);
        let stale = read(StreamResults::from_view(query(&changed), || history.back()));
        assert_eq!(&stale[..4], vec![(StreamValue::Stale, source.clone()); 4]);
        assert_eq!(stale[4], (StreamValue::Missing, source));
        let reopened = FlowRunAcceptance::new_session().execution_qualification(&doc, &plan);
        let missing = read(StreamResults::from_view(
            query(&reopened),
            || unreachable!(),
        ));
        assert_eq!(
            missing,
            vec![(StreamValue::Missing, ValueSource::NoResult); 3]
        );
    }
}
