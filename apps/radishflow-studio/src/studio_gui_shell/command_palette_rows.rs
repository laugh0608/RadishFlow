use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;

use eframe::egui;
use radishflow_studio::StudioGuiWindowCommandPaletteItemModel;

const ESTIMATED_ROW_HEIGHT: f32 = 60.0;
const OVERSCAN: f32 = 64.0;
const MEASUREMENT_TOLERANCE: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PaletteScrollAnchor {
    pub(super) row: usize,
    pub(super) inset: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PaletteRowGeometry {
    width: f32,
    pixels_per_point: f32,
    button_height: f32,
    small_text_height: f32,
    item_spacing: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct CommandPaletteRows {
    contents: Option<u64>,
    geometry: Option<PaletteRowGeometry>,
    heights: Vec<f32>,
    offsets: Vec<f32>,
    header_height: f32,
    anchor: Option<PaletteScrollAnchor>,
    restore_anchor: Option<PaletteScrollAnchor>,
    reveal_selection: bool,
}

impl CommandPaletteRows {
    pub(super) fn reveal_selection(&mut self) {
        self.restore_anchor = None;
        self.reveal_selection = true;
    }

    pub(super) fn selection_needs_reveal(&self) -> bool {
        self.reveal_selection
    }

    pub(super) fn begin(
        &mut self,
        ui: &egui::Ui,
        query: &str,
        items: &[StudioGuiWindowCommandPaletteItemModel],
    ) -> Option<f32> {
        let mut contents = DefaultHasher::new();
        query.hash(&mut contents);
        items.len().hash(&mut contents);
        for item in items {
            item.command_id.hash(&mut contents);
            item.label.hash(&mut contents);
            item.detail.hash(&mut contents);
            item.menu_path_text.hash(&mut contents);
        }
        let contents = contents.finish();
        let geometry = PaletteRowGeometry {
            width: ui.available_width().round(),
            pixels_per_point: ui.ctx().pixels_per_point(),
            button_height: ui.spacing().interact_size.y,
            small_text_height: ui.text_style_height(&egui::TextStyle::Small),
            item_spacing: ui.spacing().item_spacing.y,
        };

        let contents_changed = self.contents != Some(contents);
        if contents_changed {
            self.contents = Some(contents);
            self.header_height = 0.0;
            self.anchor = None;
            self.reveal_selection();
        } else if self.geometry != Some(geometry) && !self.reveal_selection {
            self.restore_anchor = self.anchor;
        }
        if contents_changed || self.geometry != Some(geometry) {
            self.geometry = Some(geometry);
            self.heights.clear();
            self.heights.resize(items.len(), ESTIMATED_ROW_HEIGHT);
        }
        if ui.input(|input| input.smooth_scroll_delta.y != 0.0) {
            self.restore_anchor = None;
            self.reveal_selection = false;
        }

        self.offsets.clear();
        self.offsets.push(0.0);
        let mut offset = 0.0;
        for height in &self.heights {
            offset += height;
            self.offsets.push(offset);
        }

        if let Some(anchor) = self.restore_anchor {
            let inset = anchor.inset.min(self.heights[anchor.row] - 1.0);
            Some(self.header_height + self.offsets[anchor.row] + inset)
        } else {
            contents_changed.then_some(0.0)
        }
    }

    pub(super) fn visible_range(&self, top: f32, bottom: f32) -> Range<usize> {
        let count = self.heights.len();
        if count == 0 {
            return 0..0;
        }
        let start = self
            .offsets
            .partition_point(|offset| *offset <= top - OVERSCAN)
            .saturating_sub(1)
            .min(count - 1);
        let end = self
            .offsets
            .partition_point(|offset| *offset < bottom + OVERSCAN)
            .clamp(start + 1, count);
        start..end
    }

    pub(super) fn offset(&self, row: usize) -> f32 {
        self.offsets[row]
    }

    pub(super) fn measure(&mut self, row: usize, height: f32) -> bool {
        let height = height.max(1.0);
        if (self.heights[row] - height).abs() < MEASUREMENT_TOLERANCE {
            return false;
        }
        self.heights[row] = height;
        true
    }

    pub(super) fn finish(
        &mut self,
        header_height: f32,
        anchor: Option<PaletteScrollAnchor>,
        first_changed_row: Option<usize>,
        selection_visible: bool,
    ) -> bool {
        let header_moved = (self.header_height - header_height).abs() >= MEASUREMENT_TOLERANCE;
        self.header_height = header_height;
        if let Some(anchor) = anchor {
            self.anchor = Some(anchor);
        }
        if selection_visible {
            self.reveal_selection = false;
        }
        let needs_restore = self.restore_anchor.is_some_and(|anchor| {
            header_moved || first_changed_row.is_some_and(|row| row <= anchor.row)
        });
        if !needs_restore {
            self.restore_anchor = None;
        }
        needs_restore
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_palette_limits_layout_and_restores_the_visible_row_after_reflow() {
        let ctx = egui::Context::default();
        let mut rows = CommandPaletteRows::default();
        let items: Vec<_> = (0..7_186)
            .map(|index| StudioGuiWindowCommandPaletteItemModel {
                command_id: format!("command.{index}"),
                enabled: true,
                label: "Command".to_owned(),
                detail: "Detail".to_owned(),
                menu_path_text: "Menu".to_owned(),
                hover_text: String::new(),
            })
            .collect();
        let anchor = PaletteScrollAnchor {
            row: 59,
            inset: 20.0,
        };
        let mut frame = |width, check: &mut dyn FnMut(&egui::Ui, &mut CommandPaletteRows)| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 860.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| check(ui, &mut rows));
            });
        };

        frame(560.0, &mut |ui, rows| {
            assert_eq!(rows.begin(ui, "", &items), Some(0.0));
            assert_eq!(rows.visible_range(0.0, 320.0), 0..7);
            let end = rows.offset(items.len());
            assert_eq!(rows.visible_range(end - 320.0, end).end, items.len());
            assert!(!rows.finish(48.0, Some(anchor), None, true));
        });

        frame(360.0, &mut |ui, rows| {
            let target = rows.begin(ui, "", &items).unwrap();
            assert_eq!(target, 48.0 + rows.offset(anchor.row) + anchor.inset);
            assert!(rows.measure(anchor.row - 1, 90.0));
            assert!(rows.finish(72.0, Some(anchor), Some(anchor.row - 1), false));
        });
        frame(360.0, &mut |ui, rows| {
            let target = rows.begin(ui, "", &items).unwrap();
            assert_eq!(target, 72.0 + rows.offset(anchor.row) + anchor.inset);
            assert_eq!(rows.offset(anchor.row), 59.0 * ESTIMATED_ROW_HEIGHT + 30.0);
            assert!(!rows.finish(72.0, Some(anchor), None, false));
            assert_eq!(rows.begin(ui, "command.0", &items[..1]), Some(0.0));
            assert_eq!(rows.visible_range(0.0, 320.0), 0..1);
            assert!(rows.selection_needs_reveal());
        });
    }
}
