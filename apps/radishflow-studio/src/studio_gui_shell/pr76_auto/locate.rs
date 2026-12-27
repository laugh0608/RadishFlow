use super::{Failure, Pr76RunFailure, StudioShellScreen, pr76_specs::Focus};
use crate::studio_gui_shell::ReadyAppState;
use radishflow_studio::modeling_specifications::SpecificationTarget;
use rf_types::UnitId;
use rf_ui::variable_browser::{ObjectId, VariableField};

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn locate_pr76_input(&mut self, unit: &UnitId, pressure: bool) {
        if !self.is_pr76_authoring() || self.read_only_project.is_some() {
            return;
        }
        // Feed and Heater own grouped forms, so there is no standalone
        // inspector pressure field to focus for either of them.
        let grouped = self
            .pr76_spec_owner(&rf_ui::InspectorTarget::Unit(unit.clone()))
            .is_some();
        let target = if pressure && !grouped {
            SpecificationTarget::Field {
                object: ObjectId::Unit(unit.clone()),
                field: VariableField::OutletPressure,
            }
        } else {
            SpecificationTarget::Unit(unit.clone())
        };
        if self.focus_input_target(target) && grouped {
            self.pr76_specs.request_focus(
                unit.clone(),
                if pressure {
                    Focus::Pressure
                } else {
                    Focus::Missing
                },
            );
        }
    }

    pub(super) fn locate_pr76_draft(&mut self) {
        // Workspace edits can block a whole grouped transaction. Resolve those
        // first, without applying or discarding any input during navigation.
        if self.focus_first_inspector_draft() {
            return;
        }
        if self.browser_expanded() {
            self.close_variable_browser();
        }
        self.pr76_specs.close_detail();
        let w = &self.platform_host.modeling_inputs().workspace;
        if w.canvas_interaction.pending_edit.is_some() {
            self.screen = StudioShellScreen::Workbench;
        } else if w.flow_plan.pending_count() != 0 {
            self.screen = StudioShellScreen::Run;
        } else {
            let unit = self.pr76_drafts().pending_units().next().cloned();
            if let Some(unit) = unit
                && self.focus_input_target(SpecificationTarget::Unit(unit.clone()))
            {
                self.pr76_specs.request_focus(unit, Focus::Edited);
            }
        }
    }

    pub(super) fn locate_pr76_package(&mut self) {
        self.run_log_origin = None;
        self.focus_input_target(SpecificationTarget::ProjectComponents);
    }

    pub(super) fn locate_pr76_problem(&mut self) {
        use SpecificationTarget as Target;
        self.run_log_origin = None;
        if self.pr76_basis.binding_failure().is_some() {
            self.locate_pr76_package();
        } else if let Some(issue) = &self.pr76_auto.session.state().issue {
            if issue.basis {
                self.locate_pr76_package();
            } else if let Some(target) = issue.connection.as_deref().cloned() {
                self.focus_input_target(target);
            } else if let Some(unit) = issue.unit.clone() {
                self.locate_pr76_input(&unit, issue.pressure);
            } else if !issue.blocking {
                self.focus_input_target(Target::Palette);
            } else {
                self.show_pr76_diagnostics();
            }
        } else if let Some(Failure::Run(error)) = &self.pr76_auto.session.state().failure {
            if let Pr76RunFailure::Solve(error) = error {
                let context = error.error().context();
                let document = self.platform_host.document();
                let unit = context
                    .related_unit_ids()
                    .iter()
                    .find(|id| document.flowsheet.units.contains_key(*id));
                if let Some(unit) = unit.cloned() {
                    let feed_temperature = context.diagnostic_code()
                        == Some("thermo.pr76.temperature_outside_cp_domain")
                        && document.flowsheet.units[&unit].kind == "feed";
                    self.locate_pr76_input(&unit, false);
                    if feed_temperature {
                        self.pr76_specs.request_focus(unit, Focus::Temperature);
                    }
                    return;
                }
                let target = context
                    .related_port_targets()
                    .iter()
                    .cloned()
                    .map(Target::Port)
                    .chain(
                        context
                            .related_stream_ids()
                            .iter()
                            .cloned()
                            .map(Target::Stream),
                    )
                    .find(|t| t.exists(document));
                if let Some(target) = target {
                    self.focus_input_target(target);
                    return;
                }
            }
            // Package and missing-parameter errors may carry no object ID.
            self.locate_pr76_package();
        } else {
            self.show_pr76_diagnostics();
        }
    }

    fn show_pr76_diagnostics(&mut self) {
        if self.browser_expanded() {
            self.close_variable_browser();
        }
        self.screen = StudioShellScreen::Run;
    }
}
