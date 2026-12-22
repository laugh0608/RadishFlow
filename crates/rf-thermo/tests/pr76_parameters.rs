//! Synthetic conformance tests for PR76 parameter contracts and strict validation.
//!
//! All numeric values below are synthetic test fixtures (`ParameterBasisKind::SyntheticTest`)
//! and do not represent frozen experimental or production property data.

use rf_thermo::pr76::{
    ComponentIdentityMetadata, ComponentPair, GasConstantSpec, ParameterBasisKind,
    ParameterProvenance, Pr76ParameterSet, PrBinaryInteractionRecord, PrBinaryParameterBasis,
    PrEquationVariant, PrMixingRule, PrPureComponentParameters, ValidityDomain,
};
use rf_types::{ComponentId, ErrorCode};

fn synthetic_provenance(source_id: &str, version: &str) -> ParameterProvenance {
    ParameterProvenance::new(source_id, version, ParameterBasisKind::SyntheticTest)
}

fn synthetic_gas_constant(version: &str) -> GasConstantSpec {
    GasConstantSpec::new(8.314_462_618, synthetic_provenance("synthetic-r", version))
}

fn synthetic_component(
    id: &str,
    name: &str,
    tc: f64,
    pc: f64,
    omega: f64,
    mw: f64,
) -> PrPureComponentParameters {
    PrPureComponentParameters::new(
        id,
        name,
        tc,
        pc,
        omega,
        mw,
        synthetic_provenance("synthetic-pure", "v1"),
    )
    .with_validity_domain(
        ValidityDomain::undeclared()
            .with_temperature_range_k(150.0..=450.0)
            .with_pressure_range_pa(50_000.0..=5_000_000.0),
    )
}

fn two_synthetic_components() -> Vec<PrPureComponentParameters> {
    vec![
        synthetic_component(
            "comp-methane",
            "Synthetic Methane",
            190.0,
            4_600_000.0,
            0.01,
            0.016,
        )
        .with_identity(ComponentIdentityMetadata::default().with_cas("0000-00-1")),
        synthetic_component(
            "comp-ethane",
            "Synthetic Ethane",
            305.0,
            4_870_000.0,
            0.10,
            0.030,
        )
        .with_identity(ComponentIdentityMetadata::default().with_cas("0000-00-2")),
    ]
}

#[test]
fn symmetric_binary_pair_selects_same_record_regardless_of_declaration_or_query_order() {
    let forward_set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![PrBinaryInteractionRecord::cited(
            "comp-methane",
            "comp-ethane",
            0.012,
            synthetic_provenance("synthetic-kij", "v1"),
        )],
    )
    .expect("forward pair declaration should validate");

    let reversed_set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![PrBinaryInteractionRecord::cited(
            "comp-ethane",
            "comp-methane",
            0.012,
            synthetic_provenance("synthetic-kij", "v1"),
        )],
    )
    .expect("reversed single pair declaration should validate");

    let methane = ComponentId::new("comp-methane");
    let ethane = ComponentId::new("comp-ethane");
    let expected_pair = ComponentPair::new(methane.clone(), ethane.clone()).expect("distinct pair");

    let forward_entry = forward_set
        .require_binary_interaction(&ethane, &methane)
        .expect("query in opposite order should hit forward declaration");
    let reversed_entry = reversed_set
        .require_binary_interaction(&methane, &ethane)
        .expect("query in opposite order should hit reversed declaration");

    assert_eq!(forward_entry.pair(), &expected_pair);
    assert_eq!(reversed_entry.pair(), &expected_pair);
    assert_eq!(forward_entry.k_ij(), 0.012);
    assert_eq!(reversed_entry.k_ij(), 0.012);
    assert_eq!(forward_entry.provenance(), reversed_entry.provenance());
    assert_eq!(forward_entry.declared_order(), (&methane, &ethane));
    assert_eq!(reversed_entry.declared_order(), (&ethane, &methane));
    assert!(!forward_entry.is_explicit_zero_assumption());

    forward_set
        .validate_complete_binary_pairs()
        .expect("all pairs present");
    reversed_set
        .validate_complete_binary_pairs()
        .expect("all pairs present");
}

#[test]
fn reversed_duplicate_binary_pair_is_rejected_even_with_identical_values() {
    let error = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![
            PrBinaryInteractionRecord::cited(
                "comp-methane",
                "comp-ethane",
                0.012,
                synthetic_provenance("synthetic-kij", "v1"),
            ),
            PrBinaryInteractionRecord::cited(
                "comp-ethane",
                "comp-methane",
                0.012,
                synthetic_provenance("synthetic-kij", "v1"),
            ),
        ],
    )
    .expect_err("reversed duplicate pair must be rejected without overwriting");

    assert_eq!(error.code(), ErrorCode::DuplicateId);
    assert_eq!(
        error.context().diagnostic_code(),
        Some("thermo.pr76.reversed_duplicate_binary_pair")
    );
    assert_eq!(
        error.context().related_component_ids(),
        [
            ComponentId::new("comp-ethane"),
            ComponentId::new("comp-methane")
        ]
        .as_slice()
    );
    assert!(error.message().contains("record #0"));
    assert!(error.message().contains("record #1"));
    assert!(error.message().contains("identical values and metadata"));
}

#[test]
fn reversed_duplicate_binary_pair_reports_conflicting_fields() {
    let error = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![
            PrBinaryInteractionRecord::cited(
                "comp-methane",
                "comp-ethane",
                0.012,
                synthetic_provenance("synthetic-kij", "v1"),
            )
            .with_validity_domain(
                ValidityDomain::undeclared().with_temperature_range_k(200.0..=300.0),
            ),
            PrBinaryInteractionRecord::explicit_zero_assumption(
                "comp-ethane",
                "comp-methane",
                "baseline comparison",
                "v2",
            )
            .with_validity_domain(
                ValidityDomain::undeclared().with_temperature_range_k(210.0..=320.0),
            ),
        ],
    )
    .expect_err("conflicting reversed pair must be rejected");

    assert_eq!(
        error.context().diagnostic_code(),
        Some("thermo.pr76.reversed_duplicate_binary_pair")
    );
    assert!(error.message().contains("k_ij"));
    assert!(error.message().contains("basis"));
    assert!(error.message().contains("validity_domain"));
}

#[test]
fn same_order_duplicate_binary_pair_is_rejected() {
    let error = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![
            PrBinaryInteractionRecord::cited(
                "comp-methane",
                "comp-ethane",
                0.01,
                synthetic_provenance("synthetic-kij", "v1"),
            ),
            PrBinaryInteractionRecord::cited(
                "comp-methane",
                "comp-ethane",
                0.02,
                synthetic_provenance("synthetic-kij", "v1"),
            ),
        ],
    )
    .expect_err("same-order duplicate pair must be rejected");

    assert_eq!(error.code(), ErrorCode::DuplicateId);
    assert_eq!(
        error.context().diagnostic_code(),
        Some("thermo.pr76.duplicate_binary_pair")
    );
    assert!(error.message().contains("k_ij"));
}

#[test]
fn missing_binary_parameter_does_not_default_to_zero() {
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![],
    )
    .expect("parameter set may be constructed before completeness check");

    let methane = ComponentId::new("comp-methane");
    let ethane = ComponentId::new("comp-ethane");

    assert_eq!(
        set.binary_interaction(&methane, &ethane)
            .expect("lookup should succeed with None"),
        None
    );

    let require_err = set
        .require_binary_interaction(&methane, &ethane)
        .expect_err("missing pair must fail rather than default to zero");
    assert_eq!(require_err.code(), ErrorCode::Thermo);
    assert_eq!(
        require_err.context().diagnostic_code(),
        Some("thermo.pr76.missing_binary_parameter")
    );
    assert_eq!(
        require_err.context().related_component_ids(),
        [ethane.clone(), methane.clone()].as_slice()
    );

    let completeness_err = set
        .validate_complete_binary_pairs()
        .expect_err("completeness check must fail when any pair is missing");
    assert_eq!(
        completeness_err.context().diagnostic_code(),
        Some("thermo.pr76.missing_binary_parameter")
    );
}

#[test]
fn explicit_zero_assumption_preserves_marker_and_rejects_nonzero_values() {
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![PrBinaryInteractionRecord::explicit_zero_assumption(
            "comp-methane",
            "comp-ethane",
            "explicit baseline null hypothesis",
            "baseline-v1",
        )],
    )
    .expect("explicit zero assumption should validate");

    let methane = ComponentId::new("comp-methane");
    let ethane = ComponentId::new("comp-ethane");
    let entry = set
        .require_binary_interaction(&methane, &ethane)
        .expect("explicit zero assumption should satisfy required pair");
    assert_eq!(entry.k_ij(), 0.0);
    assert!(entry.is_explicit_zero_assumption());
    assert!(entry.provenance().is_none());
    assert_eq!(
        entry.basis(),
        &PrBinaryParameterBasis::ExplicitZeroAssumption {
            rationale: "explicit baseline null hypothesis".to_string(),
            dataset_version: "baseline-v1".to_string(),
        }
    );

    let mut invalid_zero = PrBinaryInteractionRecord::explicit_zero_assumption(
        "comp-methane",
        "comp-ethane",
        "cannot hide nonzero value",
        "baseline-v1",
    );
    invalid_zero.k_ij = 0.005;

    let error = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![invalid_zero],
    )
    .expect_err("explicit zero assumption with nonzero k_ij must be rejected");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(
        error.context().diagnostic_code(),
        Some("thermo.pr76.invalid_zero_assumption")
    );
}

#[test]
fn cited_zero_is_distinct_from_explicit_zero_assumption() {
    let cited_zero = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![PrBinaryInteractionRecord::cited(
            "comp-methane",
            "comp-ethane",
            0.0,
            synthetic_provenance("synthetic-kij", "v1"),
        )],
    )
    .expect("cited zero should validate");

    let assumed_zero = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![PrBinaryInteractionRecord::explicit_zero_assumption(
            "comp-methane",
            "comp-ethane",
            "explicit zero assumption",
            "v1",
        )],
    )
    .expect("assumed zero should validate");

    let methane = ComponentId::new("comp-methane");
    let ethane = ComponentId::new("comp-ethane");
    assert!(
        !cited_zero
            .require_binary_interaction(&methane, &ethane)
            .expect("cited zero present")
            .is_explicit_zero_assumption()
    );

    let diff = cited_zero
        .compare_basis(&assumed_zero)
        .expect("same model comparison should succeed");
    assert!(diff.requires_evidence_review());
    assert!(diff.values_identical_only_basis_changed());
    assert!(diff.binary_value_changed.is_empty());
    assert_eq!(
        diff.binary_basis_only_changed,
        vec![ComponentPair::new(methane, ethane).expect("valid pair")]
    );
}

#[test]
fn basis_comparison_detects_provenance_version_change_when_numerical_values_are_unchanged() {
    let set_v1 = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![PrBinaryInteractionRecord::cited(
            "comp-methane",
            "comp-ethane",
            0.015,
            synthetic_provenance("synthetic-kij", "v1"),
        )],
    )
    .expect("v1 set should validate");

    let mut components_v2 = two_synthetic_components();
    components_v2[0].provenance = synthetic_provenance("synthetic-pure", "v2");

    let set_v2 = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v2"),
        components_v2,
        vec![PrBinaryInteractionRecord::cited(
            "comp-ethane",
            "comp-methane",
            0.015,
            synthetic_provenance("synthetic-kij", "v2"),
        )],
    )
    .expect("v2 set should validate");

    let diff = set_v1
        .compare_basis(&set_v2)
        .expect("basis comparison should succeed");
    assert!(diff.requires_evidence_review());
    assert!(diff.values_identical_only_basis_changed());
    assert!(!diff.gas_constant_value_changed);
    assert!(diff.gas_constant_basis_changed);
    assert_eq!(
        diff.pure_basis_only_changed,
        vec![ComponentId::new("comp-methane")]
    );
    assert_eq!(
        diff.binary_basis_only_changed,
        vec![
            ComponentPair::new(
                ComponentId::new("comp-ethane"),
                ComponentId::new("comp-methane")
            )
            .expect("valid pair")
        ]
    );

    let same_diff = set_v1
        .compare_basis(&set_v1)
        .expect("self comparison should succeed");
    assert!(!same_diff.requires_evidence_review());
    assert!(!same_diff.values_identical_only_basis_changed());
}

#[test]
fn rejects_self_pair_unknown_component_duplicate_component_and_invalid_numeric_inputs() {
    let self_pair_err = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![PrBinaryInteractionRecord::cited(
            "comp-methane",
            "comp-methane",
            0.0,
            synthetic_provenance("synthetic-kij", "v1"),
        )],
    )
    .expect_err("self binary pair must be rejected");
    assert_eq!(
        self_pair_err.context().diagnostic_code(),
        Some("thermo.pr76.self_binary_pair")
    );

    let unknown_err = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![PrBinaryInteractionRecord::cited(
            "comp-methane",
            "comp-propane",
            0.01,
            synthetic_provenance("synthetic-kij", "v1"),
        )],
    )
    .expect_err("unknown component in binary pair must be rejected");
    assert_eq!(unknown_err.code(), ErrorCode::MissingEntity);
    assert_eq!(
        unknown_err.context().diagnostic_code(),
        Some("thermo.pr76.unknown_binary_component")
    );
    assert_eq!(
        unknown_err.context().related_component_ids(),
        [ComponentId::new("comp-propane")].as_slice()
    );

    let dup_component_err = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        vec![
            synthetic_component("comp-a", "A", 200.0, 4_000_000.0, 0.05, 0.02),
            synthetic_component("comp-a", "A2", 210.0, 4_100_000.0, 0.06, 0.02),
        ],
        vec![],
    )
    .expect_err("duplicate pure component ID must be rejected");
    assert_eq!(dup_component_err.code(), ErrorCode::DuplicateId);
    assert_eq!(
        dup_component_err.context().diagnostic_code(),
        Some("thermo.pr76.duplicate_component")
    );

    let empty_err = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        vec![],
        vec![],
    )
    .expect_err("empty component list must be rejected");
    assert_eq!(
        empty_err.context().diagnostic_code(),
        Some("thermo.pr76.empty_components")
    );

    let bad_tc_err = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        vec![synthetic_component(
            "comp-a",
            "A",
            0.0,
            4_000_000.0,
            0.05,
            0.02,
        )],
        vec![],
    )
    .expect_err("non-positive critical temperature must be rejected");
    assert_eq!(
        bad_tc_err.context().diagnostic_code(),
        Some("thermo.pr76.invalid_pure_parameter")
    );

    let bad_domain_err = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        vec![
            synthetic_component("comp-a", "A", 200.0, 4_000_000.0, 0.05, 0.02)
                .with_validity_domain(
                    ValidityDomain::undeclared().with_temperature_range_k(300.0..=300.0),
                ),
        ],
        vec![],
    )
    .expect_err("degenerate validity temperature range must be rejected");
    assert_eq!(
        bad_domain_err.context().diagnostic_code(),
        Some("thermo.pr76.invalid_validity_domain")
    );

    let bad_gas_constant_err = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        GasConstantSpec::new(f64::NAN, synthetic_provenance("synthetic-r", "v1")),
        two_synthetic_components(),
        vec![],
    )
    .expect_err("non-finite gas constant must be rejected");
    assert_eq!(
        bad_gas_constant_err.context().diagnostic_code(),
        Some("thermo.pr76.invalid_gas_constant")
    );

    let bad_provenance_err = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        vec![PrPureComponentParameters::new(
            "comp-a",
            "A",
            200.0,
            4_000_000.0,
            0.05,
            0.02,
            ParameterProvenance::new("   ", "v1", ParameterBasisKind::SyntheticTest),
        )],
        vec![],
    )
    .expect_err("blank provenance source_id must be rejected");
    assert_eq!(
        bad_provenance_err.context().diagnostic_code(),
        Some("thermo.pr76.invalid_provenance")
    );

    let non_finite_kij_err = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant("v1"),
        two_synthetic_components(),
        vec![PrBinaryInteractionRecord::cited(
            "comp-methane",
            "comp-ethane",
            f64::INFINITY,
            synthetic_provenance("synthetic-kij", "v1"),
        )],
    )
    .expect_err("non-finite k_ij must be rejected");
    assert_eq!(
        non_finite_kij_err.context().diagnostic_code(),
        Some("thermo.pr76.invalid_binary_parameter")
    );
}

#[test]
fn validity_domain_reports_membership_and_undeclared_ranges() {
    let declared = ValidityDomain::undeclared()
        .with_temperature_range_k(200.0..=350.0)
        .with_pressure_range_pa(100_000.0..=2_000_000.0);
    assert_eq!(declared.contains_temperature_k(200.0), Some(true));
    assert_eq!(declared.contains_temperature_k(350.1), Some(false));
    assert_eq!(declared.contains_pressure_pa(1_000_000.0), Some(true));
    assert_eq!(declared.contains_pressure_pa(99_999.0), Some(false));

    let undeclared = ValidityDomain::undeclared();
    assert_eq!(undeclared.contains_temperature_k(300.0), None);
    assert_eq!(undeclared.contains_pressure_pa(100_000.0), None);
}
