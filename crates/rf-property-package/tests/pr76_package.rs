//! End-to-end loading, integrity, capability disclosure, and solver assembly tests for
//! PR76 v2 property packages.
//!
//! All numeric values below are synthetic test fixtures (`StoredParameterBasisKind::SyntheticTest`).

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rf_flash::pr76::{
    Pr76FlashOptions, Pr76PhFlashOptions, evaluate_pr76_mixture_enthalpy_at_tp,
    solve_pr76_ph_flash, solve_pr76_tp_flash,
};
use rf_property_package::{
    LoadedPr76PropertyPackage, PackageDataOrigin, PackageFailureKind, PackageResult,
    ThermoCapability, load_pr76_property_package_files, prepare_local_pr76_context,
};
use rf_store::{
    StoredComponentIdealGasEnthalpy, StoredEnthalpyReferenceState, StoredGasConstantSpec,
    StoredIdealGasCpSegment, StoredParameterBasisKind, StoredParameterProvenance,
    StoredPr76BinaryInteraction, StoredPr76Component, StoredPr76PropertyPackagePayload,
    StoredPropertyPackageManifest, StoredPropertyPackageSource,
    parse_pr76_property_package_payload_json, pr76_property_package_payload_integrity,
    pr76_property_package_payload_to_pretty_json, write_pr76_property_package_payload,
    write_property_package_manifest,
};

fn ts(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn synthetic_provenance(source: &str) -> StoredParameterProvenance {
    StoredParameterProvenance::new(
        source,
        "synthetic-v2",
        StoredParameterBasisKind::SyntheticTest,
    )
}

fn manifest_for_payload(
    payload: &StoredPr76PropertyPackagePayload,
    source: StoredPropertyPackageSource,
) -> StoredPropertyPackageManifest {
    let integrity = pr76_property_package_payload_integrity(payload).expect("valid integrity");
    let mut manifest = StoredPropertyPackageManifest::new(
        &payload.package_id,
        &payload.version,
        source,
        payload.component_ids(),
    );
    manifest.hash = integrity.hash;
    manifest.size_bytes = integrity.size_bytes;
    manifest
}

fn full_binary_pr76_payload() -> StoredPr76PropertyPackagePayload {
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
    .with_ideal_gas_enthalpy(StoredComponentIdealGasEnthalpy::new(
        vec![StoredIdealGasCpSegment::polynomial(
            200.0,
            800.0,
            [28.0, 0.03, 0.0, 0.0, 0.0],
        )],
        StoredEnthalpyReferenceState::zero_at(300.0),
        synthetic_provenance("synthetic-cp-poly"),
    ));

    let comp_b = StoredPr76Component::new(
        "comp-b",
        "Synthetic Heavy",
        380.0,
        4_200_000.0,
        0.160,
        0.044,
        synthetic_provenance("synthetic-pure"),
    )
    .with_ideal_gas_enthalpy(StoredComponentIdealGasEnthalpy::new(
        vec![StoredIdealGasCpSegment::nasa9_dimensionless(
            300.0,
            1000.0,
            [2.0e4, -30.0, 5.2, 0.012, -1.5e-6, 0.0, 0.0],
        )],
        StoredEnthalpyReferenceState::zero_at(300.0),
        synthetic_provenance("synthetic-cp-nasa9"),
    ));

    StoredPr76PropertyPackagePayload::new(
        "synthetic-pr76-binary-full",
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
        "Synthetic fixture for contract tests only.".to_string(),
    ])
}

#[test]
fn loads_full_pr76_package_from_files_and_executes_tp_and_ph_flash() {
    let payload = full_binary_pr76_payload();
    let manifest = manifest_for_payload(&payload, StoredPropertyPackageSource::LocalBundled);

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time after epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("radishflow-pr76-pkg-{unique}"));
    let manifest_path = dir.join("manifest.json");
    let payload_path = dir.join("payload.json");
    write_property_package_manifest(&manifest_path, &manifest).expect("write manifest");
    write_pr76_property_package_payload(&payload_path, &payload).expect("write payload");

    let loaded = load_pr76_property_package_files(&manifest_path, &payload_path, ts(100))
        .expect("load PR76 package files");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(loaded.provenance().origin, PackageDataOrigin::LocalFiles);
    assert_eq!(loaded.provenance().manifest_schema_version, 1);
    assert_eq!(loaded.provenance().payload_schema_version, 2);
    assert!(
        loaded
            .provenance()
            .thermo_implementation
            .starts_with("rf-thermo::pr76::Pr76Eos@")
    );
    assert!(
        loaded
            .provenance()
            .flash_implementation
            .starts_with("rf-flash::pr76@")
    );
    assert_eq!(
        loaded.descriptor().implemented_capabilities,
        vec![
            ThermoCapability::Pr76Eos,
            ThermoCapability::CompositionDependentTpFlash,
            ThermoCapability::Pr76Saturation,
            ThermoCapability::Pr76EnthalpyAndPh,
        ]
    );
    assert_eq!(
        loaded.descriptor().applicability_notices,
        vec!["Synthetic fixture for contract tests only.".to_string()]
    );
    assert!(loaded.descriptor().components[0].has_ideal_gas_enthalpy);
    assert_eq!(
        loaded.descriptor().components[1].ideal_gas_temperature_domain_k,
        Some((300.0, 1000.0))
    );

    loaded
        .check_available(ts(100))
        .expect("available at ts(100)");
    let context = prepare_local_pr76_context(loaded).expect("prepare local PR76 context");
    let enthalpy_model = context
        .require_enthalpy_model()
        .expect("full PR76 package must provide enthalpy model");

    // Verify assembled EOS + enthalpy model run real TP and PH flashes consistently.
    let z = [0.45, 0.55];
    let t_k = 330.0;
    let p_pa = 3_500_000.0;
    let tp = solve_pr76_tp_flash(context.eos(), t_k, p_pa, &z, &Pr76FlashOptions::default())
        .expect("TP flash should succeed");
    let tp_h = evaluate_pr76_mixture_enthalpy_at_tp(
        enthalpy_model,
        t_k,
        p_pa,
        &z,
        &Pr76FlashOptions::default(),
    )
    .expect("mixture enthalpy at TP");
    assert_eq!(tp.temperature_k, t_k);
    let ph = solve_pr76_ph_flash(
        enthalpy_model,
        p_pa,
        tp_h.computed_molar_enthalpy_j_per_mol,
        &z,
        &Pr76PhFlashOptions::default(),
    )
    .expect("PH flash round-trip should succeed");
    assert!((ph.temperature_k - t_k).abs() < 1e-4);
}

#[test]
fn tp_only_and_partial_cp_packages_honestly_omit_enthalpy_capability_without_fallback() {
    let mut tp_only = full_binary_pr76_payload();
    tp_only.components[0].ideal_gas_enthalpy = None;
    tp_only.components[1].ideal_gas_enthalpy = None;
    let manifest = manifest_for_payload(&tp_only, StoredPropertyPackageSource::LocalBundled);

    let loaded = LoadedPr76PropertyPackage::from_stored(
        manifest,
        tp_only,
        PackageDataOrigin::InMemory,
        ts(100),
    )
    .expect("TP-only PR76 package should load");
    assert_eq!(
        loaded.descriptor().implemented_capabilities,
        vec![
            ThermoCapability::Pr76Eos,
            ThermoCapability::CompositionDependentTpFlash,
            ThermoCapability::Pr76Saturation,
        ]
    );
    assert!(loaded.enthalpy_model().is_none());

    let ctx = prepare_local_pr76_context(loaded).expect("prepare context");
    let err = ctx
        .require_enthalpy_model()
        .expect_err("TP-only package must not fabricate fallback Cp");
    assert_eq!(
        err.context().diagnostic_code(),
        Some("property_package.pr76.missing_enthalpy_model")
    );

    // Partial Cp: 1 component has Cp, 1 lacks Cp -> enthalpy capability still omitted.
    let mut partial = full_binary_pr76_payload();
    partial.components[1].ideal_gas_enthalpy = None;
    let partial_manifest =
        manifest_for_payload(&partial, StoredPropertyPackageSource::LocalBundled);
    let partial_loaded = LoadedPr76PropertyPackage::from_stored(
        partial_manifest,
        partial,
        PackageDataOrigin::InMemory,
        ts(100),
    )
    .expect("partial Cp package should still load for TP");
    assert!(partial_loaded.enthalpy_model().is_none());
    assert!(partial_loaded.descriptor().components[0].has_ideal_gas_enthalpy);
    assert!(!partial_loaded.descriptor().components[1].has_ideal_gas_enthalpy);
    assert!(
        !partial_loaded
            .descriptor()
            .implemented_capabilities
            .contains(&ThermoCapability::Pr76EnthalpyAndPh)
    );
}

#[test]
fn rejects_missing_binary_pair_expired_remote_only_tampered_and_discontinuous_cp() {
    // Missing binary pair in 2-component package must fail (no implicit k_ij = 0).
    let mut missing_kij = full_binary_pr76_payload();
    missing_kij.binary_interactions.clear();
    let manifest_missing =
        manifest_for_payload(&missing_kij, StoredPropertyPackageSource::LocalBundled);
    let err = LoadedPr76PropertyPackage::from_stored(
        manifest_missing,
        missing_kij,
        PackageDataOrigin::InMemory,
        ts(100),
    )
    .expect_err("missing binary pair must be rejected");
    assert_eq!(err.kind, PackageFailureKind::InvalidData);

    // Expired manifest must fail with Expired.
    let payload = full_binary_pr76_payload();
    let mut expired_manifest =
        manifest_for_payload(&payload, StoredPropertyPackageSource::RemoteDerivedPackage);
    expired_manifest.expires_at = Some(ts(50));
    let err = LoadedPr76PropertyPackage::from_stored(
        expired_manifest,
        payload.clone(),
        PackageDataOrigin::Cache,
        ts(100),
    )
    .expect_err("expired package must be rejected");
    assert_eq!(err.kind, PackageFailureKind::Expired);

    // RemoteOnly source must fail with UnsupportedSource.
    let remote_manifest = manifest_for_payload(
        &payload,
        StoredPropertyPackageSource::RemoteEvaluationService,
    );
    let err = LoadedPr76PropertyPackage::from_stored(
        remote_manifest,
        payload.clone(),
        PackageDataOrigin::Cache,
        ts(100),
    )
    .expect_err("remote-only package must be rejected locally");
    assert_eq!(err.kind, PackageFailureKind::UnsupportedSource);

    // Tampered payload hash mismatch must fail with IntegrityMismatch.
    let good_manifest = manifest_for_payload(&payload, StoredPropertyPackageSource::LocalBundled);
    let mut tampered = payload.clone();
    tampered.components[0].critical_temperature_k += 1.0;
    let err = LoadedPr76PropertyPackage::from_stored(
        good_manifest,
        tampered,
        PackageDataOrigin::LocalFiles,
        ts(100),
    )
    .expect_err("tampered payload must fail integrity");
    assert_eq!(err.kind, PackageFailureKind::IntegrityMismatch);

    // Discontinuous Cp seam must fail at runtime validation even when segments are contiguous.
    let mut seam_jump = full_binary_pr76_payload();
    seam_jump.components[0].ideal_gas_enthalpy = Some(StoredComponentIdealGasEnthalpy::new(
        vec![
            StoredIdealGasCpSegment::polynomial(200.0, 400.0, [30.0, 0.0, 0.0, 0.0, 0.0]),
            StoredIdealGasCpSegment::polynomial(400.0, 800.0, [45.0, 0.0, 0.0, 0.0, 0.0]),
        ],
        StoredEnthalpyReferenceState::zero_at(300.0),
        synthetic_provenance("synthetic-seam-jump"),
    ));
    let seam_manifest = manifest_for_payload(&seam_jump, StoredPropertyPackageSource::LocalBundled);
    let err = LoadedPr76PropertyPackage::from_stored(
        seam_manifest,
        seam_jump,
        PackageDataOrigin::InMemory,
        ts(100),
    )
    .expect_err("discontinuous Cp seam must be rejected");
    assert_eq!(err.kind, PackageFailureKind::InvalidData);
}

fn synthetic_quaternary_payload() -> StoredPr76PropertyPackagePayload {
    // Separate components constrain the lower and upper ends of the common Cp interval.
    let components: Vec<_> = [
        ("synthetic-a", 275.0, 1250.0, 2.0),
        ("synthetic-b", 260.0, 1200.0, 3.0),
        ("synthetic-c", 250.0, 1000.0, 4.0),
        ("synthetic-d", 300.0, 1100.0, 5.0),
    ]
    .into_iter()
    .map(|(id, low, high, offset)| {
        StoredPr76Component::new(
            id,
            id,
            325.0,
            4_000_000.0,
            0.1,
            0.025,
            synthetic_provenance("synthetic-pure"),
        )
        .with_ideal_gas_enthalpy(StoredComponentIdealGasEnthalpy::new(
            vec![StoredIdealGasCpSegment::nasa9_dimensionless(
                low,
                high,
                [90_000.0, 0.0, offset, 0.001, 0.0, 0.0, 0.0],
            )],
            StoredEnthalpyReferenceState::new(300.0, 120.0),
            synthetic_provenance("synthetic-nasa9"),
        ))
    })
    .collect();
    let mut pairs = Vec::new();
    for (i, a) in components.iter().enumerate() {
        for b in &components[i + 1..] {
            pairs.push(StoredPr76BinaryInteraction::explicit_zero_assumption(
                a.id.clone(),
                b.id.clone(),
                "synthetic explicit zero baseline",
                "synthetic-v2",
            ));
        }
    }
    StoredPr76PropertyPackagePayload::new(
        "synthetic-pr76-quaternary",
        "2026.12.1",
        StoredGasConstantSpec::new(8.0, synthetic_provenance("synthetic-r")),
        components,
        pairs,
    )
}

fn load_v2_json(
    payload: &StoredPr76PropertyPackagePayload,
) -> PackageResult<LoadedPr76PropertyPackage> {
    let manifest = manifest_for_payload(payload, StoredPropertyPackageSource::LocalBundled);
    let json = pr76_property_package_payload_to_pretty_json(payload).expect("serialize v2");
    let parsed = parse_pr76_property_package_payload_json(&json).expect("parse v2");
    LoadedPr76PropertyPackage::from_stored(manifest, parsed, PackageDataOrigin::InMemory, ts(100))
}

#[test]
fn quaternary_v2_uses_package_gas_constant_reference_and_common_cp_interval() {
    let loaded = load_v2_json(&synthetic_quaternary_payload()).expect("load all six pairs");
    assert_eq!(loaded.provenance().payload_schema_version, 2);
    let parameters = loaded.eos().parameters();
    assert_eq!(parameters.components().len(), 4);
    assert_eq!(parameters.binary_interactions().len(), 6);
    assert!(
        parameters
            .binary_interactions()
            .values()
            .all(|pair| pair.is_explicit_zero_assumption() && pair.k_ij() == 0.0)
    );
    let model = loaded.enthalpy_model().expect("all four Cp models");
    assert_eq!(model.common_temperature_domain_k(), 300.0..=1000.0);

    // Component D has Cp/R = 90000/T² + 5 + 0.001T. The synthetic package sets R = 8.
    let d = &model.ideal_gas_models()[3];
    assert!((d.cp_j_per_mol_k(300.0).unwrap() - 50.4).abs() < 1e-12);
    assert!((d.cp_j_per_mol_k(1000.0).unwrap() - 48.72).abs() < 1e-12);
    let enthalpy = |t| model.ideal_gas_molar_enthalpy_j_per_mol(t, &[0.25; 4]);
    assert_eq!(enthalpy(300.0).unwrap(), 120.0);
    // Equimolar h(1000) = h(300) + R * (210 + 3.5 * 700 + 455) J/mol.
    assert!((enthalpy(1000.0).unwrap() - 25_040.0).abs() < 1e-9);
    for (temperature, component) in [(298.15, "synthetic-d"), (1000.1, "synthetic-c")] {
        let err = enthalpy(temperature).expect_err("no extrapolation");
        assert_eq!(
            err.context().diagnostic_code(),
            Some("thermo.pr76.temperature_outside_cp_domain")
        );
        assert_eq!(err.context().related_component_ids(), &[component.into()]);
    }
}

#[test]
fn quaternary_v2_checks_reference_before_storage_and_bounds_ph_by_the_cp_intersection() {
    let mut payload = synthetic_quaternary_payload();
    let loaded = load_v2_json(&payload).unwrap();
    let model = loaded.enthalpy_model().unwrap();
    let z = [0.1, 0.2, 0.3, 0.4];
    let p_pa = 100_000.0;
    let t_k = 410.0;
    let target =
        evaluate_pr76_mixture_enthalpy_at_tp(model, t_k, p_pa, &z, &Pr76FlashOptions::default())
            .unwrap()
            .computed_molar_enthalpy_j_per_mol;
    let solve = |bounds| {
        let options = Pr76PhFlashOptions {
            temperature_bounds_k: Some(bounds),
            ..Default::default()
        };
        solve_pr76_ph_flash(model, p_pa, target, &z, &options)
    };
    // A wider request must be intersected with the package domain before evaluation.
    let result = solve(280.0..=1050.0).expect("PH round trip inside the intersection");
    assert!((result.temperature_k - t_k).abs() < 1e-4);
    for bounds in [280.0..=300.0, 1000.0..=1050.0] {
        let err = solve(bounds).expect_err("one shared endpoint is not a search interval");
        assert_eq!(
            err.context().diagnostic_code(),
            Some("flash.pr76.ph_search_domain_empty")
        );
    }

    let d = payload.components[3].ideal_gas_enthalpy.as_mut().unwrap();
    d.reference = StoredEnthalpyReferenceState::zero_at(298.15);
    let err = pr76_property_package_payload_to_pretty_json(&payload)
        .expect_err("component D has no Cp below 300 K");
    assert!(err.to_string().contains("synthetic-d"), "{err}");
    assert!(
        err.to_string().contains("outside declared Cp domain"),
        "{err}"
    );
}

#[test]
fn quaternary_v2_rejects_each_missing_pair_but_exposes_tp_for_partial_cp() {
    let full = synthetic_quaternary_payload();
    for index in 0..6 {
        let mut incomplete = full.clone();
        let pair = incomplete.binary_interactions.remove(index);
        let err = load_v2_json(&incomplete).expect_err("missing pair cannot default to zero");
        assert_eq!(err.kind, PackageFailureKind::InvalidData);
        assert_eq!(
            err.source.context().diagnostic_code(),
            Some("thermo.pr76.missing_binary_parameter")
        );
        assert_eq!(
            err.source.context().related_component_ids(),
            &[pair.component_a, pair.component_b]
        );
    }
    let mut partial = full;
    partial.components[3].ideal_gas_enthalpy = None;
    let loaded = load_v2_json(&partial).expect("three Cp models still allow TP");
    assert_eq!(
        loaded.descriptor().components[3].ideal_gas_temperature_domain_k,
        None
    );
    assert_eq!(
        loaded.descriptor().implemented_capabilities,
        vec![
            ThermoCapability::Pr76Eos,
            ThermoCapability::CompositionDependentTpFlash,
            ThermoCapability::Pr76Saturation,
        ]
    );
    assert!(loaded.enthalpy_model().is_none());
}
