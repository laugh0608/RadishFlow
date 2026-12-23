//! One complete acyclic PR76 Feed specification. Never mutate the document
//! while validating individual fields or expose partially applied input.
use crate::state::unit_inputs::BuiltinInputRules;
use rf_app::UnitInputField;
use rf_model::{Composition, Flowsheet, MaterialStreamState, UnitNode};
use rf_types::{PortDirection, PortKind, RfError, RfResult, UnitId};
use rf_unitops::{
    BuiltinUnitKind, FEED_OUTLET_PORT,
    specifications::{
        CompositionCheck, CompositionPolicy, FeedInputField, check_composition,
        effective_feed_input, is_positive_finite,
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct FeedInput {
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub molar_flow_mol_s: f64,
    pub fractions: Composition,
}

/// A Feed may be edited before the downstream unit or the rest of the graph exists.
fn source<'a>(
    flow: &'a Flowsheet,
    id: &UnitId,
) -> RfResult<(&'a UnitNode, &'a MaterialStreamState)> {
    let invalid = || {
        RfError::invalid_input("Feed requires one connected material outlet")
            .with_diagnostic_code("studio.pr76.feed_outlet")
            .with_related_unit_id(id.clone())
    };
    let unit = flow.unit(id).map_err(|_| invalid())?;
    let [port] = unit.ports.as_slice() else {
        return Err(invalid());
    };
    if unit.id != *id
        || unit.kind != BuiltinUnitKind::Feed.as_str()
        || port.name != FEED_OUTLET_PORT
        || port.kind != PortKind::Material
        || port.direction != PortDirection::Outlet
    {
        return Err(invalid());
    }
    let stream_id = port.stream_id.as_ref().ok_or_else(invalid)?;
    let broken = || invalid().with_related_stream_id(stream_id.clone());
    let stream = flow.stream(stream_id).map_err(|_| broken())?;
    if stream.id != *stream_id {
        return Err(broken());
    }
    let mut sink = false;
    for (other_id, other) in &flow.units {
        if other_id == id {
            continue;
        }
        for binding in other
            .ports
            .iter()
            .filter(|p| p.stream_id.as_ref() == Some(stream_id))
        {
            if sink
                || binding.direction != PortDirection::Inlet
                || binding.kind != PortKind::Material
            {
                return Err(broken().with_related_unit_id(other_id.clone()));
            }
            sink = true;
        }
    }
    Ok((unit, stream))
}

/// Live preview uses precisely the same acceptance policy as Apply.
pub fn normalized(fractions: &Composition) -> bool {
    matches!(
        check_composition(fractions, CompositionPolicy::SpecifiedMoleFractions),
        CompositionCheck::Valid { .. }
    )
}

impl FeedInput {
    /// An empty composition remains empty until the user supplies every project ID.
    pub fn read(flow: &Flowsheet, unit: &UnitId) -> RfResult<Self> {
        let (node, stream) = source(flow, unit)?;
        Ok(Self::from_source(node, stream))
    }

    fn from_source(unit: &UnitNode, stream: &MaterialStreamState) -> Self {
        let value = |field| effective_feed_input(&unit.parameters, stream, field).value;
        Self {
            temperature_k: value(FeedInputField::Temperature),
            pressure_pa: value(FeedInputField::Pressure),
            molar_flow_mol_s: value(FeedInputField::MolarFlow),
            fractions: stream.overall_mole_fractions.clone(),
        }
    }

    /// Validate a complete draft without committing it or requiring a complete flowsheet.
    pub fn validate(&self, flow: &Flowsheet) -> RfResult<()> {
        self.validate_scalars()?;
        self.validate_fractions(flow)
    }

    fn validate_scalars(&self) -> RfResult<()> {
        for (field, value) in [
            ("temperature (K)", self.temperature_k),
            ("pressure (Pa)", self.pressure_pa),
            ("molar flow (mol/s)", self.molar_flow_mol_s),
        ] {
            if !is_positive_finite(value) {
                return Err(RfError::invalid_input(format!(
                    "Feed {field} must be finite and positive"
                ))
                .with_diagnostic_code("studio.pr76.feed_scalar"));
            }
        }
        Ok(())
    }

    fn validate_fractions(&self, flow: &Flowsheet) -> RfResult<()> {
        if !self.fractions.keys().eq(flow.components.keys()) {
            let mut error = RfError::invalid_input(
                "Feed mole fractions must cover exactly the project component IDs",
            )
            .with_diagnostic_code("studio.pr76.feed_components");
            for id in flow
                .components
                .keys()
                .filter(|id| !self.fractions.contains_key(*id))
                .chain(
                    self.fractions
                        .keys()
                        .filter(|id| !flow.components.contains_key(*id)),
                )
            {
                error = error.with_related_component_id(id.clone());
            }
            return Err(error);
        }
        match check_composition(&self.fractions, CompositionPolicy::SpecifiedMoleFractions) {
            CompositionCheck::Valid { .. } => Ok(()),
            CompositionCheck::InvalidFractions(ids) => {
                let error =
                    RfError::invalid_input("Feed mole fractions must be finite values in [0, 1]")
                        .with_diagnostic_code("studio.pr76.feed_fractions");
                Err(ids
                    .into_iter()
                    .fold(error, |error, id| error.with_related_component_id(id)))
            }
            CompositionCheck::Empty => Err(RfError::invalid_input(
                "Select project components before applying a Feed",
            )
            .with_diagnostic_code("studio.pr76.feed_components")),
            CompositionCheck::InvalidTotal { sum } | CompositionCheck::Unnormalized { sum } => Err(
                RfError::invalid_input(format!("Feed mole fractions must sum to 1, got {sum}"))
                    .with_diagnostic_code("studio.pr76.feed_total"),
            ),
        }
    }

    /// Produce a private candidate. The caller owns the single history commit.
    pub fn applied(&self, flow: &Flowsheet, unit: &UnitId) -> RfResult<Flowsheet> {
        let (node, stream) = source(flow, unit)?;
        self.validate_scalars().map_err(|error| {
            error
                .with_related_unit_id(unit.clone())
                .with_related_stream_id(stream.id.clone())
        })?;
        self.validate_fractions(flow).map_err(|error| {
            error
                .with_related_unit_id(unit.clone())
                .with_related_composition_stream_id(stream.id.clone())
        })?;
        let previous = Self::from_source(node, stream);
        let mut next = flow.clone();
        if self == &previous {
            return Ok(next);
        }

        // Adopt both template values on first confirmation. An existing valid
        // stream-only input stays inherited when that field was not edited.
        for (field, value, old) in [
            (
                UnitInputField::OutletTemperatureK,
                self.temperature_k,
                previous.temperature_k,
            ),
            (
                UnitInputField::OutletPressurePa,
                self.pressure_pa,
                previous.pressure_pa,
            ),
        ] {
            if previous.fractions.is_empty() || value != old {
                field
                    .apply(&mut next, unit, value, &BuiltinInputRules)
                    .map_err(|error| {
                        RfError::invalid_input(format!("Feed {field:?} rejected: {error:?}"))
                            .with_related_unit_id(unit.clone())
                            .with_related_stream_id(stream.id.clone())
                    })?;
            }
        }
        // A new specification has no valid phase or bubble/dew results.
        let outlet = MaterialStreamState::from_tpzf(
            stream.id.clone(),
            stream.name.clone(),
            self.temperature_k,
            self.pressure_pa,
            self.molar_flow_mol_s,
            self.fractions.clone(),
        );
        next.streams.insert(stream.id.clone(), outlet);
        Ok(next)
    }
}

#[cfg(test)]
mod tests;
