//! The patterns saved in the library, and importing `.pat` files into it.
//!
//! Nothing here touches egui or the pipe, so the rules can be tested alone.

use crate::catalog::{DrawingCatalog, TILE_SEARCH_LIMIT, editable_tile, within};
use crate::session::{
    UNIT_COMMENT, is_autocad_name, pat_text_for_def, pat_text_for_described_tile, pat_text_for_tile,
};
use crate::tile_text::read_tile;
use hatch_manager_protocol::{ImportItem, LibraryPattern, RawLine, RawSample, Refused, scaled_def};
use spatial_hatch_kit::model::catalog::{FillPatternDefData, ImportChoice, PatternCatalog};
use spatial_hatch_kit::model::editor::{
    DEFAULT_CHORD_TOLERANCE_MM, ParsedPattern, PatternTile, TileElement, parse_pat_text,
    to_fill_pattern_def,
};
use spatial_hatch_kit::model::fill::FillPatternDef;
use std::collections::HashMap;
use std::time::Instant;

/// The longest name AutoCAD takes.
const MAX_NAME: usize = 31;

/// One pattern in the library, ready to show: its lines in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedPattern {
    pub name: String,
    /// The file's exact text, which a replacement must name.
    pub text: String,
    pub def: FillPatternDef,
    pub tile: SavedTile,
}

/// The drawn tile of a saved pattern. Finding it can take a while, so that waits until the
/// pattern is opened.
#[derive(Debug, Clone, PartialEq)]
pub enum SavedTile {
    NotLookedFor,
    /// The pattern cannot be edited in place, or the search took too long.
    None,
    Found(PatternTile),
}

impl SavedTile {
    pub fn found(&self) -> Option<&PatternTile> {
        match self {
            SavedTile::Found(tile) => Some(tile),
            _ => None,
        }
    }
}

/// A pattern file's lines as if a hatch had them, unscaled and not turned, in drawing units.
///
/// An Apply sends the lines its draft came from, so that a hatch that still has them, as after
/// an Undo in AutoCAD, can be changed without a slide. The file may be newer by then.
pub fn sample_of(text: &str, mm_per_unit: f64) -> Option<RawSample> {
    let def = scaled_def(&library_def(text, mm_per_unit)?, 1.0 / mm_per_unit);
    Some(RawSample {
        scale: 1.0,
        angle_deg: 0.0,
        lines: def
            .lines
            .iter()
            .map(|line| RawLine {
                angle_deg: line.angle.to_degrees(),
                base: [line.origin.x(), line.origin.y()],
                offset: [line.offset.x(), line.offset.y()],
                dashes: line.dash_lengths.clone(),
            })
            .collect(),
    })
}

/// The lines of a pattern file in millimetres. AutoCAD reads the numbers in a file as drawing
/// units, so that is what they are when the file does not name a unit.
pub fn library_def(text: &str, mm_per_unit: f64) -> Option<FillPatternDef> {
    let pattern = parse_pat_text(text).patterns.into_iter().next()?;
    let mm = file_unit_mm(text, pattern.unit).unwrap_or(mm_per_unit);
    Some(scaled_def(&pattern.def, mm))
}

/// Millimetres in one unit of the file, when the file says so.
pub fn file_unit_mm(
    text: &str,
    unit: Option<spatial_hatch_kit::model::PatternUnit>,
) -> Option<f64> {
    match unit {
        Some(unit) => Some(unit_mm(unit)),
        None => comment_unit_mm(text),
    }
}

/// The size of the file's unit from our own comment, for a unit that `;%UNITS` has no word for.
fn comment_unit_mm(text: &str) -> Option<f64> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix(UNIT_COMMENT)?.parse().ok())
        .filter(|mm: &f64| mm.is_finite() && *mm > 0.0)
}

/// Feet, survey feet, yards, centimetres, decimetres, and metres. Up to version 0.4.0 a file in
/// one of these said so above its header, and that line does not reach an import. What was drawn
/// is in millimetres, so it tells which of them the lines are in.
const OTHER_UNITS_MM: [f64; 6] = [304.8, 1200.0 / 3937.0 * 1000.0, 914.4, 10.0, 100.0, 1000.0];

/// The tile a file keeps of what was drawn, when it still gives exactly the file's own lines.
/// Those are what AutoCAD draws, and someone may have changed them since.
pub fn kept_tile(text: &str, mm_per_unit: f64) -> Option<PatternTile> {
    let (tile, tolerance) = read_tile(text)?;
    // The editor opens every tile with this tolerance. With another one, its circles would come
    // out as other lines at the next Apply, and hatches would change that nobody edited.
    if tolerance != DEFAULT_CHORD_TOLERANCE_MM {
        return None;
    }
    let pattern = parse_pat_text(text).patterns.into_iter().next()?;
    let mm = file_unit_mm(text, pattern.unit).unwrap_or(mm_per_unit);
    let again = pat_text_for_tile(&pattern.name, &tile, tolerance, mm).ok()?;
    let again = parse_pat_text(&again).patterns.into_iter().next()?;
    const LAST_DECIMAL: f64 = 2e-6;
    let same = same_lines(&pattern.def, &again.def, LAST_DECIMAL)
        || curves_once_did_not_repeat(&scaled_def(&pattern.def, mm), &tile);
    same.then_some(tile)
}

/// The tile an imported file keeps of what was drawn, when it still gives the file's lines.
/// `comments` are the ones the file has for this pattern, and `def` its lines in millimetres.
fn imported_tile(comments: &str, def: &FillPatternDef) -> Option<PatternTile> {
    let (tile, tolerance) = read_tile(comments)?;
    // As in `kept_tile`: the editor opens every tile with this tolerance.
    let same = tolerance == DEFAULT_CHORD_TOLERANCE_MM
        && (same_lines(
            def,
            &to_fill_pattern_def(&tile, tolerance),
            FOUR_DECIMALS_OF_AN_INCH,
        ) || curves_once_did_not_repeat(def, &tile));
    same.then_some(tile)
}

/// Export shortens numbers down to four decimals so that a line fits: of an inch, that is
/// 0.0013 mm.
const FOUR_DECIMALS_OF_AN_INCH: f64 = 2e-3;

/// Whether `def`, in millimetres, is `tile` as version 0.2.0 wrote it. It cut splines and
/// sketches into plain straight pieces, most of which never repeat. The drawn tile is right,
/// and the next Apply writes good lines. So the tile is written once more with those pieces as
/// lines, and every number must match, as ever.
fn curves_once_did_not_repeat(def: &FillPatternDef, tile: &PatternTile) -> bool {
    let mut pieces = PatternTile::new_rectangular(tile.width, tile.height);
    let mut curves = false;
    for element in tile.elements() {
        let added = match element {
            TileElement::Spline { .. } | TileElement::Sketch { .. } => {
                curves = true;
                element
                    .stroke_points(DEFAULT_CHORD_TOLERANCE_MM)
                    .windows(2)
                    .filter(|ends| ends[0] != ends[1])
                    .all(|ends| {
                        let (p0, p1) = (ends[0], ends[1]);
                        pieces.try_add(TileElement::Line { p0, p1 }).is_ok()
                    })
            }
            _ => pieces.try_add(element.clone()).is_ok(),
        };
        if !added {
            return false;
        }
    }
    let old = to_fill_pattern_def(&pieces, DEFAULT_CHORD_TOLERANCE_MM);
    curves && same_lines(def, &old, FOUR_DECIMALS_OF_AN_INCH)
}

/// Whether two definitions have the same numbers. Lengths may differ by `length`, and angles by
/// the last decimals of a file.
fn same_lines(a: &FillPatternDef, b: &FillPatternDef, length: f64) -> bool {
    let close = |a: f64, b: f64| (a - b).abs() <= length;
    a.lines.len() == b.lines.len()
        && a.lines.iter().zip(&b.lines).all(|(a, b)| {
            (a.angle - b.angle).abs() <= 2e-6
                && close(a.origin.x(), b.origin.x())
                && close(a.origin.y(), b.origin.y())
                && close(a.offset.x(), b.offset.x())
                && close(a.offset.y(), b.offset.y())
                && a.dash_lengths.len() == b.dash_lengths.len()
                && a.dash_lengths
                    .iter()
                    .zip(&b.dash_lengths)
                    .all(|(a, b)| close(*a, *b))
        })
}

fn unit_mm(unit: spatial_hatch_kit::model::PatternUnit) -> f64 {
    match unit {
        spatial_hatch_kit::model::PatternUnit::Inches => 25.4,
        spatial_hatch_kit::model::PatternUnit::Millimeters => 1.0,
    }
}

/// Reads the library's patterns, and remembers the tiles it has found: most files stay the same
/// from one look to the next.
#[derive(Debug, Default)]
pub struct LibraryReader {
    done: HashMap<String, (f64, Option<SavedPattern>)>,
}

impl LibraryReader {
    /// The patterns that can be read, in the order given. `mm_per_unit` is the drawing's unit.
    pub fn read(&mut self, patterns: Vec<LibraryPattern>, mm_per_unit: f64) -> Vec<SavedPattern> {
        let mut now = HashMap::new();
        let mut out = Vec::new();
        for LibraryPattern { name, pat_text } in patterns {
            let known = self
                .done
                .remove(&name)
                .filter(|(mm, saved)| {
                    *mm == mm_per_unit && saved.as_ref().is_some_and(|s| s.text == pat_text)
                })
                .map(|(_, saved)| saved);
            let saved = known.unwrap_or_else(|| {
                Some(SavedPattern {
                    name: name.clone(),
                    def: library_def(&pat_text, mm_per_unit)?,
                    text: pat_text,
                    tile: SavedTile::NotLookedFor,
                })
            });
            out.extend(saved.clone());
            now.insert(name, (mm_per_unit, saved));
        }
        self.done = now;
        out
    }

    /// Looks for the tile of one pattern that was read before, and answers with the pattern.
    pub fn find_tile(&mut self, name: &str) -> Option<SavedPattern> {
        let (mm_per_unit, saved) = self.done.get_mut(name)?;
        let saved = saved.as_mut()?;
        if saved.tile == SavedTile::NotLookedFor {
            // As it was drawn, if the file still says so. Else worked out from the lines.
            let (text, mm) = (saved.text.clone(), *mm_per_unit);
            let tile = within(TILE_SEARCH_LIMIT, move || kept_tile(&text, mm))
                .or_else(|| editable_tile(&saved.def));
            saved.tile = tile.map_or(SavedTile::None, SavedTile::Found);
        }
        Some(saved.clone())
    }
}

/// `wanted` as a name AutoCAD takes: other characters become `_`, and a long name is cut.
pub fn as_autocad_name(wanted: &str) -> String {
    let mut name: String = wanted
        .trim()
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() => c,
            '-' | '_' | '$' => c,
            _ => '_',
        })
        .collect();
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        name.insert(0, 'P');
    }
    name.truncate(MAX_NAME);
    name
}

/// `name`, or the first of `name-2`, `name-3`... that is not taken.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    (2..)
        .map(|n| {
            let end = format!("-{n}");
            let start = &name[..name.len().min(MAX_NAME - end.len())];
            format!("{start}{end}")
        })
        .find(|candidate| !taken(candidate))
        .expect("an unused numbered name always exists")
}

/// A free name for a copy of `original`, that AutoCAD takes.
pub fn copy_name(original: &str, taken: impl Fn(&str) -> bool) -> String {
    const END: &str = "-copy";
    let mut start = as_autocad_name(original);
    start.truncate(MAX_NAME - END.len());
    free_name(&format!("{start}{END}"), taken)
}

/// What an import has to do.
#[derive(Debug, Default, PartialEq)]
pub struct ImportPlan {
    /// Patterns to save in the library.
    pub save: Vec<ImportItem>,
    /// Patterns that replace one the drawing uses, as `(name, text)`: these change its hatches.
    pub replace: Vec<(String, String)>,
    pub report: ImportReport,
}

/// Works out an import. `items` is what the kit read from the file, with what to do about a
/// name that is taken. The kit has turned a file in inches into millimetres already. A pattern
/// without a unit still has the file's own numbers, which AutoCAD reads as drawing units.
/// `comments` are the ones the file has for its patterns, by name: they may keep what was drawn.
pub fn plan_import(
    items: Vec<(ParsedPattern, ImportChoice)>,
    catalog: &DrawingCatalog,
    library: &[SavedPattern],
    comments: &[(String, String)],
    mm_per_unit: f64,
) -> ImportPlan {
    let mut plan = ImportPlan::default();
    let mut used: Vec<String> = Vec::new();
    // For the whole import: a file can hold any number of patterns, and comments of any size.
    let give_up = Instant::now() + TILE_SEARCH_LIMIT;
    for (pattern, choice) in items {
        if choice == ImportChoice::Skip {
            continue;
        }
        let wanted = as_autocad_name(&pattern.name);
        // The kit asked about saved patterns only, so one that is in the drawing alone is never
        // replaced: the new one takes another name.
        let existing = catalog.find(&wanted).map(|entry| entry.name.clone());
        let again = used.iter().any(|name| name.eq_ignore_ascii_case(&wanted));
        let name = match (&existing, choice) {
            (Some(existing), ImportChoice::Replace) if !again => existing.clone(),
            _ => free_name(&wanted, |candidate| {
                catalog.is_taken(candidate)
                    || used.iter().any(|name| name.eq_ignore_ascii_case(candidate))
            }),
        };
        debug_assert!(is_autocad_name(&name));
        let description = Some(pattern.description.as_str()).filter(|text| !text.is_empty());
        let left = give_up.saturating_duration_since(Instant::now());
        let own: Vec<String> = comments
            .iter()
            .filter(|(name, _)| *name == pattern.name)
            .map(|(_, comments)| comments.clone())
            .collect();
        // How many millimetres the file's numbers are, the likeliest first.
        let said = own.iter().find_map(|c| comment_unit_mm(c));
        let sizes = match (pattern.unit, said) {
            (Some(_), _) => vec![1.0],
            (None, Some(mm)) => vec![mm],
            (None, None) => [mm_per_unit].into_iter().chain(OTHER_UNITS_MM).collect(),
        };
        let mut def = scaled_def(&pattern.def, sizes[0]);
        let drawn = (!own.is_empty() && !left.is_zero())
            .then(|| {
                let lines = pattern.def.clone();
                within(left, move || {
                    sizes.iter().find_map(|mm| {
                        let def = scaled_def(&lines, *mm);
                        let tile = own.iter().find_map(|c| imported_tile(c, &def))?;
                        Some((tile, def))
                    })
                })
            })
            .flatten()
            .and_then(|(tile, lines)| {
                def = lines;
                let tolerance = DEFAULT_CHORD_TOLERANCE_MM;
                pat_text_for_described_tile(&name, description, &tile, tolerance, mm_per_unit).ok()
            });
        let text = match drawn.map_or_else(
            || pat_text_for_def(&name, description, &def, mm_per_unit),
            Ok,
        ) {
            Ok(text) => text,
            Err(reason) => {
                plan.report.refused.push(Refused {
                    name: pattern.name,
                    reason,
                });
                continue;
            }
        };
        used.push(name.clone());
        if name != pattern.name {
            plan.report.renamed.push((pattern.name, name.clone()));
        }
        let replaces = existing.is_some_and(|existing| existing == name);
        if replaces && !catalog.is_library_only(&name) {
            plan.replace.push((name, text));
        } else {
            let expected_library_text = library
                .iter()
                .find(|saved| replaces && saved.name.eq_ignore_ascii_case(&name))
                .map(|saved| saved.text.clone());
            plan.save.push(ImportItem {
                name,
                pat_text: text,
                expected_library_text,
            });
        }
    }
    plan.report.waiting = plan.replace.len() + usize::from(!plan.save.is_empty());
    plan
}

/// The person's own copy of one of the drawing's patterns, to save in the library. Its name is
/// free in the library and in the drawing, so that a later Apply of the copy cannot change the
/// drawing's hatches. Fails when AutoCAD could not read the pattern from a file.
pub fn plan_copy(
    original: &FillPatternDefData,
    catalog: &DrawingCatalog,
    mm_per_unit: f64,
) -> Result<ImportItem, String> {
    let name = copy_name(&original.name, |candidate| catalog.is_taken(candidate));
    Ok(ImportItem {
        pat_text: pat_text_for_def(&name, None, &original.def, mm_per_unit)?,
        name,
        expected_library_text: None,
    })
}

/// What has come of an import so far. It can take several requests.
#[derive(Debug, Default, PartialEq)]
pub struct ImportReport {
    /// Requests still without an answer.
    pub waiting: usize,
    pub saved: Vec<String>,
    /// Replaced patterns, with how many hatches took the new one.
    pub replaced: Vec<(String, u32)>,
    pub refused: Vec<Refused>,
    /// Names AutoCAD would not take, or that were taken: `(in the file, in the library)`.
    pub renamed: Vec<(String, String)>,
}

impl ImportReport {
    /// What to tell the user once every answer is in: `Ok` when all of it worked.
    pub fn notice(&self) -> Option<Result<String, String>> {
        if self.waiting > 0 {
            return None;
        }
        let mut text = match self.saved.len() + self.replaced.len() {
            0 => "Nothing was imported.".to_owned(),
            1 => "Imported 1 pattern.".to_owned(),
            n => format!("Imported {n} patterns."),
        };
        for (name, hatches) in &self.replaced {
            let plural = if *hatches == 1 { "" } else { "es" };
            text += &format!(" {name}: changed {hatches} hatch{plural}.");
        }
        let renamed: Vec<String> = self
            .renamed
            .iter()
            .filter(|(_, to)| {
                self.saved.contains(to) || self.replaced.iter().any(|(name, _)| name == to)
            })
            .map(|(from, to)| format!("{from} is now {to}"))
            .collect();
        if !renamed.is_empty() {
            text += &format!(" Renamed: {}.", renamed.join(", "));
        }
        for Refused { name, reason } in &self.refused {
            text += &format!(" Left out {name}: {}.", reason.trim_end_matches('.'));
        }
        Some(if self.refused.is_empty() {
            Ok(text)
        } else {
            Err(text)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hatch_manager_protocol::{PatternKind, PatternUse};

    fn saved(name: &str, text: &str, mm_per_unit: f64) -> SavedPattern {
        let pattern = LibraryPattern {
            name: name.into(),
            pat_text: text.into(),
        };
        LibraryReader::default()
            .read(vec![pattern], mm_per_unit)
            .remove(0)
    }

    /// A drawing that uses BRICK, and a library that also has PLANK.
    fn catalog() -> (DrawingCatalog, Vec<SavedPattern>) {
        let mut catalog = DrawingCatalog::from_listing(&[PatternUse {
            name: "BRICK".into(),
            count: 2,
            kind: PatternKind::CustomDefined,
            solid: false,
        }]);
        let library = vec![
            saved("BRICK", "*BRICK\n0,0,0,0,2\n", 25.4),
            saved("PLANK", "*PLANK\n0,0,0,0,6\n", 25.4),
        ];
        catalog.set_library(&library);
        (catalog, library)
    }

    /// As the kit hands a file over.
    fn items(text: &str, choice: ImportChoice) -> Vec<(ParsedPattern, ImportChoice)> {
        parse_pat_text(text)
            .patterns
            .into_iter()
            .map(|pattern| (pattern, choice))
            .collect()
    }

    fn numbers(text: &str) -> Vec<f64> {
        text.lines()
            .find(|line| !line.starts_with(['*', ';']))
            .unwrap()
            .split(',')
            .map(|field| field.trim().parse().unwrap())
            .collect()
    }

    /// The kit reads every shipped pattern, and its lines cover every piece of the tile it was
    /// drawn from, checked near both ends and in the middle. That nothing more is drawn is
    /// checked where the library is made (library/source).
    #[test]
    fn the_shipped_library_covers_every_piece_it_was_drawn_from() {
        use spatial_hatch_kit::model::coordinate::Coordinate;
        use spatial_hatch_kit::model::editor::pattern_contains_point;
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../library");
        let book = std::fs::read_to_string(format!("{root}/library.json")).unwrap();
        let book: serde_json::Value = serde_json::from_str(&book).unwrap();
        let patterns = book["patterns"].as_array().unwrap();
        let files = std::fs::read_dir(format!("{root}/patterns")).unwrap();
        assert_eq!(patterns.len(), files.count());
        for pattern in patterns {
            let name = pattern["name"].as_str().unwrap();
            let text = std::fs::read_to_string(format!("{root}/patterns/{name}.pat")).unwrap();
            let def = library_def(&text, 1.0).unwrap();
            assert_eq!(def.lines.len(), pattern["lines"].as_array().unwrap().len());
            let (sin, cos) = pattern["turn"].as_f64().unwrap().to_radians().sin_cos();
            for piece in pattern["tile"].as_array().unwrap() {
                for part in [0.02, 0.5, 0.98] {
                    let at = |axis: usize| {
                        let end = |i: usize| piece[i][axis].as_f64().unwrap() * 25.4;
                        end(0) + (end(1) - end(0)) * part
                    };
                    let (x, y) = (at(0), at(1));
                    let point = Coordinate::new(x * cos - y * sin, x * sin + y * cos);
                    assert!(pattern_contains_point(&def, point, 0.01), "{name} {piece}");
                }
            }
        }
    }

    #[test]
    fn a_saved_circle_opens_as_a_circle() {
        use spatial_hatch_kit::model::Coordinate;
        use spatial_hatch_kit::model::editor::TileElement;
        let mut tile = PatternTile::new_square(100.0);
        tile.try_add(TileElement::Arc {
            center: Coordinate::new(50.0, 50.0),
            radius: 20.0,
            start_angle: 0.0,
            end_angle: std::f64::consts::TAU,
        })
        .unwrap();
        let opened = |tolerance: f64| {
            let text = pat_text_for_tile("ROUND", &tile, tolerance, 25.4).unwrap();
            let mut reader = LibraryReader::default();
            let pattern = LibraryPattern {
                name: "ROUND".into(),
                pat_text: text,
            };
            let listed = reader.read(vec![pattern], 25.4).remove(0);
            assert_eq!(
                listed.tile,
                SavedTile::NotLookedFor,
                "listing does not wait for it"
            );
            reader.find_tile("ROUND").unwrap()
        };
        let saved = opened(DEFAULT_CHORD_TOLERANCE_MM);
        assert_eq!(saved.tile.found().unwrap().elements().len(), 1);
        // Applied again without a change, it is the same file.
        let again = saved.tile.found().unwrap();
        let again = pat_text_for_tile("ROUND", again, DEFAULT_CHORD_TOLERANCE_MM, 25.4);
        assert_eq!(again.unwrap(), saved.text);
        // Drawn coarser than the editor would draw it: its lines count, not its circle.
        let coarse = opened(1.0);
        assert!(coarse.tile.found().is_none_or(|t| t.elements().len() > 1));
    }

    /// Two straight lines and a spline between them, word for word as version 0.2.0 saved them.
    const SPLINE_FROM_0_2_0: &str = "\
;%UNITS=INCH
*OLD,Edited with HatchManager
0.000000000000, 0.000000000000, 1.181102362000, 0.000000000000, 5.000000000000
52.3737664,1.5748031,2.3622047,3.0525393,-3.9600510,0.0512625,-5000000.0000000
43.8945433,1.6060993,2.4028051,3.6030857,-3.4666660,0.0479113,-5000000.0000000
34.7135786,1.6406250,2.4360236,4.1100455,-2.8473717,0.0453692,-5000000.0000000
24.9864332,1.6779189,2.4618602,4.5320392,-2.1120182,0.0436898,-5000000.0000000
14.9578787,1.7175197,2.4803150,4.8305792,-1.2905443,0.0428999,-5000000.0000000
4.9253495,1.7589659,2.4913878,4.9815370,-0.4292886,0.0429891,-5000000.0000000
-4.8219707,1.8017963,2.4950787,4.9823035,0.4202998,0.0439085,-5000000.0000000
-14.0596869,1.8455493,2.4913878,4.8502159,1.2146628,0.0455799,-5000000.0000000
90.000000000000, 0.787401574800, 0.000000000000, 0.000000000000, -5.000000000000
;%TILE 1 127 127 0.05
;%LINE 0 30 127 30
;%SPLINE 40 60 42 63 45 64 48 63
;%LINE 20 0 20 127
;%END 3 16
";

    #[test]
    fn a_spline_from_before_curves_repeated_still_opens() {
        let kept = |text: &str| {
            let (tile, _) = read_tile(text).unwrap();
            let old = curves_once_did_not_repeat(&library_def(text, 25.4).unwrap(), &tile);
            assert!(!old || kept_tile(text, 25.4).is_some());
            old
        };
        assert!(kept(SPLINE_FROM_0_2_0));
        for (what, from, to) in [
            (
                "a straight line was moved",
                "1.181102362000",
                "1.281102362000",
            ),
            (
                "a piece was moved",
                "1.6060993,2.4028051",
                "1.6060993,2.5028051",
            ),
            ("a piece was made longer", "0.0479113", "0.1479113"),
            (
                "a gap was changed",
                "0.0479113,-5000000.0000000",
                "0.0479113,-5.0000000",
            ),
            (
                "a dash was added",
                "0.0479113,-5000000.0000000",
                "0.0479113,-1,1,-5000000.0000000",
            ),
            (
                "rows were moved",
                "3.6030857,-3.4666660",
                "3.6030857,-2.4666660",
            ),
            (
                "a piece was left out",
                "43.8945433,1.6060993,2.4028051,3.6030857,-3.4666660,0.0479113,-5000000.0000000\n",
                "",
            ),
            (
                "a line was added",
                "90.000000000000, 0.7",
                "0,0,2,0,5\n90.000000000000, 0.7",
            ),
            (
                "a line was left out",
                "90.000000000000, 0.787401574800, 0.000000000000, 0.000000000000, -5.000000000000\n",
                "",
            ),
        ] {
            assert!(SPLINE_FROM_0_2_0.contains(from), "{what}");
            assert!(!kept(&SPLINE_FROM_0_2_0.replacen(from, to, 1)), "{what}");
        }
    }

    /// The kit's own export, with our comments, and the kit's own reading of that file.
    #[test]
    fn a_circle_survives_export_and_import() {
        use spatial_hatch_kit::model::Coordinate;
        use spatial_hatch_kit::model::editor::{
            TileElement, parse_pat_comments, pat_text_with_comments,
        };
        use spatial_hatch_kit::model::units::PatternUnit;
        use spatial_hatch_kit::ui::editor::pattern_tile_pat_text_for;
        let mut tile = PatternTile::new_rectangular(203.2, 101.6);
        for (x, y, radius) in [(50.0, 50.0, 20.0), (133.3, 41.7, 17.77)] {
            tile.try_add(TileElement::Arc {
                center: Coordinate::new(x, y),
                radius,
                start_angle: 0.0,
                end_angle: std::f64::consts::TAU,
            })
            .unwrap();
        }
        let kept = crate::tile_text::tile_comments(&tile, DEFAULT_CHORD_TOLERANCE_MM).unwrap();
        for (unit, mm) in [(PatternUnit::Inches, 25.4), (PatternUnit::Millimeters, 1.0)] {
            let file = pattern_tile_pat_text_for(
                &tile,
                "ROUND",
                DEFAULT_CHORD_TOLERANCE_MM,
                "My circles",
                unit,
            );
            let file = pat_text_with_comments(&file, &kept);
            let import = |file: &str, drawing: f64| {
                let comments: Vec<_> = parse_pat_comments(file)
                    .into_iter()
                    .map(|(name, lines)| (name, lines.join("\n")))
                    .collect();
                let mut items = items(file, ImportChoice::KeepBoth);
                // The kit hands lines over in millimetres.
                items[0].0.def = scaled_def(&items[0].0.def, mm);
                let catalog = DrawingCatalog::default();
                let mut plan = plan_import(items, &catalog, &[], &comments, drawing);
                plan.save.remove(0).pat_text
            };
            for drawing in [25.4, 1.0] {
                let text = import(&file, drawing);
                assert!(text.contains("*ROUND,My circles"), "{text}");
                let opened = kept_tile(&text, drawing).expect("the drawn tile");
                assert_eq!(opened.elements().len(), 2, "{unit:?} in {drawing}");
                // Lines that someone changed in the file count, and the circles do not.
                let first = file
                    .lines()
                    .find(|l| l.starts_with(|c: char| c.is_ascii_digit()));
                let edited = import(&file.replacen(first.unwrap(), "0,0,0,0,50", 1), drawing);
                assert_eq!(kept_tile(&edited, drawing), None);
            }
        }
    }

    /// Our own file from a drawing in feet, imported into one in inches. Up to 0.4.0 the unit
    /// stood above the header, and a copy of a library pattern had no tile.
    #[test]
    fn a_file_in_feet_keeps_its_size() {
        use spatial_hatch_kit::model::Coordinate;
        use spatial_hatch_kit::model::editor::{TileElement, parse_pat_comments};
        let mut tile = PatternTile::new_square(304.8);
        tile.try_add(TileElement::Line {
            p0: Coordinate::new(0.0, 100.0),
            p1: Coordinate::new(304.8, 100.0),
        })
        .unwrap();
        let import = |file: &str| {
            let comments: Vec<_> = parse_pat_comments(file)
                .into_iter()
                .map(|(name, lines)| (name, lines.join("\n")))
                .collect();
            let items = items(file, ImportChoice::KeepBoth);
            let catalog = DrawingCatalog::default();
            let mut plan = plan_import(items, &catalog, &[], &comments, 25.4);
            let text = plan.save.remove(0).pat_text;
            library_def(&text, 25.4).unwrap().lines[0].offset.y()
        };
        let unit_line = ";%MM_PER_UNIT=304.8\n";
        let new = pat_text_for_tile("STEEL", &tile, DEFAULT_CHORD_TOLERANCE_MM, 304.8).unwrap();
        assert!(
            new.starts_with("*STEEL") && new.contains(unit_line),
            "{new}"
        );
        let old = format!("{unit_line}{}", new.replace(unit_line, ""));
        let no_tile = format!("{unit_line}*STEEL\n0,0,0,0,1\n");
        for file in [&new, &old, &no_tile] {
            assert!((import(file) - 304.8).abs() < 1e-3, "{file}");
        }
        // A file that says nothing at all is in the drawing's own unit, as in AutoCAD.
        assert!((import("*A\n0,0,0,0,1\n") - 25.4).abs() < 1e-9);
    }

    #[test]
    fn a_saved_pattern_is_its_own_sample_in_drawing_units() {
        for (text, mm_per_unit) in [
            ("*STEEL\n45, .5,.25, .1,.125, .25,-.125\n", 25.4),
            // A file in inches, in a drawing in millimetres.
            (
                ";%UNITS=INCH\n*STEEL\n45, .5,.25, .1,.125, .25,-.125\n",
                1.0,
            ),
        ] {
            let sample = sample_of(text, mm_per_unit).unwrap();
            assert_eq!((sample.scale, sample.angle_deg), (1.0, 0.0));
            // Read back as a hatch's lines are, it is the same pattern.
            let defs = hatch_manager_protocol::PatternDefinitions {
                name: "STEEL".into(),
                samples: vec![sample],
            };
            let (read, _) = hatch_manager_protocol::merged_definition(&defs, mm_per_unit);
            let file = library_def(text, mm_per_unit).unwrap();
            let (a, b) = (&read.lines[0], &file.lines[0]);
            let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} is not {b}");
            close(a.angle, b.angle);
            close(a.origin.x(), b.origin.x());
            close(a.origin.y(), b.origin.y());
            close(a.offset.x(), b.offset.x());
            close(a.offset.y(), b.offset.y());
            assert_eq!(a.dash_lengths.len(), 2);
            close(a.dash_lengths[0], b.dash_lengths[0]);
        }
    }

    #[test]
    fn a_copy_of_the_drawings_pattern_gets_a_name_that_is_free_everywhere() {
        let (mut catalog, mut library) = catalog();
        catalog.entries[0].def = library[1].def.clone();
        let copy =
            |catalog: &DrawingCatalog| plan_copy(&catalog.entries[0], catalog, 25.4).unwrap();
        let first = copy(&catalog);
        assert_eq!(first.name, "BRICK-copy");
        assert_eq!(first.expected_library_text, None, "it replaces nothing");
        // It draws the same lines, 6 inches apart.
        let read = saved(&first.name, &first.pat_text, 25.4);
        assert!((read.def.lines[0].offset.y() - 152.4).abs() < 1e-6);
        library.push(read);
        catalog.set_library(&library);
        assert_eq!(copy(&catalog).name, "BRICK-copy-2");
        // A long name is cut, and one with other characters is made to fit.
        catalog.entries[0].name = "A VERY LONG NAME, FROM ANOTHER OFFICE".into();
        let long = copy(&catalog).name;
        assert!(is_autocad_name(&long) && long.ends_with("-copy"), "{long}");
    }

    #[test]
    fn an_import_never_replaces_a_pattern_that_only_the_drawing_has() {
        let (mut catalog, _) = catalog();
        catalog.set_library(&[]);
        let plan = plan_import(
            items("*BRICK\n0,0,0,0,3\n", ImportChoice::KeepBoth),
            &catalog,
            &[],
            &[],
            25.4,
        );
        assert!(plan.replace.is_empty());
        assert_eq!(plan.save[0].name, "BRICK-2");
    }

    #[test]
    fn a_file_without_a_unit_is_in_drawing_units_as_autocad_reads_it() {
        for mm_per_unit in [25.4, 1.0, 304.8] {
            let (catalog, library) = catalog();
            let file = "*STEEL, Mild steel\n45, 0.5,0, 0,.125, .25,-.125\n";
            let plan = plan_import(
                items(file, ImportChoice::KeepBoth),
                &catalog,
                &library,
                &[],
                mm_per_unit,
            );
            let item = &plan.save[0];
            assert_eq!(item.name, "STEEL");
            assert!(
                item.pat_text.contains("*STEEL,Mild steel"),
                "{}",
                item.pat_text
            );
            let written = numbers(&item.pat_text);
            for (got, want) in written
                .iter()
                .zip([45.0, 0.5, 0.0, 0.0, 0.125, 0.25, -0.125])
            {
                assert!((got - want).abs() < 1e-7, "{mm_per_unit}: {written:?}");
            }
            // And the window shows it at that size.
            let shown = saved("STEEL", &item.pat_text, mm_per_unit);
            let spacing = shown.def.lines[0]
                .offset
                .x()
                .hypot(shown.def.lines[0].offset.y());
            assert!((spacing - 0.125 * mm_per_unit).abs() < 1e-6);
        }
    }

    #[test]
    fn names_autocad_cannot_use_are_changed_and_told() {
        let (catalog, library) = catalog();
        let long = "A".repeat(40);
        let file = format!(
            "*My Tile, x\n0,0,0,0,1\n*my tile\n0,0,0,0,2\n*{long}\n0,0,0,0,3\n*brick\n0,0,0,0,4\n*plank\n0,0,0,0,5\n"
        );
        let plan = plan_import(
            items(&file, ImportChoice::KeepBoth),
            &catalog,
            &library,
            &[],
            25.4,
        );
        let names: Vec<&str> = plan.save.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(
            names,
            ["My_Tile", "my_tile-2", &long[..31], "brick-2", "plank-2"]
        );
        assert!(names.iter().all(|name| is_autocad_name(name)));
        assert!(
            plan.save
                .iter()
                .all(|item| item.expected_library_text.is_none())
        );
        assert_eq!(plan.report.waiting, 1);
        assert_eq!(
            free_name(&long[..31], |name| name.len() == 31 && !name.ends_with('3')),
            format!("{}-3", "A".repeat(29))
        );
    }

    #[test]
    fn replacing_changes_the_hatches_only_when_the_drawing_uses_the_pattern() {
        let (catalog, library) = catalog();
        let plan = plan_import(
            items(
                "*brick\n0,0,0,0,4\n*PLANK\n0,0,0,0,5\n",
                ImportChoice::Replace,
            ),
            &catalog,
            &library,
            &[],
            25.4,
        );
        assert_eq!(plan.replace[0].0, "BRICK");
        assert_eq!(plan.save[0].name, "PLANK");
        assert_eq!(
            plan.save[0].expected_library_text.as_deref(),
            Some("*PLANK\n0,0,0,0,6\n")
        );
        assert_eq!(plan.report.waiting, 2);

        let skipped = plan_import(
            items("*brick\n0,0,0,0,4\n", ImportChoice::Skip),
            &catalog,
            &library,
            &[],
            25.4,
        );
        assert_eq!(skipped, ImportPlan::default());
    }

    #[test]
    fn a_pattern_autocad_cannot_read_is_left_out_and_the_rest_is_kept() {
        let (catalog, library) = catalog();
        let plan = plan_import(
            items(
                "*MANY\n0,0,0,0,1,1,-1,1,-1,1,-1,1,-1\n*GOOD\n0,0,0,0,1\n",
                ImportChoice::KeepBoth,
            ),
            &catalog,
            &library,
            &[],
            25.4,
        );
        assert_eq!(plan.save.len(), 1);
        assert_eq!(plan.report.refused[0].name, "MANY");
    }

    #[test]
    fn the_report_waits_for_every_answer() {
        let mut report = ImportReport {
            waiting: 1,
            renamed: vec![
                ("My Tile".into(), "My_Tile".into()),
                ("x y".into(), "x_y".into()),
            ],
            ..Default::default()
        };
        assert_eq!(report.notice(), None);
        report.waiting = 0;
        report.saved = vec!["My_Tile".into()];
        report.replaced = vec![("BRICK".into(), 9)];
        assert_eq!(
            report.notice(),
            Some(Ok(
                "Imported 2 patterns. BRICK: changed 9 hatches. Renamed: My Tile is now My_Tile."
                    .into()
            ))
        );
        report.refused = vec![Refused {
            name: "ANSI31".into(),
            reason: "It is built in.".into(),
        }];
        let Some(Err(text)) = report.notice() else {
            panic!("a pattern was left out")
        };
        assert!(text.ends_with("Left out ANSI31: It is built in."), "{text}");
        assert_eq!(
            ImportReport::default().notice(),
            Some(Ok("Nothing was imported.".into()))
        );
    }

    #[test]
    fn the_reader_follows_the_unit_and_a_changed_file() {
        let mut reader = LibraryReader::default();
        let file = |text: &str| {
            vec![LibraryPattern {
                name: "A".into(),
                pat_text: text.into(),
            }]
        };
        let step = |saved: &[SavedPattern]| saved[0].def.lines[0].offset.y();
        assert_eq!(step(&reader.read(file("*A\n0,0,0,0,2\n"), 1.0)), 2.0);
        assert_eq!(step(&reader.read(file("*A\n0,0,0,0,2\n"), 25.4)), 50.8);
        assert_eq!(step(&reader.read(file("*A\n0,0,0,0,3\n"), 1.0)), 3.0);
        // A file that names its unit keeps its size in every drawing.
        let inches = ";%UNITS=INCH\n*A\n0,0,0,0,2\n";
        assert_eq!(step(&reader.read(file(inches), 1.0)), 50.8);
        let feet = format!("{UNIT_COMMENT}304.8\n*A\n0,0,0,0,2\n");
        assert_eq!(step(&reader.read(file(&feet), 1.0)), 609.6);
        assert!(reader.read(file("no pattern"), 1.0).is_empty());
    }

    #[test]
    fn a_tile_is_looked_for_once_and_only_when_asked() {
        let mut reader = LibraryReader::default();
        let file = || {
            vec![LibraryPattern {
                name: "A".into(),
                pat_text: "*A\n0,0,0,0,20\n90,0,0,0,30\n".into(),
            }]
        };
        assert_eq!(reader.read(file(), 1.0)[0].tile, SavedTile::NotLookedFor);
        assert!(
            reader
                .find_tile("A")
                .is_some_and(|saved| saved.tile.found().is_some())
        );
        assert!(reader.read(file(), 1.0)[0].tile.found().is_some());
        assert_eq!(reader.find_tile("B"), None);
    }
}
