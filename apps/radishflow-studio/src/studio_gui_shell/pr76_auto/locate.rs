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
        let target = if pressure
            && self
                .pr76_spec_owner(&rf_ui::InspectorTarget::Unit(unit.clone()))
                .is_none()
        {
            SpecificationTarget::Field {
                object: ObjectId::Unit(unit.clone()),
                field: VariableField::OutletPressure,
            }
        } else {
            SpecificationTarget::Unit(unit.clone())
        };
        self.focus_input_target(target);
    }
}
