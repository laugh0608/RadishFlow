//! Material flows from the final, independently verified single-phase recycle evaluation.
use rf_model::MaterialStreamState;
use rf_solver::{UnitSolveStep, single_phase_recycle::SinglePhaseRecycleResult};
use rf_types::ComponentId;
use std::collections::BTreeMap;

pub(super) fn fresh_feed_streams(
    result: &SinglePhaseRecycleResult,
) -> impl Iterator<Item = &MaterialStreamState> {
    result
        .final_units
        .iter()
        .filter(|step| step.unit_kind == rf_ui::BuiltinUnitKind::Feed.as_str())
        .flat_map(|step| &step.produced_streams)
}

#[derive(Default)]
pub(super) struct MaterialTotal {
    pub flow: f64,
    components: BTreeMap<ComponentId, f64>,
}

impl MaterialTotal {
    pub fn add(&mut self, stream: &MaterialStreamState) {
        self.flow += stream.total_molar_flow_mol_s;
        for (id, fraction) in &stream.overall_mole_fractions {
            *self.components.entry(id.clone()).or_default() +=
                stream.total_molar_flow_mol_s * fraction;
        }
    }

    pub fn component_flow(&self, id: &ComponentId) -> f64 {
        self.components.get(id).copied().unwrap_or_default()
    }

    pub fn from_streams<'a>(streams: impl IntoIterator<Item = &'a MaterialStreamState>) -> Self {
        let mut total = Self::default();
        for stream in streams {
            total.add(stream);
        }
        total
    }
}

pub(super) struct UnitMaterialBalance {
    /// Feed is an external supply boundary and has no measured inlet.
    pub inlet: Option<MaterialTotal>,
    pub outlet: MaterialTotal,
}

impl UnitMaterialBalance {
    pub fn from_final_step(step: &UnitSolveStep) -> Self {
        // The recycle Mixer consumed the assumed tear, not the final returned stream.
        Self {
            inlet: (!step.consumed_streams.is_empty())
                .then(|| MaterialTotal::from_streams(&step.consumed_streams)),
            outlet: MaterialTotal::from_streams(&step.produced_streams),
        }
    }
}
