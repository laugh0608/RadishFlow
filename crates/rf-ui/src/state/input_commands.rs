use super::unit_inputs::{BuiltinInputRules, unit_input_error};
use super::*;
use rf_app::{CompositionError, InputCommandCommit, StreamInput, StreamInputError};

impl AppState {
    pub fn clear_heater_cooler_outlet_temperature(
        &mut self,
        unit_id: UnitId,
        changed_at: DateTimeUtc,
    ) -> RfResult<Option<DocumentCommand>> {
        let command = DocumentCommand::ClearHeaterCoolerOutletTemperature { unit_id };
        let commit = self
            .workspace
            .commit_input_document_command(command.clone(), changed_at)?;
        if commit.changed {
            self.refresh_run_panel_state();
        }
        Ok(commit.changed.then_some(command))
    }
}

impl WorkspaceState {
    /// Prepare all values against a clone before committing one existing history transaction.
    /// Inspector callers own their drafts; non-UI callers must check draft/revision conflicts.
    pub(crate) fn commit_input_document_command(
        &mut self,
        command: DocumentCommand,
        changed_at: DateTimeUtc,
    ) -> RfResult<InputCommandCommit> {
        let next = self.prepare_input_document_command(&command)?;
        Ok(self.commit_prepared_input(command, next, changed_at))
    }

    pub(super) fn commit_prepared_input(
        &mut self,
        command: DocumentCommand,
        next: Flowsheet,
        changed_at: DateTimeUtc,
    ) -> InputCommandCommit {
        let commit = self
            .document_session()
            .commit_input(command, next, changed_at);
        if commit.changed {
            self.flow_plan.truncate_pr76_redo();
            self.document_revision_advanced(commit.revision);
            self.refresh_numeric_edits();
        }
        commit
    }

    /// A numeric preview only borrows the document. Formal writes validate again
    /// against their candidate before changing any parameter or outlet.
    pub(super) fn validate_input_document_command(
        &self,
        command: &DocumentCommand,
    ) -> RfResult<()> {
        self.check_pr76_input_command(command)?;
        if let DocumentCommand::SetUnitParameter {
            unit_id,
            parameter,
            value,
        } = command
            && let Some((field, number)) =
                unit_number(self.flow_plan.current(), unit_id, parameter, value)?
        {
            let flow = &self.document.flowsheet;
            return field
                .validate(flow, unit_id, number, &BuiltinInputRules)
                .map_err(|error| unit_input_error(flow, unit_id, parameter, error));
        }
        if let DocumentCommand::SetStreamSpecification {
            stream_id,
            field,
            value,
        } = command
        {
            let field = stream_field(field)?;
            let stream = self
                .document
                .flowsheet
                .streams
                .get(stream_id)
                .ok_or_else(|| RfError::missing_entity("stream", stream_id))?;
            return field
                .input(value)?
                .validate_for(stream)
                .map_err(|error| field.input_error(stream_id, value, error));
        }
        self.prepare_input_document_command(command).map(|_| ())
    }

    pub(crate) fn prepare_input_document_command(
        &self,
        command: &DocumentCommand,
    ) -> RfResult<Flowsheet> {
        self.check_pr76_input_command(command)?;
        let mut next = self.document.flowsheet.clone();
        match command {
            DocumentCommand::RenameUnit { unit_id, new_name } => {
                rename_unit(&mut next, unit_id, new_name)?;
            }
            DocumentCommand::SetUnitParameter {
                unit_id,
                parameter,
                value,
            } => {
                if let Some((field, number)) =
                    unit_number(self.flow_plan.current(), unit_id, parameter, value)?
                {
                    field
                        .apply(&mut next, unit_id, number, &BuiltinInputRules)
                        .map_err(|error| unit_input_error(&next, unit_id, parameter, error))?;
                } else if let CommandValue::Text(name) = value {
                    rename_unit(&mut next, unit_id, name)?;
                } else {
                    return Err(RfError::invalid_input("unit name requires text"));
                }
            }
            DocumentCommand::ClearHeaterCoolerOutletTemperature { unit_id } => {
                let unit = next
                    .units
                    .get_mut(unit_id)
                    .ok_or_else(|| RfError::missing_entity("unit", unit_id))?;
                if self.flow_plan.current().project_model_method().is_none()
                    || !matches!(unit.kind.as_str(), "heater" | "cooler")
                {
                    return Err(RfError::invalid_input(
                        "clearing outlet temperature requires a single-vapor Heater/Cooler",
                    ));
                }
                unit.parameters.outlet_temperature_k = None;
            }
            DocumentCommand::SetStreamSpecification {
                stream_id,
                field,
                value,
            } => {
                apply_stream_input(&mut next, stream_id, field, value)?;
            }
            DocumentCommand::SetStreamSpecifications { stream_id, values } => {
                if values.is_empty() {
                    return Err(RfError::invalid_input(
                        "stream input transaction cannot be empty",
                    ));
                }
                for value in values {
                    apply_stream_input(&mut next, stream_id, &value.field, &value.value)?;
                }
            }
            _ => return Err(RfError::invalid_input("command is not an input edit")),
        }
        Ok(next)
    }
}

fn rename_unit(flow: &mut Flowsheet, unit_id: &UnitId, name: &str) -> RfResult<()> {
    if name.trim().is_empty() {
        return Err(RfError::invalid_input("unit name cannot be empty"));
    }
    let unit = flow
        .units
        .get_mut(unit_id)
        .ok_or_else(|| RfError::missing_entity("unit", unit_id))?;
    name.clone_into(&mut unit.name);
    Ok(())
}

fn unit_number(
    plan: &crate::flow_plan::FlowPlanConfiguration,
    unit_id: &UnitId,
    parameter: &str,
    value: &CommandValue,
) -> RfResult<Option<(rf_app::UnitInputField, f64)>> {
    let field = UnitInspectorDraftField::from_static_key_segment(parameter)
        .ok_or_else(|| RfError::invalid_input("unsupported unit input field"))?;
    let Some(field) = field.numeric() else {
        return Ok(None);
    };
    let CommandValue::Number(number) = value else {
        return Err(RfError::invalid_input(format!(
            "unit parameter `{parameter}` cannot be set from value `{value:?}`"
        )));
    };
    if field == rf_app::UnitInputField::OutletTemperatureK {
        plan.validate_pr76_outlet_temperature(unit_id)?;
    }
    Ok(Some((field, *number)))
}

fn apply_stream_input(
    flowsheet: &mut Flowsheet,
    stream_id: &StreamId,
    field: &str,
    value: &CommandValue,
) -> RfResult<()> {
    apply_stream_specification_value(flowsheet, stream_id, &stream_field(field)?, value)
}

fn stream_field(field: &str) -> RfResult<StreamInspectorDraftField> {
    StreamInspectorDraftField::from_static_key_segment(field)
        .or_else(|| {
            field
                .strip_prefix("overall_mole_fraction:")
                .filter(|component| !component.is_empty())
                .map(|component| {
                    StreamInspectorDraftField::OverallMoleFraction(ComponentId::new(component))
                })
        })
        .ok_or_else(|| RfError::invalid_input("unsupported stream input field"))
}

impl StreamInspectorDraftField {
    pub(super) fn accepts_number(&self, value: f64) -> bool {
        self.numeric_input(value)
            .is_some_and(|input| input.validate_value().is_ok())
    }

    fn numeric_input(&self, value: f64) -> Option<StreamInput<'_>> {
        Some(match self {
            Self::Name => return None,
            Self::TemperatureK => StreamInput::TemperatureK(value),
            Self::PressurePa => StreamInput::PressurePa(value),
            Self::TotalMolarFlowMolS => StreamInput::TotalMolarFlowMolS(value),
            Self::OverallMoleFraction(id) => StreamInput::OverallMoleFraction {
                component_id: id.as_str(),
                value,
            },
        })
    }

    fn input<'a>(&'a self, value: &'a CommandValue) -> RfResult<StreamInput<'a>> {
        match (self, value) {
            (Self::Name, CommandValue::Text(name)) => Some(StreamInput::Name(name)),
            (_, CommandValue::Number(number)) => self.numeric_input(*number),
            _ => None,
        }
        .ok_or_else(|| self.invalid_value(value))
    }

    fn invalid_value(&self, value: &CommandValue) -> RfError {
        RfError::invalid_input(format!(
            "stream field `{}` cannot be set from value `{value:?}`",
            self.command_field()
        ))
    }

    fn input_error(&self, id: &StreamId, value: &CommandValue, error: StreamInputError) -> RfError {
        match error {
            StreamInputError::EmptyName => RfError::invalid_input("stream name cannot be empty"),
            StreamInputError::EmptyComponentId | StreamInputError::InvalidScalar => {
                self.invalid_value(value)
            }
            StreamInputError::Composition(error) => stream_composition_error(id, error),
        }
    }
}

pub(super) fn stream_composition_error(id: &StreamId, error: CompositionError) -> RfError {
    let reason = match error {
        CompositionError::Empty => "must define at least one overall mole fraction entry",
        CompositionError::InvalidFraction => {
            "overall mole fractions must be finite values between zero and one"
        }
        CompositionError::ZeroTotal => "overall mole fractions must sum to a positive finite value",
    };
    RfError::invalid_input(format!("stream `{id}` {reason}"))
}

pub(super) fn apply_stream_specification_value(
    flowsheet: &mut Flowsheet,
    stream_id: &StreamId,
    field: &StreamInspectorDraftField,
    value: &CommandValue,
) -> RfResult<()> {
    let stream = flowsheet
        .streams
        .get_mut(stream_id)
        .ok_or_else(|| RfError::missing_entity("stream", stream_id))?;
    field
        .input(value)?
        .apply(stream)
        .map_err(|error| field.input_error(stream_id, value, error))
}
