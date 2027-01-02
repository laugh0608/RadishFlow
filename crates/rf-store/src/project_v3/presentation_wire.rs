use crate::project_presentation::{
    PROJECT_V3_V4_QUANTITIES, restore_display_units, validate_v3_v4_projection,
};
use rf_types::{
    RfError, RfResult,
    units::{ALL_UNITS, DisplayUnitSet},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PresentationWire {
    display_units: Vec<DisplayUnitChoice>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DisplayUnitChoice {
    quantity_id: String,
    unit_id: String,
}
impl PresentationWire {
    pub(crate) fn into_display_units(self) -> RfResult<DisplayUnitSet> {
        let entries = self
            .display_units
            .into_iter()
            .enumerate()
            .map(|(i, choice)| {
                let quantity = PROJECT_V3_V4_QUANTITIES
                    .iter()
                    .copied()
                    .find(|q| q.definition().id == choice.quantity_id)
                    .ok_or_else(|| {
                        RfError::invalid_input(format!(
                            "presentation.displayUnits[{i}].quantityId: unknown quantity {}",
                            choice.quantity_id
                        ))
                    })?;
                let unit = ALL_UNITS
                    .iter()
                    .copied()
                    .find(|u| u.definition().id == choice.unit_id)
                    .ok_or_else(|| {
                        RfError::invalid_input(format!(
                            "presentation.displayUnits[{i}].unitId: unknown unit {}",
                            choice.unit_id
                        ))
                    })?;
                if !quantity.definition().units.contains(&unit) {
                    return Err(RfError::invalid_input(format!(
                        "presentation.displayUnits[{i}].unitId: incompatible unit {}",
                        choice.unit_id
                    )));
                }
                Ok((quantity, unit))
            })
            .collect::<RfResult<Vec<_>>>()?;
        restore_display_units(entries, PROJECT_V3_V4_QUANTITIES).map_err(RfError::invalid_input)
    }
}
impl TryFrom<&DisplayUnitSet> for PresentationWire {
    type Error = RfError;

    fn try_from(units: &DisplayUnitSet) -> RfResult<Self> {
        validate_v3_v4_projection(units).map_err(RfError::invalid_input)?;
        Ok(Self {
            display_units: PROJECT_V3_V4_QUANTITIES
                .iter()
                .map(|quantity| DisplayUnitChoice {
                    quantity_id: quantity.definition().id.into(),
                    unit_id: units.unit_for(*quantity).definition().id.into(),
                })
                .collect(),
        })
    }
}
