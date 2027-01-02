//! Peng-Robinson 1976 (PR76) parameter contracts and strict validation.
//!
//! This module defines validated pure-component and symmetric binary-interaction
//! parameter sets with explicit provenance, validity domains and zero-assumption
//! tracking. It does not bundle unreviewed physical datasets or modify existing
//! placeholder thermo providers.

mod domain;
mod enthalpy;
mod eos;
mod parameters;
mod validation;

pub use enthalpy::{
    ComponentIdealGasEnthalpyModel, EnthalpyReferenceState, IdealGasCpSegment, Pr76EnthalpyModel,
    Pr76PhaseEnthalpyEvaluation,
};
pub use eos::{
    PR76_OMEGA_A, PR76_OMEGA_B, Pr76Eos, Pr76PhaseEvaluation, Pr76RootCandidate,
    PrPhaseRootPreference, pr76_kappa,
};
pub use parameters::{
    ComponentIdentityMetadata, ComponentPair, GasConstantSpec, ParameterBasisKind,
    ParameterProvenance, Pr76BasisDiff, PrBinaryInteractionEntry, PrBinaryInteractionRecord,
    PrBinaryParameterBasis, PrEquationVariant, PrMixingRule, PrPureComponentParameters,
    ValidityDomain,
};
pub use validation::Pr76ParameterSet;
