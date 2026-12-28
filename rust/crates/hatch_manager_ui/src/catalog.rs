//! The pattern list for the drawing AutoCAD has active.
//!
//! Entries come from the drawing's pattern listing. Their lines arrive later, one
//! pattern at a time, when the window asks for that pattern's definition (ADR 0015).
//! Until then an entry has empty lines, which the kit's thumbnail painter draws as
//! nothing.
//!
//! The drawing's patterns and the saved ones are two lists. The drawing's are to look at, and
//! to copy. Only the saved ones open in the editor.

use crate::library::{SavedPattern, as_autocad_name, copy_name, free_name};
use hatch_manager_protocol::{
    PatternDefinitions, PatternKind, PatternUse, RawSample, merged_definition,
};
use spatial_hatch_kit::model::catalog::{
    FillPatternDefData, LibraryFolder, LibrarySection, PatternCatalog,
};
use spatial_hatch_kit::model::editor::{PatternTile, tile_from_fill_pattern_def_with_notes};
use spatial_hatch_kit::model::fill::FillPatternDef;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

/// How long to look for a pattern's tile. Most take a few milliseconds. With some very fine
/// patterns the search never seemed to end (AutoCAD's own acad.pat read as millimetres,
/// December 23, 2026), and the requests to AutoCAD wait behind it.
pub const TILE_SEARCH_LIMIT: Duration = Duration::from_secs(4);

/// The editable tile for `def` when it converts exactly, with no import notes. `None`
/// for an approximated or impossible conversion, and for a definition with no lines:
/// an empty pattern must not open in place on a blank tile. `None` too when the search
/// takes too long.
pub fn editable_tile(def: &FillPatternDef) -> Option<PatternTile> {
    if def.lines.is_empty() {
        return None;
    }
    let def = def.clone();
    within(
        TILE_SEARCH_LIMIT,
        move || match tile_from_fill_pattern_def_with_notes(&def) {
            Ok((tile, notes)) if notes.is_empty() => Some(tile),
            _ => None,
        },
    )
}

/// `search` on a thread of its own, for as long as `limit`. A search that takes longer goes on
/// by itself, and its answer is not used: the kit has no way to stop one.
pub fn within<T: Send + 'static>(
    limit: Duration,
    search: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        let _ = tx.send(search());
    });
    rx.recv_timeout(limit).ok().flatten()
}

/// A pattern definition converted to millimetres.
pub struct PreparedDef {
    pub name: String,
    pub def: FillPatternDef,
    pub disagree: bool,
    /// The sample `def` came from, exactly as the plug-in sent it.
    pub sample: Option<RawSample>,
}

/// Converts one AutoCAD definition for the catalog. The first sample is the one shown.
/// `mm_per_unit` is the size of one drawing unit.
pub fn prepare_definition(defs: &PatternDefinitions, mm_per_unit: f64) -> PreparedDef {
    let (def, disagree) = merged_definition(defs, mm_per_unit);
    PreparedDef {
        name: defs.name.clone(),
        def,
        disagree,
        sample: defs.samples.first().cloned(),
    }
}

/// The warning shown when a pattern's hatches disagree about its lines.
pub fn disagreement_warning(name: &str) -> String {
    format!("{name}: hatches in this drawing store different versions; showing the first.")
}

/// One library, as the list shows it.
#[derive(Debug, Clone, Default)]
pub struct Library {
    pub id: String,
    pub heading: String,
    /// `None` while there is nothing to show. Then `message` says why.
    pub root: Option<Arc<LibraryFolder>>,
    pub message: Option<String>,
    /// Where an added library is. `None` for the built-in one.
    pub folder: Option<PathBuf>,
}

impl Library {
    fn section(&self) -> LibrarySection<'_> {
        let added = self.folder.is_some();
        LibrarySection {
            id: self.id.clone(),
            heading: &self.heading,
            root: self.root.as_deref(),
            message: self.message.as_deref(),
            can_copy_into: added && self.root.is_some(),
            can_rename: added,
            can_remove: added,
        }
    }
}

#[derive(Debug, Default)]
pub struct DrawingCatalog {
    /// The patterns the drawing's hatches use.
    pub entries: Vec<FillPatternDefData>,
    /// The saved patterns. One may be in the drawing too.
    saved: Vec<FillPatternDefData>,
    /// The libraries, in the order of the list. Every drawing shares them.
    libraries: Arc<Vec<Library>>,
    /// Built-in pattern names, stored in ASCII upper case.
    pub predefined: HashSet<String>,
    /// Warnings for patterns whose hatches disagree, keyed by the entry's name.
    pub warnings: HashMap<String, String>,
    /// The sample each loaded definition came from, keyed by the name in ASCII upper case.
    samples: HashMap<String, RawSample>,
}

impl DrawingCatalog {
    /// A catalog of the drawing's patterns, with no lines loaded yet.
    pub fn from_listing(patterns: &[PatternUse]) -> Self {
        let predefined = patterns
            .iter()
            .filter(|p| p.kind == PatternKind::Predefined)
            .map(|p| p.name.to_ascii_uppercase())
            .collect();
        let entries = patterns
            .iter()
            .map(|p| FillPatternDefData {
                name: p.name.clone(),
                def: FillPatternDef { lines: Vec::new() },
                source_tile: None,
                solid: p.solid,
                meta: Default::default(),
            })
            .collect();
        Self {
            entries,
            saved: Vec::new(),
            libraries: Default::default(),
            predefined,
            warnings: HashMap::new(),
            samples: HashMap::new(),
        }
    }

    /// Lists the saved patterns. Their lines come from their files, and nothing is asked of
    /// AutoCAD for them.
    pub fn set_library(&mut self, library: &[SavedPattern]) {
        self.saved = library
            .iter()
            .map(|saved| FillPatternDefData {
                name: saved.name.clone(),
                def: saved.def.clone(),
                source_tile: saved.tile.found().cloned(),
                solid: false,
                meta: Default::default(),
            })
            .collect();
    }

    pub fn set_libraries(&mut self, libraries: &Arc<Vec<Library>>) {
        self.libraries = Arc::clone(libraries);
    }

    pub fn a_library(&self, id: &str) -> Option<&Library> {
        self.libraries.iter().find(|library| library.id == id)
    }

    /// The drawing's own pattern called `name`.
    pub fn in_drawing(&self, name: &str) -> Option<&FillPatternDefData> {
        self.entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
    }

    /// Whether `name` is saved, and no hatch in the drawing uses it.
    pub fn is_library_only(&self, name: &str) -> bool {
        self.find(name).is_some() && self.in_drawing(name).is_none()
    }

    /// Whether a new pattern cannot be called `name`.
    pub fn is_taken(&self, name: &str) -> bool {
        self.is_reserved(name) || self.find(name).is_some() || self.in_drawing(name).is_some()
    }

    /// The sample the listed definition of `name` came from.
    pub fn sample(&self, name: &str) -> Option<&RawSample> {
        self.samples.get(&name.to_ascii_uppercase())
    }

    /// Stores a prepared definition for its entry. Returns the warning text when the
    /// drawing's hatches disagree. Solid entries have no lines, so they
    /// are left alone.
    pub fn set_prepared(&mut self, prepared: PreparedDef) -> Option<String> {
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.name.eq_ignore_ascii_case(&prepared.name))?;
        if entry.solid {
            return None;
        }
        entry.def = prepared.def;
        let key = entry.name.to_ascii_uppercase();
        match prepared.sample {
            Some(sample) => self.samples.insert(key, sample),
            None => self.samples.remove(&key),
        };
        if prepared.disagree {
            let warning = disagreement_warning(&entry.name);
            self.warnings.insert(entry.name.clone(), warning.clone());
            Some(warning)
        } else {
            self.warnings.remove(&entry.name);
            None
        }
    }

    /// Copies loaded definitions and warnings from the previous catalog for every
    /// name that `keep` accepts, so a reload does not forget what was already read.
    pub fn carry_over(&mut self, old: &DrawingCatalog, keep: impl Fn(&str) -> bool) {
        for entry in &mut self.entries {
            if !keep(&entry.name) {
                continue;
            }
            if let Some(previous) = old.in_drawing(&entry.name) {
                entry.def = previous.def.clone();
                if let Some(sample) = old.sample(&entry.name) {
                    self.samples
                        .insert(entry.name.to_ascii_uppercase(), sample.clone());
                }
            }
            if let Some(warning) = old.warnings.get(&entry.name) {
                self.warnings.insert(entry.name.clone(), warning.clone());
            }
        }
    }
}

impl PatternCatalog for DrawingCatalog {
    fn patterns(&self) -> &[FillPatternDefData] {
        &self.saved
    }

    fn drawing_patterns(&self) -> Option<&[FillPatternDefData]> {
        Some(&self.entries)
    }

    fn library_sections(&self) -> Option<Vec<LibrarySection<'_>>> {
        (!self.libraries.is_empty()).then(|| self.libraries.iter().map(Library::section).collect())
    }

    /// Built-in patterns are reserved, compared case-insensitively as AutoCAD does.
    fn is_reserved(&self, name: &str) -> bool {
        self.predefined.contains(&name.to_ascii_uppercase())
    }

    /// The names the kit gives a new pattern and a copy have spaces, which AutoCAD refuses at
    /// the first Apply.
    fn unique_name(&self, base: &str) -> String {
        free_name(&as_autocad_name(&base.replace(' ', "-")), |name| {
            self.is_taken(name)
        })
    }

    fn unique_copy_name(&self, original: &str) -> String {
        copy_name(original, |name| self.is_taken(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hatch_manager_protocol::{RawLine, RawSample};
    use spatial_hatch_kit::model::Coordinate;
    use spatial_hatch_kit::model::editor::{
        DEFAULT_CHORD_TOLERANCE_MM, TileElement, to_fill_pattern_def,
    };
    use spatial_hatch_kit::model::fill::FillPatternLine;

    fn use_of(name: &str, kind: PatternKind, solid: bool) -> PatternUse {
        PatternUse {
            name: name.into(),
            count: 1,
            kind,
            solid,
        }
    }

    #[test]
    fn drafts_get_names_that_autocad_takes() {
        let mut catalog = DrawingCatalog::default();
        assert_eq!(catalog.unique_name("New Pattern"), "New-Pattern");
        assert_eq!(catalog.unique_copy_name("ANSI31"), "ANSI31-copy");
        let used = |name| use_of(name, PatternKind::CustomDefined, false);
        catalog = DrawingCatalog::from_listing(&[used("new-pattern"), used("Oak-copy")]);
        assert_eq!(catalog.unique_name("New Pattern"), "New-Pattern-2");
        assert_eq!(catalog.unique_copy_name("Oak"), "Oak-copy-2");
        assert!(crate::session::is_autocad_name(
            &catalog.unique_copy_name(&"A".repeat(31))
        ));
    }

    #[test]
    fn catalog_reserved_is_case_insensitive() {
        let catalog = DrawingCatalog::from_listing(&[
            use_of("ANSI31", PatternKind::Predefined, false),
            use_of("STEEL", PatternKind::UserDefined, false),
        ]);
        assert!(catalog.is_reserved("ANSI31"));
        assert!(catalog.is_reserved("ansi31"));
        assert!(catalog.is_reserved("Ansi31"));
        assert!(!catalog.is_reserved("ANSI31X"));
        assert!(!catalog.is_reserved("steel"));
    }

    #[test]
    fn unloaded_entry_has_no_lines_and_paints_without_panic() {
        let catalog =
            DrawingCatalog::from_listing(&[use_of("NOT_LOADED", PatternKind::UserDefined, false)]);
        let entry = catalog.in_drawing("NOT_LOADED").unwrap();
        assert!(entry.def.lines.is_empty());

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(60.0, 40.0), egui::Sense::hover());
                spatial_hatch_kit::ui::thumbnail::paint_builtin_thumbnail(
                    ui.painter(),
                    rect,
                    entry,
                    egui::Color32::WHITE,
                );
            });
        });
        // Nothing draws this frame, so drop its font texture on purpose; egui panics otherwise.
        output.textures_delta.clear();
    }

    #[test]
    fn set_definition_loads_lines_and_flags_disagreement() {
        let mut catalog =
            DrawingCatalog::from_listing(&[use_of("STEEL", PatternKind::UserDefined, false)]);
        let line = |offset_y: f64| RawLine {
            angle_deg: 45.0,
            base: [0.0, 0.0],
            offset: [0.0, offset_y],
            dashes: vec![],
        };
        let defs = PatternDefinitions {
            name: "STEEL".into(),
            samples: vec![
                RawSample {
                    scale: 1.0,
                    angle_deg: 0.0,
                    lines: vec![line(0.125)],
                },
                RawSample {
                    scale: 1.0,
                    angle_deg: 0.0,
                    lines: vec![line(0.25)],
                },
            ],
        };
        let warning = catalog.set_prepared(prepare_definition(&defs, 25.4));
        assert_eq!(warning, Some(disagreement_warning("STEEL")));
        assert_eq!(catalog.in_drawing("STEEL").unwrap().def.lines.len(), 1);
    }

    /// The raw AutoCAD sample for a kit definition already in millimetres, with a unit
    /// scale of 1 and no angle, so the window reads it back unchanged.
    fn raw_sample_of(def: &FillPatternDef) -> RawSample {
        RawSample {
            scale: 1.0,
            angle_deg: 0.0,
            lines: def
                .lines
                .iter()
                .map(|l| RawLine {
                    angle_deg: l.angle.to_degrees(),
                    base: [l.origin.x(), l.origin.y()],
                    offset: [l.offset.x(), l.offset.y()],
                    dashes: l.dash_lengths.clone(),
                })
                .collect(),
        }
    }

    #[test]
    fn exact_custom_pattern_opens_in_place() {
        // A 10 mm tile with one horizontal line converts exactly, so the editor can
        // edit the pattern under its own name.
        let mut tile = PatternTile::new_square(10.0);
        tile.try_add(TileElement::Line {
            p0: Coordinate::new(0.0, 0.0),
            p1: Coordinate::new(10.0, 0.0),
        })
        .unwrap();
        let def = to_fill_pattern_def(&tile, DEFAULT_CHORD_TOLERANCE_MM);
        assert!(
            editable_tile(&def).is_some(),
            "an exact pattern has a tile to edit in place"
        );
    }

    #[test]
    fn empty_pattern_has_no_tile_to_edit_in_place() {
        // No samples means no lines. The kit would convert that to an empty tile, which
        // would open the editor on a blank tile instead of as a copy.
        let defs = PatternDefinitions {
            name: "EMPTY".into(),
            samples: vec![],
        };
        let prepared = prepare_definition(&defs, 1.0);
        assert!(prepared.def.lines.is_empty());
        assert!(editable_tile(&prepared.def).is_none());
    }

    #[test]
    fn approximated_custom_pattern_opens_as_a_copy() {
        // Two families with unrelated spacing and slope share no rectangular tile, so the
        // kit cannot reproduce them exactly. Either way there is no tile to edit.
        let slope = 1.0_f64;
        let def = FillPatternDef {
            lines: vec![
                FillPatternLine {
                    angle: 0.0,
                    origin: Coordinate::new(0.0, 0.0),
                    offset: Coordinate::new(0.0, 0.1),
                    dash_lengths: vec![],
                },
                FillPatternLine {
                    angle: slope,
                    origin: Coordinate::new(0.0, 0.0),
                    offset: Coordinate::new(-7.3 * slope.sin(), 7.3 * slope.cos()),
                    dash_lengths: vec![],
                },
            ],
        };
        assert!(
            !matches!(
                tile_from_fill_pattern_def_with_notes(&def),
                Ok((_, ref notes)) if notes.is_empty()
            ),
            "precondition: this definition must not convert exactly"
        );
        assert!(editable_tile(&def).is_none());
    }

    #[test]
    fn a_search_that_does_not_end_is_given_up() {
        assert_eq!(within(Duration::from_secs(5), || Some(1)), Some(1));
        let endless = || {
            thread::sleep(Duration::from_secs(60));
            Some(1)
        };
        assert_eq!(within(Duration::from_millis(50), endless), None);
    }

    #[test]
    fn the_drawings_patterns_and_the_saved_ones_are_two_lists() {
        let saved = |name: &str| SavedPattern {
            name: name.into(),
            text: String::new(),
            def: FillPatternDef { lines: Vec::new() },
            tile: crate::library::SavedTile::None,
        };
        let names = |patterns: &[FillPatternDefData]| -> Vec<String> {
            patterns.iter().map(|e| e.name.clone()).collect()
        };
        let mut catalog = DrawingCatalog::from_listing(&[
            use_of("STEEL", PatternKind::CustomDefined, false),
            use_of("ANSI31", PatternKind::Predefined, false),
        ]);
        catalog.set_library(&[saved("BRICK"), saved("steel")]);
        assert_eq!(names(catalog.patterns()), ["BRICK", "steel"]);
        assert_eq!(
            names(catalog.drawing_patterns().unwrap()),
            ["STEEL", "ANSI31"]
        );
        // Only a saved pattern opens in the editor.
        assert!(catalog.find("ANSI31").is_none());
        assert!(catalog.is_library_only("brick") && !catalog.is_library_only("STEEL"));
        for name in ["Brick", "Steel", "ansi31"] {
            assert!(catalog.is_taken(name), "{name}");
        }
        assert!(!catalog.is_taken("PLANK"));
        catalog.set_library(&[saved("PLANK")]);
        assert_eq!(names(catalog.patterns()), ["PLANK"]);
        assert!(!catalog.is_library_only("BRICK"));
    }

    /// An Apply sends the sample back, so the plug-in can tell how far each hatch was moved.
    #[test]
    fn the_sample_stays_with_its_definition() {
        let listing = [use_of("Brick", PatternKind::CustomDefined, false)];
        let mut catalog = DrawingCatalog::from_listing(&listing);
        assert_eq!(catalog.sample("BRICK"), None);
        let mut sample = raw_sample_of(&FillPatternDef { lines: Vec::new() });
        sample.scale = 2.5;
        let defs = PatternDefinitions {
            name: "BRICK".into(),
            samples: vec![
                sample.clone(),
                raw_sample_of(&FillPatternDef { lines: Vec::new() }),
            ],
        };
        catalog.set_prepared(prepare_definition(&defs, 25.4));
        assert_eq!(catalog.sample("brick"), Some(&sample));

        let mut reloaded = DrawingCatalog::from_listing(&listing);
        reloaded.carry_over(&catalog, |_| true);
        assert_eq!(reloaded.sample("Brick"), Some(&sample));
        let mut forgotten = DrawingCatalog::from_listing(&listing);
        forgotten.carry_over(&catalog, |_| false);
        assert_eq!(forgotten.sample("Brick"), None);
    }
}
