//! Replay the actual managed snapshot, without the workbench's in-memory edits.
use super::*;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-12 * expected.abs().max(1.),
        "{actual} vs {expected}"
    );
}

pub(super) fn check(c: &Client) {
    let graph = c.view.graph.as_ref().unwrap();
    let project =
        c.w.project
            .as_ref()
            .unwrap()
            .app
            .workspace
            .document_path
            .as_ref()
            .unwrap();
    let before = fs::read(project).unwrap();
    let sha = rf_store::sha256_hex(&before);
    assert_eq!(c.view.controls.saved_sha256.as_ref(), Some(&sha));
    let req = json!({
        "schema_version": 17,
        "project": project,
        "property_package_manifest": c.files().manifest,
        "property_package_payload": c.files().payload,
        "expected_project": { "document_id": graph.document_id, "file_sha256": sha },
        "steps": [{"id": "run", "action": {"kind": "run_pr76_flow"}}],
        "queries": [{"id": "results", "query": {"kind": "results", "scope": "flow"}}]
    });
    let file = c.root.path().join("check-feed.json");
    fs::write(&file, serde_json::to_vec(&req).unwrap()).unwrap();
    let (mut out, mut errors) = (Vec::new(), Vec::new());
    let exit = crate::headless::run_cli(&["execute".into(), file.into()], &mut out, &mut errors);
    let reply: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(exit, 0, "{reply}");
    assert!(errors.is_empty());
    assert_eq!(fs::read(project).unwrap(), before);
    assert_eq!(reply["schema_version"], 17);
    assert_eq!(reply["project"]["file_sha256"], sha);
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow["status"], "converged");
    assert_eq!(
        flow["property_package"]["payload_fingerprint"],
        c.view.package.bound.as_ref().unwrap().fingerprint
    );
    let live = &c.view.result.as_ref().unwrap().readings;
    assert_eq!(live.streams.len(), 5);
    assert_eq!(flow["streams"].as_object().unwrap().len(), 5);
    let feed = live.streams.iter().find(|s| s.id == "s-feed").unwrap();
    let saved = &history(c).saved;
    close(feed.temperature_k, saved.feed_temperature_k);
    close(feed.pressure_pa, saved.feed_pressure_pa);
    close(feed.total_molar_flow_mol_s, saved.total_molar_flow_mol_s);
    for (id, x) in &saved.overall_mole_fractions {
        close(feed.overall_mole_fractions[id], *x);
    }
    for stream in &live.streams {
        let other = &flow["streams"][&stream.id];
        close(
            stream.temperature_k,
            other["temperature_k"].as_f64().unwrap(),
        );
        close(stream.pressure_pa, other["pressure_pa"].as_f64().unwrap());
        close(
            stream.total_molar_flow_mol_s,
            other["total_molar_flow_mol_s"].as_f64().unwrap(),
        );
        let fractions = other["overall_mole_fractions"].as_object().unwrap();
        assert_eq!(stream.overall_mole_fractions.len(), 4);
        assert_eq!(fractions.len(), 4);
        for (id, x) in &stream.overall_mole_fractions {
            close(*x, fractions[id].as_f64().unwrap());
        }
    }
    let steps = flow["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 4);
    assert_eq!(live.steps.len(), 4);
    assert!(live.steps.iter().any(|s| s.energy_balance.is_some()));
    for step in &live.steps {
        let other = steps.iter().find(|s| s["unit_id"] == step.unit_id).unwrap();
        let energy = &other["energy_balance"];
        if let Some(b) = &step.energy_balance {
            close(b.heat_duty_w, energy["heat_duty_w"].as_f64().unwrap());
            close(b.residual_w, energy["residual_w"].as_f64().unwrap());
            close(
                b.scaled_residual,
                energy["scaled_residual"].as_f64().unwrap(),
            );
            assert!(b.residual_w.abs() <= 1e-6 && b.scaled_residual.abs() <= 1e-10);
        } else {
            assert!(energy.is_null());
        }
    }
}
