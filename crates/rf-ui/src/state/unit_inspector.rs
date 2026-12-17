use super::*;
use rf_app::{NumericInputBaseline, UnitInputError, UnitInputField, UnitInputRules};
use rf_unitops::specifications::{
    OutletPressureRule, ParameterViolation, UnitParameter, check_parameter_value,
    input_specification,
};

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
        if !unit_inspector_draft_fields(unit).contains(&field) {
            return None;
        }
        let raw_value = raw_value.into();
        if field != UnitInspectorDraftField::Name {
            let numeric_field = match field {
                UnitInspectorDraftField::OutletTemperatureK => {
                    crate::variable_browser::VariableField::OutletTemperature
                }
                UnitInspectorDraftField::OutletPressurePa => {
                    crate::variable_browser::VariableField::OutletPressure
                }
                UnitInspectorDraftField::OutletASplitFraction => {
                    crate::variable_browser::VariableField::OutletASplitFraction
                }
                UnitInspectorDraftField::Name => unreachable!(),
            };
            let (is_dirty, validation) = self.update_numeric_inspector(
                crate::variable_browser::ObjectId::Unit(unit_id.clone()),
                numeric_field,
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
        if !unit_inspector_draft_fields(unit).contains(&field) {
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

pub(crate) fn unit_inspector_draft_fields(unit: &UnitNode) -> Vec<UnitInspectorDraftField> {
    let mut fields = vec![UnitInspectorDraftField::Name];
    if let Some(kind) = BuiltinUnitKind::parse(&unit.kind) {
        fields.extend(input_specification(kind).parameters.iter().map(
            |parameter| match parameter {
                UnitParameter::OutletTemperature => UnitInspectorDraftField::OutletTemperatureK,
                UnitParameter::OutletPressure => UnitInspectorDraftField::OutletPressurePa,
                UnitParameter::OutletASplitFraction => {
                    UnitInspectorDraftField::OutletASplitFraction
                }
            },
        ));
    }
    fields
}

/// Adapt the built-in contracts without introducing unit-operation or solver
/// dependencies in the document application layer.
pub(crate) struct BuiltinInputRules;

impl UnitInputRules for BuiltinInputRules {
    type Violation = ParameterViolation;

    fn default_value(&self, unit: &UnitNode, field: UnitInputField) -> Option<f64> {
        use BuiltinUnitKind::*;
        use UnitInputField::*;
        match (BuiltinUnitKind::parse(&unit.kind)?, field) {
            (Feed | FlashDrum, OutletTemperatureK) => Some(298.15),
            (Heater, OutletTemperatureK) => Some(345.0),
            (Cooler, OutletTemperatureK) => Some(285.0),
            (Feed | Heater | Cooler | Mixer | FlashDrum, OutletPressurePa) => Some(101_325.0),
            (Valve, OutletPressurePa) => Some(90_000.0),
            _ => None,
        }
    }

    fn check(
        &self,
        flow: &Flowsheet,
        unit: &UnitNode,
        field: UnitInputField,
        value: f64,
    ) -> Result<(), ParameterViolation> {
        let kind = BuiltinUnitKind::parse(&unit.kind).ok_or(ParameterViolation::Unsupported)?;
        let parameter = match field {
            UnitInputField::OutletTemperatureK => UnitParameter::OutletTemperature,
            UnitInputField::OutletPressurePa => UnitParameter::OutletPressure,
            UnitInputField::OutletASplitFraction => UnitParameter::OutletASplitFraction,
        };
        let limit = if parameter == UnitParameter::OutletPressure {
            rf_flowsheet::pressure_context::document_pressure_context(flow, unit, kind).limit()
        } else {
            None
        };
        check_parameter_value(kind, parameter, value, limit.as_ref())
    }
}

pub fn unit_outlet_pressure_cannot_exceed_inlet(unit: &UnitNode) -> bool {
    BuiltinUnitKind::parse(&unit.kind).is_some_and(|kind| {
        input_specification(kind).outlet_pressure_rule != OutletPressureRule::Unrestricted
    })
}

pub fn inlet_pressure_limit(flowsheet: &Flowsheet, unit: &UnitNode) -> Option<f64> {
    let kind = BuiltinUnitKind::parse(&unit.kind)?;
    rf_flowsheet::pressure_context::document_pressure_context(flowsheet, unit, kind)
        .limit()
        .map(|limit| limit.pressure_pa)
}

pub(super) fn unit_input_error(
    flow: &Flowsheet,
    id: &UnitId,
    parameter: &str,
    error: UnitInputError<ParameterViolation>,
) -> RfError {
    match error {
        UnitInputError::MissingUnit => RfError::missing_entity("unit", id),
        UnitInputError::Rejected(ParameterViolation::Unsupported) => {
            RfError::invalid_input(format!(
                "unit `{id}` of kind `{}` does not support parameter `{parameter}`",
                flow.units[id].kind,
            ))
        }
        UnitInputError::Rejected(_) => RfError::invalid_input(format!(
            "unit parameter `{parameter}` is outside the supported SI constraint"
        )),
    }
}
