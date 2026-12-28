//! HatchManager's side of the shared hatch list and editor.
//!
//! The kit draws the list and the editor; this file answers the few questions only
//! HatchManager can answer: the drawing's unit, the palette, and which patterns can be
//! deleted.

use crate::catalog::DrawingCatalog;
use crate::libraries::{BUILT_IN, own_folder};
use crate::library::as_autocad_name;
use crate::session::{NAME_RULE_NOTICE, is_autocad_name};
use crate::tile_text::tile_comments;
use hatch_manager_protocol::{CursorLook, DrawingUnit, SelectionLook};
use spatial_hatch_kit::model::catalog::PatternCatalog;
use spatial_hatch_kit::model::editor::{PatternTile, TileUnitPreference};
use spatial_hatch_kit::model::line_pattern::LinePattern;
use spatial_hatch_kit::model::units::PatternUnit;
use spatial_hatch_kit::ui::{HatchHost, HatchTheme, HeadingItem, ListHeading, MenuRequest};
use spatial_ui_kit::command_status_panel::{AnnunciatorStyle, Glyph, annunciator_response_styled};
use std::cell::RefCell;
use std::path::Path;

/// The description written into every `.pat` text HatchManager applies.
pub const PAT_DESCRIPTION: &str = "Edited with HatchManager";

/// Shown with the question about a name that is taken, when the drawing uses that pattern.
pub const REPLACE_NOTE: &str = "Replace also changes the hatches in this drawing that use it. Undo in AutoCAD brings them back.";

/// Shown in place of a DWG export, which this version does not do yet.
pub const EXPORT_NOTICE: &str = "Hatch Manager cannot export DWG samples yet.";

/// What this window adds to the menus of the list's headings.
pub const ADD_LIBRARY: u32 = 1;
pub const OPEN_FOLDER: u32 = 2;
pub const CHANGE_FOLDER: u32 = 3;

/// The kit's pattern unit for a drawing's unit.
pub fn pattern_unit(unit: DrawingUnit) -> PatternUnit {
    match unit {
        DrawingUnit::Inches => PatternUnit::Inches,
        DrawingUnit::Millimeters => PatternUnit::Millimeters,
    }
}

/// The unit the editor shows tile sizes in: inches for an inch drawing, centimetres
/// for a millimetre drawing (gap G2 in the spec).
pub fn tile_unit(unit: DrawingUnit) -> TileUnitPreference {
    match unit {
        DrawingUnit::Inches => TileUnitPreference::Inches,
        DrawingUnit::Millimeters => TileUnitPreference::Centimeters,
    }
}

/// The four snap buttons in the kit's order, with their hover text. The kit supplies
/// the last one's.
const SNAP_BUTTONS: [(&str, Option<&str>); 4] = [
    ("SNAP", Some("Grid snap: round points to the grid")),
    (
        "OSNAP",
        Some("Object snap: snap to ends, centers, and tile edges"),
    ),
    ("ORTHO", Some("Ortho: keep lines horizontal or vertical")),
    ("POLAR", None),
];

/// The picture on snap button `index`, in a unit square.
fn snap_picture(index: usize) -> Vec<Glyph> {
    match index {
        // A grid of nine dots.
        0 => (0..9)
            .map(|i| Glyph::Dot(0.2 + 0.3 * (i % 3) as f32, 0.2 + 0.3 * (i / 3) as f32))
            .collect(),
        1 => vec![
            Glyph::Seg(0.15, 0.15, 0.85, 0.15),
            Glyph::Seg(0.85, 0.15, 0.85, 0.85),
            Glyph::Seg(0.85, 0.85, 0.15, 0.85),
            Glyph::Seg(0.15, 0.85, 0.15, 0.15),
            Glyph::Dot(0.5, 0.5),
        ],
        // An upright on a level line.
        2 => vec![
            Glyph::Seg(0.5, 0.1, 0.5, 0.85),
            Glyph::Seg(0.1, 0.85, 0.9, 0.85),
        ],
        _ => vec![
            Glyph::Seg(0.1, 0.85, 0.9, 0.85),
            Glyph::Seg(0.1, 0.85, 0.75, 0.2),
            Glyph::Arc(0.1, 0.85, 0.5, -45.0, 0.0),
        ],
    }
}

/// The host the kit's editor and list draw with, for one drawing.
pub struct HmHost<'a> {
    pub unit: DrawingUnit,
    pub visuals_dark: bool,
    /// AutoCAD's model space background. Patterns are drawn on the same color.
    pub background: Option<[u8; 3]>,
    /// AutoCAD's own cursor. Without it, the window draws the one AutoCAD starts out with.
    pub cursor: Option<&'a CursorLook>,
    /// AutoCAD's selection rectangle colors and fill strength.
    pub selection: Option<&'a SelectionLook>,
    pub catalog: &'a DrawingCatalog,
    /// The comments of the files being imported, by pattern name. The kit hands them over
    /// before the import itself.
    pub imported_comments: &'a RefCell<Vec<(String, String)>>,
    /// A right-click menu to show when this frame is done.
    pub menu: &'a RefCell<Option<MenuRequest>>,
    /// Renames a saved pattern, and answers when it is done: the old name, then the new one.
    pub rename: &'a dyn Fn(&str, &str) -> Result<(), String>,
}

impl HmHost<'_> {
    fn selection_colors(&self) -> [(egui::Color32, egui::Color32); 2] {
        let colors = [
            self.selection
                .and_then(SelectionLook::window_rgb)
                .unwrap_or([0, 127, 255]),
            self.selection
                .and_then(SelectionLook::crossing_rgb)
                .unwrap_or([0, 255, 63]),
        ];
        let opacity = self.selection.map_or(25, |look| look.opacity).clamp(0, 100);
        let alpha = ((opacity * 255 + 50) / 100) as u8;
        colors.map(|[r, g, b]| {
            (
                egui::Color32::from_rgb(r, g, b),
                egui::Color32::from_rgba_unmultiplied(r, g, b, alpha),
            )
        })
    }

    /// The first `N` snap buttons, and which were clicked.
    fn snap_buttons<const N: usize>(
        &self,
        ui: &mut egui::Ui,
        states: [bool; N],
        polar_tip: &str,
    ) -> [bool; N] {
        let v = ui.visuals();
        // Amber, as in Spatial Drawing Board's Pattern Editor. A light window takes the
        // accent of its own colors, as Spatial Drawing Board does.
        let accent = if self.visuals_dark {
            egui::Color32::from_rgb(255, 178, 82)
        } else {
            v.hyperlink_color
        };
        let style = if self.visuals_dark {
            AnnunciatorStyle::cockpit()
        } else {
            AnnunciatorStyle {
                background: v.widgets.inactive.bg_fill,
                foreground: v.widgets.inactive.fg_stroke.color,
                border: v.widgets.noninteractive.bg_stroke.color,
                border_hovered: v.widgets.hovered.fg_stroke.color,
                backlit: false,
            }
        };
        let mut clicked = [false; N];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, (label, tip)) in SNAP_BUTTONS.into_iter().take(N).enumerate() {
                clicked[i] = annunciator_response_styled(
                    ui,
                    label,
                    &snap_picture(i),
                    states[i],
                    accent,
                    tip.unwrap_or(polar_tip),
                    egui::vec2(48.0, 28.0),
                    style,
                )
                .clicked();
            }
        });
        clicked
    }
}

impl HatchHost for HmHost<'_> {
    fn theme(&self) -> HatchTheme {
        let visuals = if self.visuals_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        let mut theme = HatchTheme::from_visuals(&visuals);
        if let Some([r, g, b]) = self.background {
            theme.surface = egui::Color32::from_rgb(r, g, b);
        }
        theme
    }

    fn line_patterns(&self) -> &[LinePattern] {
        // HatchManager has no line-type library, so line families draw as solid lines.
        &[]
    }

    fn pattern_unit(&self) -> PatternUnit {
        pattern_unit(self.unit)
    }

    fn pat_description(&self) -> &str {
        PAT_DESCRIPTION
    }

    /// The kit's shared picture buttons, in place of its plain words.
    fn drawing_assist_caps(
        &self,
        ui: &mut egui::Ui,
        states: [bool; 4],
        polar_tip: &str,
    ) -> [bool; 4] {
        self.snap_buttons(ui, states, polar_tip)
    }

    /// The crosshair and the pickbox, as this person has them in AutoCAD.
    fn cursor_look(&self) -> Option<spatial_hatch_kit::ui::CursorLook> {
        // CURSORSIZE and PICKBOX as AutoCAD starts out.
        let (size, pick_box) = self.cursor.map_or((5, 3), |c| (c.size, c.pick_box));
        let color = match self.cursor.and_then(CursorLook::rgb) {
            Some([r, g, b]) => egui::Color32::from_rgb(r, g, b),
            None => egui::Color32::WHITE,
        };
        // About what AutoCAD 2027 shows on black. How it mixes them is not documented.
        let [x, y] = if self.cursor.is_some_and(|c| c.tint) {
            [[255, 127, 127], [127, 255, 127]].map(|[r, g, b]| egui::Color32::from_rgb(r, g, b))
        } else {
            [color; 2]
        };
        Some(spatial_hatch_kit::ui::CursorLook {
            size_percent: size.clamp(1, 100) as f32,
            pick_box: pick_box.clamp(0, 50) as f32,
            x,
            y,
            // AutoCAD tints the lines only.
            pick_box_color: color,
        })
    }

    /// AutoCAD's window and crossing rectangle colors and fill strength.
    fn selection_box_colors(&self, _: &egui::Ui) -> [(egui::Color32, egui::Color32); 2] {
        self.selection_colors()
    }

    /// One distance for every gap, from the window's edges to the drawing.
    fn even_margins(&self) -> bool {
        true
    }

    /// On a black background the preview and the drawing would have no edges.
    fn pane_borders(&self) -> bool {
        true
    }

    /// Plain messages go between the zoom hint and Close, and one with buttons under Hatch
    /// Angles. Nothing covers the drawing.
    fn footer_messages(&self) -> bool {
        true
    }

    /// What was drawn, so that the file opens again as it was drawn and not as short lines.
    fn pat_comments(&self, tile: &PatternTile, chord_tolerance_mm: f64) -> Option<String> {
        tile_comments(tile, chord_tolerance_mm)
    }

    fn pat_comments_read(&self, name: &str, comments: &[String]) {
        let read = (name.to_owned(), comments.join("\n"));
        self.imported_comments.borrow_mut().push(read);
    }

    /// Replacing a pattern that the drawing uses is an Apply.
    fn replace_note(&self, name: &str) -> Option<String> {
        let name = as_autocad_name(name);
        let changes =
            self.catalog.find(&name).is_some() && self.catalog.in_drawing(&name).is_some();
        changes.then(|| REPLACE_NOTE.to_owned())
    }

    /// Hatch Angles: a red line is adjusted after it is drawn, with a note beside it.
    fn hatch_angles(&self) -> bool {
        true
    }

    fn snap_caps(&self, ui: &mut egui::Ui, states: [bool; 3]) -> [bool; 3] {
        self.snap_buttons(ui, states, "")
    }

    /// A line snapped to a circle's center keeps that end exact, and its free start gives
    /// way, so that a hatch can repeat it.
    fn free_line_start_moves(&self) -> bool {
        true
    }

    /// Only a saved pattern that no hatch in this drawing uses can be deleted.
    fn delete_blocker(&self, name: &str) -> Option<String> {
        (!self.catalog.is_library_only(name)).then(|| {
            format!(
                "{name} cannot be deleted, because hatches in this drawing use it. Give them another pattern first."
            )
        })
    }

    /// The menu Windows draws, as in AutoCAD.
    fn show_pattern_menu(&self, request: &MenuRequest) -> bool {
        self.menu.replace(Some(request.clone()));
        true
    }

    fn heading_hint(&self, heading: &ListHeading) -> Option<String> {
        let hint = |text: &str, folder: &Path| format!("{text}\n{}", folder.display());
        Some(match heading {
            ListHeading::MyPatterns => {
                let text = "Patterns you saved, in your user profile.";
                own_folder().map_or(text.to_owned(), |folder| hint(text, &folder))
            }
            ListHeading::ThisDrawing => "Hatch patterns used in this drawing.".to_owned(),
            ListHeading::Library(id) => match &self.catalog.a_library(id)?.folder {
                Some(folder) => hint("Patterns in a folder you added.", folder),
                None => "Patterns that come with Hatch Manager.".to_owned(),
            },
            _ => return None,
        })
    }

    fn heading_menu(&self, heading: &ListHeading) -> Vec<HeadingItem> {
        let item = |id, label: &str| HeadingItem {
            id,
            label: label.to_owned(),
            enabled: true,
        };
        let open = item(OPEN_FOLDER, "Open Folder");
        let add = item(ADD_LIBRARY, "Add Library...");
        match heading {
            ListHeading::MyPatterns => vec![open],
            ListHeading::Library(id) if id == BUILT_IN => vec![add],
            ListHeading::Library(_) => {
                vec![add, open, item(CHANGE_FOLDER, "Change Folder...")]
            }
            _ => vec![],
        }
    }

    fn my_patterns_folder_item(&self) -> Option<u32> {
        Some(OPEN_FOLDER)
    }

    /// As in File Explorer.
    fn can_rename_pattern(&self, name: &str) -> bool {
        self.catalog.find(name).is_some()
    }

    /// The name is checked here first, where the reason is at hand. AutoCAD's side checks what
    /// only it can know.
    fn rename_pattern(&self, old: &str, new: &str) -> Result<(), String> {
        if !is_autocad_name(new) {
            return Err(NAME_RULE_NOTICE.to_owned());
        }
        if !old.eq_ignore_ascii_case(new) {
            if self.catalog.is_reserved(new) {
                return Err(format!(
                    "{new} is a built-in AutoCAD pattern. Pick another name."
                ));
            }
            if self.catalog.find(new).is_some() {
                return Err(format!("You already have a pattern called {new}."));
            }
        }
        (self.rename)(old, new)
    }

    fn delete_question(&self, name: &str) -> String {
        format!(
            "Delete {name} from your saved patterns? No hatch changes. Undo does not bring it back, but a copy of its file is kept in the backups folder."
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryReader;
    use hatch_manager_protocol::{LibraryPattern, PatternKind, PatternUse};

    #[test]
    fn patterns_are_drawn_on_autocads_background() {
        let catalog = DrawingCatalog::default();
        let surface = |background| {
            HmHost {
                unit: DrawingUnit::Inches,
                visuals_dark: true,
                background,
                cursor: None,
                selection: None,
                catalog: &catalog,
                imported_comments: &Default::default(),
                menu: &Default::default(),
                rename: &|_, _| Ok(()),
            }
            .theme()
            .surface
        };
        assert_eq!(
            surface(Some([0x21, 0x28, 0x30])),
            egui::Color32::from_rgb(0x21, 0x28, 0x30)
        );
        assert_eq!(surface(Some([0; 3])), egui::Color32::BLACK);
        assert_eq!(surface(Some([255; 3])), egui::Color32::WHITE);
        assert_ne!(surface(None), egui::Color32::WHITE);
    }

    #[test]
    fn replace_says_when_it_changes_the_drawing() {
        let mut catalog =
            DrawingCatalog::from_listing(&["MY_BRICK", "STEEL"].map(|name| PatternUse {
                name: name.into(),
                count: 2,
                kind: PatternKind::CustomDefined,
                solid: false,
            }));
        let library = ["MY_BRICK", "PLANK"].map(|name| LibraryPattern {
            name: name.into(),
            pat_text: format!("*{name}\n0,0,0,0,2\n"),
        });
        catalog.set_library(&LibraryReader::default().read(library.to_vec(), 25.4));
        let host = HmHost {
            unit: DrawingUnit::Inches,
            visuals_dark: true,
            background: None,
            cursor: None,
            selection: None,
            catalog: &catalog,
            imported_comments: &Default::default(),
            menu: &Default::default(),
            rename: &|_, _| Ok(()),
        };
        // The drawing has it, and My Patterns does not: the import takes another name.
        assert_eq!(host.replace_note("STEEL"), None);
        // As the file spells it, before AutoCAD's rule for names.
        assert!(host.replace_note("My brick").is_some());
        assert_eq!(host.replace_note("PLANK"), None);
    }

    #[test]
    fn the_cursor_is_the_one_from_autocad() {
        let catalog = DrawingCatalog::default();
        let look = |cursor: Option<&CursorLook>| {
            let host = HmHost {
                unit: DrawingUnit::Inches,
                visuals_dark: true,
                background: None,
                cursor,
                selection: None,
                catalog: &catalog,
                imported_comments: &Default::default(),
                menu: &Default::default(),
                rename: &|_, _| Ok(()),
            };
            host.cursor_look().unwrap()
        };
        let mut mine = CursorLook {
            size: 24,
            pick_box: 5,
            color: Some("#7FFFBF".into()),
            tint: false,
        };
        let shown = look(Some(&mine));
        assert_eq!((shown.size_percent, shown.pick_box), (24.0, 5.0));
        assert_eq!(shown.x, egui::Color32::from_rgb(0x7F, 0xFF, 0xBF));
        assert_eq!(shown.x, shown.y);
        mine.tint = true;
        let tinted = look(Some(&mine));
        assert!(tinted.x.r() > tinted.x.g() && tinted.y.g() > tinted.y.r());
        assert_eq!(tinted.pick_box_color, shown.x, "the box keeps its color");
        // Not known, or no number that AutoCAD would take.
        assert_eq!((look(None).size_percent, look(None).pick_box), (5.0, 3.0));
        mine.size = 4000;
        mine.pick_box = -1;
        assert_eq!(
            (look(Some(&mine)).size_percent, look(Some(&mine)).pick_box),
            (100.0, 0.0)
        );
    }

    #[test]
    fn selection_box_colors_follow_autocad_and_use_defaults_when_missing() {
        let catalog = DrawingCatalog::default();
        let colors = |selection| {
            let host = HmHost {
                unit: DrawingUnit::Inches,
                visuals_dark: true,
                background: None,
                cursor: None,
                selection,
                catalog: &catalog,
                imported_comments: &Default::default(),
                menu: &Default::default(),
                rename: &|_, _| Ok(()),
            };
            host.selection_colors()
        };
        let defaults = colors(None);
        assert_eq!(defaults[0].0, egui::Color32::from_rgb(0, 127, 255));
        assert_eq!(defaults[1].0, egui::Color32::from_rgb(0, 255, 63));
        assert_eq!(defaults[0].1.a(), 64);
        let look = SelectionLook {
            window: Some("#112233".into()),
            crossing: Some("#445566".into()),
            opacity: 0,
        };
        let shown = colors(Some(&look));
        assert_eq!(shown[0].0, egui::Color32::from_rgb(0x11, 0x22, 0x33));
        assert_eq!(shown[1].0, egui::Color32::from_rgb(0x44, 0x55, 0x66));
        assert_eq!(shown[0].1.a(), 0);
        let partial = SelectionLook {
            window: None,
            crossing: Some("#010203".into()),
            opacity: 200,
        };
        let shown = colors(Some(&partial));
        assert_eq!(shown[0].0, defaults[0].0);
        assert_eq!(shown[1].0, egui::Color32::from_rgb(1, 2, 3));
        assert_eq!(shown[0].1.a(), 255);
    }

    #[test]
    fn only_a_saved_pattern_the_drawing_does_not_use_can_be_deleted() {
        let mut catalog = DrawingCatalog::from_listing(&[PatternUse {
            name: "BRICK".into(),
            count: 2,
            kind: PatternKind::CustomDefined,
            solid: false,
        }]);
        let library = ["BRICK", "PLANK"].map(|name| LibraryPattern {
            name: name.into(),
            pat_text: format!("*{name}\n0,0,0,0,2\n"),
        });
        catalog.set_library(&LibraryReader::default().read(library.to_vec(), 25.4));
        let host = HmHost {
            unit: DrawingUnit::Inches,
            visuals_dark: true,
            background: None,
            cursor: None,
            selection: None,
            catalog: &catalog,
            imported_comments: &Default::default(),
            menu: &Default::default(),
            rename: &|_, _| Ok(()),
        };
        assert!(host.delete_blocker("brick").unwrap().contains("use it"));
        assert_eq!(host.delete_blocker("plank"), None);
        assert!(host.delete_question("PLANK").contains("Undo does not"));
    }
}
