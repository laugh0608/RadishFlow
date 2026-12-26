use super::unit_inputs::{BuiltinInputRules, unit_input_fields};
use super::*;
use rf_app::{NumericInputBaseline, UnitInputField};
use rf_unitops::specifications::ParameterViolation;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitInspectorDraftField {
    Name,
    OutletTemperatureK,
    OutletPressurePa,
    OutletASplitFraction,
}

impl UnitInspectorDraftField {
    pub fn key_segment(&self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::OutletTemperatureK => "outlet_temperature_k",
            Self::OutletPressurePa => "outlet_pressure_pa",
            Self::OutletASplitFraction => "outlet_a_split_fraction",
        }
    }

    pub fn command_parameter(&self) -> String {
        self.key_segment().to_string()
    }

    pub fn from_static_key_segment(value: &str) -> Option<Self> {
        match value {
            "name" => Some(Self::Name),
            "outlet_temperature_k" => Some(Self::OutletTemperatureK),
            "outlet_pressure_pa" => Some(Self::OutletPressurePa),
            "outlet_a_split_fraction" => Some(Self::OutletASplitFraction),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitInspectorDraftUpdateResult {
    pub key: String,
    pub active_target: InspectorTarget,
    pub is_dirty: bool,
    pub validation: DraftValidationState,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnitInspectorDraftCommitResult {
    pub key: String,
    pub active_target: InspectorTarget,
    pub command: DocumentCommand,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitInspectorDraftDiscardResult {
    pub key: String,
    pub active_target: InspectorTarget,
}

impl WorkspaceState {
    // For PR76 a missing Valve pressure means no drop, and a missing Flash
    // temperature selects adiabatic operation. Outlet templates specify neither.
    pub(super) fn uses_explicit_pr76_parameters(&self, unit: &UnitNode) -> bool {
        matches!(
            self.flow_plan.current(),
            crate::flow_plan::FlowPlanConfiguration::Pr76 { .. }
        ) && matches!(
            BuiltinUnitKind::parse(&unit.kind),
            Some(BuiltinUnitKind::Valve | BuiltinUnitKind::FlashDrum)
        )
    }
}

impl AppState {
    pub fn update_unit_inspector_draft(
        &mut self,
        unit_id: &UnitId,
        field: UnitInspectorDraftField,
        raw_value: impl Into<String>,
    ) -> Option<UnitInspectorDraftUpdateResult> {
        let active_target = InspectorTarget::Unit(unit_id.clone());
        if self.workspace.drafts.active_target.as_ref() != Some(&active_target) {
            return None;
        }

        let unit = self.workspace.document.flowsheet.units.get(unit_id)?;
        if !unit_inspector_draft_fields(unit).any(|supported| supported == field) {
            return None;
        }
        let raw_value = raw_value.into();
        if let Some(input) = field.numeric() {
            let (is_dirty, validation) = self.update_numeric_inspector(
                crate::variable_browser::ObjectId::Unit(unit_id.clone()),
                input.into(),
                raw_value,
            )?;
            return Some(UnitInspectorDraftUpdateResult {
                key: unit_inspector_draft_key(unit_id, &field),
                active_target,
                is_dirty,
                validation,
            });
        }
        let key = unit_inspector_draft_key(unit_id, &field);
        let validation = if raw_value.trim().is_empty() {
            DraftValidationState::Invalid
        } else {
            DraftValidationState::Valid
        };
        let is_dirty = raw_value != unit.name;
        let draft_value = DraftValue::Text(FieldDraft {
            original: unit.name.clone(),
            current: raw_value,
            is_dirty,
            validation,
        });

        if !is_dirty && validation != DraftValidationState::Invalid {
            self.workspace.drafts.fields.remove(&key);
        } else {
            self.workspace
                .drafts
                .fields
                .insert(key.clone(), draft_value);
        }

        Some(UnitInspectorDraftUpdateResult {
            key,
            active_target,
            is_dirty,
            validation,
        })
    }

    pub fn commit_unit_inspector_draft(
        &mut self,
        unit_id: &UnitId,
        field: UnitInspectorDraftField,
        changed_at: DateTimeUtc,
    ) -> RfResult<Option<UnitInspectorDraftCommitResult>> {
        let active_target = InspectorTarget::Unit(unit_id.clone());
        if self.workspace.drafts.active_target.as_ref() != Some(&active_target) {
            return Ok(None);
        }

        if !self
            .workspace
            .document
            .flowsheet
            .units
            .contains_key(unit_id)
        {
            return Ok(None);
        }

        let key = unit_inspector_draft_key(unit_id, &field);
        if let Some(DraftValue::Numeric(session)) = self.workspace.drafts.fields.get(&key) {
            let id = session.variable().clone();
            let generation = session.generation();
            if session.validation().is_err() {
                return Ok(None);
            }
            let result = self
                .commit_numeric_edit(&id, generation, changed_at)
                .map_err(|error| RfError::invalid_input(error.to_string()))?;
            return Ok(result
                .command
                .map(|command| UnitInspectorDraftCommitResult {
                    key,
                    active_target,
                    command,
                    revision: result.revision,
                }));
        }
        let command_value = if let Some(draft_value) = self.workspace.drafts.fields.get(&key) {
            unit_command_value_from_draft(&field, draft_value)?
        } else {
            let flowsheet = &self.workspace.document.flowsheet;
            let unit = flowsheet
                .units
                .get(unit_id)
                .ok_or_else(|| RfError::missing_entity("unit", unit_id))?;
            if self.workspace.uses_explicit_pr76_parameters(unit) {
                return Ok(None);
            }
            let Ok(Some(value)) = field.adoptable_value(flowsheet, unit) else {
                return Ok(None);
            };
            Some(CommandValue::Number(value))
        };
        let Some(command_value) = command_value else {
            return Ok(None);
        };

        let command = match (&field, command_value) {
            (UnitInspectorDraftField::Name, CommandValue::Text(new_name)) => {
                DocumentCommand::RenameUnit {
                    unit_id: unit_id.clone(),
                    new_name,
                }
            }
            (_, value) => DocumentCommand::SetUnitParameter {
                unit_id: unit_id.clone(),
                parameter: field.command_parameter(),
                value,
            },
        };
        let revision = self
            .workspace
            .commit_input_document_command(command.clone(), changed_at)?
            .revision;
        self.workspace.drafts.fields.remove(&key);
        self.refresh_run_panel_state();

        Ok(Some(UnitInspectorDraftCommitResult {
            key,
            active_target,
            command,
            revision,
        }))
    }

    pub fn discard_unit_inspector_draft(
        &mut self,
        unit_id: &UnitId,
        field: UnitInspectorDraftField,
    ) -> Option<UnitInspectorDraftDiscardResult> {
        let active_target = InspectorTarget::Unit(unit_id.clone());
        if self.workspace.drafts.active_target.as_ref() != Some(&active_target) {
            return None;
        }

        let unit = self.workspace.document.flowsheet.units.get(unit_id)?;
        if !unit_inspector_draft_fields(unit).any(|supported| supported == field) {
            return None;
        }

        let key = unit_inspector_draft_key(unit_id, &field);
        self.workspace.drafts.fields.remove(&key)?;

        Some(UnitInspectorDraftDiscardResult { key, active_target })
    }
}

pub fn unit_inspector_draft_key(unit_id: &UnitId, field: &UnitInspectorDraftField) -> String {
    format!("unit:{}:{}", unit_id.as_str(), field.key_segment())
}

pub fn unit_inspector_draft_key_parts(key: &str) -> Option<(UnitId, UnitInspectorDraftField)> {
    let rest = key.strip_prefix("unit:")?;
    let (unit_id, field) = rest.rsplit_once(':')?;
    if unit_id.is_empty() {
        return None;
    }
    Some((
        UnitId::new(unit_id),
        UnitInspectorDraftField::from_static_key_segment(field)?,
    ))
}

pub fn unit_inspector_parameter_value(
    flowsheet: &Flowsheet,
    unit_id: &UnitId,
    field: &UnitInspectorDraftField,
) -> Option<f64> {
    let unit = flowsheet.units.get(unit_id)?;
    field.baseline(flowsheet, unit)?.value()
}

pub fn unit_inspector_parameter_is_explicit(
    unit: &UnitNode,
    field: &UnitInspectorDraftField,
) -> bool {
    field
        .numeric()
        .is_none_or(|field| field.specified(&unit.parameters).is_some())
}

impl UnitInspectorDraftField {
    pub(crate) fn numeric(&self) -> Option<UnitInputField> {
        Some(match self {
            Self::Name => return None,
            Self::OutletTemperatureK => UnitInputField::OutletTemperatureK,
            Self::OutletPressurePa => UnitInputField::OutletPressurePa,
            Self::OutletASplitFraction => UnitInputField::OutletASplitFraction,
        })
    }

    pub(super) fn baseline(
        &self,
        flow: &Flowsheet,
        unit: &UnitNode,
    ) -> Option<NumericInputBaseline> {
        Some(self.numeric()?.baseline(flow, unit, &BuiltinInputRules))
    }

    /// Distinguish an invalid hint from a field with nothing to adopt.
    pub fn adoptable_value(
        &self,
        flow: &Flowsheet,
        unit: &UnitNode,
    ) -> Result<Option<f64>, ParameterViolation> {
        let Some(field) = self.numeric() else {
            return Ok(None);
        };
        field.adoptable_value(flow, unit, &BuiltinInputRules)
    }
}

fn unit_command_value_from_draft(
    field: &UnitInspectorDraftField,
    draft_value: &DraftValue,
) -> RfResult<Option<CommandValue>> {
    match (field, draft_value) {
        (UnitInspectorDraftField::Name, DraftValue::Text(draft)) => {
            if !draft.is_dirty
                || draft.validation != DraftValidationState::Valid
                || draft.current.trim().is_empty()
            {
                return Ok(None);
            }
            Ok(Some(CommandValue::Text(draft.current.clone())))
        }
        _ => Ok(None),
    }
}

/// Name followed by the built-in numeric inputs in specification order.
pub fn unit_inspector_draft_fields(
    unit: &UnitNode,
) -> impl Iterator<Item = UnitInspectorDraftField> {
    std::iter::once(UnitInspectorDraftField::Name)
        .chain(unit_input_fields(unit).map(UnitInspectorDraftField::from))
}

impl From<UnitInputField> for UnitInspectorDraftField {
    fn from(field: UnitInputField) -> Self {
        match field {
            UnitInputField::OutletTemperatureK => Self::OutletTemperatureK,
            UnitInputField::OutletPressurePa => Self::OutletPressurePa,
            UnitInputField::OutletASplitFraction => Self::OutletASplitFraction,
        }
    }
}
