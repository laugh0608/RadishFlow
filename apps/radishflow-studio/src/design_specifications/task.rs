use super::{Field, Issue, Reason};
use crate::FlowResultGuard;
use rf_solver::equation_oriented::{
    MaterialPort, ParameterBinding, ParameterField, PortBinding, ProductTarget,
    ReleasedSplitFraction,
};
use rf_types::{
    ComponentId,
    units::{MeasurementUnit, QuantityKind, convert},
};
use rf_ui::{AppState, FlowExecutionQualification, flow_plan::FlowPlanConfiguration};
use std::sync::Arc;

/// Stable output identity. A stream template and a component's position are never readings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductReference {
    pub producer: PortBinding,
    pub component: ComponentId,
}

impl ProductReference {
    pub fn product_b_methane() -> Self {
        Self {
            producer: PortBinding {
                unit: "splitter-2".into(),
                port: MaterialPort::OutletB,
                stream: "s-pb".into(),
            },
            component: "methane".into(),
        }
    }
}

pub fn alpha() -> ParameterBinding {
    ParameterBinding {
        unit: "splitter-1".into(),
        field: ParameterField::OutletASplitFraction,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    EquationOriented,
    SequentialModular,
    SimultaneousModular,
    Mixed,
}

impl Strategy {
    pub const ALL: [Self; 4] = [
        Self::EquationOriented,
        Self::SequentialModular,
        Self::SimultaneousModular,
        Self::Mixed,
    ];
}

/// Invalid edits replace the previous valid value. Display conversion never writes back.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum CompositionInput {
    #[default]
    Empty,
    MolPerMol(f64),
    Invalid {
        text: String,
        unit: MeasurementUnit,
        reason: Reason,
    },
}

impl CompositionInput {
    pub fn parse(text: &str, unit: MeasurementUnit) -> Self {
        if text.trim().is_empty() {
            return Self::Empty;
        }
        let invalid = |reason| Self::Invalid {
            text: text.into(),
            unit,
            reason,
        };
        let Ok(value) = text.trim().parse::<f64>() else {
            return invalid(Reason::InvalidNumber);
        };
        if !value.is_finite() {
            return invalid(Reason::InvalidNumber);
        }
        match convert(
            value,
            QuantityKind::MoleFraction,
            unit,
            MeasurementUnit::MolePerMole,
        ) {
            Ok(x) if (0.0..=1.0).contains(&x) => Self::MolPerMol(x),
            Ok(_) => invalid(Reason::OutsideFraction),
            Err(_) => invalid(Reason::WrongUnit),
        }
    }

    pub fn mol_mol(&self) -> Result<f64, Issue> {
        let reason = match self {
            Self::Empty => Reason::MissingTarget,
            Self::MolPerMol(x) if !x.is_finite() => Reason::InvalidNumber,
            Self::MolPerMol(x) if !(0.0..=1.0).contains(x) => Reason::OutsideFraction,
            Self::MolPerMol(x) => return Ok(*x),
            Self::Invalid { reason, .. } => *reason,
        };
        Err(Issue::new(Field::TargetValue, reason))
    }

    pub fn display(&self, unit: MeasurementUnit) -> Result<f64, Issue> {
        convert(
            self.mol_mol()?,
            QuantityKind::MoleFraction,
            MeasurementUnit::MolePerMole,
            unit,
        )
        .map_err(|_| Issue::new(Field::TargetValue, Reason::WrongUnit))
    }
}

/// Only needed when extending a forward EO plan with existing explicit scales.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AddedScales {
    pub parameter: f64,
    pub composition_row_mol_s: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub product: ProductReference,
    pub target: CompositionInput,
    pub release: ReleasedSplitFraction,
    pub strategy: Strategy,
    pub added_scales: Option<AddedScales>,
}

/// A single owner edits the draft. Independent workspaces never inherit this identity.
#[derive(Debug)]
pub struct DesignTask {
    pub(super) start: FlowExecutionQualification,
    pub(super) generation: Arc<()>,
    pub(super) forward: Option<FlowResultGuard>,
    settings: Settings,
}

impl DesignTask {
    /// Import an applied composition specification exactly. A forward plan has no target.
    pub fn new(app: &AppState) -> Self {
        let mut settings = Settings {
            product: ProductReference::product_b_methane(),
            target: CompositionInput::Empty,
            release: ReleasedSplitFraction {
                binding: alpha(),
                lower: 0.0,
                upper: 0.95,
                max_iterations: 64,
            },
            strategy: Strategy::EquationOriented,
            added_scales: None,
        };
        if let FlowPlanConfiguration::EquationOriented(o) = app.workspace.flow_plan.current()
            && let (Some(ProductTarget::MoleFraction(t)), Some(release)) = (&o.target, &o.released)
        {
            settings.product = ProductReference {
                producer: t.source.clone(),
                component: t.component.clone(),
            };
            settings.target = CompositionInput::MolPerMol(t.value_mol_mol);
            settings.release = release.clone();
        }
        Self {
            start: app.workspace.flow_execution_qualification(),
            generation: Arc::new(()),
            forward: None,
            settings,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn edit(&mut self, update: impl FnOnce(&mut Settings)) {
        let mut next = self.settings.clone();
        update(&mut next);
        if next != self.settings {
            self.generation = Arc::new(());
            self.settings = next;
        }
    }
}
