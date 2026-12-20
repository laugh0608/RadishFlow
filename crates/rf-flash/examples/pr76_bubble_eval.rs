//! Generic offline PR76 binary bubble-point evaluation harness.
//!
//! Reads a JSON specification of two PR76 components plus `k_ij` from a path
//! passed as the first CLI argument, then reads `id\ttemperature_k\tx1` TSV
//! rows from stdin and emits `id\tstatus\tp_bubble_pa\ty1\trho_l_kg_m3\trho_v_kg_m3\tmax_fug_res\titerations\tdiagnostic`
//! on stdout. Contains no hardcoded experimental datasets or private paths.

use std::env;
use std::error::Error;
use std::fs;
use std::io::{self, BufRead, Write};

use rf_flash::pr76::{Pr76SaturationOptions, solve_pr76_bubble_pressure};
use rf_thermo::pr76::{
    ComponentIdentityMetadata, GasConstantSpec, ParameterBasisKind, ParameterProvenance, Pr76Eos,
    Pr76ParameterSet, PrBinaryInteractionRecord, PrEquationVariant, PrMixingRule,
    PrPureComponentParameters,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct BinaryEvalConfig {
    gas_constant_j_mol_k: f64,
    components: [ComponentSpec; 2],
    k_ij: f64,
    #[serde(default)]
    explicit_zero_assumption: bool,
}

#[derive(Debug, Deserialize)]
struct ComponentSpec {
    id: String,
    name: String,
    cas: Option<String>,
    tc_k: f64,
    pc_pa: f64,
    omega: f64,
    molar_mass_kg_mol: f64,
}

fn main() -> Result<(), Box<dyn Error>> {
    let config_path = env::args()
        .nth(1)
        .ok_or("usage: pr76_bubble_eval <binary-config.json>")?;
    let raw = fs::read_to_string(&config_path)?;
    let cfg: BinaryEvalConfig = serde_json::from_str(&raw)?;

    let prov = ParameterProvenance::new(
        "offline-cli-eval-input",
        "caller-supplied",
        ParameterBasisKind::Cited,
    );
    let gas_constant = GasConstantSpec::new(cfg.gas_constant_j_mol_k, prov.clone());

    let comps: Vec<PrPureComponentParameters> = cfg
        .components
        .iter()
        .map(|c| {
            let mut p = PrPureComponentParameters::new(
                c.id.clone(),
                c.name.clone(),
                c.tc_k,
                c.pc_pa,
                c.omega,
                c.molar_mass_kg_mol,
                prov.clone(),
            );
            if let Some(cas) = &c.cas {
                p = p.with_identity(ComponentIdentityMetadata::default().with_cas(cas.clone()));
            }
            p
        })
        .collect();

    let pair = if cfg.explicit_zero_assumption && cfg.k_ij == 0.0 {
        PrBinaryInteractionRecord::explicit_zero_assumption(
            cfg.components[0].id.clone(),
            cfg.components[1].id.clone(),
            "caller-requested explicit zero baseline",
            "offline-eval",
        )
    } else {
        PrBinaryInteractionRecord::cited(
            cfg.components[0].id.clone(),
            cfg.components[1].id.clone(),
            cfg.k_ij,
            prov,
        )
    };

    let param_set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        gas_constant,
        comps,
        vec![pair],
    )?;
    let eos = Pr76Eos::new(param_set)?;
    let opts = Pr76SaturationOptions::default();

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    writeln!(
        out,
        "id\tstatus\tp_bubble_pa\ty1\trho_l_kg_m3\trho_v_kg_m3\tmax_fug_res\titerations\tdiagnostic"
    )?;

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("id\t") {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() < 3 {
            return Err(
                format!("expected at least 3 tab-separated columns, got `{trimmed}`").into(),
            );
        }
        let id = cols[0];
        let temperature_k: f64 = cols[1].parse()?;
        let x1: f64 = cols[2].parse()?;
        let x = [x1, 1.0 - x1];

        match solve_pr76_bubble_pressure(&eos, temperature_k, &x, &opts) {
            Ok(res) => {
                writeln!(
                    out,
                    "{id}\tok\t{:.12e}\t{:.12e}\t{:.12e}\t{:.12e}\t{:.6e}\t{}\t",
                    res.pressure_pa,
                    res.vapor_mole_fractions[0],
                    res.liquid_evaluation.mass_density_kg_per_m3,
                    res.vapor_evaluation.mass_density_kg_per_m3,
                    res.max_fugacity_residual,
                    res.iterations
                )?;
            }
            Err(err) => {
                let code = err.context().diagnostic_code().unwrap_or("unknown");
                let msg = err.to_string().replace(['\t', '\n', '\r'], " ");
                writeln!(out, "{id}\terr\t\t\t\t\t\t0\t{code}: {msg}")?;
            }
        }
    }

    out.flush()?;
    Ok(())
}
