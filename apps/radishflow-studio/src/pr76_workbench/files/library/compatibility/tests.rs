use super::*;

const DEV: &str = "v26.12.4-dev";

fn body() -> Value {
    serde_json::from_slice(saved::INITIAL).unwrap()
}

fn blocked(bytes: &[u8], required: &Requirements, label: &str) {
    for scope in [Scope::Managed, Scope::DeliveryV1] {
        blocked_in(bytes, required, label, scope);
    }
}

fn blocked_in(bytes: &[u8], required: &Requirements, label: &str, scope: Scope) {
    let rows = check(bytes, required, Some(DEV), Some(DEV), DEV, scope);
    let index = rows.iter().position(|r| r.label == label).unwrap();
    assert!(rows[..index].iter().all(|r| r.status == CheckStatus::Ok));
    assert_eq!(rows[index].status, CheckStatus::Blocked);
    assert!(
        rows[index + 1..]
            .iter()
            .all(|r| r.status == CheckStatus::Unknown)
    );
    assert_eq!(rows.last().unwrap().label, FIELDS);
}

#[test]
fn software_notes_are_independent_of_direction_and_content_support() {
    let required = requirements();
    for (old, new) in [("v26.12.2", "v26.12.4"), ("v26.12.2", "v26.11.1")] {
        let rows = check(
            saved::INITIAL,
            &required,
            Some(new),
            Some(old),
            new,
            Scope::Managed,
        );
        assert_eq!(rows[0].status, CheckStatus::Ok);
        assert_eq!(rows[1].status, CheckStatus::Notice);
        assert!(rows[1].detail.contains(old) && rows[1].detail.contains(new));
        assert!(rows[2..].iter().all(|r| r.status == CheckStatus::Ok));
    }
    let rows = check(
        saved::INITIAL,
        &required,
        Some("v26.11.1"),
        Some(DEV),
        DEV,
        Scope::Managed,
    );
    assert_eq!(rows[0].status, CheckStatus::Notice);
    assert_eq!(rows[1].status, CheckStatus::Ok);
    let rows = check(
        saved::INITIAL,
        &required,
        None,
        Some(" "),
        DEV,
        Scope::Managed,
    );
    assert!(
        rows[..2]
            .iter()
            .all(|r| r.status == CheckStatus::Notice && r.detail.contains("未知"))
    );
}

#[test]
fn original_and_edited_project_match_the_same_requirements() {
    let required = requirements();
    let mut edited = body();
    let flow = &mut edited["document"]["flowsheet"];
    flow["thermo"] = json!({"property_package_id": PACKAGE_ID});
    flow["units"]["u-feed"]["parameters"] = json!({"outlet_temperature_k": 331.0});
    flow["streams"]["s-feed"]["temperature_k"] = json!(331.0);
    edited["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"]["u-heater"] = json!(36000.0);
    edited["document"]["revision"] = json!(2);
    for bytes in [saved::INITIAL, &serde_json::to_vec(&edited).unwrap()] {
        for scope in [Scope::Managed, Scope::DeliveryV1] {
            let rows = check(bytes, &required, Some(DEV), Some(DEV), DEV, scope);
            assert!(rows.iter().all(|r| r.status == CheckStatus::Ok), "{rows:?}");
        }
    }
}

#[test]
fn only_managed_cases_allow_editor_produced_feed_changes() {
    let mut pressure = body();
    let flow = &mut pressure["document"]["flowsheet"];
    flow["units"]["u-feed"]["parameters"] = json!({"outlet_pressure_pa":4_900_000.0});
    flow["streams"]["s-feed"]["pressure_pa"] = json!(4_900_000.0);
    let mut rate = body();
    rate["document"]["flowsheet"]["streams"]["s-feed"]["total_molar_flow_mol_s"] = json!(8.0);
    let mut recipe = body();
    recipe["document"]["flowsheet"]["streams"]["s-feed"]["overall_mole_fractions"] =
        json!({"comp-a":0.0, "comp-b":0.4, "comp-c":0.25, "comp-d":0.35});
    for edited in [pressure, rate, recipe] {
        let bytes = serde_json::to_vec(&edited).unwrap();
        let rows = check(
            &bytes,
            &requirements(),
            Some(DEV),
            Some(DEV),
            DEV,
            Scope::Managed,
        );
        assert!(rows.iter().all(|r| r.status == CheckStatus::Ok), "{rows:?}");
        blocked_in(&bytes, &requirements(), FIELDS, Scope::DeliveryV1);
        assert!(saved::check_project(&bytes).is_err());
    }
}

#[test]
fn managed_feed_must_have_matching_overrides_valid_rates_and_complete_fractions() {
    for (path, value) in [
        (
            "/units/u-feed/parameters",
            json!({"outlet_pressure_pa":4_900_000.0}),
        ),
        (
            "/units/u-feed/parameters",
            json!({"outlet_pressure_pa":null}),
        ),
        (
            "/units/u-feed/parameters",
            json!({"outlet_temperature_k":335.0}),
        ),
        ("/streams/s-feed/total_molar_flow_mol_s", json!(0.0)),
        ("/streams/s-feed/total_molar_flow_mol_s", json!(-2.0)),
        ("/streams/s-feed/overall_mole_fractions/comp-a", json!(0.23)),
        (
            "/streams/s-feed/overall_mole_fractions",
            json!({"comp-a":-0.01, "comp-b":0.41, "comp-c":0.25, "comp-d":0.35}),
        ),
        ("/streams/s-vap/total_molar_flow_mol_s", json!(1.0)),
    ] {
        let mut edited = body();
        let flow = &mut edited["document"]["flowsheet"];
        if path.ends_with("parameters") {
            flow["units"]["u-feed"]["parameters"] = value;
        } else {
            *flow.pointer_mut(path).unwrap() = value;
        }
        blocked(
            &serde_json::to_vec(&edited).unwrap(),
            &requirements(),
            FIELDS,
        );
    }
}

#[test]
fn same_build_still_checks_each_manifest_requirement() {
    for (key, value, label) in [
        ("schemaVersion", json!(5), FORMAT),
        ("requiredCapabilities", json!([]), CAPABILITIES),
        ("methodId", json!(project_v4::PR76_RECYCLE_METHOD), METHOD),
        ("methodVersion", json!(2), METHOD),
        ("packageId", json!("other"), PACKAGE),
        ("packageVersion", json!("2027.1.1"), PACKAGE),
        ("payloadFingerprint", json!("sha256:changed"), PACKAGE),
        ("componentIds", json!(["comp-a"]), COMPONENTS),
    ] {
        let mut manifest = json!(requirements());
        manifest[key] = value;
        blocked(
            saved::INITIAL,
            &serde_json::from_value(manifest).unwrap(),
            label,
        );
    }
}

#[test]
fn required_capabilities_and_program_fields_come_from_actual_bytes() {
    for (pointer, replacement, label) in [
        ("/schemaVersion", json!(5), FORMAT),
        ("/requiredCapabilities/0/version", json!(2), CAPABILITIES),
        (
            "/requiredCapabilities/1/id",
            json!("other.plugin"),
            CAPABILITIES,
        ),
        (
            "/simulation/steadyStatePlan/method/version",
            json!(2),
            METHOD,
        ),
        (
            "/document/flowsheet/components/comp-c/id",
            json!("comp-a"),
            COMPONENTS,
        ),
        (
            "/document/flowsheet/streams/s-feed/overall_mole_fractions",
            json!({"other":1.0}),
            COMPONENTS,
        ),
        (
            "/document/flowsheet/streams/s-feed/pressure_pa",
            json!(2.0),
            FIELDS,
        ),
        (
            "/document/flowsheet/units/u-feed/ports/0/stream_id",
            json!("unknown"),
            FIELDS,
        ),
        (
            "/simulation/steadyStatePlan/pr76/heatDutiesW/u-heater",
            json!("1 W"),
            FIELDS,
        ),
        ("/document/metadata/updatedAt", json!("invalid"), FIELDS),
    ] {
        let mut project = body();
        *project.pointer_mut(pointer).unwrap() = replacement;
        blocked(
            &serde_json::to_vec(&project).unwrap(),
            &requirements(),
            label,
        );
    }
    let mut project = body();
    project["document"]["flowsheet"]["thermo"] = json!({"property_package_id":"other"});
    blocked(
        &serde_json::to_vec(&project).unwrap(),
        &requirements(),
        PACKAGE,
    );
}

#[test]
fn duplicate_json_keys_are_rejected_before_dynamic_field_access() {
    let duplicate =
        std::str::from_utf8(saved::INITIAL)
            .unwrap()
            .replacen('{', r#"{"schemaVersion":5,"#, 1);
    blocked(duplicate.as_bytes(), &requirements(), FORMAT);
    blocked(&[0xff], &requirements(), FORMAT);
}
