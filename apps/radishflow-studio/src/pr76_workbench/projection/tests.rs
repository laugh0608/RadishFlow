use super::*;
use crate::{StudioProjectOpen, read_studio_project_for_editing};
use std::path::Path;

#[test]
fn graph_exposes_effective_feed_inputs_without_downstream_template_readings() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json");
    let StudioProjectOpen::Editable(mut app) = read_studio_project_for_editing(&sample).unwrap()
    else {
        panic!("expected editable v17 PR76 sample");
    };
    let w = &mut app.workspace;
    let flow = &mut w.document.flowsheet;
    flow.units
        .get_mut(&"u-feed".into())
        .unwrap()
        .parameters
        .outlet_temperature_k = Some(325.0);
    let view = graph(w);
    let heater = view.units.iter().find(|u| u.id == "u-heater").unwrap();
    assert_eq!(heater.tag, "E-101");
    assert_eq!(heater.heat_duty_w, Some(35_000.0));
    let tags: Vec<_> = view.streams.iter().map(|s| s.tag.as_str()).collect();
    assert_eq!(tags, ["S-01", "S-02", "S-03", "S-04", "S-05"]);
    assert_eq!(view.streams[3].id, "s-vap");
    assert_eq!(view.streams[4].id, "s-liq");
    assert_eq!(view.streams[0].feed.as_ref().unwrap().temperature_k, 325.0);
    assert!(view.streams[1..].iter().all(|s| s.feed.is_none()));
    assert_eq!(tag("different", "s-vap"), "s-vap");
    let json = serde_json::to_value(view).unwrap();
    assert_eq!(
        json["streams"][0]["feed"]["overallMoleFractions"]["comp-d"],
        0.35
    );
    assert!(!json.to_string().contains("298.15"));
}

#[test]
fn a_worker_error_does_not_expose_os_messages_or_local_paths() {
    let state = State {
        failure: Some(Failure::Worker("failed reading /private/local/file".into())),
        ..State::default()
    };
    let diagnostic = issue(&state).unwrap();
    assert_eq!(diagnostic.code, "studio.pr76.worker_failed");
    assert!(
        !serde_json::to_string(&diagnostic)
            .unwrap()
            .contains("private")
    );
    assert!(results(&state).is_none());
}
