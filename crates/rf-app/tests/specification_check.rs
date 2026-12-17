use rf_app::specification_check::{
    CheckCompletion, ModelingCheckFailure, ModelingCheckPhase, ModelingCheckState,
    SpecificationReport, SpecificationReportIdentity,
};
use rf_app::{DocumentMetadata, FlowPlanGeneration, FlowRunAcceptance, FlowsheetDocument};
use rf_model::Flowsheet;

#[derive(Debug, PartialEq, Eq)]
struct Report {
    identity: SpecificationReportIdentity,
    plan: Option<FlowPlanGeneration>,
    version: u32,
}

impl SpecificationReport for Report {
    const CONTRACT_VERSION: u32 = 1;

    fn contract_version(&self) -> u32 {
        self.version
    }
    fn identity(&self) -> &SpecificationReportIdentity {
        &self.identity
    }
    fn plan_generation(&self) -> Option<&FlowPlanGeneration> {
        self.plan.as_ref()
    }
}

fn document(id: &str) -> FlowsheetDocument {
    FlowsheetDocument::new(
        Flowsheet::new(id),
        DocumentMetadata::new(id, id, std::time::UNIX_EPOCH),
    )
}

#[test]
fn only_the_active_document_check_may_observe_a_replacement() {
    let original = document("a");
    let other = document("b");
    let mut state = ModelingCheckState::<()>::new(&original);
    let first = state.begin();
    let second = state.begin();
    let failed = Err::<Report, _>(ModelingCheckFailure::Panicked);
    let before = state.clone();
    assert_eq!(
        state.finish(&first, failed, &other),
        CheckCompletion::Ignored
    );
    assert_eq!(state, before);
    assert_eq!(
        state.finish::<Report>(&second, Err(ModelingCheckFailure::Panicked), &other),
        CheckCompletion::DocumentReplaced
    );
    assert_eq!(state.phase(), &ModelingCheckPhase::NotChecked);
    assert_ne!(state.identity().session, first.identity.session);
    assert_eq!(state.identity().document_id, other.metadata.document_id);
}

#[test]
fn owners_sharing_one_workspace_and_generation_cannot_settle_each_others_checks() {
    let doc = document("a");
    let mut runs = FlowRunAcceptance::new_session();
    let plan = FlowPlanGeneration::fresh();
    let input = runs.execution_qualification(&doc, &plan);
    let mut checks = ModelingCheckState::<()>::new(&doc);
    let mut other = checks.clone();
    let ticket = checks.begin_workspace(input.clone());
    let foreign = other.begin_workspace(input.clone());
    let before = checks.clone();
    assert_eq!(
        checks.finish_workspace::<Report>(&foreign, Err(ModelingCheckFailure::Panicked), &input),
        CheckCompletion::Ignored
    );
    assert_eq!(checks, before);
    runs.revoke();
    let revoked = runs.execution_qualification(&doc, &plan);
    assert!(!checks.needs_workspace_check(&revoked));
    let report = Report {
        identity: ticket.identity().clone(),
        plan: Some(plan.clone()),
        version: Report::CONTRACT_VERSION,
    };
    assert!(matches!(
        checks.finish_workspace(&ticket, Ok(report), &revoked),
        CheckCompletion::Current(_)
    ));
    assert_eq!(
        checks.finish_workspace::<Report>(&ticket, Err(ModelingCheckFailure::Panicked), &input),
        CheckCompletion::Ignored
    );
    assert_eq!(checks.phase(), &ModelingCheckPhase::Current);
    assert!(!checks.needs_workspace_check(&revoked));
    runs.input_changed();
    assert!(checks.needs_workspace_check(&runs.execution_qualification(&doc, &plan)));
}

#[test]
fn invalid_report_metadata_consumes_the_ticket_and_waits_for_retry() {
    let doc = document("a");
    let runs = FlowRunAcceptance::new_session();
    let plan = FlowPlanGeneration::fresh();
    let input = runs.execution_qualification(&doc, &plan);
    let mut state = ModelingCheckState::<()>::new(&doc);
    for (version, plan) in [
        (2, Some(plan.clone())),
        (1, None),
        (1, Some(FlowPlanGeneration::fresh())),
    ] {
        let ticket = state.begin_workspace(input.clone());
        let report = Report {
            identity: ticket.identity().clone(),
            plan,
            version,
        };
        assert_eq!(
            state.finish_workspace(&ticket, Ok(report), &input),
            CheckCompletion::Failed
        );
        assert_eq!(
            state.phase(),
            &ModelingCheckPhase::Failed(ModelingCheckFailure::RejectedReportIdentity)
        );
        assert!(!state.needs_workspace_check(&input));
        assert_eq!(
            state.finish_workspace::<Report>(&ticket, Err(ModelingCheckFailure::Panicked), &input),
            CheckCompletion::Ignored
        );
    }
    assert!(
        state.needs_workspace_check(
            &runs.execution_qualification(&doc, &FlowPlanGeneration::fresh())
        )
    );
}
