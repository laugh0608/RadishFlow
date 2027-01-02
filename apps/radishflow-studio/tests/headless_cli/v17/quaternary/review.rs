//! Run the same files through Studio's read-only API and the v17 subprocess.
use super::*;
use examples::{acyclic_example, read_json};
use radishflow_studio::{
    StudioProjectOpen,
    pr76_review::{Pr76ReviewJob, Pr76ReviewSession, Pr76RunFailure},
    read_studio_project_for_review,
};
use rf_app::{
    FlowRunDiscardReason::{AcceptanceRevoked, DifferentSession, InputChanged},
    FlowRunDisposition::{Applied, Discarded},
};
use rf_property_package::{PackageFailureKind, PackageResult};
use rf_solver::pr76_execution::{Pr76FlowExecutionError, Pr76FlowExecutionOutcome as Outcome};

fn open(path: &Path) -> Pr76ReviewSession {
    let StudioProjectOpen::ReadOnly(review) = read_studio_project_for_review(path).unwrap() else {
        panic!("legacy GUI must keep PR76 read-only");
    };
    let session = Pr76ReviewSession::open(&review).unwrap();
    assert!(session.package().is_none());
    assert!(session.pending().is_none());
    assert!(session.result().is_none());
    session
}

fn prepare(session: &mut Pr76ReviewSession, f: &Fixture) -> PackageResult<Pr76ReviewJob> {
    session.prepare(
        &f.root.join("full-manifest.json"),
        &f.root.join("full-payload.json"),
    )
}

fn run(session: &mut Pr76ReviewSession, f: &Fixture) {
    let job = prepare(session, f).unwrap();
    let id = job.run_id().clone();
    assert_eq!(session.pending(), Some(&id));
    assert!(session.result().is_none());
    let mut progress = 0;
    let completion = job.execute(|_| progress += 1);
    assert!(progress > 0);
    assert_eq!(session.accept(completion).unwrap(), Applied);
    assert!(session.pending().is_none());
    assert_eq!(session.result().unwrap().run_id, id);
}

#[path = "../../../support/pr76_snapshot.rs"]
mod pr76_snapshot;
use pr76_snapshot::wire;

pub(super) fn assert_same_run(f: &Fixture, file: &str, reply: &Value) {
    let before = inventory(&f.root);
    let mut session = open(&f.root.join(file));
    let identity = &reply["project"];
    assert_eq!(
        identity["document_id"],
        session.document().metadata.document_id.to_string()
    );
    assert_eq!(identity["flow_revision"], session.document().revision);
    assert_eq!(identity["file_sha256"], session.file_sha256());
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow["method"], session.plan().method_version_label());
    run(&mut session, f);
    let (descriptor, provenance) = session.package().unwrap();
    let package = &flow["property_package"];
    assert_eq!(package["package_id"], descriptor.manifest.package_id);
    assert_eq!(package["version"], descriptor.manifest.version);
    assert_eq!(
        package["payload_fingerprint"],
        provenance.payload_fingerprint
    );
    pr76_snapshot::assert_snapshot(flow, session.result().unwrap().outcome.as_ref().unwrap());
    assert_eq!(inventory(&f.root), before);
}

#[test]
fn same_path_replacement_rejects_queued_work_and_invalidates_published_results() {
    let outlet_temperature = |session: &Pr76ReviewSession| {
        let Ok(Outcome::Acyclic(snapshot)) = &session.result().unwrap().outcome else {
            panic!("expected a converged heater");
        };
        snapshot.streams[&StreamId::new("s-heated")].temperature_k
    };
    let f = acyclic_example();
    let mut session = open(&f.root.join("acyclic.rfproj.json"));
    run(&mut session, &f);
    let original_temperature = outlet_temperature(&session);
    let (desc, provenance) = session.package().unwrap();
    let identity = desc.manifest.clone();
    let first = provenance.payload_fingerprint.clone();

    let job = prepare(&mut session, &f).unwrap();
    assert!(session.result().is_none());
    let queued = job.execute(|_| {});
    let mut replacement = payload();
    replacement.components[0].critical_temperature_k += 1.0;
    let (_, _, second) = write_pr76_package(&f.root, "full", &replacement);
    assert_ne!(first, second);
    assert_eq!(
        session.accept(queued).unwrap_err().kind,
        PackageFailureKind::MetadataMismatch
    );
    assert!(session.pending().is_none());
    assert!(session.package().is_none());
    assert!(session.result().is_none());

    run(&mut session, &f);
    let (desc, provenance) = session.package().unwrap();
    assert_eq!(desc.manifest.package_id, identity.package_id);
    assert_eq!(desc.manifest.version, identity.version);
    assert_eq!(provenance.payload_fingerprint, second);
    let updated_temperature = outlet_temperature(&session);
    assert_ne!(updated_temperature, original_temperature);
    let (code, reply) = f.v3("execute", &read_json(&f.root.join("execute-acyclic.json")));
    assert_eq!(code, 0, "{reply}");
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow["property_package"]["payload_fingerprint"], second);
    assert_eq!(
        flow["streams"]["s-heated"]["temperature_k"],
        wire(json!(updated_temperature))
    );
    session.revalidate_package().unwrap();
    assert!(session.result().is_some());
    write_pr76_package(&f.root, "full", &payload());
    assert_eq!(
        session.revalidate_package().unwrap_err().kind,
        PackageFailureKind::MetadataMismatch
    );
    assert!(session.result().is_none());

    run(&mut session, &f);
    assert_eq!(outlet_temperature(&session), original_temperature);
    let mut invalid = payload();
    invalid.binary_interactions.remove(0);
    write_pr76_package(&f.root, "full", &invalid);
    assert_eq!(
        prepare(&mut session, &f).unwrap_err().kind,
        PackageFailureKind::InvalidData
    );
    assert!(session.result().is_none());
    assert!(session.package().is_none());
    assert!(session.pending().is_none());
}

#[test]
fn eos_domain_failure_and_repair_require_fresh_results_in_both_hosts() {
    let f = acyclic_example();
    let request = read_json(&f.root.join("execute-acyclic.json"));
    let mut session = open(&f.root.join("acyclic.rfproj.json"));
    run(&mut session, &f);
    let initial = session.result().unwrap().run_id.clone();
    let original = session.package().unwrap().1.payload_fingerprint.clone();
    let mut limited = payload();
    limited.binary_interactions[1].validity_domain = rf_store::StoredValidityDomain::undeclared()
        .with_pressure_range_pa(3_000_000.0, 5_000_000.0);
    let (_, _, changed) = write_pr76_package(&f.root, "full", &limited);
    assert_ne!(original, changed);
    assert_eq!(
        session.revalidate_package().unwrap_err().kind,
        PackageFailureKind::MetadataMismatch
    );
    assert!(session.result().is_none());
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 4);
    let failed = &reply["queries"][0]["value"];
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["property_package"]["payload_fingerprint"], changed);
    run(&mut session, &f);
    let rejected = session.result().unwrap();
    assert_ne!(initial, rejected.run_id);
    let Err(Pr76RunFailure::Solve(error)) = &rejected.outcome else {
        panic!("the intermediate valve cannot publish an out-of-domain stream");
    };
    assert_eq!(failed["diagnostic"]["message"], error.error().message());
    assert_eq!(
        failed["diagnostic"]["code"].as_str(),
        error.error().context().diagnostic_code()
    );
    let rejected_id = rejected.run_id.clone();
    let (_, _, repaired) = write_pr76_package(&f.root, "full", &payload());
    assert_eq!(repaired, original);
    assert_eq!(
        session.revalidate_package().unwrap_err().kind,
        PackageFailureKind::MetadataMismatch
    );
    assert!(session.result().is_none());
    let (code, success) = f.v3("execute", &request);
    assert_eq!(code, 0, "{success}");
    let flow = &success["queries"][0]["value"];
    assert_eq!(flow["property_package"]["payload_fingerprint"], original);
    assert_acyclic_balances(flow, DUTY_W);
    run(&mut session, &f);
    let fresh = session.result().unwrap();
    assert_ne!(fresh.run_id, initial);
    assert_ne!(fresh.run_id, rejected_id);
    pr76_snapshot::assert_snapshot(flow, fresh.outcome.as_ref().unwrap());
}

#[test]
fn changing_back_to_the_same_package_and_reopening_never_restore_old_tickets() {
    let f = acyclic_example();
    let path = f.root.join("acyclic.rfproj.json");
    let mut session = open(&path);
    let first = prepare(&mut session, &f).unwrap();
    let id = first.run_id().clone();
    let queued = first.execute(|_| {});
    let mut tp_only = payload();
    tp_only.components[0].ideal_gas_enthalpy = None;
    write_pr76_package(&f.root, "full", &tp_only);
    let failed = prepare(&mut session, &f)
        .unwrap()
        .execute(|_| panic!("missing enthalpy must block solve"));
    write_pr76_package(&f.root, "full", &payload());
    let current = prepare(&mut session, &f).unwrap();
    assert!(!session.cancel(&id));
    assert_eq!(session.accept(queued).unwrap(), Discarded(InputChanged));
    assert_eq!(session.pending(), Some(current.run_id()));
    assert_eq!(session.accept(current.execute(|_| {})).unwrap(), Applied);
    assert_eq!(session.accept(failed).unwrap(), Discarded(InputChanged));
    assert!(session.result().unwrap().outcome.is_ok());

    let queued = prepare(&mut session, &f).unwrap().execute(|_| {});
    let mut reopened = open(&path);
    assert_eq!(reopened.file_sha256(), session.file_sha256());
    let current = prepare(&mut reopened, &f).unwrap();
    assert_eq!(
        reopened.accept(queued).unwrap(),
        Discarded(DifferentSession)
    );
    assert_eq!(reopened.pending(), Some(current.run_id()));
    assert!(reopened.result().is_none());
    assert_eq!(reopened.accept(current.execute(|_| {})).unwrap(), Applied);
}

#[test]
fn cancel_before_start_during_solve_and_after_completion_revokes_only_that_run() {
    use std::sync::mpsc::sync_channel;
    use std::time::Duration;

    let f = acyclic_example();
    save_v4_pr76(
        &f.root,
        "recycle.rfproj.json",
        recycle::project(100, StoredPr76TearInitialization::ZeroFlowsAndEnthalpy),
    );
    for file in ["acyclic.rfproj.json", "recycle.rfproj.json"] {
        let mut session = open(&f.root.join(file));
        let job = prepare(&mut session, &f).unwrap();
        assert!(session.cancel(job.run_id()));
        let stopped = job.execute(|_| panic!("cancelled before start"));
        assert_eq!(
            session.accept(stopped).unwrap(),
            Discarded(AcceptanceRevoked)
        );

        let job = prepare(&mut session, &f).unwrap();
        let id = job.run_id().clone();
        let (started, wait) = sync_channel(0);
        let (resume, paused) = sync_channel(0);
        let worker = std::thread::spawn(move || {
            let mut seen = false;
            job.execute(|_| {
                assert!(!seen, "unexpected progress after cancellation");
                seen = true;
                started.send(()).unwrap();
                paused.recv().unwrap();
            })
        });
        wait.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(session.cancel(&id));
        assert!(!session.cancel(&id));
        resume.send(()).unwrap();
        assert_eq!(
            session.accept(worker.join().unwrap()).unwrap(),
            Discarded(AcceptanceRevoked)
        );
        assert!(session.result().is_none());

        let job = prepare(&mut session, &f).unwrap();
        let id = job.run_id().clone();
        let queued = job.execute(|_| {});
        assert!(session.cancel(&id));
        assert_eq!(
            session.accept(queued).unwrap(),
            Discarded(AcceptanceRevoked)
        );
        assert!(session.result().is_none());
        run(&mut session, &f);
        assert!(session.result().unwrap().outcome.is_ok());
    }
}

#[test]
fn tp_only_keeps_the_same_package_diagnostic_and_never_starts_the_solver() {
    let f = acyclic_example();
    let mut tp_only = payload();
    tp_only.components[0].ideal_gas_enthalpy = None;
    let (_, _, fingerprint) = write_pr76_package(&f.root, "full", &tp_only);
    let mut request = read_json(&f.root.join("execute-acyclic.json"));
    request["queries"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"pkg","query":{"kind":"property_package"}}));
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 4, "{reply}");
    assert_eq!(reply["error"]["code"], "run_start_failed");
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow["status"], "failed");
    assert_eq!(flow["diagnostic"], reply["error"]["details"]["diagnostic"]);
    assert_eq!(flow["property_package"]["payload_fingerprint"], fingerprint);
    assert_eq!(
        reply["queries"][1]["value"]["provenance"]["payload_fingerprint"],
        fingerprint
    );
    let mut session = open(&f.root.join("acyclic.rfproj.json"));
    let job = prepare(&mut session, &f).unwrap();
    let completion = job.execute(|_| panic!("unexpected solver checkpoint"));
    assert_eq!(session.accept(completion).unwrap(), Applied);
    let Err(Pr76RunFailure::MissingEnthalpy(error)) = &session.result().unwrap().outcome else {
        panic!("expected preflight failure");
    };
    assert_eq!(
        error.context().diagnostic_code(),
        Some("property_package.pr76.missing_enthalpy_model")
    );
    assert_eq!(
        error.context().diagnostic_code(),
        flow["diagnostic"]["code"].as_str()
    );
    assert_eq!(
        session.package().unwrap().1.payload_fingerprint,
        fingerprint
    );
}

#[test]
fn failed_solves_keep_the_core_diagnostic_and_recycle_evidence() {
    for (project, id, expected) in [
        (
            acyclic_with_feed(299.0, &FEED),
            "doc-pr76-acyclic",
            "thermo.pr76.temperature_outside_cp_domain",
        ),
        (
            recycle::project(1, StoredPr76TearInitialization::ZeroFlowsAndEnthalpy),
            "doc-pr76-recycle",
            "solver.pr76_recycle.iteration_limit",
        ),
    ] {
        let f = Fixture::empty();
        let (request, _, _) = query_project(&f, project, id);
        let (code, reply) = f.v3("execute", &request);
        assert_eq!(code, 4, "{reply}");
        assert_eq!(reply["error"]["code"], "run_failed");
        let flow = &reply["queries"][0]["value"];
        assert!(flow.get("streams").is_none());
        assert_eq!(flow["diagnostic"]["code"], expected);

        let before = inventory(&f.root);
        let mut session = open(&f.root.join("quaternary.rfproj.json"));
        run(&mut session, &f);
        let Err(Pr76RunFailure::Solve(error)) = &session.result().unwrap().outcome else {
            panic!("expected structured solver error");
        };
        assert_eq!(error.error().context().diagnostic_code(), Some(expected));
        assert_eq!(flow["diagnostic"]["message"], error.error().message());
        match error {
            Pr76FlowExecutionError::Acyclic(_) => assert_eq!(id, "doc-pr76-acyclic"),
            Pr76FlowExecutionError::Recycle(report) => {
                assert_eq!(id, "doc-pr76-recycle");
                assert_eq!(report.trace.len(), 1);
                assert!(report.last_evaluation.is_some());
            }
        }
        assert_eq!(inventory(&f.root), before);
    }
}

#[test]
fn review_cannot_bypass_unknown_capabilities_or_package_source_restrictions() {
    let f = acyclic_example();
    let path = f.root.join("acyclic.rfproj.json");
    let mut session = open(&path);
    let mut project = read_json(&path);
    project["requiredCapabilities"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"radishflow.future","version":1}));
    fs::write(&path, serde_json::to_vec(&project).unwrap()).unwrap();
    let StudioProjectOpen::ReadOnly(review) = read_studio_project_for_review(&path).unwrap() else {
        panic!("unknown capability became editable");
    };
    assert_eq!(
        Pr76ReviewSession::open(&review)
            .unwrap_err()
            .context()
            .diagnostic_code(),
        Some("studio.pr76_review.unsupported_project")
    );

    let manifest = f.root.join("full-manifest.json");
    let mut data = read_json(&manifest);
    data["source"] = json!("remote-derived-package");
    data["leaseRequired"] = json!(true);
    fs::write(manifest, serde_json::to_vec(&data).unwrap()).unwrap();
    assert_eq!(
        prepare(&mut session, &f).unwrap_err().kind,
        PackageFailureKind::UnsupportedSource
    );
    assert!(session.package().is_none());
    assert!(session.pending().is_none());
}

#[test]
fn cli_does_not_substitute_pr76_for_a_different_v4_plan() {
    let f = acyclic_example();
    let mut project = acyclic_with_feed(330.0, &FEED);
    project.steady_state_plan = StoredFlowPlan::Acyclic;
    let hash = save_v4_pr76(&f.root, "other.rfproj.json", project);
    let mut request = read_json(&f.root.join("execute-acyclic.json"));
    request["project"] = json!("other.rfproj.json");
    request["expected_project"]["file_sha256"] = json!(hash);
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 2, "{reply}");
    assert_eq!(reply["error"]["code"], "action_rejected");
    assert_eq!(reply["steps"][0]["outcome"], "rejected");
    assert_eq!(reply["queries"][0]["value"], json!({"status":"not_run"}));
}
