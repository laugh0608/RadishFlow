use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use rf_store::{
    StoredStudioCanvasUnitPosition, StoredStudioCanvasViewport, StoredStudioLayoutFile,
    StoredStudioLayoutPanelState, StoredStudioLayoutRegionWeight,
    StoredStudioLayoutStackGroupState, StoredStudioWindowLayoutEntry,
    parse_studio_layout_file_json, studio_layout_path_for_project, write_studio_layout_file,
};
use rf_types::{RfError, RfResult, UnitId};
use rf_ui::CanvasPoint;

use crate::{
    StudioGuiWindowAreaId, StudioGuiWindowDockRegion, StudioGuiWindowLayoutPersistenceState,
    StudioGuiWindowPanelLayoutState, StudioGuiWindowRegionWeight, StudioGuiWindowStackGroupState,
};

pub fn load_persisted_window_layouts(
    project_path: &Path,
) -> RfResult<BTreeMap<String, StudioGuiWindowLayoutPersistenceState>> {
    let layout_path = studio_layout_path_for_project(project_path);
    let stored = read_stored_layout_or_empty(&layout_path)?;
    stored
        .entries
        .into_iter()
        .map(persistence_from_stored_entry)
        .map(|result| result.map(|entry| (entry.layout_key.clone(), entry)))
        .collect::<RfResult<_>>()
        .map_err(|error| layout_read_error(&layout_path, error))
}

pub fn load_persisted_canvas_unit_positions(
    project_path: &Path,
) -> RfResult<BTreeMap<UnitId, CanvasPoint>> {
    let layout_path = studio_layout_path_for_project(project_path);
    let stored = read_stored_layout_or_empty(&layout_path)?;
    stored
        .canvas_unit_positions
        .into_iter()
        .map(|position| {
            Ok((
                UnitId::new(position.unit_id),
                CanvasPoint::new(position.x, position.y),
            ))
        })
        .collect()
}

pub fn load_persisted_canvas_viewport(project_path: &Path) -> RfResult<Option<CanvasPoint>> {
    let layout_path = studio_layout_path_for_project(project_path);
    Ok(read_stored_layout_or_empty(&layout_path)?
        .canvas_viewport
        .map(|viewport| CanvasPoint::new(viewport.offset_x, viewport.offset_y)))
}

pub fn save_persisted_window_layouts(
    project_path: &Path,
    layouts: &BTreeMap<String, StudioGuiWindowLayoutPersistenceState>,
) -> RfResult<()> {
    update_stored_layout(project_path, |stored| {
        stored.entries = layouts
            .values()
            .cloned()
            .map(stored_entry_from_persistence)
            .collect();
    })
}

pub fn save_persisted_canvas_unit_positions(
    project_path: &Path,
    positions: &BTreeMap<UnitId, CanvasPoint>,
) -> RfResult<()> {
    update_stored_layout(project_path, |stored| {
        stored.canvas_unit_positions = stored_unit_positions(positions);
    })
}

/// Save the project's canvas in one layout write, retaining the destination's window settings.
/// An absent manual viewport lets Studio fit the canvas when the project is reopened.
pub fn save_persisted_canvas_layout(
    project_path: &Path,
    positions: &BTreeMap<UnitId, CanvasPoint>,
    manual_viewport: Option<CanvasPoint>,
) -> RfResult<()> {
    update_stored_layout(project_path, |stored| {
        stored.canvas_unit_positions = stored_unit_positions(positions);
        stored.canvas_viewport = manual_viewport.map(stored_viewport);
    })
}

pub fn save_persisted_canvas_viewport(project_path: &Path, offset: CanvasPoint) -> RfResult<()> {
    update_stored_layout(project_path, |stored| {
        stored.canvas_viewport = Some(stored_viewport(offset));
    })
}

fn stored_unit_positions(
    positions: &BTreeMap<UnitId, CanvasPoint>,
) -> Vec<StoredStudioCanvasUnitPosition> {
    positions
        .iter()
        .map(|(unit_id, position)| StoredStudioCanvasUnitPosition {
            unit_id: unit_id.as_str().to_string(),
            x: position.x,
            y: position.y,
        })
        .collect()
}

fn stored_viewport(offset: CanvasPoint) -> StoredStudioCanvasViewport {
    StoredStudioCanvasViewport {
        offset_x: offset.x,
        offset_y: offset.y,
    }
}

fn update_stored_layout(
    project_path: &Path,
    update: impl FnOnce(&mut StoredStudioLayoutFile),
) -> RfResult<()> {
    let layout_path = studio_layout_path_for_project(project_path);
    let mut stored = read_stored_layout_or_empty(&layout_path)?;
    update(&mut stored);
    write_studio_layout_file(&layout_path, &stored)
}

fn read_stored_layout_or_empty(layout_path: &Path) -> RfResult<StoredStudioLayoutFile> {
    match fs::read_to_string(layout_path) {
        Ok(contents) => parse_studio_layout_file_json(&contents)
            .map_err(|error| layout_read_error(layout_path, error)),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            Ok(StoredStudioLayoutFile::new(Vec::new()))
        }
        Err(error) => Err(RfError::invalid_input(format!(
            "read stored studio layout file `{}`: {error}",
            layout_path.display()
        ))),
    }
}

fn layout_read_error(path: &Path, error: RfError) -> RfError {
    RfError::new(
        error.code(),
        format!(
            "read stored studio layout file `{}`: {}",
            path.display(),
            error.message()
        ),
    )
}

fn persistence_from_stored_entry(
    entry: StoredStudioWindowLayoutEntry,
) -> RfResult<StudioGuiWindowLayoutPersistenceState> {
    Ok(StudioGuiWindowLayoutPersistenceState {
        layout_key: entry.layout_key,
        center_area: parse_area_id(&entry.center_area)?,
        panels: entry
            .panels
            .into_iter()
            .map(panel_state_from_stored)
            .collect::<RfResult<Vec<_>>>()?,
        stack_groups: entry
            .stack_groups
            .into_iter()
            .map(stack_group_state_from_stored)
            .collect::<RfResult<Vec<_>>>()?,
        region_weights: entry
            .region_weights
            .into_iter()
            .map(region_weight_from_stored)
            .collect::<RfResult<Vec<_>>>()?,
    })
}

fn stored_entry_from_persistence(
    entry: StudioGuiWindowLayoutPersistenceState,
) -> StoredStudioWindowLayoutEntry {
    StoredStudioWindowLayoutEntry {
        layout_key: entry.layout_key,
        center_area: area_id_key(entry.center_area).to_string(),
        panels: entry
            .panels
            .into_iter()
            .map(|panel| StoredStudioLayoutPanelState {
                area_id: area_id_key(panel.area_id).to_string(),
                dock_region: dock_region_key(panel.dock_region).to_string(),
                stack_group: panel.stack_group,
                order: panel.order,
                visible: panel.visible,
                collapsed: panel.collapsed,
            })
            .collect(),
        stack_groups: entry
            .stack_groups
            .into_iter()
            .map(|stack_group| StoredStudioLayoutStackGroupState {
                dock_region: dock_region_key(stack_group.dock_region).to_string(),
                stack_group: stack_group.stack_group,
                active_area_id: area_id_key(stack_group.active_area_id).to_string(),
            })
            .collect(),
        region_weights: entry
            .region_weights
            .into_iter()
            .map(|region| StoredStudioLayoutRegionWeight {
                dock_region: dock_region_key(region.dock_region).to_string(),
                weight: region.weight,
            })
            .collect(),
    }
}

fn panel_state_from_stored(
    panel: StoredStudioLayoutPanelState,
) -> RfResult<StudioGuiWindowPanelLayoutState> {
    Ok(StudioGuiWindowPanelLayoutState {
        area_id: parse_area_id(&panel.area_id)?,
        dock_region: parse_dock_region(&panel.dock_region)?,
        stack_group: panel.stack_group,
        order: panel.order,
        visible: panel.visible,
        collapsed: panel.collapsed,
    })
}

fn stack_group_state_from_stored(
    stack_group: StoredStudioLayoutStackGroupState,
) -> RfResult<StudioGuiWindowStackGroupState> {
    Ok(StudioGuiWindowStackGroupState {
        dock_region: parse_dock_region(&stack_group.dock_region)?,
        stack_group: stack_group.stack_group,
        active_area_id: parse_area_id(&stack_group.active_area_id)?,
    })
}

fn region_weight_from_stored(
    region: StoredStudioLayoutRegionWeight,
) -> RfResult<StudioGuiWindowRegionWeight> {
    Ok(StudioGuiWindowRegionWeight {
        dock_region: parse_dock_region(&region.dock_region)?,
        weight: region.weight,
    })
}

fn area_id_key(area_id: StudioGuiWindowAreaId) -> &'static str {
    match area_id {
        StudioGuiWindowAreaId::Commands => "commands",
        StudioGuiWindowAreaId::Canvas => "canvas",
        StudioGuiWindowAreaId::Runtime => "runtime",
    }
}

fn parse_area_id(value: &str) -> RfResult<StudioGuiWindowAreaId> {
    match value {
        "commands" => Ok(StudioGuiWindowAreaId::Commands),
        "canvas" => Ok(StudioGuiWindowAreaId::Canvas),
        "runtime" => Ok(StudioGuiWindowAreaId::Runtime),
        other => Err(RfError::invalid_input(format!(
            "unsupported stored studio layout area `{other}`"
        ))),
    }
}

fn dock_region_key(region: StudioGuiWindowDockRegion) -> &'static str {
    match region {
        StudioGuiWindowDockRegion::LeftSidebar => "left-sidebar",
        StudioGuiWindowDockRegion::CenterStage => "center-stage",
        StudioGuiWindowDockRegion::RightSidebar => "right-sidebar",
    }
}

fn parse_dock_region(value: &str) -> RfResult<StudioGuiWindowDockRegion> {
    match value {
        "left-sidebar" => Ok(StudioGuiWindowDockRegion::LeftSidebar),
        "center-stage" => Ok(StudioGuiWindowDockRegion::CenterStage),
        "right-sidebar" => Ok(StudioGuiWindowDockRegion::RightSidebar),
        other => Err(RfError::invalid_input(format!(
            "unsupported stored studio layout dock region `{other}`"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    use crate::{
        StudioGuiWindowAreaId, StudioGuiWindowDockRegion, StudioGuiWindowLayoutPersistenceState,
        StudioGuiWindowPanelLayoutState, StudioGuiWindowRegionWeight,
        StudioGuiWindowStackGroupState,
    };

    use rf_types::UnitId;
    use rf_ui::CanvasPoint;

    use super::{
        load_persisted_canvas_unit_positions, load_persisted_canvas_viewport,
        load_persisted_window_layouts, save_persisted_canvas_unit_positions,
        save_persisted_canvas_viewport, save_persisted_window_layouts,
    };

    #[test]
    fn layout_store_round_trips_persisted_window_layouts() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("expected time after epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("radishflow-layout-store-{unique}"));
        fs::create_dir_all(&root).expect("expected temp root");
        let project_path = root.join("demo.rfproj.json");
        fs::write(&project_path, "{}").expect("expected temp project file");

        let layouts = BTreeMap::from([(
            "studio.window.owner.slot-1".to_string(),
            StudioGuiWindowLayoutPersistenceState {
                layout_key: "studio.window.owner.slot-1".to_string(),
                center_area: StudioGuiWindowAreaId::Runtime,
                panels: vec![
                    StudioGuiWindowPanelLayoutState {
                        area_id: StudioGuiWindowAreaId::Commands,
                        dock_region: StudioGuiWindowDockRegion::RightSidebar,
                        stack_group: 20,
                        order: 12,
                        visible: true,
                        collapsed: false,
                    },
                    StudioGuiWindowPanelLayoutState {
                        area_id: StudioGuiWindowAreaId::Runtime,
                        dock_region: StudioGuiWindowDockRegion::CenterStage,
                        stack_group: 10,
                        order: 5,
                        visible: true,
                        collapsed: true,
                    },
                ],
                stack_groups: vec![
                    StudioGuiWindowStackGroupState {
                        dock_region: StudioGuiWindowDockRegion::CenterStage,
                        stack_group: 10,
                        active_area_id: StudioGuiWindowAreaId::Runtime,
                    },
                    StudioGuiWindowStackGroupState {
                        dock_region: StudioGuiWindowDockRegion::RightSidebar,
                        stack_group: 20,
                        active_area_id: StudioGuiWindowAreaId::Commands,
                    },
                ],
                region_weights: vec![StudioGuiWindowRegionWeight {
                    dock_region: StudioGuiWindowDockRegion::RightSidebar,
                    weight: 31,
                }],
            },
        )]);

        save_persisted_window_layouts(&project_path, &layouts).expect("expected save");
        let loaded = load_persisted_window_layouts(&project_path).expect("expected load");

        assert_eq!(loaded, layouts);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn layout_store_preserves_window_layouts_when_canvas_positions_change() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("expected time after epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("radishflow-canvas-layout-store-{unique}"));
        fs::create_dir_all(&root).expect("expected temp root");
        let project_path = root.join("demo.rfproj.json");
        fs::write(&project_path, "{}").expect("expected temp project file");

        let layouts = BTreeMap::from([(
            "studio.window.owner.slot-1".to_string(),
            StudioGuiWindowLayoutPersistenceState {
                layout_key: "studio.window.owner.slot-1".to_string(),
                center_area: StudioGuiWindowAreaId::Canvas,
                panels: vec![StudioGuiWindowPanelLayoutState {
                    area_id: StudioGuiWindowAreaId::Canvas,
                    dock_region: StudioGuiWindowDockRegion::CenterStage,
                    stack_group: 10,
                    order: 1,
                    visible: true,
                    collapsed: false,
                }],
                stack_groups: vec![StudioGuiWindowStackGroupState {
                    dock_region: StudioGuiWindowDockRegion::CenterStage,
                    stack_group: 10,
                    active_area_id: StudioGuiWindowAreaId::Canvas,
                }],
                region_weights: Vec::new(),
            },
        )]);
        save_persisted_window_layouts(&project_path, &layouts).expect("expected window save");

        let positions = BTreeMap::from([(UnitId::new("feed-1"), CanvasPoint::new(64.0, 40.0))]);
        save_persisted_canvas_unit_positions(&project_path, &positions)
            .expect("expected canvas position save");
        save_persisted_canvas_viewport(&project_path, CanvasPoint::new(12.0, -8.0))
            .expect("expected canvas viewport save");

        assert_eq!(
            load_persisted_window_layouts(&project_path).expect("expected window load"),
            layouts
        );
        assert_eq!(
            load_persisted_canvas_unit_positions(&project_path)
                .expect("expected canvas position load"),
            positions
        );
        assert_eq!(
            load_persisted_canvas_viewport(&project_path).expect("expected canvas viewport load"),
            Some(CanvasPoint::new(12.0, -8.0))
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn layout_store_treats_missing_project_sidecar_as_empty_layout() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("expected time after epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("radishflow-missing-layout-store-{unique}"));
        fs::create_dir_all(&root).expect("expected temp root");
        let project_path = root.join("demo.rfproj.json");
        fs::write(&project_path, "{}").expect("expected temp project file");

        assert!(
            load_persisted_window_layouts(&project_path)
                .expect("expected empty window layouts")
                .is_empty()
        );
        assert!(
            load_persisted_canvas_unit_positions(&project_path)
                .expect("expected empty canvas positions")
                .is_empty()
        );

        let _ = fs::remove_dir_all(&root);
    }
}
