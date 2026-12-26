use std::collections::{BTreeMap, BTreeSet};

use rf_model::{Flowsheet, MaterialStreamState, UnitPort};
use rf_types::{PortDirection, PortKind, StreamId, UnitId};
use rf_ui::{
    AppState, CanvasSuggestedMaterialConnection, CanvasSuggestedStreamBinding, CanvasSuggestion,
    CanvasSuggestionAcceptance, CanvasSuggestionId, GhostElement, GhostElementKind,
    StreamVisualKind, StreamVisualState, SuggestionSource,
};

const FEED_KIND: &str = "feed";
const FEED_OUTLET_PORT: &str = "outlet";
const HEATER_KIND: &str = "heater";
const COOLER_KIND: &str = "cooler";
const VALVE_KIND: &str = "valve";
const MIXER_KIND: &str = "mixer";
const MIXER_INLET_A_PORT: &str = "inlet_a";
const MIXER_INLET_B_PORT: &str = "inlet_b";
const MIXER_OUTLET_PORT: &str = "outlet";
const SINGLE_INLET_PORT: &str = "inlet";
const SINGLE_OUTLET_PORT: &str = "outlet";
const FLASH_DRUM_KIND: &str = "flash_drum";
const FLASH_DRUM_INLET_PORT: &str = "inlet";
const FLASH_DRUM_LIQUID_PORT: &str = "liquid";
const FLASH_DRUM_VAPOR_PORT: &str = "vapor";

#[derive(Debug, Clone, Default)]
struct MaterialStreamEndpoints {
    source: Option<(UnitId, String)>,
    sinks: Vec<(UnitId, String)>,
}

pub fn generate_local_canvas_suggestions(app_state: &AppState) -> Vec<CanvasSuggestion> {
    let workspace = &app_state.workspace;
    generate_suggestions(StreamIdentityAllocation {
        flowsheet: &workspace.document.flowsheet,
        reserved: workspace.reserved_stream_identities(),
        use_demo_defaults: !matches!(
            workspace.flow_plan.current(),
            rf_ui::flow_plan::FlowPlanConfiguration::Pr76 { .. }
        ),
    })
}
struct StreamIdentityAllocation<'a> {
    flowsheet: &'a Flowsheet,
    reserved: &'a BTreeSet<StreamId>,
    use_demo_defaults: bool,
}

#[cfg(test)]
fn generate_local_canvas_suggestions_for_flowsheet(
    flowsheet: &Flowsheet,
    reserved: &BTreeSet<StreamId>,
) -> Vec<CanvasSuggestion> {
    generate_suggestions(StreamIdentityAllocation {
        flowsheet,
        reserved,
        use_demo_defaults: true,
    })
}

fn generate_suggestions(allocation: StreamIdentityAllocation<'_>) -> Vec<CanvasSuggestion> {
    let flowsheet = allocation.flowsheet;
    let endpoints = material_stream_endpoints(flowsheet);
    let connectable_source_only_streams = connectable_source_only_streams(flowsheet, &endpoints);
    let mut suggestions = Vec::new();

    for unit in flowsheet.units.values() {
        if unit.kind == FEED_KIND {
            suggestions.extend(build_missing_feed_outlet_suggestions(
                &allocation,
                unit.id.clone(),
                &unit.name,
                &unit.ports,
            ));
        }

        if is_single_inlet_outlet_unit_kind(&unit.kind) {
            suggestions.extend(build_single_inlet_outlet_unit_suggestions(
                &allocation,
                &endpoints,
                &connectable_source_only_streams,
                unit.id.clone(),
                &unit.kind,
                &unit.name,
                &unit.ports,
            ));
        }

        if unit.kind == MIXER_KIND {
            suggestions.extend(build_mixer_suggestions(
                &allocation,
                &endpoints,
                &connectable_source_only_streams,
                unit.id.clone(),
                &unit.name,
                &unit.ports,
            ));
        }

        if unit.kind != FLASH_DRUM_KIND {
            continue;
        }

        let inlet = unit
            .ports
            .iter()
            .find(|port| port.name == FLASH_DRUM_INLET_PORT);
        if let Some(inlet) = inlet.filter(|port| port.stream_id.is_none())
            && connectable_source_only_streams.len() == 1
        {
            let stream_id = connectable_source_only_streams[0].clone();
            if let Some((source_unit_id, source_port)) = endpoints
                .get(&stream_id)
                .and_then(|endpoint| endpoint.source.clone())
            {
                suggestions.push(
                    CanvasSuggestion::new(
                        CanvasSuggestionId::new(format!(
                            "local.flash_drum.connect_inlet.{}.{}",
                            unit.id, stream_id
                        )),
                        SuggestionSource::LocalRules,
                        0.97,
                        GhostElement {
                            kind: GhostElementKind::Connection,
                            target_unit_id: unit.id.clone(),
                            visual_kind: StreamVisualKind::Material,
                            visual_state: StreamVisualState::Suggested,
                        },
                        format!(
                            "Connect stream `{}` to flash drum inlet `{}`",
                            stream_id, inlet.name
                        ),
                    )
                    .with_acceptance(
                        CanvasSuggestionAcceptance::MaterialConnection(
                            CanvasSuggestedMaterialConnection {
                                stream: CanvasSuggestedStreamBinding::Existing { stream_id },
                                source_unit_id,
                                source_port,
                                sink_unit_id: Some(unit.id.clone()),
                                sink_port: Some(inlet.name.clone()),
                            },
                        ),
                    ),
                );
            }
        }

        if inlet.is_some_and(|port| port.stream_id.is_some()) {
            suggestions.extend(build_missing_flash_drum_outlet_suggestions(
                &allocation,
                unit.id.clone(),
                &unit.name,
                &unit.ports,
            ));
        }
    }

    suggestions
}

fn build_missing_feed_outlet_suggestions(
    allocation: &StreamIdentityAllocation<'_>,
    unit_id: UnitId,
    unit_name: &str,
    ports: &[UnitPort],
) -> Vec<CanvasSuggestion> {
    let flowsheet = allocation.flowsheet;
    let Some(port) = ports
        .iter()
        .find(|candidate| candidate.name == FEED_OUTLET_PORT)
    else {
        return Vec::new();
    };
    if port.stream_id.is_some() {
        return Vec::new();
    }

    let stream_id = unique_stream_id(allocation, &unit_id, FEED_OUTLET_PORT);
    let stream_name = format!("{unit_name} Outlet");
    vec![
        CanvasSuggestion::new(
            CanvasSuggestionId::new(format!("local.feed.create_outlet.{}", unit_id)),
            SuggestionSource::LocalRules,
            0.96,
            GhostElement {
                kind: GhostElementKind::Connection,
                target_unit_id: unit_id.clone(),
                visual_kind: StreamVisualKind::Material,
                visual_state: StreamVisualState::Suggested,
            },
            format!(
                "Create source stream `{}` for feed outlet `{}`",
                stream_name, port.name
            ),
        )
        .with_acceptance(CanvasSuggestionAcceptance::MaterialConnection(
            CanvasSuggestedMaterialConnection {
                stream: CanvasSuggestedStreamBinding::Create {
                    stream: if allocation.use_demo_defaults {
                        default_source_stream(flowsheet, stream_id, stream_name)
                    } else {
                        MaterialStreamState::new(stream_id, stream_name)
                    },
                },
                source_unit_id: unit_id,
                source_port: port.name.clone(),
                sink_unit_id: None,
                sink_port: None,
            },
        )),
    ]
}

fn build_single_inlet_outlet_unit_suggestions(
    allocation: &StreamIdentityAllocation<'_>,
    endpoints: &BTreeMap<StreamId, MaterialStreamEndpoints>,
    connectable_source_only_streams: &[StreamId],
    unit_id: UnitId,
    unit_kind: &str,
    unit_name: &str,
    ports: &[UnitPort],
) -> Vec<CanvasSuggestion> {
    let mut suggestions = Vec::new();

    let inlet = ports
        .iter()
        .find(|candidate| candidate.name == SINGLE_INLET_PORT);
    if let Some(inlet) = inlet.filter(|port| port.stream_id.is_none())
        && connectable_source_only_streams.len() == 1
    {
        let stream_id = connectable_source_only_streams[0].clone();
        if let Some((source_unit_id, source_port)) = endpoints
            .get(&stream_id)
            .and_then(|endpoint| endpoint.source.clone())
        {
            suggestions.push(
                CanvasSuggestion::new(
                    CanvasSuggestionId::new(format!(
                        "local.{}.connect_inlet.{}.{}",
                        unit_kind, unit_id, stream_id
                    )),
                    SuggestionSource::LocalRules,
                    0.965,
                    GhostElement {
                        kind: GhostElementKind::Connection,
                        target_unit_id: unit_id.clone(),
                        visual_kind: StreamVisualKind::Material,
                        visual_state: StreamVisualState::Suggested,
                    },
                    format!(
                        "Connect stream `{}` to {} inlet `{}`",
                        stream_id,
                        unit_display_name(unit_kind),
                        inlet.name
                    ),
                )
                .with_acceptance(CanvasSuggestionAcceptance::MaterialConnection(
                    CanvasSuggestedMaterialConnection {
                        stream: CanvasSuggestedStreamBinding::Existing { stream_id },
                        source_unit_id,
                        source_port,
                        sink_unit_id: Some(unit_id.clone()),
                        sink_port: Some(inlet.name.clone()),
                    },
                )),
            );
        }
    }

    let inlet_is_bound = inlet.is_some_and(|port| port.stream_id.is_some());
    let outlet = ports
        .iter()
        .find(|candidate| candidate.name == SINGLE_OUTLET_PORT);
    if inlet_is_bound && let Some(outlet) = outlet.filter(|port| port.stream_id.is_none()) {
        let stream_id = unique_stream_id(allocation, &unit_id, SINGLE_OUTLET_PORT);
        let stream_name = format!("{} Outlet", unit_name);
        suggestions.push(
            CanvasSuggestion::new(
                CanvasSuggestionId::new(format!("local.{}.create_outlet.{}", unit_kind, unit_id)),
                SuggestionSource::LocalRules,
                0.94,
                GhostElement {
                    kind: GhostElementKind::Connection,
                    target_unit_id: unit_id.clone(),
                    visual_kind: StreamVisualKind::Material,
                    visual_state: StreamVisualState::Suggested,
                },
                format!(
                    "Create source stream `{}` for {} outlet `{}`",
                    stream_name,
                    unit_display_name(unit_kind),
                    outlet.name
                ),
            )
            .with_acceptance(CanvasSuggestionAcceptance::MaterialConnection(
                CanvasSuggestedMaterialConnection {
                    stream: CanvasSuggestedStreamBinding::Create {
                        stream: if allocation.use_demo_defaults {
                            default_single_inlet_outlet_stream(unit_kind, stream_id, stream_name)
                        } else {
                            MaterialStreamState::new(stream_id, stream_name)
                        },
                    },
                    source_unit_id: unit_id,
                    source_port: outlet.name.clone(),
                    sink_unit_id: None,
                    sink_port: None,
                },
            )),
        );
    }

    suggestions
}

fn is_single_inlet_outlet_unit_kind(unit_kind: &str) -> bool {
    matches!(unit_kind, HEATER_KIND | COOLER_KIND | VALVE_KIND)
}

fn build_mixer_suggestions(
    allocation: &StreamIdentityAllocation<'_>,
    endpoints: &BTreeMap<StreamId, MaterialStreamEndpoints>,
    connectable_source_only_streams: &[StreamId],
    unit_id: UnitId,
    unit_name: &str,
    ports: &[UnitPort],
) -> Vec<CanvasSuggestion> {
    let mut suggestions = Vec::new();
    let unbound_inlets: Vec<_> = [MIXER_INLET_A_PORT, MIXER_INLET_B_PORT]
        .into_iter()
        .filter_map(|port_name| {
            ports
                .iter()
                .find(|candidate| candidate.name == port_name)
                .filter(|port| port.stream_id.is_none())
        })
        .collect();

    if !unbound_inlets.is_empty() && connectable_source_only_streams.len() == unbound_inlets.len() {
        for (index, inlet) in unbound_inlets.iter().enumerate() {
            let stream_id = connectable_source_only_streams[index].clone();
            if let Some((source_unit_id, source_port)) = endpoints
                .get(&stream_id)
                .and_then(|endpoint| endpoint.source.clone())
            {
                suggestions.push(
                    CanvasSuggestion::new(
                        CanvasSuggestionId::new(format!(
                            "local.mixer.connect_{}.{}.{}",
                            inlet.name, unit_id, stream_id
                        )),
                        SuggestionSource::LocalRules,
                        0.966 - (index as f32 * 0.001),
                        GhostElement {
                            kind: GhostElementKind::Connection,
                            target_unit_id: unit_id.clone(),
                            visual_kind: StreamVisualKind::Material,
                            visual_state: StreamVisualState::Suggested,
                        },
                        format!(
                            "Connect stream `{}` to mixer inlet `{}`",
                            stream_id, inlet.name
                        ),
                    )
                    .with_acceptance(
                        CanvasSuggestionAcceptance::MaterialConnection(
                            CanvasSuggestedMaterialConnection {
                                stream: CanvasSuggestedStreamBinding::Existing { stream_id },
                                source_unit_id,
                                source_port,
                                sink_unit_id: Some(unit_id.clone()),
                                sink_port: Some(inlet.name.clone()),
                            },
                        ),
                    ),
                );
            }
        }
    }

    let all_inlets_are_bound =
        [MIXER_INLET_A_PORT, MIXER_INLET_B_PORT]
            .into_iter()
            .all(|port_name| {
                ports
                    .iter()
                    .find(|candidate| candidate.name == port_name)
                    .is_some_and(|port| port.stream_id.is_some())
            });
    let outlet = ports
        .iter()
        .find(|candidate| candidate.name == MIXER_OUTLET_PORT);
    if all_inlets_are_bound && let Some(outlet) = outlet.filter(|port| port.stream_id.is_none()) {
        let stream_id = unique_stream_id(allocation, &unit_id, MIXER_OUTLET_PORT);
        let stream_name = format!("{unit_name} Outlet");
        suggestions.push(
            CanvasSuggestion::new(
                CanvasSuggestionId::new(format!("local.mixer.create_outlet.{}", unit_id)),
                SuggestionSource::LocalRules,
                0.94,
                GhostElement {
                    kind: GhostElementKind::Connection,
                    target_unit_id: unit_id.clone(),
                    visual_kind: StreamVisualKind::Material,
                    visual_state: StreamVisualState::Suggested,
                },
                format!(
                    "Create source stream `{}` for mixer outlet `{}`",
                    stream_name, outlet.name
                ),
            )
            .with_acceptance(CanvasSuggestionAcceptance::MaterialConnection(
                CanvasSuggestedMaterialConnection {
                    stream: CanvasSuggestedStreamBinding::Create {
                        stream: MaterialStreamState::new(stream_id, stream_name),
                    },
                    source_unit_id: unit_id,
                    source_port: outlet.name.clone(),
                    sink_unit_id: None,
                    sink_port: None,
                },
            )),
        );
    }

    suggestions
}

fn connectable_source_only_streams(
    flowsheet: &Flowsheet,
    endpoints: &BTreeMap<StreamId, MaterialStreamEndpoints>,
) -> Vec<StreamId> {
    endpoints
        .iter()
        .filter_map(|(stream_id, endpoint)| {
            let (source_unit_id, source_port) = endpoint.source.as_ref()?;
            if !endpoint.sinks.is_empty()
                || is_terminal_flash_drum_outlet(flowsheet, source_unit_id, source_port)
            {
                return None;
            }

            Some(stream_id.clone())
        })
        .collect()
}

fn is_terminal_flash_drum_outlet(
    flowsheet: &Flowsheet,
    source_unit_id: &UnitId,
    source_port: &str,
) -> bool {
    flowsheet.units.get(source_unit_id).is_some_and(|unit| {
        unit.kind == FLASH_DRUM_KIND
            && matches!(source_port, FLASH_DRUM_LIQUID_PORT | FLASH_DRUM_VAPOR_PORT)
    })
}

fn build_missing_flash_drum_outlet_suggestions(
    allocation: &StreamIdentityAllocation<'_>,
    unit_id: UnitId,
    unit_name: &str,
    ports: &[UnitPort],
) -> Vec<CanvasSuggestion> {
    let mut suggestions = Vec::new();
    for (port_name, confidence, display_name) in [
        (FLASH_DRUM_LIQUID_PORT, 0.93, "Liquid Outlet"),
        (FLASH_DRUM_VAPOR_PORT, 0.92, "Vapor Outlet"),
    ] {
        let Some(port) = ports.iter().find(|candidate| candidate.name == port_name) else {
            continue;
        };
        if port.stream_id.is_some() {
            continue;
        }

        let stream_id = unique_stream_id(allocation, &unit_id, port_name);
        let stream_name = format!("{unit_name} {display_name}");
        suggestions.push(
            CanvasSuggestion::new(
                CanvasSuggestionId::new(format!(
                    "local.flash_drum.create_outlet.{}.{}",
                    unit_id, port_name
                )),
                SuggestionSource::LocalRules,
                confidence,
                GhostElement {
                    kind: GhostElementKind::Connection,
                    target_unit_id: unit_id.clone(),
                    visual_kind: StreamVisualKind::Material,
                    visual_state: StreamVisualState::Suggested,
                },
                format!(
                    "Create terminal stream `{}` for flash drum outlet `{}`",
                    stream_name, port_name
                ),
            )
            .with_acceptance(CanvasSuggestionAcceptance::MaterialConnection(
                CanvasSuggestedMaterialConnection {
                    stream: CanvasSuggestedStreamBinding::Create {
                        stream: MaterialStreamState::new(stream_id, stream_name),
                    },
                    source_unit_id: unit_id.clone(),
                    source_port: port_name.to_string(),
                    sink_unit_id: None,
                    sink_port: None,
                },
            )),
        );
    }

    suggestions
}

fn default_source_stream(
    flowsheet: &Flowsheet,
    stream_id: StreamId,
    stream_name: String,
) -> MaterialStreamState {
    let composition = if flowsheet.components.is_empty() {
        Default::default()
    } else {
        let fraction = 1.0 / flowsheet.components.len() as f64;
        flowsheet
            .components
            .keys()
            .cloned()
            .map(|component_id| (component_id, fraction))
            .collect()
    };
    MaterialStreamState::from_tpzf(stream_id, stream_name, 298.15, 101_325.0, 1.0, composition)
}

fn default_single_inlet_outlet_stream(
    unit_kind: &str,
    stream_id: StreamId,
    stream_name: String,
) -> MaterialStreamState {
    let (temperature_k, pressure_pa) = match unit_kind {
        HEATER_KIND => (345.0, 101_325.0),
        COOLER_KIND => (285.0, 101_325.0),
        VALVE_KIND => (298.15, 90_000.0),
        _ => (298.15, 101_325.0),
    };
    MaterialStreamState::from_tpzf(
        stream_id,
        stream_name,
        temperature_k,
        pressure_pa,
        0.0,
        Default::default(),
    )
}

fn unit_display_name(unit_kind: &str) -> &'static str {
    match unit_kind {
        HEATER_KIND => "heater",
        COOLER_KIND => "cooler",
        VALVE_KIND => "valve",
        FLASH_DRUM_KIND => "flash drum",
        FEED_KIND => "feed",
        _ => "unit",
    }
}

fn material_stream_endpoints(flowsheet: &Flowsheet) -> BTreeMap<StreamId, MaterialStreamEndpoints> {
    let mut endpoints = BTreeMap::<StreamId, MaterialStreamEndpoints>::new();
    for unit in flowsheet.units.values() {
        for port in &unit.ports {
            if port.kind != PortKind::Material {
                continue;
            }
            let Some(stream_id) = port.stream_id.clone() else {
                continue;
            };
            let entry = endpoints.entry(stream_id).or_default();
            match port.direction {
                PortDirection::Outlet => {
                    if entry.source.is_none() {
                        entry.source = Some((unit.id.clone(), port.name.clone()));
                    }
                }
                PortDirection::Inlet => {
                    entry.sinks.push((unit.id.clone(), port.name.clone()));
                }
            }
        }
    }
    endpoints
}

fn unique_stream_id(
    allocation: &StreamIdentityAllocation<'_>,
    unit_id: &UnitId,
    port_name: &str,
) -> StreamId {
    let flowsheet = allocation.flowsheet;
    let base = format!("stream-{}-{}", unit_id.as_str(), port_name);
    if !flowsheet.streams.contains_key(&StreamId::new(base.clone()))
        && !allocation.reserved.contains(&StreamId::new(base.clone()))
    {
        return StreamId::new(base);
    }

    let mut next_suffix = 2_u32;
    loop {
        let candidate = format!("{}-{}", base, next_suffix);
        let stream_id = StreamId::new(candidate);
        if !flowsheet.streams.contains_key(&stream_id) && !allocation.reserved.contains(&stream_id)
        {
            return stream_id;
        }
        next_suffix += 1;
    }
}

#[cfg(test)]
mod tests {
    use rf_model::{Component, Flowsheet, UnitNode, UnitPort};
    use rf_types::{StreamId, UnitId};

    use super::{FLASH_DRUM_INLET_PORT, generate_local_canvas_suggestions_for_flowsheet};

    fn insert_official_binary_hydrocarbon_components(flowsheet: &mut Flowsheet) {
        for (component_id, component_name) in
            crate::test_support::OFFICIAL_BINARY_HYDROCARBON_COMPONENT_SPECS
        {
            flowsheet
                .insert_component(Component::new(component_id, component_name))
                .unwrap_or_else(|_| panic!("expected {component_id}"));
        }
    }

    fn sample_flowsheet() -> Flowsheet {
        let mut flowsheet = Flowsheet::new("demo");
        insert_official_binary_hydrocarbon_components(&mut flowsheet);
        flowsheet
            .insert_stream(rf_model::MaterialStreamState::new("stream-feed", "Feed"))
            .expect("expected feed stream");
        flowsheet
            .insert_unit(UnitNode::new(
                "feed-1",
                "Feed",
                "feed",
                vec![UnitPort::new(
                    "outlet",
                    rf_types::PortDirection::Outlet,
                    rf_types::PortKind::Material,
                    Some("stream-feed".into()),
                )],
            ))
            .expect("expected feed unit");
        flowsheet
            .insert_unit(UnitNode::new(
                "flash-1",
                "Flash Drum",
                "flash_drum",
                vec![
                    UnitPort::new(
                        "inlet",
                        rf_types::PortDirection::Inlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                    UnitPort::new(
                        "liquid",
                        rf_types::PortDirection::Outlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                    UnitPort::new(
                        "vapor",
                        rf_types::PortDirection::Outlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                ],
            ))
            .expect("expected flash unit");

        flowsheet
    }

    #[test]
    fn local_rules_generate_flash_drum_inlet_suggestion_before_outlet_suggestions() {
        let suggestions = generate_local_canvas_suggestions_for_flowsheet(
            &sample_flowsheet(),
            &Default::default(),
        );

        assert_eq!(suggestions.len(), 1);
        assert_eq!(
            suggestions[0].id.as_str(),
            "local.flash_drum.connect_inlet.flash-1.stream-feed"
        );
    }

    #[test]
    fn local_rules_generate_flash_drum_outlet_suggestions_after_inlet_is_bound() {
        let mut flowsheet = sample_flowsheet();
        let flash = flowsheet
            .units
            .get_mut(&UnitId::new("flash-1"))
            .expect("expected flash unit");
        flash
            .ports
            .iter_mut()
            .find(|port| port.name == FLASH_DRUM_INLET_PORT)
            .expect("expected flash inlet")
            .stream_id = Some(StreamId::new("stream-feed"));

        let suggestions =
            generate_local_canvas_suggestions_for_flowsheet(&flowsheet, &Default::default());

        assert_eq!(suggestions.len(), 2);
        assert_eq!(
            suggestions[0].id.as_str(),
            "local.flash_drum.create_outlet.flash-1.liquid"
        );
        assert_eq!(
            suggestions[1].id.as_str(),
            "local.flash_drum.create_outlet.flash-1.vapor"
        );
    }

    #[test]
    fn local_rules_generate_feed_outlet_suggestion_for_unbound_feed() {
        let mut flowsheet = Flowsheet::new("demo");
        insert_official_binary_hydrocarbon_components(&mut flowsheet);
        flowsheet
            .insert_unit(UnitNode::new(
                "feed-1",
                "Feed",
                "feed",
                vec![UnitPort::new(
                    "outlet",
                    rf_types::PortDirection::Outlet,
                    rf_types::PortKind::Material,
                    None,
                )],
            ))
            .expect("expected feed unit");

        let suggestions =
            generate_local_canvas_suggestions_for_flowsheet(&flowsheet, &Default::default());

        assert_eq!(suggestions.len(), 1);
        assert_eq!(
            suggestions[0].id.as_str(),
            "local.feed.create_outlet.feed-1"
        );
        let Some(rf_ui::CanvasSuggestionAcceptance::MaterialConnection(connection)) =
            suggestions[0].acceptance.as_ref()
        else {
            panic!("expected material connection acceptance");
        };
        assert_eq!(connection.source_unit_id.as_str(), "feed-1");
        assert_eq!(connection.source_port, "outlet");
        assert!(connection.sink_unit_id.is_none());
        let rf_ui::CanvasSuggestedStreamBinding::Create { stream } = &connection.stream else {
            panic!("expected stream creation");
        };
        assert_eq!(stream.id.as_str(), "stream-feed-1-outlet");
        assert_eq!(stream.total_molar_flow_mol_s, 1.0);
        assert_eq!(stream.overall_mole_fractions.len(), 2);
    }

    #[test]
    fn local_rules_generate_single_inlet_outlet_unit_connection_suggestions() {
        let mut flowsheet = Flowsheet::new("demo");
        insert_official_binary_hydrocarbon_components(&mut flowsheet);
        flowsheet
            .insert_stream(rf_model::MaterialStreamState::new("stream-feed", "Feed"))
            .expect("expected feed stream");
        flowsheet
            .insert_unit(UnitNode::new(
                "feed-1",
                "Feed",
                "feed",
                vec![UnitPort::new(
                    "outlet",
                    rf_types::PortDirection::Outlet,
                    rf_types::PortKind::Material,
                    Some("stream-feed".into()),
                )],
            ))
            .expect("expected feed unit");
        flowsheet
            .insert_unit(UnitNode::new(
                "heater-1",
                "Heater",
                "heater",
                vec![
                    UnitPort::new(
                        "inlet",
                        rf_types::PortDirection::Inlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                    UnitPort::new(
                        "outlet",
                        rf_types::PortDirection::Outlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                ],
            ))
            .expect("expected heater unit");

        let suggestions =
            generate_local_canvas_suggestions_for_flowsheet(&flowsheet, &Default::default());

        assert_eq!(suggestions.len(), 1);
        assert_eq!(
            suggestions[0].id.as_str(),
            "local.heater.connect_inlet.heater-1.stream-feed"
        );
    }

    #[test]
    fn local_rules_generate_single_inlet_outlet_unit_outlet_after_inlet_is_bound() {
        let mut flowsheet = Flowsheet::new("demo");
        insert_official_binary_hydrocarbon_components(&mut flowsheet);
        flowsheet
            .insert_stream(rf_model::MaterialStreamState::new("stream-feed", "Feed"))
            .expect("expected feed stream");
        flowsheet
            .insert_unit(UnitNode::new(
                "feed-1",
                "Feed",
                "feed",
                vec![UnitPort::new(
                    "outlet",
                    rf_types::PortDirection::Outlet,
                    rf_types::PortKind::Material,
                    Some("stream-feed".into()),
                )],
            ))
            .expect("expected feed unit");
        flowsheet
            .insert_unit(UnitNode::new(
                "heater-1",
                "Heater",
                "heater",
                vec![
                    UnitPort::new(
                        "inlet",
                        rf_types::PortDirection::Inlet,
                        rf_types::PortKind::Material,
                        Some("stream-feed".into()),
                    ),
                    UnitPort::new(
                        "outlet",
                        rf_types::PortDirection::Outlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                ],
            ))
            .expect("expected heater unit");

        let suggestions =
            generate_local_canvas_suggestions_for_flowsheet(&flowsheet, &Default::default());

        assert_eq!(suggestions.len(), 1);
        assert_eq!(
            suggestions[0].id.as_str(),
            "local.heater.create_outlet.heater-1"
        );
        let Some(rf_ui::CanvasSuggestionAcceptance::MaterialConnection(connection)) =
            suggestions[0].acceptance.as_ref()
        else {
            panic!("expected outlet material connection acceptance");
        };
        let rf_ui::CanvasSuggestedStreamBinding::Create { stream } = &connection.stream else {
            panic!("expected heater outlet stream creation");
        };
        assert_eq!(stream.id.as_str(), "stream-heater-1-outlet");
        assert_eq!(stream.temperature_k, 345.0);
        assert_eq!(stream.pressure_pa, 101_325.0);
    }

    #[test]
    fn local_rules_generate_mixer_connection_suggestions_when_sources_match_unbound_inlets() {
        let mut flowsheet = Flowsheet::new("demo");
        insert_official_binary_hydrocarbon_components(&mut flowsheet);
        for stream_id in ["stream-feed-a", "stream-feed-b"] {
            flowsheet
                .insert_stream(rf_model::MaterialStreamState::new(stream_id, stream_id))
                .expect("expected feed stream");
        }
        flowsheet
            .insert_unit(UnitNode::new(
                "feed-a",
                "Feed A",
                "feed",
                vec![UnitPort::new(
                    "outlet",
                    rf_types::PortDirection::Outlet,
                    rf_types::PortKind::Material,
                    Some("stream-feed-a".into()),
                )],
            ))
            .expect("expected feed-a unit");
        flowsheet
            .insert_unit(UnitNode::new(
                "feed-b",
                "Feed B",
                "feed",
                vec![UnitPort::new(
                    "outlet",
                    rf_types::PortDirection::Outlet,
                    rf_types::PortKind::Material,
                    Some("stream-feed-b".into()),
                )],
            ))
            .expect("expected feed-b unit");
        flowsheet
            .insert_unit(UnitNode::new(
                "mixer-1",
                "Mixer",
                "mixer",
                vec![
                    UnitPort::new(
                        "inlet_a",
                        rf_types::PortDirection::Inlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                    UnitPort::new(
                        "inlet_b",
                        rf_types::PortDirection::Inlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                    UnitPort::new(
                        "outlet",
                        rf_types::PortDirection::Outlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                ],
            ))
            .expect("expected mixer unit");

        let suggestions =
            generate_local_canvas_suggestions_for_flowsheet(&flowsheet, &Default::default());

        assert_eq!(suggestions.len(), 2);
        assert_eq!(
            suggestions[0].id.as_str(),
            "local.mixer.connect_inlet_a.mixer-1.stream-feed-a"
        );
        assert_eq!(
            suggestions[1].id.as_str(),
            "local.mixer.connect_inlet_b.mixer-1.stream-feed-b"
        );
    }

    #[test]
    fn local_rules_generate_mixer_outlet_after_all_inlets_are_bound() {
        let mut flowsheet = Flowsheet::new("demo");
        insert_official_binary_hydrocarbon_components(&mut flowsheet);
        for stream_id in ["stream-feed-a", "stream-feed-b"] {
            flowsheet
                .insert_stream(rf_model::MaterialStreamState::new(stream_id, stream_id))
                .expect("expected feed stream");
        }
        flowsheet
            .insert_unit(UnitNode::new(
                "feed-a",
                "Feed A",
                "feed",
                vec![UnitPort::new(
                    "outlet",
                    rf_types::PortDirection::Outlet,
                    rf_types::PortKind::Material,
                    Some("stream-feed-a".into()),
                )],
            ))
            .expect("expected feed-a unit");
        flowsheet
            .insert_unit(UnitNode::new(
                "feed-b",
                "Feed B",
                "feed",
                vec![UnitPort::new(
                    "outlet",
                    rf_types::PortDirection::Outlet,
                    rf_types::PortKind::Material,
                    Some("stream-feed-b".into()),
                )],
            ))
            .expect("expected feed-b unit");
        flowsheet
            .insert_unit(UnitNode::new(
                "mixer-1",
                "Mixer",
                "mixer",
                vec![
                    UnitPort::new(
                        "inlet_a",
                        rf_types::PortDirection::Inlet,
                        rf_types::PortKind::Material,
                        Some("stream-feed-a".into()),
                    ),
                    UnitPort::new(
                        "inlet_b",
                        rf_types::PortDirection::Inlet,
                        rf_types::PortKind::Material,
                        Some("stream-feed-b".into()),
                    ),
                    UnitPort::new(
                        "outlet",
                        rf_types::PortDirection::Outlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                ],
            ))
            .expect("expected mixer unit");

        let suggestions =
            generate_local_canvas_suggestions_for_flowsheet(&flowsheet, &Default::default());

        assert_eq!(suggestions.len(), 1);
        assert_eq!(
            suggestions[0].id.as_str(),
            "local.mixer.create_outlet.mixer-1"
        );
    }

    #[test]
    fn local_rules_do_not_guess_mixer_inlet_when_source_count_is_ambiguous() {
        let mut flowsheet = Flowsheet::new("demo");
        for stream_id in ["stream-feed-a", "stream-feed-b", "stream-feed-c"] {
            flowsheet
                .insert_stream(rf_model::MaterialStreamState::new(stream_id, stream_id))
                .expect("expected feed stream");
        }
        for (unit_id, stream_id) in [
            ("feed-a", "stream-feed-a"),
            ("feed-b", "stream-feed-b"),
            ("feed-c", "stream-feed-c"),
        ] {
            flowsheet
                .insert_unit(UnitNode::new(
                    unit_id,
                    unit_id,
                    "feed",
                    vec![UnitPort::new(
                        "outlet",
                        rf_types::PortDirection::Outlet,
                        rf_types::PortKind::Material,
                        Some(stream_id.into()),
                    )],
                ))
                .expect("expected feed unit");
        }
        flowsheet
            .insert_unit(UnitNode::new(
                "mixer-1",
                "Mixer",
                "mixer",
                vec![
                    UnitPort::new(
                        "inlet_a",
                        rf_types::PortDirection::Inlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                    UnitPort::new(
                        "inlet_b",
                        rf_types::PortDirection::Inlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                    UnitPort::new(
                        "outlet",
                        rf_types::PortDirection::Outlet,
                        rf_types::PortKind::Material,
                        None,
                    ),
                ],
            ))
            .expect("expected mixer unit");

        let suggestions =
            generate_local_canvas_suggestions_for_flowsheet(&flowsheet, &Default::default());

        assert!(suggestions.is_empty());
    }
}
