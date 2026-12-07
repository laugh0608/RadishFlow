use std::collections::BTreeSet;

use crate::{
    StudioAppHostUiCommandGroup, StudioAppHostUiCommandModel, StudioGuiCanvasActionId,
    StudioGuiCanvasObjectListItemViewModel, StudioGuiCanvasState, StudioGuiCanvasWidgetModel,
    StudioWindowHostId,
};

mod shortcuts;
pub use shortcuts::{
    StudioGuiShortcut, StudioGuiShortcutKey, StudioGuiShortcutModifier, StudioGuiShortcutPlatform,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiCommandEntry {
    pub command_id: String,
    pub label: String,
    pub detail: String,
    pub enabled: bool,
    pub sort_order: u16,
    pub target_window_id: Option<StudioWindowHostId>,
    pub menu_path: Vec<String>,
    pub search_terms: Vec<String>,
    pub shortcut: Option<StudioGuiShortcut>,
    pub shortcut_aliases: Vec<StudioGuiShortcut>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiCommandPresentation {
    pub label: String,
    pub label_with_shortcut: String,
    pub palette_label: String,
    pub shortcut_label: Option<String>,
    pub menu_path_text: String,
    pub hover_text: String,
}

impl StudioGuiCommandEntry {
    pub fn matches_palette_query(&self, query: &str) -> bool {
        let terms = normalize_palette_query_terms(query);
        if terms.is_empty() {
            return true;
        }

        let mut fields = Vec::with_capacity(2 + self.search_terms.len());
        fields.push(normalize_palette_query_field(&self.label));
        fields.push(normalize_palette_query_field(&self.menu_path.join(" ")));
        fields.extend(
            self.search_terms
                .iter()
                .map(|term| normalize_palette_query_field(term)),
        );

        terms
            .iter()
            .all(|term| fields.iter().any(|field| field.contains(term)))
    }

    pub fn presentation(&self) -> StudioGuiCommandPresentation {
        self.presentation_for_platform(StudioGuiShortcutPlatform::current())
    }

    pub fn presentation_for_platform(
        &self,
        platform: StudioGuiShortcutPlatform,
    ) -> StudioGuiCommandPresentation {
        let shortcut_label = self
            .shortcut
            .as_ref()
            .map(|shortcut| shortcut.format(platform));
        let label_with_shortcut = match shortcut_label.as_ref() {
            Some(shortcut) => format!("{} ({shortcut})", self.label),
            None => self.label.clone(),
        };
        let palette_label = if self.enabled {
            label_with_shortcut.clone()
        } else {
            format!("{label_with_shortcut} [disabled]")
        };
        let menu_path_text = self.menu_path.join(" > ");
        let hover_text = if menu_path_text.is_empty() {
            self.detail.clone()
        } else {
            format!("{}\nMenu: {menu_path_text}", self.detail)
        };

        StudioGuiCommandPresentation {
            label: self.label.clone(),
            label_with_shortcut,
            palette_label,
            shortcut_label,
            menu_path_text,
            hover_text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiCommandSection {
    pub group: StudioGuiCommandGroup,
    pub title: &'static str,
    pub commands: Vec<StudioGuiCommandEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiCommandMenuNode {
    pub label: String,
    pub command: Option<StudioGuiCommandMenuCommandModel>,
    pub children: Vec<StudioGuiCommandMenuNode>,
    sort_order: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiCommandMenuCommandModel {
    pub command_id: String,
    pub enabled: bool,
    pub label: String,
    pub hover_text: String,
    pub target_window_id: Option<StudioWindowHostId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioGuiCommandGroup {
    File,
    Edit,
    RunPanel,
    Recovery,
    Entitlement,
    Result,
    Canvas,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StudioGuiCommandRegistry {
    pub sections: Vec<StudioGuiCommandSection>,
}

impl StudioGuiCommandRegistry {
    pub fn from_model(model: &StudioAppHostUiCommandModel) -> Self {
        Self::from_surfaces(model, &StudioGuiCanvasState::default(), None)
    }

    pub fn from_surfaces(
        model: &StudioAppHostUiCommandModel,
        canvas: &StudioGuiCanvasState,
        canvas_target_window_id: Option<StudioWindowHostId>,
    ) -> Self {
        Self::from_surfaces_with_results(model, canvas, canvas_target_window_id, None)
    }

    pub fn from_surfaces_with_results(
        model: &StudioAppHostUiCommandModel,
        canvas: &StudioGuiCanvasState,
        canvas_target_window_id: Option<StudioWindowHostId>,
        latest_solve_snapshot: Option<&rf_ui::FlowResultRecord>,
    ) -> Self {
        Self::from_surfaces_with_results_for_platform(
            model,
            canvas,
            canvas_target_window_id,
            latest_solve_snapshot,
            StudioGuiShortcutPlatform::current(),
        )
    }

    pub fn from_surfaces_with_results_for_platform(
        model: &StudioAppHostUiCommandModel,
        canvas: &StudioGuiCanvasState,
        canvas_target_window_id: Option<StudioWindowHostId>,
        latest_solve_snapshot: Option<&rf_ui::FlowResultRecord>,
        platform: StudioGuiShortcutPlatform,
    ) -> Self {
        Self::from_canvas_widget_for_platform(
            model,
            &canvas.widget(),
            canvas_target_window_id,
            latest_solve_snapshot,
            platform,
        )
    }

    pub(crate) fn from_canvas_widget_for_platform(
        model: &StudioAppHostUiCommandModel,
        widget: &StudioGuiCanvasWidgetModel,
        canvas_target_window_id: Option<StudioWindowHostId>,
        latest_solve_snapshot: Option<&rf_ui::FlowResultRecord>,
        platform: StudioGuiShortcutPlatform,
    ) -> Self {
        let mut run_panel = Vec::new();
        let mut file = Vec::new();
        let mut edit = Vec::new();
        let mut recovery = Vec::new();
        let mut entitlement = Vec::new();
        let mut result_commands = Vec::new();
        let mut canvas_commands = Vec::new();

        for action in &model.actions {
            let defaults = command_defaults(action.command_id, platform);
            let entry = StudioGuiCommandEntry {
                command_id: action.command_id.to_string(),
                label: action.label.to_string(),
                detail: action.detail.to_string(),
                enabled: action.enabled,
                sort_order: action.sort_order,
                target_window_id: action.target_window_id,
                menu_path: defaults
                    .menu_path
                    .iter()
                    .map(|segment| (*segment).to_string())
                    .collect(),
                search_terms: defaults
                    .search_terms
                    .iter()
                    .map(|term| (*term).to_string())
                    .collect(),
                shortcut: defaults.shortcut,
                shortcut_aliases: shortcut_aliases(action.command_id, platform),
            };
            match action.group {
                StudioAppHostUiCommandGroup::File => file.push(entry),
                StudioAppHostUiCommandGroup::Edit => edit.push(entry),
                StudioAppHostUiCommandGroup::RunPanel => run_panel.push(entry),
                StudioAppHostUiCommandGroup::Recovery => recovery.push(entry),
                StudioAppHostUiCommandGroup::Entitlement => entitlement.push(entry),
            }
        }

        let canvas = widget.view();
        for action in &widget.actions {
            let is_place_unit = matches!(action.id, StudioGuiCanvasActionId::BeginPlaceUnit(_));
            let is_unit_edit = matches!(
                action.id,
                StudioGuiCanvasActionId::MoveSelectedUnit(_)
                    | StudioGuiCanvasActionId::DeleteSelectedUnit
            );
            let is_stream_edit = matches!(
                action.id,
                StudioGuiCanvasActionId::DisconnectSelectedStream
                    | StudioGuiCanvasActionId::DisconnectSelectedStreamSource
                    | StudioGuiCanvasActionId::DisconnectSelectedStreamSink
                    | StudioGuiCanvasActionId::ReconnectSelectedStream
                    | StudioGuiCanvasActionId::DeleteSelectedStream
            );
            let should_include = if is_place_unit {
                canvas_target_window_id.is_some()
            } else if is_unit_edit || is_stream_edit {
                canvas_target_window_id.is_some() && action.enabled
            } else {
                !canvas.suggestions.is_empty() || canvas.pending_edit.is_some()
            };
            if should_include {
                let defaults = command_defaults(action.command_id.as_str(), platform);
                canvas_commands.push(StudioGuiCommandEntry {
                    command_id: action.command_id.to_string(),
                    label: action.label.to_string(),
                    detail: action.detail.to_string(),
                    enabled: action.enabled,
                    sort_order: canvas_sort_order(action.id),
                    target_window_id: canvas_target_window_id,
                    menu_path: defaults
                        .menu_path
                        .iter()
                        .map(|segment| (*segment).to_string())
                        .collect(),
                    search_terms: defaults
                        .search_terms
                        .iter()
                        .map(|term| (*term).to_string())
                        .collect(),
                    shortcut: defaults.shortcut,
                    shortcut_aliases: shortcut_aliases(action.command_id.as_ref(), platform),
                });
            }
        }
        if canvas_target_window_id.is_some() {
            canvas_commands.extend(canvas.object_list.items.iter().enumerate().map(
                |(index, item)| {
                    canvas_object_navigation_command_entry(item, index, canvas_target_window_id)
                },
            ));
        }
        if let Some(snapshot) = latest_solve_snapshot {
            result_commands.extend(result_snapshot_command_entries(
                snapshot,
                canvas_target_window_id,
            ));
        }

        let mut sections = Vec::new();
        if !file.is_empty() {
            file.sort_by_key(|entry| entry.sort_order);
            sections.push(StudioGuiCommandSection {
                group: StudioGuiCommandGroup::File,
                title: "File",
                commands: file,
            });
        }
        if !edit.is_empty() {
            edit.sort_by_key(|entry| entry.sort_order);
            sections.push(StudioGuiCommandSection {
                group: StudioGuiCommandGroup::Edit,
                title: "Edit",
                commands: edit,
            });
        }
        if !run_panel.is_empty() {
            run_panel.sort_by_key(|entry| entry.sort_order);
            sections.push(StudioGuiCommandSection {
                group: StudioGuiCommandGroup::RunPanel,
                title: "Run Panel",
                commands: run_panel,
            });
        }
        if !recovery.is_empty() {
            recovery.sort_by_key(|entry| entry.sort_order);
            sections.push(StudioGuiCommandSection {
                group: StudioGuiCommandGroup::Recovery,
                title: "Recovery",
                commands: recovery,
            });
        }
        if !entitlement.is_empty() {
            entitlement.sort_by_key(|entry| entry.sort_order);
            sections.push(StudioGuiCommandSection {
                group: StudioGuiCommandGroup::Entitlement,
                title: "Entitlement",
                commands: entitlement,
            });
        }
        if !result_commands.is_empty() {
            result_commands.sort_by_key(|entry| entry.sort_order);
            sections.push(StudioGuiCommandSection {
                group: StudioGuiCommandGroup::Result,
                title: "Results",
                commands: result_commands,
            });
        }
        if !canvas_commands.is_empty() {
            canvas_commands.sort_by_key(|entry| entry.sort_order);
            sections.push(StudioGuiCommandSection {
                group: StudioGuiCommandGroup::Canvas,
                title: "Canvas",
                commands: canvas_commands,
            });
        }

        Self { sections }
    }

    pub fn find_by_shortcut(&self, shortcut: &StudioGuiShortcut) -> Option<&StudioGuiCommandEntry> {
        self.sections
            .iter()
            .flat_map(|section| section.commands.iter())
            .find(|entry| {
                entry.shortcut.as_ref() == Some(shortcut)
                    || entry.shortcut_aliases.contains(shortcut)
            })
    }

    pub fn command(&self, command_id: &str) -> Option<&StudioGuiCommandEntry> {
        self.sections
            .iter()
            .flat_map(|section| section.commands.iter())
            .find(|entry| entry.command_id == command_id)
    }

    pub fn filtered_commands(&self, query: &str) -> Vec<&StudioGuiCommandEntry> {
        self.sections
            .iter()
            .flat_map(|section| section.commands.iter())
            .filter(|entry| entry.matches_palette_query(query))
            .collect()
    }

    pub fn menu_tree(&self) -> Vec<StudioGuiCommandMenuNode> {
        let mut roots = Vec::new();
        for command in self
            .sections
            .iter()
            .flat_map(|section| section.commands.iter())
        {
            let path = if command.menu_path.is_empty() {
                vec![command.label.clone()]
            } else {
                command.menu_path.clone()
            };
            insert_menu_command(&mut roots, &path, command);
        }
        sort_menu_nodes(&mut roots);
        roots
    }
}

fn result_snapshot_command_entries(
    snapshot: &rf_ui::FlowResultRecord,
    target_window_id: Option<StudioWindowHostId>,
) -> Vec<StudioGuiCommandEntry> {
    let Some(target_window_id) = target_window_id else {
        return Vec::new();
    };

    let stream_commands = snapshot.streams.iter().enumerate().map(|(index, stream)| {
        result_stream_command_entry(snapshot, stream, index, target_window_id)
    });

    let mut seen_units = BTreeSet::new();
    let unit_commands = match snapshot {
        rf_ui::FlowResultRecord::SinglePhaseRecycle(s) => s
            .result
            .final_units
            .iter()
            .enumerate()
            .map(|(index, unit)| {
                result_unit_command_entry(
                    snapshot,
                    &unit.unit_id,
                    unit.summary.clone(),
                    index,
                    target_window_id,
                )
            })
            .collect(),
        rf_ui::FlowResultRecord::Mixed(s) => s
            .final_units
            .keys()
            .enumerate()
            .map(|(index, id)| {
                result_unit_command_entry(
                    snapshot,
                    id,
                    "Mixed final local verification".into(),
                    index,
                    target_window_id,
                )
            })
            .collect(),
        rf_ui::FlowResultRecord::EquationOriented(s) => s
            .final_units
            .keys()
            .enumerate()
            .map(|(index, id)| {
                result_unit_command_entry(
                    snapshot,
                    id,
                    "Final EO local verification".into(),
                    index,
                    target_window_id,
                )
            })
            .collect(),
        rf_ui::FlowResultRecord::Simultaneous(s) => s
            .result
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(block, b)| b.members.iter().map(move |id| (block, id)))
            .enumerate()
            .map(|(index, (block, id))| {
                result_unit_command_entry(
                    snapshot,
                    id,
                    format!("Final local evaluation in block #{}", block + 1),
                    index,
                    target_window_id,
                )
            })
            .collect(),
        rf_ui::FlowResultRecord::Acyclic(s) => s
            .steps
            .iter()
            .filter_map(|step| {
                if !seen_units.insert(step.unit_id.clone()) {
                    return None;
                }
                Some(result_unit_command_entry(
                    snapshot,
                    &step.unit_id,
                    format!("Latest step #{}, {}", step.index, step.summary),
                    seen_units.len() - 1,
                    target_window_id,
                ))
            })
            .collect::<Vec<_>>(),
        rf_ui::FlowResultRecord::Partitioned(s) => s
            .result
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(block, b)| b.members.iter().map(move |id| (block, id)))
            .enumerate()
            .map(|(index, (block, id))| {
                result_unit_command_entry(
                    snapshot,
                    id,
                    format!("Final local evaluation in block #{}", block + 1),
                    index,
                    target_window_id,
                )
            })
            .collect(),
    };

    stream_commands.chain(unit_commands).collect()
}

fn result_stream_command_entry(
    snapshot: &rf_ui::FlowResultRecord,
    stream: &rf_ui::StreamStateSnapshot,
    index: usize,
    target_window_id: StudioWindowHostId,
) -> StudioGuiCommandEntry {
    let target = rf_ui::InspectorTarget::Stream(stream.stream_id.clone());
    let command_id = crate::inspector_target_command_id(&target);
    let label = if stream.label.is_empty() {
        format!("Inspect Result Stream {}", stream.stream_id.as_str())
    } else {
        format!("Inspect Result Stream {}", stream.label)
    };
    let summary = result_stream_summary(stream);
    StudioGuiCommandEntry {
        command_id,
        label,
        detail: format!(
            "Open the Stream Inspector for result stream `{}` from SolveSnapshot `{}`. {summary}",
            stream.stream_id.as_str(),
            snapshot.id.as_str()
        ),
        enabled: true,
        sort_order: 500u16.saturating_add(index.min(u16::MAX as usize - 500) as u16),
        target_window_id: Some(target_window_id),
        menu_path: vec![
            "Results".to_string(),
            "Streams".to_string(),
            stream_result_menu_label(stream),
        ],
        search_terms: vec![
            "result".to_string(),
            "results".to_string(),
            "solve".to_string(),
            "snapshot".to_string(),
            "stream".to_string(),
            "inspect".to_string(),
            snapshot.id.as_str().to_string(),
            stream.stream_id.as_str().to_string(),
            stream.label.clone(),
            summary,
        ],
        shortcut: None,
        shortcut_aliases: Vec::new(),
    }
}

fn result_unit_command_entry(
    snapshot: &rf_ui::FlowResultRecord,
    unit_id: &rf_types::UnitId,
    detail: String,
    index: usize,
    target_window_id: StudioWindowHostId,
) -> StudioGuiCommandEntry {
    let target = rf_ui::InspectorTarget::Unit(unit_id.clone());
    let command_id = crate::inspector_target_command_id(&target);
    StudioGuiCommandEntry {
        command_id,
        label: format!("Inspect Result Unit {}", unit_id.as_str()),
        detail: format!(
            "Open the Unit Inspector for result unit `{}` from {} `{}`. {}",
            unit_id.as_str(),
            match snapshot {
                rf_ui::FlowResultRecord::Acyclic(_) => "SolveSnapshot",
                rf_ui::FlowResultRecord::Partitioned(_) => "PartitionedSolveResult",
                rf_ui::FlowResultRecord::Simultaneous(_) => "ModularResult",
                rf_ui::FlowResultRecord::EquationOriented(_) => "EquationResult",
                rf_ui::FlowResultRecord::Mixed(_) => "MixedResult",
                rf_ui::FlowResultRecord::SinglePhaseRecycle(_) => "SinglePhaseRecycleResult",
            },
            snapshot.id.as_str(),
            detail
        ),
        enabled: true,
        sort_order: 700u16.saturating_add(index.min(u16::MAX as usize - 700) as u16),
        target_window_id: Some(target_window_id),
        menu_path: vec![
            "Results".to_string(),
            "Units".to_string(),
            unit_id.as_str().to_string(),
        ],
        search_terms: vec![
            "result".to_string(),
            "results".to_string(),
            "solve".to_string(),
            "snapshot".to_string(),
            "unit".to_string(),
            "inspect".to_string(),
            snapshot.id.as_str().to_string(),
            unit_id.as_str().to_string(),
            detail,
        ],
        shortcut: None,
        shortcut_aliases: Vec::new(),
    }
}

fn stream_result_menu_label(stream: &rf_ui::StreamStateSnapshot) -> String {
    if stream.label.is_empty() {
        stream.stream_id.as_str().to_string()
    } else {
        stream.label.clone()
    }
}

fn result_stream_summary(stream: &rf_ui::StreamStateSnapshot) -> String {
    let mut parts = vec![
        format!("T {:.2} K", stream.temperature_k),
        format!("P {:.0} Pa", stream.pressure_pa),
        format!("F {:.6} mol/s", stream.total_molar_flow_mol_s),
    ];
    if let Some(enthalpy) = stream
        .phases
        .iter()
        .find(|phase| phase.label == "overall")
        .and_then(|phase| phase.molar_enthalpy_j_per_mol)
    {
        parts.push(format!("H {enthalpy:.3} J/mol"));
    }
    parts.join(" | ")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StudioGuiCommandDefaults {
    menu_path: &'static [&'static str],
    search_terms: &'static [&'static str],
    shortcut: Option<StudioGuiShortcut>,
}

fn command_defaults(
    command_id: &str,
    platform: StudioGuiShortcutPlatform,
) -> StudioGuiCommandDefaults {
    match command_id {
        "file.save" => StudioGuiCommandDefaults {
            menu_path: &["File", "Save"],
            search_terms: &["file", "save", "project"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: vec![StudioGuiShortcutModifier::Primary],
                key: StudioGuiShortcutKey::S,
            }),
        },
        "edit.undo" => StudioGuiCommandDefaults {
            menu_path: &["Edit", "Undo"],
            search_terms: &["edit", "undo", "history"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: vec![StudioGuiShortcutModifier::Primary],
                key: StudioGuiShortcutKey::Z,
            }),
        },
        "edit.redo" => StudioGuiCommandDefaults {
            menu_path: &["Edit", "Redo"],
            search_terms: &["edit", "redo", "history"],
            shortcut: Some(platform.redo_shortcut()),
        },
        "run_panel.run_manual" => StudioGuiCommandDefaults {
            menu_path: &["Run", "Run Workspace"],
            search_terms: &["run", "workspace", "manual", "solve"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: Vec::new(),
                key: StudioGuiShortcutKey::F5,
            }),
        },
        "run_panel.resume_workspace" => StudioGuiCommandDefaults {
            menu_path: &["Run", "Resume Workspace"],
            search_terms: &["resume", "workspace", "continue", "solve"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: vec![StudioGuiShortcutModifier::Shift],
                key: StudioGuiShortcutKey::F5,
            }),
        },
        "run_panel.set_hold" => StudioGuiCommandDefaults {
            menu_path: &["Run", "Hold Workspace"],
            search_terms: &["hold", "pause", "workspace", "simulation"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: Vec::new(),
                key: StudioGuiShortcutKey::F6,
            }),
        },
        "run_panel.set_active" => StudioGuiCommandDefaults {
            menu_path: &["Run", "Activate Workspace"],
            search_terms: &["active", "activate", "workspace", "simulation"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: vec![StudioGuiShortcutModifier::Shift],
                key: StudioGuiShortcutKey::F6,
            }),
        },
        "run_panel.recover_failure" => StudioGuiCommandDefaults {
            menu_path: &["Run", "Recovery", "Recover Run Panel Failure"],
            search_terms: &["recover", "failure", "run panel", "diagnostic", "inspector"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: Vec::new(),
                key: StudioGuiShortcutKey::F8,
            }),
        },
        "entitlement.sync" => StudioGuiCommandDefaults {
            menu_path: &["Entitlement", "Sync Entitlement"],
            search_terms: &["entitlement", "sync", "license", "package manifests"],
            shortcut: None,
        },
        "entitlement.refresh_offline_lease" => StudioGuiCommandDefaults {
            menu_path: &["Entitlement", "Refresh Offline Lease"],
            search_terms: &["entitlement", "offline", "lease", "refresh"],
            shortcut: None,
        },
        "canvas.accept_focused" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Accept Suggestion"],
            search_terms: &["canvas", "accept", "suggestion", "apply"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: Vec::new(),
                key: StudioGuiShortcutKey::Tab,
            }),
        },
        "canvas.reject_focused" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Reject Suggestion"],
            search_terms: &["canvas", "reject", "dismiss", "suggestion"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: Vec::new(),
                key: StudioGuiShortcutKey::Escape,
            }),
        },
        "canvas.focus_next" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Next Suggestion"],
            search_terms: &["canvas", "next", "focus", "suggestion"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: vec![StudioGuiShortcutModifier::Ctrl],
                key: StudioGuiShortcutKey::Tab,
            }),
        },
        "canvas.focus_previous" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Previous Suggestion"],
            search_terms: &["canvas", "previous", "focus", "suggestion"],
            shortcut: Some(StudioGuiShortcut {
                modifiers: vec![
                    StudioGuiShortcutModifier::Ctrl,
                    StudioGuiShortcutModifier::Shift,
                ],
                key: StudioGuiShortcutKey::Tab,
            }),
        },
        "canvas.cancel_pending_edit" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Cancel Pending Edit"],
            search_terms: &["canvas", "cancel", "pending", "edit"],
            shortcut: None,
        },
        "canvas.begin_place_unit.feed" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Place Unit", "Feed"],
            search_terms: &["canvas", "place", "unit", "feed"],
            shortcut: None,
        },
        "canvas.begin_place_unit.mixer" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Place Unit", "Mixer"],
            search_terms: &["canvas", "place", "unit", "mixer"],
            shortcut: None,
        },
        "canvas.begin_place_unit.heater" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Place Unit", "Heater"],
            search_terms: &["canvas", "place", "unit", "heater"],
            shortcut: None,
        },
        "canvas.begin_place_unit.cooler" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Place Unit", "Cooler"],
            search_terms: &["canvas", "place", "unit", "cooler"],
            shortcut: None,
        },
        "canvas.begin_place_unit.valve" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Place Unit", "Valve"],
            search_terms: &["canvas", "place", "unit", "valve"],
            shortcut: None,
        },
        "canvas.begin_place_unit.splitter" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Place Unit", "Splitter"],
            search_terms: &["canvas", "place", "unit", "splitter"],
            shortcut: None,
        },
        "canvas.begin_place_unit.flash_drum" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Place Unit", "Flash Drum"],
            search_terms: &["canvas", "place", "unit", "flash drum"],
            shortcut: None,
        },
        "canvas.move_selected_unit.left" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Layout", "Move Left"],
            search_terms: &["canvas", "layout", "unit", "move", "left", "nudge"],
            shortcut: None,
        },
        "canvas.move_selected_unit.right" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Layout", "Move Right"],
            search_terms: &["canvas", "layout", "unit", "move", "right", "nudge"],
            shortcut: None,
        },
        "canvas.move_selected_unit.up" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Layout", "Move Up"],
            search_terms: &["canvas", "layout", "unit", "move", "up", "nudge"],
            shortcut: None,
        },
        "canvas.move_selected_unit.down" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Layout", "Move Down"],
            search_terms: &["canvas", "layout", "unit", "move", "down", "nudge"],
            shortcut: None,
        },
        "canvas.disconnect_selected_stream" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Stream", "Disconnect Selected Stream"],
            search_terms: &[
                "canvas",
                "stream",
                "disconnect",
                "unbind",
                "connection",
                "recover",
            ],
            shortcut: None,
        },
        "canvas.disconnect_selected_stream_source" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Stream", "Disconnect Selected Stream Source"],
            search_terms: &[
                "canvas",
                "stream",
                "disconnect",
                "source",
                "outlet",
                "upstream",
                "connection",
                "recover",
            ],
            shortcut: None,
        },
        "canvas.disconnect_selected_stream_sink" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Stream", "Disconnect Selected Stream Sink"],
            search_terms: &[
                "canvas",
                "stream",
                "disconnect",
                "sink",
                "inlet",
                "downstream",
                "connection",
                "recover",
            ],
            shortcut: None,
        },
        "canvas.reconnect_selected_stream" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Stream", "Reconnect Selected Stream"],
            search_terms: &[
                "canvas",
                "stream",
                "reconnect",
                "connect",
                "inlet",
                "recover",
            ],
            shortcut: None,
        },
        "canvas.delete_selected_unit" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Unit", "Delete Selected Unit"],
            search_terms: &["unit", "delete", "remove", "删除", "单元"],
            shortcut: None,
        },
        "canvas.delete_selected_stream" => StudioGuiCommandDefaults {
            menu_path: &["Canvas", "Stream", "Delete Selected Stream"],
            search_terms: &[
                "canvas",
                "stream",
                "delete",
                "remove",
                "connection",
                "recover",
            ],
            shortcut: None,
        },
        _ => StudioGuiCommandDefaults {
            menu_path: &["Commands"],
            search_terms: &[],
            shortcut: None,
        },
    }
}

fn canvas_sort_order(action_id: StudioGuiCanvasActionId) -> u16 {
    match action_id {
        StudioGuiCanvasActionId::BeginPlaceUnit(kind) => 290 + kind.sort_index(),
        StudioGuiCanvasActionId::AcceptFocused => 300,
        StudioGuiCanvasActionId::RejectFocused => 310,
        StudioGuiCanvasActionId::FocusNext => 320,
        StudioGuiCanvasActionId::FocusPrevious => 330,
        StudioGuiCanvasActionId::CancelPendingEdit => 340,
        StudioGuiCanvasActionId::MoveSelectedUnit(direction) => match direction {
            crate::StudioGuiCanvasUnitLayoutNudgeDirection::Left => 350,
            crate::StudioGuiCanvasUnitLayoutNudgeDirection::Up => 360,
            crate::StudioGuiCanvasUnitLayoutNudgeDirection::Down => 370,
            crate::StudioGuiCanvasUnitLayoutNudgeDirection::Right => 380,
        },
        StudioGuiCanvasActionId::DisconnectSelectedStream => 390,
        StudioGuiCanvasActionId::DisconnectSelectedStreamSource => 392,
        StudioGuiCanvasActionId::DisconnectSelectedStreamSink => 394,
        StudioGuiCanvasActionId::ReconnectSelectedStream => 400,
        StudioGuiCanvasActionId::DeleteSelectedStream => 410,
        StudioGuiCanvasActionId::DeleteSelectedUnit => 420,
    }
}

fn canvas_object_navigation_command_entry(
    item: &StudioGuiCanvasObjectListItemViewModel,
    index: usize,
    target_window_id: Option<StudioWindowHostId>,
) -> StudioGuiCommandEntry {
    let target = item.command_target();
    let sort_order = 400u16.saturating_add(index.min(u16::MAX as usize - 400) as u16);
    let mut search_terms = vec![
        "canvas".to_string(),
        "object".to_string(),
        "objects".to_string(),
    ];
    let (label, detail) = match target.viewport_anchor_label.as_deref() {
        Some(anchor) => {
            search_terms.extend(["locate", "focus", "viewport"].map(str::to_string));
            (
                format!("Locate {} {}", target.kind_label, target.label),
                format!(
                    "Open the {} Inspector for `{}` and request Canvas viewport focus at `{}`. {}",
                    target.kind_label, target.target_id, anchor, item.detail
                ),
            )
        }
        None => {
            search_terms.extend(["inspect", "focus"].map(str::to_string));
            (
                format!("Inspect {} {}", target.kind_label, target.label),
                format!(
                    "Open the {} Inspector for `{}`. {}",
                    target.kind_label, target.target_id, item.detail
                ),
            )
        }
    };
    search_terms.extend([
        target.kind_label.to_string(),
        target.target_id,
        target.label.clone(),
        item.detail.clone(),
    ]);
    search_terms.extend(target.viewport_anchor_label);

    StudioGuiCommandEntry {
        command_id: target.command_id,
        label,
        detail,
        enabled: true,
        sort_order,
        target_window_id,
        menu_path: vec![
            "Canvas".to_string(),
            "Objects".to_string(),
            target.kind_label.to_string(),
            target.label.clone(),
        ],
        search_terms,
        shortcut: None,
        shortcut_aliases: Vec::new(),
    }
}

fn insert_menu_command(
    nodes: &mut Vec<StudioGuiCommandMenuNode>,
    path: &[String],
    command: &StudioGuiCommandEntry,
) {
    if path.is_empty() {
        return;
    }

    if path.len() == 1 {
        let presentation = command.presentation();
        nodes.push(StudioGuiCommandMenuNode {
            label: path[0].clone(),
            command: Some(StudioGuiCommandMenuCommandModel {
                command_id: command.command_id.clone(),
                enabled: command.enabled,
                label: presentation.label_with_shortcut,
                hover_text: presentation.hover_text,
                target_window_id: command.target_window_id,
            }),
            children: Vec::new(),
            sort_order: command.sort_order,
        });
        return;
    }

    let label = &path[0];
    let index = nodes
        .iter()
        .position(|node| node.command.is_none() && node.label == *label)
        .unwrap_or_else(|| {
            nodes.push(StudioGuiCommandMenuNode {
                label: label.clone(),
                command: None,
                children: Vec::new(),
                sort_order: command.sort_order,
            });
            nodes.len() - 1
        });
    nodes[index].sort_order = nodes[index].sort_order.min(command.sort_order);
    insert_menu_command(&mut nodes[index].children, &path[1..], command);
}

fn sort_menu_nodes(nodes: &mut [StudioGuiCommandMenuNode]) {
    for node in nodes.iter_mut() {
        sort_menu_nodes(&mut node.children);
    }
    nodes.sort_by(|left, right| {
        left.sort_order
            .cmp(&right.sort_order)
            .then_with(|| left.label.cmp(&right.label))
    });
}

fn normalize_palette_query_terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(normalize_palette_query_field)
        .filter(|term| !term.is_empty())
        .collect()
}

fn normalize_palette_query_field(value: &str) -> String {
    value.trim().to_lowercase()
}

fn shortcut_aliases(
    command_id: &str,
    platform: StudioGuiShortcutPlatform,
) -> Vec<StudioGuiShortcut> {
    if command_id == crate::EDIT_REDO_COMMAND_ID && platform == StudioGuiShortcutPlatform::MacOs {
        vec![StudioGuiShortcut {
            modifiers: vec![StudioGuiShortcutModifier::Primary],
            key: StudioGuiShortcutKey::Y,
        }]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
