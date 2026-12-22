//! A converged return stream can seed a new v4 project. The CLI never persists results.
use super::*;

const COOLER_W: f64 = -20_000.0;
const METHOD: &str = "radishflow.pr76-single-tear-recycle/1";

pub(super) fn project(budget: usize, initial: StoredPr76TearInitialization) -> StoredProjectV4 {
    let mut project = recycle_with_feed(350.0, &FEED);
    let StoredFlowPlan::Pr76Recycle(saved) = &mut project.steady_state_plan else {
        unreachable!()
    };
    saved.max_iteration_evaluations = budget;
    saved.acceleration = StoredPr76Acceleration::DirectSubstitution;
    saved.tear.initialization = initial;
    project
}

fn execute(budget: usize, initial: StoredPr76TearInitialization, expected_exit: i32) -> Value {
    let f = Fixture::empty();
    let (request, fingerprint, plan) =
        query_project(&f, project(budget, initial), "doc-pr76-recycle");
    assert_eq!(plan["kind"], "pr76_single_tear_recycle");
    assert_eq!(plan["tear_stream_id"], "s-rec");
    assert_eq!(plan["heat_duties_w"]["u-cooler"], COOLER_W);
    assert_eq!(plan["max_iteration_evaluations"], budget);
    assert_eq!(plan["acceleration"]["kind"], "direct_substitution");

    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, expected_exit, "{reply}");
    for key in ["document_id", "file_sha256"] {
        assert_eq!(reply["project"][key], request["expected_project"][key]);
    }
    let flow = &reply["queries"][0]["value"];
    assert_eq!(reply["steps"][0]["result"], *flow);
    assert_eq!(flow["method"], METHOD);
    assert_eq!(flow["property_package"]["payload_fingerprint"], fingerprint);

    // A fresh process reads the same project without inheriting either outcome.
    let (code, fresh) = f.v3(
        "query",
        &json!({
            "schema_version": 17, "project": request["project"], "queries": request["queries"]
        }),
    );
    assert_eq!(code, 0, "{fresh}");
    assert_eq!(fresh["queries"][0]["value"], json!({"status":"not_run"}));
    reply
}

#[test]
fn cold_recycle_exhausts_one_evaluation_without_returning_partial_streams() {
    let reply = execute(1, StoredPr76TearInitialization::ZeroFlowsAndEnthalpy, 4);
    assert_eq!(reply["error"]["code"], "run_failed");
    assert_eq!(reply["steps"][0]["outcome"], "failed");
    assert_eq!(reply["steps"][0]["error"], reply["error"]);
    let diagnostic = &reply["error"]["details"]["diagnostic"];
    assert_eq!(diagnostic["code"], "solver.pr76_recycle.iteration_limit");
    let flow = &reply["queries"][0]["value"];
    // No last iterate, final units, or verification summary on budget exhaustion.
    assert_eq!(
        *flow,
        json!({
            "status": "failed", "method": METHOD,
            "property_package": flow["property_package"], "diagnostic": diagnostic
        })
    );
}

#[test]
fn verified_recycle_restarts_with_one_evaluation_and_a_fresh_verification() {
    let cold = execute(100, StoredPr76TearInitialization::ZeroFlowsAndEnthalpy, 0);
    let flow = assert_converged(&cold);
    // The trace counts the verification pass in addition to the budgeted iterations.
    assert!((3..=101).contains(&flow["recycle"]["iterations"].as_u64().unwrap()));
    let tear = &flow["streams"]["s-rec"];
    let initial = StoredPr76TearInitialization::ComponentFlowsAndEnthalpy {
        component_flows_mol_s: FEED
            .map(|(id, _, _)| (ComponentId::new(id), component_flow(tear, id)))
            .into(),
        enthalpy_flow_w: enthalpy_flow(tear),
        pressure_pa: tear["pressure_pa"].as_f64().unwrap(),
    };

    let warm = execute(1, initial, 0);
    let restarted = assert_converged(&warm);
    assert_ne!(
        cold["project"]["file_sha256"],
        warm["project"]["file_sha256"]
    );
    assert_eq!(flow["property_package"], restarted["property_package"]);
    assert_eq!(restarted["recycle"]["iterations"], 2);
    for s in ["s-rec", "s-prod", "s-purge"] {
        let original = &flow["streams"][s];
        let repeated = &restarted["streams"][s];
        for (id, _, _) in FEED {
            assert!(
                (component_flow(original, id) - component_flow(repeated, id)).abs() <= 1e-10,
                "{s}: {id}"
            );
        }
        assert!(
            (enthalpy_flow(original) - enthalpy_flow(repeated)).abs() <= 1e-6,
            "{s}"
        );
    }
}

pub(super) fn assert_converged(reply: &Value) -> &Value {
    assert_eq!(reply["steps"][0]["outcome"], "completed");
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow["status"], "converged");
    let recycle = &flow["recycle"];
    assert_eq!(recycle["tear_stream_id"], "s-rec");
    assert_eq!(recycle["acceleration_steps_applied"], 0);
    let residual = &recycle["verification"];
    for key in [
        "max_component_residual_mol_s",
        "max_scaled_component_residual",
    ] {
        assert!(
            (0.0..=1e-10).contains(&residual[key].as_f64().unwrap()),
            "{residual}"
        );
    }
    assert!(residual["enthalpy_flow_residual_w"].as_f64().unwrap().abs() <= 1e-6);
    assert!(
        residual["scaled_enthalpy_flow_residual"]
            .as_f64()
            .unwrap()
            .abs()
            <= 1e-10
    );
    assert_eq!(residual["pressure_residual_pa"], 0.0);
    assert_eq!(residual["scaled_pressure_residual"], 0.0);

    let streams = &flow["streams"];
    assert_eq!(streams.as_object().unwrap().len(), 8);
    assert_eq!(streams["s-feed"]["temperature_k"], 350.0);
    assert_flash_streams(streams, |id| {
        if id == "s-prod" {
            1_500_000.0
        } else {
            3_500_000.0
        }
    });
    assert_recycle_material(streams);
    assert_recycle_energy(
        streams,
        flow["steps"].as_array().unwrap(),
        &recycle["overall_energy_balance"],
    );
    flow
}

fn assert_recycle_material(streams: &Value) {
    let products = molar_flow(&streams["s-purge"]) + molar_flow(&streams["s-prod"]);
    assert!((products - 10.0).abs() <= FEED.len() as f64 * 1e-10);
    for (id, _, z) in FEED {
        let n = |s: &str| component_flow(&streams[s], id);
        let fresh = 10.0 * z;
        for (unit, defect) in [
            ("feed", n("s-feed") - fresh),
            ("mixer", n("s-mix") - fresh - n("s-rec")),
            ("cooler", n("s-cooled") - n("s-mix")),
            ("flash", n("s-vap") + n("s-liq") - n("s-cooled")),
            ("recycle", n("s-rec") - 0.6 * n("s-vap")),
            ("purge", n("s-purge") - 0.4 * n("s-vap")),
            ("valve", n("s-prod") - n("s-liq")),
            ("overall", n("s-prod") + n("s-purge") - fresh),
        ] {
            assert!(defect.abs() <= 1e-10, "{unit}: {id} defect {defect} mol/s");
        }
    }
}

fn assert_recycle_energy(streams: &Value, steps: &[Value], overall: &Value) {
    let h = |s: &str| enthalpy_flow(&streams[s]);
    let products = h("s-prod") + h("s-purge");
    assert_energy_balance("overall", overall, h("s-feed"), products, COOLER_W);
    assert_eq!(steps.len(), 6);
    assert_eq!(steps[0]["unit_id"], "u-feed");
    assert_eq!(steps[0].get("energy_balance"), Some(&Value::Null));
    for (step, (unit, inlet, outlet, duty)) in steps[1..].iter().zip([
        ("u-mix", h("s-feed") + h("s-rec"), h("s-mix"), 0.0),
        ("u-cooler", h("s-mix"), h("s-cooled"), COOLER_W),
        ("u-flash", h("s-cooled"), h("s-vap") + h("s-liq"), 0.0),
        ("u-split", h("s-vap"), h("s-rec") + h("s-purge"), 0.0),
        ("u-valve", h("s-liq"), h("s-prod"), 0.0),
    ]) {
        assert_eq!(step["unit_id"], unit);
        assert_energy_balance(unit, &step["energy_balance"], inlet, outlet, duty);
    }
}
