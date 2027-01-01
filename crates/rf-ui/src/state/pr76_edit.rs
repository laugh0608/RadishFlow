//! The document cursor orders all PR76 operations, including duty-only edits.
//! The plan stack owns duty snapshots. A marker identifies the matching plan
//! transition and whether the document must also be replayed.
use super::*;
use crate::{CommandHistoryEntry, flow_plan::FlowPlanConfiguration, pr76_feed::FeedInput};
use rf_app::{UnitInputField, UnitInputRules};
use rf_flowsheet::pressure_context::{
    DocumentPressureSource, PressureContextGapReason, document_pressure_context,
};
use rf_unitops::specifications::{
    InletPressureLimit, ParameterViolation, UnitParameter, check_parameter_value,
};
use unit_inputs::{BuiltinInputRules, unit_input_error};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq)]
pub enum Specification {
    Feed(FeedInput),
    Heater {
        outlet_temperature_k: Option<f64>,
        heat_duty_w: Option<f64>,
        outlet_pressure_pa: Option<f64>,
    },
    Valve {
        outlet_pressure_pa: Option<f64>,
    },
    Flash {
        outlet_temperature_k: Option<f64>,
        outlet_pressure_pa: Option<f64>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeatChange {
    unit: UnitId,
    before_w: Option<f64>,
    after_w: Option<f64>,
    with_document: bool,
}

fn mismatch() -> RfError {
    RfError::invalid_input("PR76 document and plan histories do not match")
        .with_diagnostic_code("studio.pr76.history_mismatch")
}

fn duties(plan: &FlowPlanConfiguration) -> RfResult<&BTreeMap<UnitId, f64>> {
    match plan {
        FlowPlanConfiguration::Pr76 { heat_duties_w } => Ok(heat_duties_w),
        _ => Err(RfError::invalid_input(
            "an editable acyclic PR76 plan is required",
        )),
    }
}

impl HeatChange {
    fn target(&self, plan: &FlowPlanConfiguration, undo: bool) -> RfResult<FlowPlanConfiguration> {
        let (from, to) = if undo {
            (self.after_w, self.before_w)
        } else {
            (self.before_w, self.after_w)
        };
        let mut next = duties(plan)?.clone();
        if next.remove(&self.unit) != from {
            return Err(mismatch());
        }
        if let Some(value) = to {
            next.insert(self.unit.clone(), value);
        }
        Ok(FlowPlanConfiguration::Pr76 {
            heat_duties_w: next,
        })
    }
}

/// Follow only the pressure-inheriting PR76 units. The ordinary explicit
/// parameter checker stops at the first missing specification. A newly
/// created Feed stream has template numbers but no applied composition.
pub fn pr76_inlet_pressure_limit(flow: &Flowsheet, unit: &UnitId) -> Option<InletPressureLimit> {
    let mut current = flow.units.get(unit)?;
    let mut visited = BTreeSet::new();
    while visited.insert(&current.id) {
        let kind = BuiltinUnitKind::parse(&current.kind)?;
        if !matches!(kind, BuiltinUnitKind::Heater | BuiltinUnitKind::Valve) {
            return None;
        }
        let context = document_pressure_context(flow, current, kind);
        if let Some(limit) = context.limit() {
            if let DocumentPressureSource::FeedStream { stream_id, .. } =
                &context.inputs.first()?.source
                && flow
                    .streams
                    .get(stream_id)?
                    .overall_mole_fractions
                    .is_empty()
            {
                return None;
            }
            return Some(limit);
        }
        let PressureContextGapReason::MissingExplicitPressure(id) = &context.gaps.first()?.reason
        else {
            return None;
        };
        current = flow.units.get(id)?;
    }
    None
}

pub fn pr76_inlet_pressure(flow: &Flowsheet, unit: &UnitId) -> Option<f64> {
    pr76_inlet_pressure_limit(flow, unit).map(|limit| limit.pressure_pa)
}

struct Pr76InputRules;

impl UnitInputRules for Pr76InputRules {
    type Violation = ParameterViolation;

    fn default_value(&self, _: &UnitNode, _: UnitInputField) -> Option<f64> {
        None
    }

    fn check(
        &self,
        flow: &Flowsheet,
        unit: &UnitNode,
        field: UnitInputField,
        value: f64,
    ) -> Result<(), ParameterViolation> {
        if field != UnitInputField::OutletPressurePa {
            return BuiltinInputRules.check(flow, unit, field, value);
        }
        let kind = BuiltinUnitKind::parse(&unit.kind).ok_or(ParameterViolation::Unsupported)?;
        check_parameter_value(
            kind,
            UnitParameter::OutletPressure,
            value,
            pr76_inlet_pressure_limit(flow, &unit.id).as_ref(),
        )
    }
}

fn equipment(
    flow: &Flowsheet,
    id: &UnitId,
    kind: BuiltinUnitKind,
    temperature: Option<f64>,
    pressure: Option<f64>,
) -> RfResult<Flowsheet> {
    let unit = flow.unit(id)?;
    if unit.id != *id || unit.kind != kind.as_str() {
        return Err(
            RfError::invalid_input(format!("expected {}", kind.as_str()))
                .with_related_unit_id(id.clone()),
        );
    }
    if kind == BuiltinUnitKind::FlashDrum && temperature.is_some() && pressure.is_none() {
        return Err(
            RfError::invalid_input("A fixed-temperature Flash requires pressure")
                .with_diagnostic_code("studio.pr76.missing_flash_pressure")
                .with_related_unit_id(id.clone()),
        );
    }
    let mut next = flow.clone();
    for (field, parameter, existing, requested) in [
        (
            UnitInputField::OutletTemperatureK,
            "outlet_temperature_k",
            unit.parameters.outlet_temperature_k,
            temperature,
        ),
        (
            UnitInputField::OutletPressurePa,
            "outlet_pressure_pa",
            unit.parameters.outlet_pressure_pa,
            pressure,
        ),
    ] {
        if kind == BuiltinUnitKind::Valve && field == UnitInputField::OutletTemperatureK {
            continue;
        }
        if let Some(value) = requested {
            // Recheck even an unchanged pressure after upstream edits, but
            // never rewrite outlet templates on a no-op or duty-only change.
            if existing == requested {
                field.validate(&next, id, value, &Pr76InputRules)
            } else {
                field.apply(&mut next, id, value, &Pr76InputRules)
            }
            .map_err(|e| {
                unit_input_error(flow, id, parameter, e).with_related_unit_id(id.clone())
            })?;
        } else if existing.is_some() {
            let parameters = &mut next.units.get_mut(id).expect("validated unit").parameters;
            match field {
                UnitInputField::OutletTemperatureK => parameters.outlet_temperature_k = None,
                UnitInputField::OutletPressurePa => parameters.outlet_pressure_pa = None,
                UnitInputField::OutletASplitFraction => {
                    unreachable!("temperature or pressure only")
                }
            }
        }
    }
    // UnitInputField mirrors explicit values to outlet templates. A stream
    // reconnected from a Feed may still carry its recipe for source review.
    // Preserve those inputs even while the stream has a different source.
    for stream_id in unit.material_outlets().filter_map(|p| p.stream_id.as_ref()) {
        let original = flow.stream(stream_id)?;
        if !original.overall_mole_fractions.is_empty() {
            let outlet = next.streams.get_mut(stream_id).expect("cloned outlet");
            outlet.temperature_k = original.temperature_k;
            outlet.pressure_pa = original.pressure_pa;
        }
    }
    Ok(next)
}

impl WorkspaceState {
    /// A Feed and its material outlet share an editor and a single commit.
    pub fn pr76_spec_owner(&self, target: &InspectorTarget) -> Option<UnitId> {
        if !matches!(self.flow_plan.current(), FlowPlanConfiguration::Pr76 { .. }) {
            return None;
        }
        let units = &self.document.flowsheet.units;
        match target {
            InspectorTarget::Unit(id) => units
                .get(id)
                .filter(|unit| matches!(unit.kind.as_str(), "feed" | "heater"))
                .map(|_| id.clone()),
            InspectorTarget::Stream(id) => units
                .values()
                .find(|node| {
                    node.kind == "feed"
                        && node
                            .material_outlets()
                            .any(|p| p.stream_id.as_ref() == Some(id))
                })
                .map(|node| node.id.clone()),
        }
    }

    /// Preserve renaming and unrelated equipment edits. Reject single-field
    /// and composition-only writes from legacy inspectors and variable commands.
    pub(super) fn check_pr76_input_command(&self, command: &DocumentCommand) -> RfResult<()> {
        if !matches!(self.flow_plan.current(), FlowPlanConfiguration::Pr76 { .. }) {
            return Ok(());
        }
        let target = match command {
            DocumentCommand::SetUnitParameter {
                unit_id, parameter, ..
            } if parameter != "name" => {
                if parameter == "outlet_temperature_k" {
                    self.flow_plan
                        .current()
                        .validate_pr76_outlet_temperature(unit_id)?;
                }
                InspectorTarget::Unit(unit_id.clone())
            }
            DocumentCommand::ClearHeaterCoolerOutletTemperature { unit_id } => {
                InspectorTarget::Unit(unit_id.clone())
            }
            DocumentCommand::SetStreamSpecification {
                stream_id, field, ..
            } if field != "name" => InspectorTarget::Stream(stream_id.clone()),
            DocumentCommand::SetStreamSpecifications { stream_id, values }
                if values.iter().any(|v| v.field != "name") =>
            {
                InspectorTarget::Stream(stream_id.clone())
            }
            DocumentCommand::RemoveStreamCompositionComponent { stream_id, .. } => {
                InspectorTarget::Stream(stream_id.clone())
            }
            _ => return Ok(()),
        };
        if let Some(owner) = self.pr76_spec_owner(&target) {
            return Err(RfError::invalid_input(
                "Apply the complete PR76 specification in the unit editor",
            )
            .with_diagnostic_code("studio.pr76.group_required")
            .with_related_unit_id(owner));
        }
        Ok(())
    }

    fn check_joint_cursor(&self) -> RfResult<()> {
        let h = &self.command_history;
        if h.cursor > h.len() {
            return Err(mismatch());
        }
        let (applied, future) = h.entries.split_at(h.cursor);
        let count = |entries: &[CommandHistoryEntry]| {
            entries
                .iter()
                .filter(|e| matches!(e.command, DocumentCommand::Pr76HeatChange(_)))
                .count()
        };
        if self.flow_plan.history_depths() != (count(applied), count(future)) {
            return Err(mismatch());
        }
        Ok(())
    }
}

impl AppState {
    pub fn apply_pr76_specification(
        &mut self,
        expected: &ProjectDepartureCheckpoint,
        unit: &UnitId,
        spec: Specification,
        at: DateTimeUtc,
    ) -> RfResult<bool> {
        let w = &self.workspace;
        if expected != &w.project_departure_checkpoint() {
            return Err(
                RfError::invalid_input("PR76 inputs changed since this edit was prepared")
                    .with_diagnostic_code("studio.pr76.stale_specification"),
            );
        }
        if w.drafts.pending_count() != 0
            || w.flow_plan.pending_count() != 0
            || w.canvas_interaction.pending_edit.is_some()
        {
            return Err(RfError::invalid_input(
                "finish other pending edits before applying a specification",
            )
            .with_diagnostic_code("studio.pr76.pending_edits"));
        }
        let before_w = duties(w.flow_plan.current())?.get(unit).copied();
        w.check_joint_cursor()?;
        let flow = &w.document.flowsheet;
        let (next, after_w) = match spec {
            Specification::Feed(input) => (input.applied(flow, unit)?, None),
            Specification::Heater {
                outlet_temperature_k,
                heat_duty_w,
                outlet_pressure_pa,
            } => {
                if outlet_temperature_k.is_some() && heat_duty_w.is_some() {
                    return Err(RfError::invalid_input(
                        "specify either outlet temperature or duty",
                    )
                    .with_diagnostic_code("solver.pr76.conflicting_heat_specifications")
                    .with_related_unit_id(unit.clone()));
                }
                (
                    equipment(
                        flow,
                        unit,
                        BuiltinUnitKind::Heater,
                        outlet_temperature_k,
                        outlet_pressure_pa,
                    )?,
                    heat_duty_w,
                )
            }
            Specification::Valve { outlet_pressure_pa } => (
                equipment(flow, unit, BuiltinUnitKind::Valve, None, outlet_pressure_pa)?,
                None,
            ),
            Specification::Flash {
                outlet_temperature_k,
                outlet_pressure_pa,
            } => (
                equipment(
                    flow,
                    unit,
                    BuiltinUnitKind::FlashDrum,
                    outlet_temperature_k,
                    outlet_pressure_pa,
                )?,
                None,
            ),
        };
        let with_document = &next != flow;
        if before_w == after_w {
            if !with_document {
                return Ok(false);
            }
            self.commit_document_change(
                DocumentCommand::SetPr76Specification {
                    unit_id: unit.clone(),
                },
                next,
                at,
            )?;
            return Ok(true);
        }
        let edit = HeatChange {
            unit: unit.clone(),
            before_w,
            after_w,
            with_document,
        };
        let plan = edit.target(w.flow_plan.current(), false)?;
        plan.validate_pr76_heat_duties(&next)?;
        let mut candidate = self.clone();
        candidate.workspace.publish_pr76_edit(plan, None)?;
        let command = DocumentCommand::Pr76HeatChange(edit);
        if with_document {
            candidate.commit_document_change(command, next, at)?;
        } else {
            candidate
                .workspace
                .command_history
                .record(CommandHistoryEntry::new(w.document.revision, command));
            candidate.refresh_run_panel_state();
        }
        *self = candidate;
        Ok(true)
    }

    /// Only the explicit joint deletion may remove an applied duty. The ordinary
    /// low-level document operation still rejects orphaning plan references.
    pub fn delete_unit_with_plan(&mut self, id: &UnitId, at: DateTimeUtc) -> RfResult<u64> {
        let current = self.workspace.flow_plan.current();
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = current else {
            return self.delete_unit(id, at);
        };
        let Some(&watts) = heat_duties_w.get(id) else {
            return self.delete_unit(id, at);
        };
        self.workspace.check_joint_cursor()?;
        let edit = HeatChange {
            unit: id.clone(),
            before_w: Some(watts),
            after_w: None,
            with_document: true,
        };
        let mut candidate = self.clone();
        candidate
            .workspace
            .publish_pr76_edit(edit.target(current, false)?, None)?;
        let revision =
            candidate.delete_unit_recording(id, at, DocumentCommand::Pr76HeatChange(edit))?;
        *self = candidate;
        Ok(revision)
    }

    pub(super) fn replay_pr76(
        &mut self,
        direction: DocumentHistoryDirection,
        at: DateTimeUtc,
    ) -> RfResult<Option<DocumentHistoryApplyResult>> {
        let w = &self.workspace;
        w.check_joint_cursor()?;
        let undo = direction == DocumentHistoryDirection::Undo;
        let history = &w.command_history;
        let Some(entry) = (if undo {
            history.undo_entry()
        } else {
            history.redo_entry()
        }) else {
            return Ok(None);
        };
        let (source, target) = if undo {
            (&entry.after, &entry.before)
        } else {
            (&entry.before, &entry.after)
        };
        let current = w.flow_plan.current();
        let DocumentCommand::Pr76HeatChange(change) = &entry.command else {
            if let Some(flow) = target {
                current.validate_pr76_heat_duties(flow)?;
            }
            return self.replay_document(direction, at);
        };
        let plan = change.target(current, undo)?;
        if change.with_document && source.as_ref() != Some(&w.document.flowsheet) {
            return Err(mismatch());
        }
        plan.validate_pr76_heat_duties(target.as_ref().unwrap_or(&w.document.flowsheet))?;
        let mut candidate = self.clone();
        candidate
            .workspace
            .publish_pr76_edit(plan, Some(direction))?;
        let result = if change.with_document {
            candidate
                .replay_document(direction, at)?
                .ok_or_else(mismatch)?
        } else {
            let history = &mut candidate.workspace.command_history;
            (if undo {
                history.step_undo()
            } else {
                history.step_redo()
            })
            .ok_or_else(mismatch)?;
            candidate.refresh_run_panel_state();
            DocumentHistoryApplyResult {
                direction,
                command: entry.command.clone(),
                revision: w.document.revision,
            }
        };
        *self = candidate;
        Ok(Some(result))
    }
}
