use super::*;
use crate::pr76_edit_session::specs::Field;
use rf_types::units::{MeasurementUnit, QuantityKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaterField {
    Target,
    Lower,
    Upper,
}

#[derive(Debug, Clone)]
pub struct HeaterSettings {
    pub product: HeaterOutlet,
    pub release: UnitId,
    pub strategy: Strategy,
    target: Field,
    lower: Field,
    upper: Field,
}

impl HeaterSettings {
    pub(super) fn empty(product: HeaterOutlet) -> Self {
        let target = Field::new(
            QuantityKind::AbsoluteTemperature,
            MeasurementUnit::Kelvin,
            None,
        )
        .expect("K is the canonical absolute temperature unit");
        let power = Field::new(QuantityKind::Power, MeasurementUnit::Watt, None)
            .expect("W is the canonical power unit");
        Self {
            release: product.unit.clone(),
            product,
            strategy: Strategy::SequentialModular,
            target,
            lower: power.clone(),
            upper: power,
        }
    }

    pub fn input(&self, field: HeaterField) -> &Field {
        match field {
            HeaterField::Target => &self.target,
            HeaterField::Lower => &self.lower,
            HeaterField::Upper => &self.upper,
        }
    }

    fn input_mut(&mut self, field: HeaterField) -> &mut Field {
        match field {
            HeaterField::Target => &mut self.target,
            HeaterField::Lower => &mut self.lower,
            HeaterField::Upper => &mut self.upper,
        }
    }

    pub fn replace(&mut self, field: HeaterField, text: &str) {
        self.input_mut(field).replace(text);
    }

    pub fn select(
        &mut self,
        field: HeaterField,
        unit: MeasurementUnit,
    ) -> Result<(), NumericEditError> {
        self.input_mut(field).select(unit)
    }

    fn same_task(&self, other: &Self) -> bool {
        let same = |a: &Field, b: &Field| match (a.candidate(), b.candidate()) {
            (Ok(x), Ok(y)) => x == y,
            _ => a == b,
        };
        self.strategy == other.strategy
            && self.product == other.product
            && self.release == other.release
            && same(&self.target, &other.target)
            && same(&self.lower, &other.lower)
            && same(&self.upper, &other.upper)
    }

    pub(super) fn values(
        &self,
        domain: &std::ops::RangeInclusive<f64>,
    ) -> Result<Values, HeaterIssue> {
        use HeaterField::*;
        let read = |field| {
            self.input(field)
                .candidate()
                .map_err(|error| HeaterIssue::Input(field, error))
        };
        let target_k = read(Target)?;
        check_temperature(TemperatureSource::Target, target_k, domain)?;
        let lower = read(Lower)?;
        let upper = read(Upper)?;
        if lower >= upper {
            return Err(HeaterIssue::UnorderedInterval);
        }
        Ok(Values {
            target_k,
            bounds_w: (lower, upper),
        })
    }
}

impl HeaterTask {
    pub fn edit(&mut self, edit: impl FnOnce(&mut HeaterSettings)) {
        self.revise(edit, HeaterSettings::same_task);
    }
}

#[derive(Debug)]
pub(super) struct Values {
    pub target_k: f64,
    pub bounds_w: (f64, f64),
}

// Only temperatures actually specified by the model are knowable here.
// Ignore downstream stream templates and leave calculated states to the solver.
pub(super) fn check_fixed_temperatures(
    workspace: &WorkspaceState,
    domain: &std::ops::RangeInclusive<f64>,
) -> Result<(), HeaterIssue> {
    let flow = &workspace.document.flowsheet;
    for unit in flow.units.values() {
        if BuiltinUnitKind::parse(&unit.kind) == Some(BuiltinUnitKind::Feed) {
            let feed = rf_ui::pr76_feed::FeedInput::read(flow, &unit.id)
                .map_err(|_| HeaterIssue::Changed)?;
            check_temperature(
                TemperatureSource::Feed(unit.id.clone()),
                feed.temperature_k,
                domain,
            )?;
        } else if let Some(k) = unit.parameters.outlet_temperature_k {
            check_temperature(TemperatureSource::FixedOutlet(unit.id.clone()), k, domain)?;
        }
    }
    Ok(())
}

fn check_temperature(
    source: TemperatureSource,
    temperature_k: f64,
    domain: &std::ops::RangeInclusive<f64>,
) -> Result<(), HeaterIssue> {
    if domain.contains(&temperature_k) {
        Ok(())
    } else {
        Err(HeaterIssue::OutsideCpDomain {
            source,
            temperature_k,
            domain_k: domain.clone(),
        })
    }
}
