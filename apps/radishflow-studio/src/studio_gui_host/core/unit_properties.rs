use super::*;

pub(super) fn unit_property_fields(
    flowsheet: &rf_model::Flowsheet,
    unit: &rf_model::UnitNode,
    drafts: &rf_ui::InspectorDraftState,
) -> Vec<StudioGuiInspectorTargetFieldSnapshot> {
    use rf_ui::UnitInspectorDraftField::*;
    rf_ui::unit_inspector_draft_fields(unit)
        .map(|field| {
            let label = match field {
                Name => {
                    let mut name = inspector_text_field(
                        drafts,
                        rf_ui::unit_inspector_draft_key(&unit.id, &field),
                        "Name",
                        unit.name.clone(),
                    );
                    name.constraint_text = Some("Name cannot be blank; duplicate display names are allowed. Object ID and connections remain unchanged.".to_string());
                    return name;
                }
                OutletTemperatureK => match unit.kind.as_str() {
                    "feed" => "Source temperature (K)",
                    "flash_drum" => "Flash temperature (K)",
                    _ => "Outlet temperature (K)",
                },
                OutletPressurePa => match unit.kind.as_str() {
                    "feed" => "Source pressure (Pa)",
                    "flash_drum" => "Flash pressure (Pa)",
                    _ => "Outlet pressure (Pa)",
                },
                OutletASplitFraction => "Outlet A split fraction (1)",
            };
            unit_number_property_field(flowsheet, unit, drafts, field, label)
        })
        .collect()
}

fn unit_number_property_field(
    flowsheet: &rf_model::Flowsheet,
    unit: &rf_model::UnitNode,
    drafts: &rf_ui::InspectorDraftState,
    field: rf_ui::UnitInspectorDraftField,
    label: &str,
) -> StudioGuiInspectorTargetFieldSnapshot {
    let original_value = rf_ui::unit_inspector_parameter_value(flowsheet, &unit.id, &field);
    let original = original_value.unwrap_or(0.0);
    let key = rf_ui::unit_inspector_draft_key(&unit.id, &field);
    let mut property_field = inspector_number_field(drafts, key.clone(), label, original);
    if !drafts.fields.contains_key(&key)
        && matches!(field.adoptable_value(flowsheet, unit), Ok(Some(_)))
    {
        property_field.is_dirty = true;
        property_field.validation = StudioGuiInspectorTargetFieldValidationSnapshot::Valid;
        property_field.commit_command_id = Some(crate::inspector_draft_commit_command_id(&key));
        property_field.discard_command_id = None;
    }
    if original_value.is_none() && !drafts.fields.contains_key(&key) {
        property_field.original_value.clear();
        property_field.current_value.clear();
        property_field.is_dirty = false;
        property_field.commit_command_id = None;
    }
    let constraint = unit_parameter_constraint_text(flowsheet, unit, &field);
    property_field.constraint_text = Some(match property_field.constraint_text.take() {
        Some(error) => format!("{error}; {constraint}"),
        None => constraint,
    });
    property_field
}

fn unit_parameter_constraint_text(
    flowsheet: &rf_model::Flowsheet,
    unit: &rf_model::UnitNode,
    field: &rf_ui::UnitInspectorDraftField,
) -> String {
    match field {
        rf_ui::UnitInspectorDraftField::OutletASplitFraction => {
            "Explicit dimensionless outlet A fraction in [0, 1]; outlet B uses 1 − alpha.".into()
        }
        rf_ui::UnitInspectorDraftField::Name => "Name cannot be blank.".to_string(),
        rf_ui::UnitInspectorDraftField::OutletTemperatureK => {
            if unit.kind == "feed" {
                return "Absolute source outlet temperature must be finite and above 0 K; commit syncs the Feed outlet template.".to_string();
            }
            if unit.kind == "flash_drum" {
                return "Absolute flash temperature must be finite and above 0 K; commit syncs liquid/vapor outlet templates.".to_string();
            }
            "Absolute outlet temperature must be finite and above 0 K; commit syncs the outlet stream template."
                .to_string()
        }
        rf_ui::UnitInspectorDraftField::OutletPressurePa => {
            if unit_outlet_pressure_cannot_exceed_inlet(unit) {
                let inlet_limit = inlet_pressure_limit(flowsheet, unit)
                    .map(|pressure_pa| format!(" Inlet limit: {pressure_pa:.0} Pa."));
                return format!(
                    "Absolute outlet pressure must be finite and above 0 Pa; cannot exceed connected inlet pressure.{}",
                    inlet_limit.unwrap_or_default()
                );
            }
            if unit.kind == "feed" {
                return "Absolute source outlet pressure must be finite and above 0 Pa; commit syncs the Feed outlet template.".to_string();
            }
            "Absolute flash pressure must be finite and above 0 Pa; commit syncs liquid/vapor outlet templates."
                .to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::unit_property_fields;
    use rf_model::{Flowsheet, MaterialStreamState, UnitNode, UnitPort};
    use rf_types::{PortDirection, PortKind};

    #[test]
    fn inspector_keeps_kind_specific_labels_and_leaves_an_unset_split_blank() {
        let thermal = &["Name", "Outlet temperature (K)", "Outlet pressure (Pa)"][..];
        for (kind, labels) in [
            ("heater", thermal),
            ("cooler", thermal),
            (
                "feed",
                &["Name", "Source temperature (K)", "Source pressure (Pa)"],
            ),
            (
                "flash_drum",
                &["Name", "Flash temperature (K)", "Flash pressure (Pa)"],
            ),
            ("valve", &["Name", "Outlet pressure (Pa)"]),
            ("mixer", &["Name", "Outlet pressure (Pa)"]),
            ("splitter", &["Name", "Outlet A split fraction (1)"]),
            ("unsupported", &["Name"]),
        ] {
            let mut flow = Flowsheet::new(kind);
            let unit = UnitNode::new("u", "Unit", kind, vec![]);
            let id = unit.id.clone();
            flow.insert_unit(unit).unwrap();
            let fields = unit_property_fields(&flow, &flow.units[&id], &Default::default());
            assert!(
                fields
                    .iter()
                    .map(|f| f.label.as_str())
                    .eq(labels.iter().copied()),
                "{kind}"
            );
            if kind == "splitter" {
                assert!(fields[1].current_value.is_empty());
                assert!(fields[1].commit_command_id.is_none());
            }
        }
    }

    #[test]
    fn inherited_pressure_actions_and_limits_follow_the_feed_specification() {
        for (specified, template, allowed) in
            [(80_000.0, 120_000.0, false), (120_000.0, 80_000.0, true)]
        {
            let mut flow = Flowsheet::new("pressure provenance");
            let port = |name: &str, direction, id: &str| {
                UnitPort::new(name, direction, PortKind::Material, Some(id.into()))
            };
            let mut feed = UnitNode::new(
                "feed",
                "Feed",
                "feed",
                vec![port("outlet", PortDirection::Outlet, "in")],
            );
            feed.parameters.outlet_pressure_pa = Some(specified);
            flow.insert_unit(feed).unwrap();
            for (id, pressure) in [("in", template), ("out", 100_000.0)] {
                let mut stream = MaterialStreamState::new(id, id);
                stream.pressure_pa = pressure;
                flow.insert_stream(stream).unwrap();
            }
            let valve = UnitNode::new(
                "valve",
                "Valve",
                "valve",
                vec![
                    port("inlet", PortDirection::Inlet, "in"),
                    port("outlet", PortDirection::Outlet, "out"),
                ],
            );
            let id = valve.id.clone();
            flow.insert_unit(valve).unwrap();
            let fields = unit_property_fields(&flow, &flow.units[&id], &Default::default());
            let pressure = fields
                .iter()
                .find(|field| field.key == "unit:valve:outlet_pressure_pa")
                .unwrap();
            assert_eq!(pressure.commit_command_id.is_some(), allowed);
            assert_eq!(pressure.is_dirty, allowed);
            assert!(
                pressure
                    .constraint_text
                    .as_deref()
                    .unwrap()
                    .contains(&format!("Inlet limit: {specified:.0} Pa"))
            );
        }
    }
}
