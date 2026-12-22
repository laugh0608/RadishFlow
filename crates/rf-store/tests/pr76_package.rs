//! Persistence, strict JSON validation, and manifest integrity tests for PR76 v2 property
//! package payloads.
//!
//! All numeric values below are synthetic test fixtures (`StoredParameterBasisKind::SyntheticTest`).

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use rf_store::{
    STORED_PR76_PROPERTY_PACKAGE_PAYLOAD_KIND, STORED_PR76_PROPERTY_PACKAGE_SCHEMA_VERSION,
    StoredComponentIdealGasEnthalpy, StoredComponentIdentityMetadata, StoredEnthalpyReferenceState,
    StoredGasConstantSpec, StoredIdealGasCpSegment, StoredPackageFailureStage,
    StoredParameterBasisKind, StoredParameterProvenance, StoredPr76BinaryInteraction,
    StoredPr76Component, StoredPr76PropertyPackagePayload, StoredPropertyPackageManifest,
    StoredPropertyPackagePayload, StoredPropertyPackageSource, StoredThermoComponent,
    StoredValidityDomain, parse_pr76_property_package_payload_json,
    pr76_property_package_payload_integrity, pr76_property_package_payload_to_pretty_json,
    property_package_payload_to_pretty_json, read_pr76_property_package_payload,
    write_pr76_property_package_payload,
};
use rf_types::ComponentId;

fn synthetic_provenance(source: &str) -> StoredParameterProvenance {
    StoredParameterProvenance::new(
        source,
        "synthetic-v2",
        StoredParameterBasisKind::SyntheticTest,
    )
}

fn sample_pr76_payload() -> StoredPr76PropertyPackagePayload {
    let gas_constant =
        StoredGasConstantSpec::new(8.314_462_618, synthetic_provenance("synthetic-r"));
    let comp_a = StoredPr76Component::new(
        "comp-a",
        "Synthetic Light",
        195.0,
        4_550_000.0,
        0.015,
        0.016,
        synthetic_provenance("synthetic-pure"),
    )
    .with_identity(
        StoredComponentIdentityMetadata::default()
            .with_cas("0000-00-1")
            .with_inchi_key("SYNTHETICKEYA"),
    )
    .with_validity_domain(
        StoredValidityDomain::undeclared()
            .with_temperature_range_k(120.0, 500.0)
            .with_pressure_range_pa(10_000.0, 12_000_000.0),
    )
    .with_ideal_gas_enthalpy(StoredComponentIdealGasEnthalpy::new(
        vec![StoredIdealGasCpSegment::polynomial(
            150.0,
            600.0,
            [28.0, 0.03, 0.0, 0.0, 0.0],
        )],
        StoredEnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp-poly"),
    ));

    let comp_b = StoredPr76Component::new(
        "comp-b",
        "Synthetic Heavy",
        310.0,
        4_800_000.0,
        0.105,
        0.030,
        synthetic_provenance("synthetic-pure"),
    )
    .with_ideal_gas_enthalpy(StoredComponentIdealGasEnthalpy::new(
        vec![StoredIdealGasCpSegment::nasa9_dimensionless(
            300.0,
            1000.0,
            [2.0e4, -30.0, 4.2, 0.009, -1.2e-6, 0.0, 0.0],
        )],
        StoredEnthalpyReferenceState::zero_at(300.0),
        synthetic_provenance("synthetic-cp-nasa9"),
    ));

    StoredPr76PropertyPackagePayload::new(
        "synthetic-pr76-binary-v2",
        "2026.12.1",
        gas_constant,
        vec![comp_a, comp_b],
        vec![StoredPr76BinaryInteraction::explicit_zero_assumption(
            "comp-a",
            "comp-b",
            "synthetic explicit zero baseline",
            "synthetic-v2",
        )],
    )
    .with_applicability_notices(vec![
        "Synthetic test fixture only; do not use for engineering design.".to_string(),
    ])
}

#[test]
fn pr76_payload_round_trips_strict_json_files_and_verifies_against_manifest() {
    let payload = sample_pr76_payload();
    assert_eq!(payload.kind, STORED_PR76_PROPERTY_PACKAGE_PAYLOAD_KIND);
    assert_eq!(
        payload.schema_version,
        STORED_PR76_PROPERTY_PACKAGE_SCHEMA_VERSION
    );

    let json = pr76_property_package_payload_to_pretty_json(&payload).expect("serialize v2");
    let parsed = parse_pr76_property_package_payload_json(&json).expect("parse v2");
    assert_eq!(parsed, payload);

    // File write/read round-trip.
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time after epoch")
        .as_nanos();
    let temp_dir = std::env::temp_dir().join(format!("radishflow-pr76-store-{unique}"));
    let payload_path = temp_dir.join("payload.json");
    write_pr76_property_package_payload(&payload_path, &payload).expect("write payload file");
    let loaded = read_pr76_property_package_payload(&payload_path).expect("read payload file");
    assert_eq!(loaded, payload);
    let _ = fs::remove_dir_all(&temp_dir);

    // Manifest integrity check passes with matching hash/size and rejects tampering.
    let integrity = pr76_property_package_payload_integrity(&payload).expect("integrity");
    let mut manifest = StoredPropertyPackageManifest::new(
        &payload.package_id,
        &payload.version,
        StoredPropertyPackageSource::LocalBundled,
        payload.component_ids(),
    );
    manifest.hash = integrity.hash.clone();
    manifest.size_bytes = integrity.size_bytes;

    let verified = payload
        .verified_integrity_against_manifest(&manifest)
        .expect("matching manifest integrity should pass");
    assert_eq!(verified, integrity);

    let mut tampered = payload.clone();
    tampered.components[0].acentric_factor += 0.001;
    let err = tampered
        .verified_integrity_against_manifest(&manifest)
        .expect_err("tampered payload must fail integrity check");
    assert_eq!(err.stage, StoredPackageFailureStage::Integrity);
}

#[test]
fn pr76_payload_rejects_unknown_fields_duplicate_keys_wrong_schema_and_v1_payloads() {
    let payload = sample_pr76_payload();
    let json = pr76_property_package_payload_to_pretty_json(&payload).expect("serialize");

    // Unknown field must be rejected.
    let with_unknown = json.replacen(
        "\"equationVariant\": \"PR76\",",
        "\"equationVariant\": \"PR76\",\n  \"unexpectedField\": true,",
        1,
    );
    assert!(parse_pr76_property_package_payload_json(&with_unknown).is_err());

    // Duplicate JSON key must be rejected by strict_json.
    let with_duplicate = json.replacen(
        "\"version\": \"2026.12.1\",",
        "\"version\": \"2026.12.1\",\n  \"version\": \"2026.12.2\",",
        1,
    );
    let dup_err = parse_pr76_property_package_payload_json(&with_duplicate)
        .expect_err("duplicate key must fail");
    assert!(dup_err.to_string().contains("duplicate key"));

    // Wrong schemaVersion (1 or 3) must be rejected.
    let v1_version = json.replacen("\"schemaVersion\": 2,", "\"schemaVersion\": 1,", 1);
    assert!(parse_pr76_property_package_payload_json(&v1_version).is_err());
    let v3_version = json.replacen("\"schemaVersion\": 2,", "\"schemaVersion\": 3,", 1);
    assert!(parse_pr76_property_package_payload_json(&v3_version).is_err());

    // Legacy v1 payload remains untouched and is rejected by PR76 v2 parser.
    let v1_payload = StoredPropertyPackagePayload::new(
        "legacy-v1",
        "1.0.0",
        vec![StoredThermoComponent::new(
            ComponentId::new("comp-a"),
            "Comp A",
        )],
    );
    let v1_json = property_package_payload_to_pretty_json(&v1_payload).expect("serialize v1");
    assert!(parse_pr76_property_package_payload_json(&v1_json).is_err());
}

#[test]
fn pr76_payload_rejects_duplicate_or_self_binary_pairs_and_invalid_zero_assumption() {
    let mut dup_pair = sample_pr76_payload();
    dup_pair
        .binary_interactions
        .push(StoredPr76BinaryInteraction::explicit_zero_assumption(
            "comp-b",
            "comp-a",
            "reversed duplicate",
            "synthetic-v2",
        ));
    assert!(dup_pair.validate().is_err());

    let mut self_pair = sample_pr76_payload();
    self_pair
        .binary_interactions
        .push(StoredPr76BinaryInteraction::explicit_zero_assumption(
            "comp-a",
            "comp-a",
            "self pair",
            "synthetic-v2",
        ));
    assert!(self_pair.validate().is_err());

    let mut nonzero_zero_assumption = sample_pr76_payload();
    nonzero_zero_assumption.binary_interactions[0].k_ij = 0.02;
    assert!(nonzero_zero_assumption.validate().is_err());
}
