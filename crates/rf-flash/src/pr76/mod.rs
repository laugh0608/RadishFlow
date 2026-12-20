//! Composition-dependent Peng-Robinson (1976) two-phase TP flash and Michelsen TPD
//! phase stability analysis.
//!
//! This module pairs `rf_thermo::pr76::Pr76Eos` with `rf-flash`'s certified
//! Rachford-Rice phase-fraction solver. Existing `PlaceholderTpFlashSolver`
//! behavior, DTOs and golden expectations remain unchanged.

mod ph_flash;
mod saturation;
mod stability;
mod tp_flash;

pub use ph_flash::{
    Pr76PhFlashOptions, Pr76PhFlashResult, evaluate_pr76_mixture_enthalpy_at_tp,
    solve_pr76_ph_flash,
};
pub use saturation::{
    Pr76SaturationKind, Pr76SaturationOptions, Pr76SaturationResult, solve_pr76_bubble_pressure,
    solve_pr76_bubble_temperature, solve_pr76_dew_pressure, solve_pr76_dew_temperature,
};
pub use stability::{
    Pr76StabilityAnalysis, Pr76StabilityOptions, Pr76StabilityTrialSummary,
    Pr76TrialInitialization, analyze_pr76_phase_stability,
};
pub use tp_flash::{
    Pr76FlashOptions, Pr76FlashPhase, Pr76FlashPhaseState, Pr76SinglePhaseKind,
    Pr76SinglePhaseResult, Pr76TpFlashResult, Pr76TwoPhaseResult, solve_pr76_tp_flash,
};
