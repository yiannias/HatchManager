//! Editor events and pipe replies, as plain logic the window's UI code calls.
//!
//! Nothing here touches egui or the real pipe, so the rules can be tested alone. The
//! pipe is reached through [`Pipe`], which `PipeClient` implements and tests fake.

use crate::host::{EXPORT_NOTICE, PAT_DESCRIPTION};
use crate::tile_text::{is_tile_line, tile_comments};
use acad_bridge::PipeClient;
use hatch_manager_protocol::{RawSample, Request, Response, scaled_def};
use spatial_hatch_kit::model::acad::round_significant;
use spatial_hatch_kit::model::editor::{
    PatternTile, pattern_def_to_pat_text, to_fill_pattern_def, validate_exportable,
};
use spatial_hatch_kit::model::fill::FillPatternDef;
use spatial_hatch_kit::model::units::PatternUnit;
use spatial_hatch_kit::ui::{HatchEditorRequest, HatchEvent};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Shown when a name AutoCAD cannot use is applied. Nothing is sent.
pub const NAME_RULE_NOTICE: &str = "Pattern names for AutoCAD start with a letter or a digit, and can use letters, digits, -, _ and $ (up to 31 characters). Rename it and Apply again.";

/// Sent when the window has no drawing to apply to.
pub const NO_DRAWING_NOTICE: &str = "No drawing is open in AutoCAD.";

/// Whether `name` is a pattern name AutoCAD accepts: 1 to 31 characters of letters,
/// digits, `-`, `_` and `$`, starting with a letter or a digit.
pub fn is_autocad_name(name: &str) -> bool {
    let length = name.chars().count();
    (1..=31).contains(&length)
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '$'))
}

/// Pattern definition requests still in flight. Each request is keyed by the drawing
/// generation it was sent for, and [`reset`](Self::reset) starts a new generation. A
/// late reply for an earlier drawing therefore cannot clear a name that the current
/// drawing is still waiting for.
#[derive(Debug, Default)]
pub struct DefinitionFlights {
    generation: u64,
    /// `(generation, name)` with the name in ASCII upper case.
    pending: HashSet<(u64, String)>,
}

impl DefinitionFlights {
    /// The generation a request sent now belongs to.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Records a request for `name` in the current generation.
    pub fn start(&mut self, name: &str) {
        self.pending
            .insert((self.generation, name.to_ascii_uppercase()));
    }

    /// Clears `name` for the request that was sent in `generation`. Other generations are
    /// left alone.
    pub fn finish(&mut self, generation: u64, name: &str) {
        self.pending
            .remove(&(generation, name.to_ascii_uppercase()));
    }

    /// Whether a request for `name` in the current generation is still in flight.
    pub fn is_pending(&self, name: &str) -> bool {
        self.pending
            .contains(&(self.generation, name.to_ascii_uppercase()))
    }

    /// Forgets every pending request and starts a new generation, for a drawing switch.
    pub fn reset(&mut self) {
        self.generation += 1;
        self.pending.clear();
    }
}

/// How long the window waits before it asks again for a list it did not get.
pub const LIST_RETRY_INTERVAL: Duration = Duration::from_secs(3);

/// Shown when the list arrives after a try that failed.
pub const LIST_RECOVERED_NOTICE: &str = "The drawing's patterns are loaded.";

/// Asks again for the drawing's pattern list after a failed try, so one lost or refused
/// request does not leave the list empty until the drawing changes.
#[derive(Debug, Default)]
pub struct ListRetry {
    /// When to ask next, and whether that try should announce the gradient count.
    due: Option<(Instant, bool)>,
    failed: bool,
}

impl ListRetry {
    /// Records a failed try, and returns what to tell the user.
    pub fn on_failed(&mut self, now: Instant, announce: bool, reason: &str) -> String {
        self.due = Some((now + LIST_RETRY_INTERVAL, announce));
        self.failed = true;
        format!(
            "The drawing's patterns could not be read, so this list may be out of date. {reason} Trying again."
        )
    }

    /// The `announce` of the try to send now, once per failure.
    pub fn take_due(&mut self, now: Instant) -> Option<bool> {
        let (at, announce) = self.due?;
        (now >= at).then(|| {
            self.due = None;
            announce
        })
    }

    /// Whether a try is still to come.
    pub fn is_waiting(&self) -> bool {
        self.due.is_some()
    }

    /// Records that the list arrived. True when the user was told it had failed.
    pub fn on_loaded(&mut self) -> bool {
        self.due = None;
        std::mem::take(&mut self.failed)
    }

    /// Forgets everything, for a drawing switch.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The file the editor's draft was made from, held from the moment the editor opened.
///
/// The file can change while the draft is open. The draft still sits where the first one put it,
/// so those are the lines an Apply must send. The text is kept, and not its lines: a draft can
/// stay open while the drawing changes, and the next one may have other units.
///
/// It also knows which saved pattern the editor shows, so that a Delete can close it.
#[derive(Debug, Default)]
pub struct DraftSource {
    text: Option<(String, String)>,
    shown: Option<String>,
}

impl DraftSource {
    /// The editor opened on `request`, and `text` is the file its pattern was read from. A copy
    /// is a new pattern, so it has no source.
    pub fn on_open(&mut self, request: &HatchEditorRequest, text: Option<&str>) {
        self.shown = request.editing.clone().filter(|_| !request.copy);
        self.text = match (&request.editing, text) {
            (Some(name), Some(text)) if !request.copy => Some((name.clone(), text.to_owned())),
            _ => None,
        };
    }

    /// An Apply saved the open draft as `name`, in a file with this `text`. A new pattern had no
    /// source, and has this one from now on: hatches made with it start from its lines.
    pub fn on_saved(&mut self, name: &str, text: &str) {
        self.shown = Some(name.to_owned());
        if self.text_of(name).is_none() {
            self.text = Some((name.to_owned(), text.to_owned()));
        }
    }

    /// The saved pattern `old` is called `new` now, with the same lines.
    pub fn on_renamed(&mut self, old: &str, new: &str) {
        let source = self.text.as_mut().map(|(name, _)| name);
        for name in source.into_iter().chain(self.shown.as_mut()) {
            if name.eq_ignore_ascii_case(old) {
                *name = new.to_owned();
            }
        }
    }

    /// Whether the editor shows the saved pattern `name`.
    pub fn is_showing(&self, name: &str) -> bool {
        self.shown
            .as_deref()
            .is_some_and(|shown| shown.eq_ignore_ascii_case(name))
    }

    /// The lines to send with an Apply under `name`, for a drawing with this unit.
    pub fn for_apply(&self, name: &str, mm_per_unit: f64) -> Option<RawSample> {
        crate::library::sample_of(self.text_of(name)?, mm_per_unit)
    }

    fn text_of(&self, name: &str) -> Option<&str> {
        self.text
            .as_ref()
            .filter(|(source, _)| source.eq_ignore_ascii_case(name))
            .map(|(_, text)| text.as_str())
    }
}

/// AutoCAD's longest line in a `.pat` file, in characters.
const MAX_PAT_LINE: usize = 80;
/// The most dash lengths AutoCAD reads on one `.pat` line.
const MAX_PAT_DASHES: usize = 6;
/// Decimals the kit writes, and the fewest this window will cut a long line down to.
const PAT_DECIMALS: usize = 6;
const MIN_PAT_DECIMALS: usize = 4;
/// Decimals enough for any size. A line the kit wrote with these or more is left as it is.
const FULL_DECIMALS: usize = 8;
/// Starts the comment that records a unit `;%UNITS` has no word for. AutoCAD ignores
/// comments, and the kit's reader skips a directive it does not know.
pub const UNIT_COMMENT: &str = ";%MM_PER_UNIT=";

/// The `.pat` text for one tile, written in the drawing's unit. `mm_per_unit` is the size
/// of one drawing unit.
///
/// `pattern_def_to_pat_text` does not convert, so the tile is converted from its
/// millimetres first. The values are written once, in that unit, and rounded to 10
/// significant digits so float noise does not reach the file. Fails when AutoCAD could
/// not read the result.
pub fn pat_text_for_tile(
    name: &str,
    tile: &PatternTile,
    chord_tolerance_mm: f64,
    mm_per_unit: f64,
) -> Result<String, String> {
    pat_text_for_described_tile(name, None, tile, chord_tolerance_mm, mm_per_unit)
}

/// [`pat_text_for_tile`], with a description of the pattern's own.
pub fn pat_text_for_described_tile(
    name: &str,
    description: Option<&str>,
    tile: &PatternTile,
    chord_tolerance_mm: f64,
    mm_per_unit: f64,
) -> Result<String, String> {
    // The kit still writes such a line, but only as stray dashes, and the saved pattern can
    // then not be opened for editing again (seen in AutoCAD on December 23, 2026).
    match validate_exportable(tile, tile.width, tile.height).len() {
        0 => {}
        1 => return Err(RED_LINE_NOTICE.to_owned()),
        n => return Err(red_lines_notice(n)),
    }
    // As the kit writes it. Files of older versions are compared with this text, number by
    // number, to know that they still show what was drawn.
    let mut text = pat_text(
        name,
        description,
        &to_fill_pattern_def(tile, chord_tolerance_mm),
        mm_per_unit,
        |text, _| text,
    )?;
    // What was drawn, for opening it again. AutoCAD and the hatch do without.
    if let Some(comments) = tile_comments(tile, chord_tolerance_mm) {
        text += &comments;
    }
    Ok(text)
}

/// The `.pat` text for lines in millimetres that no tile was drawn for, with every decimal
/// there is room for.
pub fn pat_text_for_def(
    name: &str,
    description: Option<&str>,
    def_mm: &FillPatternDef,
    mm_per_unit: f64,
) -> Result<String, String> {
    pat_text(name, description, def_mm, mm_per_unit, with_more_decimals)
}

fn pat_text(
    name: &str,
    description: Option<&str>,
    def_mm: &FillPatternDef,
    mm_per_unit: f64,
    finish: impl Fn(String, &FillPatternDef) -> String,
) -> Result<String, String> {
    let def = round_significant(&scaled_def(def_mm, 1.0 / mm_per_unit), 10);
    let unit = declared_unit(mm_per_unit);
    // AutoCAD reads plain ASCII, and a header line no longer than any other.
    let description: String = description
        .unwrap_or(PAT_DESCRIPTION)
        .chars()
        .filter(|c| c.is_ascii() && !c.is_ascii_control() && *c != ';')
        .take(MAX_PAT_LINE - 2 - name.len())
        .collect();
    let text = pattern_def_to_pat_text(name, &description, &def, unit);
    let text = fit_pat_lines(&finish(text, &def))?;
    Ok(match (unit, text.split_once('\n')) {
        // Below the header, where an import looks for a pattern's own comments. Version 0.4.0 and
        // older wrote it above.
        (None, Some((header, lines))) => format!("{header}\n{UNIT_COMMENT}{mm_per_unit}\n{lines}"),
        _ => text,
    })
}

/// The kit unit that is exactly `mm_per_unit`, or `None` for feet, metres and the rest,
/// which `;%UNITS` cannot name.
fn declared_unit(mm_per_unit: f64) -> Option<PatternUnit> {
    if mm_per_unit == 1.0 {
        Some(PatternUnit::Millimeters)
    } else if mm_per_unit == 25.4 {
        Some(PatternUnit::Inches)
    } else {
        None
    }
}

/// `text`, the kit's own text for `def`, with more decimals in the lines that are short of
/// them. The kit writes every number of a line with the same decimals, zeros too, so a line
/// with four dashes or more got four: `2.6667` for `2.666667`. Such a pattern no longer
/// repeated exactly, and its copy could not be opened for editing.
fn with_more_decimals(text: String, def: &FillPatternDef) -> String {
    let mut families = def.lines.iter();
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let is_pattern_line = !line.is_empty() && !line.starts_with(['*', ';']);
        let better = is_pattern_line
            .then(|| families.next())
            .flatten()
            .and_then(|family| {
                let first = line.split(',').next().unwrap_or_default();
                let written = first
                    .split('.')
                    .nth(1)
                    .map_or(0, |digits| digits.trim().len());
                let (sin, cos) = family.angle.sin_cos();
                let (x, y) = (family.offset.x(), family.offset.y());
                let mut numbers = vec![
                    family.angle.to_degrees(),
                    family.origin.x(),
                    family.origin.y(),
                    x * cos + y * sin,
                    y * cos - x * sin,
                ];
                numbers.extend(&family.dash_lengths);
                (written + 1..=FULL_DECIMALS).rev().find_map(|decimals| {
                    let fields: Vec<String> =
                        numbers.iter().map(|n| short_number(*n, decimals)).collect();
                    Some(fields.join(",")).filter(|short| short.len() <= MAX_PAT_LINE)
                })
            });
        out.push_str(better.as_deref().unwrap_or(line));
        out.push('\n');
    }
    out
}

/// Shortens every line AutoCAD would find too long. A line that already fits is left as
/// it is. A long one loses its spaces and trailing zeros first, then decimals, down to
/// four. Fails when a line still does not fit, or has more dashes than AutoCAD reads.
fn fit_pat_lines(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let is_pattern_line = !line.is_empty() && !line.starts_with(['*', ';']);
        if is_pattern_line && line.split(',').count() > 5 + MAX_PAT_DASHES {
            return Err(TOO_MANY_DASHES_NOTICE.to_owned());
        }
        if line.len() <= MAX_PAT_LINE {
            out.push_str(line);
        } else if is_pattern_line {
            out.push_str(&shortened_pat_line(line).ok_or_else(|| LONG_LINE_NOTICE.to_owned())?);
        } else {
            return Err(LONG_LINE_NOTICE.to_owned());
        }
        out.push('\n');
    }
    Ok(out)
}

/// `line` rewritten to fit [`MAX_PAT_LINE`], with as many decimals as there is room for.
fn shortened_pat_line(line: &str) -> Option<String> {
    let numbers: Vec<f64> = line
        .split(',')
        .map(|field| field.trim().parse().ok())
        .collect::<Option<_>>()?;
    (MIN_PAT_DECIMALS..=PAT_DECIMALS)
        .rev()
        .map(|decimals| {
            let fields: Vec<String> = numbers.iter().map(|n| short_number(*n, decimals)).collect();
            fields.join(",")
        })
        .find(|short| short.len() <= MAX_PAT_LINE)
}

/// `value` with at most `decimals` decimals and no trailing zeros.
fn short_number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// Shown when a pattern line cannot be made short enough for AutoCAD.
pub const LONG_LINE_NOTICE: &str = "This pattern has a line AutoCAD cannot read (over 80 characters). Try a smaller tile. Nothing was changed.";

/// Shown when a pattern line has more dashes than AutoCAD reads.
pub const TOO_MANY_DASHES_NOTICE: &str = "This pattern has a line with more than 6 dashes, which AutoCAD cannot read. Nothing was changed.";

/// Why a tile with one red line is not applied. The kit draws a line in red when no hatch can
/// repeat it.
const RED_LINE_NOTICE: &str = "Nothing was changed: one line's angle cannot repeat in a hatch. What to do is at the left, under Hatch Angles.";

fn red_lines_notice(count: usize) -> String {
    format!(
        "Nothing was changed: {count} lines have angles that cannot repeat in a hatch. What to do is at the left, under Hatch Angles."
    )
}

/// The lines of a `.pat` text without blank lines or outer spaces, for telling whether two
/// texts say the same thing. A kept tile says nothing about the hatch. The plug-in's
/// `PatternLibrary.IsClash` does the same.
fn meaningful_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !is_tile_line(line))
}

/// What to do when the library already has a different pattern under the name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClashStep {
    /// This window wrote the file for this drawing: Apply again, replacing exactly this text.
    Replace(String),
    /// Another drawing may use the file: show this notice and send nothing.
    Ask(String),
}

/// Keeps one drawing from quietly replacing a pattern that another drawing uses.
///
/// The library has one file per name, and every drawing shares it. The file is replaced
/// without asking only when this window wrote it, and wrote it last for the same drawing. A
/// file that merely looks like the drawing's own pattern may be another drawing's too, so
/// that is no reason to skip the question. Pressing Apply again for the same name is the yes.
#[derive(Debug, Default)]
pub struct LibraryGuard {
    /// For each name, the drawing it was last applied for, and the text.
    last_applied: HashMap<String, (String, String)>,
    /// The clash the user was just told about: drawing, name, and the library's text.
    offered: Option<(String, String, String)>,
}

impl LibraryGuard {
    /// The library text a new Apply may replace: what the user was told about, when this
    /// Apply is the very next one and is for the same drawing and name.
    pub fn take_consent(&mut self, drawing_id: &str, name: &str) -> Option<String> {
        let (drawing, offered_name, text) = self.offered.take()?;
        (drawing == drawing_id && offered_name.eq_ignore_ascii_case(name)).then_some(text)
    }

    /// Records a finished Apply.
    pub fn note_applied(&mut self, drawing_id: &str, name: &str, pat_text: &str) {
        self.last_applied.insert(
            name.to_ascii_uppercase(),
            (drawing_id.to_owned(), pat_text.to_owned()),
        );
    }

    /// The saved pattern `old` is called `new` now, and `library_text` is its file. A pattern
    /// this drawing applied last stays its own, so the next Apply asks nothing.
    pub fn on_renamed(&mut self, old: &str, new: &str, library_text: &str) {
        let Some((drawing, text)) = self.last_applied.remove(&old.to_ascii_uppercase()) else {
            return;
        };
        let lines = |text| meaningful_lines(text).filter(|line| !line.starts_with('*'));
        if lines(&text).eq(lines(library_text)) {
            self.note_applied(&drawing, new, library_text);
        }
    }

    /// Decides what a [`Response::NameTaken`] means. `already_retried` is true when this
    /// Apply was itself a [`ClashStep::Replace`], so a file that keeps changing cannot loop.
    pub fn on_name_taken(
        &mut self,
        drawing_id: &str,
        name: &str,
        library_text: String,
        already_retried: bool,
    ) -> ClashStep {
        let ours = self
            .last_applied
            .get(&name.to_ascii_uppercase())
            .is_some_and(|(drawing, text)| {
                drawing == drawing_id && meaningful_lines(text).eq(meaningful_lines(&library_text))
            });
        if ours && !already_retried {
            return ClashStep::Replace(library_text);
        }
        self.offered = Some((drawing_id.to_owned(), name.to_owned(), library_text));
        ClashStep::Ask(name_taken_notice(name))
    }
}

/// Shown when the library's file under this name is a different pattern.
pub fn name_taken_notice(name: &str) -> String {
    format!(
        "Your library already has a {name}, and another drawing may use it. Rename yours, or press Apply again to replace it. The old one is kept as a backup."
    )
}

/// The ApplyPattern request for a finished tile. `expected_library_text` is the library
/// file this Apply may replace; see [`LibraryGuard`]. `mm_per_unit` is the unit size
/// `pat_text` was written for.
pub fn apply_request(
    drawing_id: &str,
    drawing_name: &str,
    name: &str,
    pat_text: String,
    expected_library_text: Option<String>,
    mm_per_unit: f64,
    read_from: Option<RawSample>,
) -> Request {
    Request::ApplyPattern {
        drawing_id: drawing_id.to_owned(),
        drawing_name: drawing_name.to_owned(),
        name: name.to_owned(),
        pat_text,
        expected_library_text,
        mm_per_unit: Some(mm_per_unit),
        read_from,
    }
}

/// The notice for an Apply that went through, and whether it needs the user's attention:
/// anything but every hatch changed does. Zero hatches is never called a success.
pub fn applied_notice(
    name: &str,
    applied: u32,
    skipped_locked: u32,
    failed: u32,
    failure_reasons: Option<&str>,
) -> (String, bool) {
    if applied == 0 && skipped_locked == 0 && failed == 0 {
        // Nothing is wrong: this is how a new pattern of one's own is saved.
        return (
            format!("Saved {name} in My Patterns. No hatch in this drawing uses it yet."),
            false,
        );
    }
    let mut notice = match applied {
        0 => format!("Saved {name} in My Patterns, but no hatch changed"),
        1 => "Changed 1 hatch".to_owned(),
        _ => format!("Changed {applied} hatches"),
    };
    if skipped_locked > 0 {
        notice += &format!(". {skipped_locked} on locked layers left alone");
    }
    if failed > 0 {
        notice += &format!(". {failed} left as they were");
        if let Some(reasons) = failure_reasons {
            notice += &format!(": {reasons}");
        }
    }
    notice += ".";
    (notice, applied == 0 || skipped_locked > 0 || failed > 0)
}

/// What a finished ApplyPattern means for the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyOutcome {
    /// True when AutoCAD applied the pattern.
    pub ok: bool,
    /// True when the notice needs attention, even though the Apply went through.
    pub warn: bool,
    /// The text to show, as the list notice and the editor's status line.
    pub notice: String,
}

/// Turns the pipe's reply to ApplyPattern into what the window shows. Every failure,
/// including a plain pipe error, becomes a notice; nothing here panics.
pub fn apply_outcome(name: &str, reply: Result<Response, String>) -> ApplyOutcome {
    let refused = |notice: String| ApplyOutcome {
        ok: false,
        warn: true,
        notice,
    };
    match reply {
        Ok(Response::Applied {
            applied,
            skipped_locked,
            failed,
            failure_reasons,
        }) => {
            let (notice, warn) = applied_notice(
                name,
                applied,
                skipped_locked,
                failed,
                failure_reasons.as_deref(),
            );
            ApplyOutcome {
                ok: true,
                warn,
                notice,
            }
        }
        // The window handles this reply before it gets here; see `LibraryGuard`.
        Ok(Response::NameTaken { name, .. }) => refused(name_taken_notice(&name)),
        Ok(Response::Error(message)) | Err(message) => refused(message),
        Ok(_) => refused("AutoCAD sent an unexpected reply.".to_owned()),
    }
}

/// What to tell the user about a Delete: `Ok` when the pattern is gone.
pub fn delete_notice(name: &str, result: Result<Response, String>) -> Result<String, String> {
    match result {
        Ok(Response::Deleted { name, backup }) => {
            Ok(format!("Deleted {name}. A copy is kept in {backup}."))
        }
        Ok(Response::Error(reason)) => Err(reason),
        // No answer, so it may have happened anyway. The list is read again after this.
        Err(reason) => Err(format!("{name} may not have been deleted. {reason}")),
        Ok(_) => Err("AutoCAD sent an unexpected reply.".to_owned()),
    }
}

/// The notice for an editor event this version does not carry out, or `None` for
/// events the window handles itself. `ExportDwg` reports through the editor's status
/// line rather than the list notice; the caller decides where it goes.
pub fn unsupported_notice(event: &HatchEvent) -> Option<&'static str> {
    match event {
        HatchEvent::ExportDwg { .. } => Some(EXPORT_NOTICE),
        _ => None,
    }
}

/// The pipe the window talks through. `PipeClient` implements it for real; tests
/// implement it with canned replies.
pub trait Pipe {
    fn request(&self, request: &Request) -> Result<Response, String>;
}

impl Pipe for PipeClient {
    /// Polls try the pipe 3 times and stay quiet in the trace log. A rename tries for about a
    /// second, because the window waits for it (RENAME_WAIT in main.rs). Other requests try 50
    /// times (about 5 s), as Layer Herder's requests do.
    fn request(&self, request: &Request) -> Result<Response, String> {
        match request {
            Request::PollEvents { .. } => self.send(request, 3, false),
            Request::RenamePattern { .. } => self.send(request, 10, true),
            _ => self.send(request, 50, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::library_def;
    use hatch_manager_protocol::{PatternDefinitions, RawLine};
    use spatial_hatch_kit::model::Coordinate;
    use spatial_hatch_kit::model::editor::{DEFAULT_CHORD_TOLERANCE_MM, TileElement};

    /// A pipe that always answers with the same reply.
    struct FakePipe(Result<Response, String>);

    impl Pipe for FakePipe {
        fn request(&self, _request: &Request) -> Result<Response, String> {
            self.0.clone()
        }
    }

    fn ten_mm_tile() -> PatternTile {
        let mut tile = PatternTile::new_square(10.0);
        tile.try_add(TileElement::Line {
            p0: Coordinate::new(0.0, 0.0),
            p1: Coordinate::new(10.0, 0.0),
        })
        .unwrap();
        tile
    }

    #[test]
    fn apply_writes_drawing_units_once() {
        let text =
            pat_text_for_tile("STEEL_2", &ten_mm_tile(), DEFAULT_CHORD_TOLERANCE_MM, 25.4).unwrap();
        assert!(
            text.starts_with(";%UNITS=INCH\n"),
            "unit header first: {text}"
        );
        // The horizontal family's repeat step is the 10 mm tile, which is 0.3937007874
        // inches. The writer prints six decimals, so the file carries 0.393701.
        // Line 0 is the unit header, line 1 the `*NAME,description` line, line 2 the family.
        let family = text.lines().nth(2).expect("one family line");
        let fields: Vec<f64> = family
            .split(',')
            .map(|f| f.trim().parse().unwrap())
            .collect();
        // angle, x-origin, y-origin, delta-x, delta-y. The family is horizontal, so
        // the repeat step is all in delta-y.
        assert!(
            (fields[4] - 0.3937007874).abs() < 1e-6,
            "offset in inches: {text}"
        );
        assert!(!text.contains("254"), "no millimetre value: {text}");
    }

    #[test]
    fn name_rule_accepts_only_autocad_names() {
        assert!(is_autocad_name("STEEL_2-A$"));
        assert!(is_autocad_name(&"A".repeat(31)));
        assert!(!is_autocad_name(&"A".repeat(32)));
        assert!(!is_autocad_name(""));
        assert!(!is_autocad_name("New Pattern"));
        assert!(!is_autocad_name("A.B"));
        assert!(!is_autocad_name("a/b"));
        assert!(!is_autocad_name("-STEEL"));
        assert!(!is_autocad_name("_STEEL"));
        assert!(!is_autocad_name("$STEEL"));
        assert!(is_autocad_name("2STEEL"));
    }

    #[test]
    fn a_delete_says_where_the_copy_is_or_why_it_did_not_happen() {
        let gone = delete_notice(
            "PLANK",
            Ok(Response::Deleted {
                name: "PLANK".into(),
                backup: r"C:\b\PLANK_1.pat".into(),
            }),
        );
        assert_eq!(
            gone.unwrap(),
            r"Deleted PLANK. A copy is kept in C:\b\PLANK_1.pat."
        );
        for result in [Ok(Response::Error("Why.".into())), Err("Why.".into())] {
            assert!(
                delete_notice("PLANK", result)
                    .unwrap_err()
                    .ends_with("Why.")
            );
        }
        assert!(delete_notice("PLANK", Ok(Response::Pong)).is_err());
    }

    #[test]
    fn notices_for_unsupported_events() {
        let export = HatchEvent::ExportDwg {
            name: "STEEL".into(),
            tile: ten_mm_tile(),
            chord_tolerance_mm: DEFAULT_CHORD_TOLERANCE_MM,
            path: std::path::PathBuf::from("x.dwg"),
        };
        assert_eq!(unsupported_notice(&export), Some(EXPORT_NOTICE));
        assert_eq!(unsupported_notice(&HatchEvent::Close), None);
    }

    #[test]
    fn pipe_error_shows_notice_not_panic() {
        let down = FakePipe(Err("AutoCAD IPC pipe is not available".into()));
        let request = apply_request("doc-1", "A.dwg", "STEEL_2", String::new(), None, 25.4, None);
        let outcome = apply_outcome("STEEL_2", down.request(&request));
        assert!(!outcome.ok);
        assert_eq!(outcome.notice, "AutoCAD IPC pipe is not available");

        let busy = FakePipe(Ok(Response::Error(
            "AutoCAD is busy (a command or dialog is open). Finish it and try again.".into(),
        )));
        let outcome = apply_outcome("STEEL_2", busy.request(&request));
        assert!(!outcome.ok);
        assert!(outcome.notice.starts_with("AutoCAD is busy"));
    }

    /// The outcome of an Apply of STEEL with these counts.
    fn applied(applied: u32, skipped_locked: u32, failed: u32) -> ApplyOutcome {
        apply_outcome(
            "STEEL",
            Ok(Response::Applied {
                applied,
                skipped_locked,
                failed,
                failure_reasons: (failed > 0)
                    .then(|| "AutoCAD did not take the new pattern".into()),
            }),
        )
    }

    #[test]
    fn applied_reply_reports_what_changed_and_what_did_not() {
        assert_eq!(applied(2, 0, 0).notice, "Changed 2 hatches.");
        assert_eq!(applied(1, 0, 0).notice, "Changed 1 hatch.");
        assert_eq!(
            applied(3, 1, 0).notice,
            "Changed 3 hatches. 1 on locked layers left alone."
        );
        assert_eq!(
            applied(4, 1, 2).notice,
            "Changed 4 hatches. 1 on locked layers left alone. 2 left as they were: AutoCAD did not take the new pattern."
        );
    }

    #[test]
    fn an_apply_warns_when_a_hatch_that_uses_the_pattern_did_not_change() {
        assert!(!applied(2, 0, 0).warn);
        assert!(applied(2, 1, 0).warn);
        assert!(applied(2, 0, 1).warn);
        let none = applied(0, 0, 0);
        assert!(none.ok, "the pattern was saved");
        assert!(!none.warn, "a new pattern has no hatches yet");
        assert!(
            none.notice.contains("in My Patterns") && none.notice.contains("uses it yet"),
            "{}",
            none.notice
        );
        assert!(applied(0, 2, 0).warn);
        assert!(applied(0, 2, 0).notice.contains("no hatch changed"));
    }

    #[test]
    fn name_rule_notice_text_is_the_ruled_sentence() {
        assert_eq!(
            NAME_RULE_NOTICE,
            "Pattern names for AutoCAD start with a letter or a digit, and can use letters, digits, -, _ and $ (up to 31 characters). Rename it and Apply again."
        );
    }

    #[test]
    fn an_apply_sends_the_sample_the_draft_was_opened_on() {
        let open = |name: Option<&str>, copy| HatchEditorRequest {
            editing: name.map(str::to_owned),
            copy,
            retargets: false,
        };
        let file = ";%UNITS=INCH\n*BRICK\n0,0,0,0,2\n";
        let spacing = |source: &DraftSource, name: &str, mm_per_unit| {
            let sample = source.for_apply(name, mm_per_unit)?;
            Some((sample.lines[0].offset[1] * 1e9).round() / 1e9)
        };
        let mut source = DraftSource::default();
        assert_eq!(spacing(&source, "BRICK", 25.4), None);

        source.on_open(&open(Some("Brick"), false), Some(file));
        assert_eq!(spacing(&source, "BRICK", 25.4), Some(2.0));
        assert_eq!(spacing(&source, "OTHER", 25.4), None);
        // The draft stayed open, and a drawing in millimeters came to the front.
        assert_eq!(spacing(&source, "BRICK", 1.0), Some(50.8));

        source.on_open(&open(Some("Brick"), true), Some(file));
        assert_eq!(
            spacing(&source, "Brick", 25.4),
            None,
            "a copy is a new pattern"
        );
        source.on_open(&open(Some("Brick"), false), Some(file));
        source.on_open(&open(None, false), None);
        assert_eq!(spacing(&source, "Brick", 25.4), None);
    }

    #[test]
    fn the_editor_shows_what_it_opened_or_what_was_saved_from_it() {
        let open = |name: Option<&str>, copy| HatchEditorRequest {
            editing: name.map(str::to_owned),
            copy,
            retargets: false,
        };
        let mut source = DraftSource::default();
        source.on_open(&open(Some("Brick"), false), None);
        assert!(source.is_showing("BRICK") && !source.is_showing("PLANK"));

        // As in the test on another computer: copy, save under a new name, delete that one.
        source.on_open(&open(Some("Brick"), true), None);
        assert!(
            !source.is_showing("BRICK"),
            "an unsaved copy is no saved pattern"
        );
        source.on_saved("TESTNEW", "");
        assert!(source.is_showing("testnew") && !source.is_showing("BRICK"));

        source.on_open(&open(None, false), None);
        assert!(!source.is_showing("TESTNEW"));
    }

    #[test]
    fn a_list_that_failed_is_asked_for_again_until_it_arrives() {
        let start = Instant::now();
        let mut retry = ListRetry::default();
        assert_eq!(retry.take_due(start), None);

        let notice = retry.on_failed(start, true, "AutoCAD is busy.");
        assert!(notice.contains("AutoCAD is busy."));
        assert!(retry.is_waiting());
        assert_eq!(retry.take_due(start), None);
        let later = start + LIST_RETRY_INTERVAL;
        assert_eq!(retry.take_due(later), Some(true));
        assert_eq!(retry.take_due(later), None, "one try per failure");

        retry.on_failed(later, false, "AutoCAD is busy.");
        assert_eq!(retry.take_due(later + LIST_RETRY_INTERVAL), Some(false));
        assert!(retry.on_loaded(), "the user is told it worked after all");
        assert!(!retry.on_loaded());
        assert!(!retry.is_waiting());
    }

    #[test]
    fn a_drawing_switch_forgets_the_old_retry() {
        let start = Instant::now();
        let mut retry = ListRetry::default();
        retry.on_failed(start, true, "AutoCAD is busy.");
        retry.reset();
        assert_eq!(retry.take_due(start + LIST_RETRY_INTERVAL), None);
        assert!(!retry.on_loaded());
    }

    #[test]
    fn late_reply_for_old_drawing_keeps_new_drawing_in_flight() {
        let mut flights = DefinitionFlights::default();
        flights.start("STEEL");
        let old = flights.generation();

        // The drawing switches while STEEL is still on its way for the old drawing.
        flights.reset();
        flights.start("STEEL");
        assert!(flights.is_pending("steel"));

        // The old drawing's late reply must not clear the new request.
        flights.finish(old, "STEEL");
        assert!(flights.is_pending("STEEL"));

        // The reply for the current generation does clear it.
        flights.finish(flights.generation(), "steel");
        assert!(!flights.is_pending("STEEL"));
    }

    #[test]
    fn reset_forgets_requests_from_the_previous_drawing() {
        let mut flights = DefinitionFlights::default();
        flights.start("ANSI31");
        flights.reset();
        assert!(!flights.is_pending("ANSI31"));
    }

    /// The numbers of the first pattern line in `text`.
    fn first_family(text: &str) -> Vec<f64> {
        text.lines()
            .find(|line| !line.starts_with(['*', ';']))
            .expect("one pattern line")
            .split(',')
            .map(|field| field.trim().parse().unwrap())
            .collect()
    }

    #[test]
    fn a_drawing_in_feet_gets_feet_and_no_wrong_unit_word() {
        let text =
            pat_text_for_tile("STEEL", &ten_mm_tile(), DEFAULT_CHORD_TOLERANCE_MM, 304.8).unwrap();
        assert!(
            (first_family(&text)[4] - 10.0 / 304.8).abs() < 1e-6,
            "{text}"
        );
        assert!(!text.contains("%UNITS"), "{text}");
        // The file still says what it is in, for a reader that knows to look.
        assert_eq!(text.lines().nth(1), Some(";%MM_PER_UNIT=304.8"), "{text}");
    }

    #[test]
    fn long_pattern_lines_are_cut_to_what_autocad_reads() {
        let long = "*BIG\n26.565051, 1123.456789, 1111.111111, 1987.654321, -1234.567891, 1380.123456, -1380.123456\n";
        assert!(long.lines().any(|line| line.len() > MAX_PAT_LINE));
        let text = fit_pat_lines(long).unwrap();
        assert!(
            text.lines().all(|line| line.len() <= MAX_PAT_LINE),
            "{text}"
        );
        for (short, full) in first_family(&text).iter().zip(first_family(long)) {
            assert!((short - full).abs() <= 1e-4, "{short} != {full}");
        }
    }

    /// In AutoCAD, on December 23, 2026, a circle and two steep lines came out with gaps:
    /// some pieces were drawn in only one tile out of several. A dashed line drawn once per
    /// tile has a dash length times line spacing equal to the tile's area.
    #[test]
    fn every_piece_of_a_pattern_is_drawn_in_every_tile() {
        let mut tile = PatternTile::new_rectangular(8.0 * 25.4, 4.0 * 25.4);
        tile.try_add(TileElement::Arc {
            center: Coordinate::new(3.9 * 25.4, 2.0 * 25.4),
            radius: 1.4 * 25.4,
            start_angle: 0.0,
            end_angle: std::f64::consts::TAU,
        })
        .unwrap();
        // One tile across for five up, as in a hand-drawn pattern.
        tile.try_add(TileElement::Line {
            p0: Coordinate::new(25.4, 0.0),
            p1: Coordinate::new(1.4 * 25.4, 25.4),
        })
        .unwrap();
        let text = pat_text_for_tile("GAPS", &tile, DEFAULT_CHORD_TOLERANCE_MM, 25.4).unwrap();
        let mut slanted = 0;
        for line in text.lines().filter(|line| !line.starts_with(['*', ';'])) {
            let v: Vec<f64> = line
                .split(',')
                .filter_map(|field| field.trim().parse().ok())
                .collect();
            if v.len() < 6 {
                continue;
            }
            slanted += usize::from(v[0].rem_euclid(90.0) > 0.01);
            let repeat: f64 = v[5..].iter().map(|dash| dash.abs()).sum();
            let area = repeat * v[4].abs();
            assert!((area - 32.0).abs() < 1e-3, "{area} square inches: {line}");
        }
        assert!(slanted > 5, "the circle needs slanted pieces");
    }

    /// What the plug-in would read from a plain hatch that has `text` as its pattern.
    fn as_read_from_autocad(text: &str) -> RawSample {
        let lines = text
            .lines()
            .filter(|line| !line.starts_with(['*', ';']) && !line.trim().is_empty())
            .map(|line| {
                let v: Vec<f64> = line
                    .split(',')
                    .filter_map(|field| field.trim().parse().ok())
                    .collect();
                // AutoCAD stores the step as a direction in the drawing.
                let (sin, cos) = v[0].to_radians().sin_cos();
                RawLine {
                    angle_deg: v[0],
                    base: [v[1], v[2]],
                    offset: [v[3] * cos - v[4] * sin, v[3] * sin + v[4] * cos],
                    dashes: v[5..].to_vec(),
                }
            })
            .collect();
        RawSample {
            scale: 1.0,
            angle_deg: 0.0,
            lines,
        }
    }

    /// In AutoCAD, on December 23, 2026, a saved pattern with a circle and a steep line could
    /// not be opened again. Here each one goes through the text of a file in inches, twice, as
    /// when a pattern is saved, opened, and saved again.
    #[test]
    fn a_red_line_is_not_applied() {
        // From the work machine's test: a circle, and a line snapped to its center.
        let mut tile = PatternTile::new_rectangular(203.2, 101.6);
        let line = |x: f64, y: f64| TileElement::Line {
            p0: Coordinate::new(x, y),
            p1: Coordinate::new(51.4, 57.3),
        };
        tile.try_add(TileElement::Arc {
            center: Coordinate::new(51.4, 57.3),
            radius: 17.0,
            start_angle: 0.0,
            end_angle: std::f64::consts::TAU,
        })
        .unwrap();
        let text =
            |tile: &PatternTile| pat_text_for_tile("RED", tile, DEFAULT_CHORD_TOLERANCE_MM, 25.4);
        assert!(text(&tile).is_ok());
        tile.try_add(line(90.0, 57.3)).unwrap();
        assert!(text(&tile).is_ok(), "a level line repeats");
        tile.try_add(line(83.4, 17.9)).unwrap();
        assert!(text(&tile).unwrap_err().contains("one line's angle"));
        tile.try_add(line(95.1, 23.7)).unwrap();
        assert!(text(&tile).unwrap_err().contains("2 lines have angles"));
    }

    #[test]
    fn a_saved_pattern_opens_again_and_again() {
        let circle = TileElement::Arc {
            center: Coordinate::new(2.34 * 25.4, 2.5 * 25.4),
            radius: 1.1 * 25.4,
            start_angle: 0.0,
            end_angle: std::f64::consts::TAU,
        };
        let steep = TileElement::Line {
            p0: Coordinate::new(5.6 * 25.4, 0.0),
            p1: Coordinate::new(7.2 * 25.4, 4.0 * 25.4),
        };
        // Every dash is drawn once per tile, so their sum is the length of the lines in one.
        let drawn = |sample: &RawSample| -> f64 {
            let on = |line: &RawLine| line.dashes.iter().filter(|d| **d > 0.0).sum::<f64>();
            sample.lines.iter().map(on).sum()
        };
        for (what, elements) in [
            ("circle", vec![circle.clone()]),
            ("steep line", vec![steep.clone()]),
            ("both", vec![circle, steep]),
        ] {
            let mut tile = PatternTile::new_rectangular(8.0 * 25.4, 4.0 * 25.4);
            for element in elements {
                tile.try_add(element).unwrap();
            }
            let mut length = None;
            for save in 1..=2 {
                let text =
                    pat_text_for_tile("AGAIN", &tile, DEFAULT_CHORD_TOLERANCE_MM, 25.4).unwrap();
                let sample = as_read_from_autocad(&text);
                let first = *length.get_or_insert(drawn(&sample));
                assert!(
                    (drawn(&sample) - first).abs() < 1e-3,
                    "{what}, save {save}: {first} inches became {}",
                    drawn(&sample)
                );
                let read = PatternDefinitions {
                    name: "AGAIN".into(),
                    samples: vec![sample],
                };
                let def = crate::catalog::prepare_definition(&read, 25.4).def;
                tile = crate::catalog::editable_tile(&def)
                    .unwrap_or_else(|| panic!("{what} does not open after save {save}"));
                assert!((tile.width - 203.2).abs() < 1e-6, "{what}: {}", tile.width);
                assert!(
                    (tile.height - 101.6).abs() < 1e-6,
                    "{what}: {}",
                    tile.height
                );
            }
        }
    }

    #[test]
    fn the_same_lines_with_another_kept_tile_are_no_other_pattern() {
        let mut guard = LibraryGuard::default();
        guard.note_applied(
            "doc-1",
            "BRICK",
            "*BRICK\n0,0,0,0,2\n;%TILE 1 5 5 0.05\n;%END 0 0\n",
        );
        let library = "*BRICK\r\n0,0,0,0,2\r\n\r\n".to_owned();
        assert_eq!(
            guard.on_name_taken("doc-1", "BRICK", library.clone(), false),
            ClashStep::Replace(library)
        );
    }

    /// After an Undo in AutoCAD, the hatches have the lines from before the Apply again, and the
    /// file has the later ones. The Apply after that must still say what the draft came from.
    #[test]
    fn a_draft_keeps_the_lines_it_started_from() {
        let file = |spacing: f64| format!("*BRICK\n0,0,0,0,{spacing}\n");
        let spacing = |source: &DraftSource, name: &str| {
            let sample = source.for_apply(name, 25.4)?;
            Some((sample.lines[0].offset[1] * 1e9).round() / 1e9)
        };
        let open = |name: Option<&str>| HatchEditorRequest {
            editing: name.map(str::to_owned),
            copy: false,
            retargets: false,
        };
        let mut source = DraftSource::default();
        source.on_open(&open(Some("BRICK")), Some(&file(1.0)));
        source.on_saved("BRICK", &file(2.0));
        assert_eq!(spacing(&source, "brick"), Some(1.0));
        // A new pattern starts from its own first Apply.
        source.on_open(&open(None), None);
        assert_eq!(spacing(&source, "PLANK"), None);
        source.on_saved("PLANK", &file(3.0));
        source.on_saved("PLANK", &file(4.0));
        assert_eq!(spacing(&source, "PLANK"), Some(3.0));
        // Saved again under another name, it is another pattern.
        assert_eq!(spacing(&source, "BRICK"), None);
    }

    #[test]
    fn a_line_that_cannot_fit_is_refused() {
        let line = "123456789012.123456, ".repeat(7);
        let text = format!("*BIG\n{}\n", line.trim_end_matches(", "));
        assert_eq!(fit_pat_lines(&text), Err(LONG_LINE_NOTICE.to_owned()));
    }

    /// A line and a circle in a millimetre drawing, as version 0.3.2 saved them. The angle is
    /// rounded, and a long offset makes much of it.
    #[test]
    fn a_large_drawn_tile_is_written_as_before() {
        let mut tile = PatternTile::new_rectangular(400.0, 300.0);
        tile.try_add(TileElement::Line {
            p0: Coordinate::new(94.4, 47.5),
            p1: Coordinate::new(174.4, 107.5),
        })
        .unwrap();
        let line = "36.869898,94.400000,47.500000,320.000000,-240.000000,100.000000,-400.000000";
        let text = pat_text_for_tile("OLD", &tile, DEFAULT_CHORD_TOLERANCE_MM, 1.0).unwrap();
        assert!(text.lines().any(|written| written == line), "{text}");
        assert!(crate::library::kept_tile(&text, 1.0).is_some());
    }

    /// Common Bond: ten numbers and more on a line, most of them short.
    #[test]
    fn a_line_with_many_dashes_keeps_its_decimals() {
        let source = ";%UNITS=INCH\n*BOND\n90,0,0,0,8,2.666667,-2.666667,2.666667,-2.666667,2.666667,-2.666667\n30,1,2,0.5,8,1.234567,-2\n";
        let def = library_def(source, 25.4).unwrap();
        for mm_per_unit in [25.4, 1.0] {
            let text = pat_text_for_def("BOND", None, &def, mm_per_unit).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            assert!(
                lines.iter().all(|line| line.len() <= MAX_PAT_LINE),
                "{text}"
            );
            let family = first_family(&text);
            assert!(
                (family[5] * mm_per_unit - 2.666667 * 25.4).abs() < 2e-6,
                "{text}"
            );
            assert_eq!(text.matches(',').count(), 10 + 6 + 1, "{text}");
            let back = library_def(&text, mm_per_unit).unwrap();
            for (a, b) in back.lines.iter().zip(&def.lines) {
                assert!((a.offset.x() - b.offset.x()).abs() < 1e-5, "{text}");
                assert!((a.offset.y() - b.offset.y()).abs() < 1e-5, "{text}");
                assert!((a.angle - b.angle).abs() < 1e-7, "{text}");
                assert!((a.origin.x() - b.origin.x()).abs() < 1e-5, "{text}");
                assert!((a.origin.y() - b.origin.y()).abs() < 1e-5, "{text}");
                assert_eq!(a.dash_lengths.len(), b.dash_lengths.len());
                for (a, b) in a.dash_lengths.iter().zip(&b.dash_lengths) {
                    assert!((a - b).abs() < 1e-5, "{text}");
                }
            }
        }
    }

    #[test]
    fn short_numbers_lose_only_what_says_nothing() {
        assert_eq!(short_number(100.0, 6), "100");
        assert_eq!(short_number(0.125, 6), "0.125");
        assert_eq!(short_number(-0.0000001, 6), "0");
        assert_eq!(short_number(1.234567, 4), "1.2346");
        assert_eq!(short_number(0.0, 6), "0");
    }

    #[test]
    fn more_than_six_dashes_is_refused() {
        let six = "*A\n0, 0, 0, 0, 1, 1, -1, 1, -1, 1, -1\n";
        assert_eq!(fit_pat_lines(six).unwrap(), six);
        let seven = "*A\n0, 0, 0, 0, 1, 1, -1, 1, -1, 1, -1, 1\n";
        assert_eq!(fit_pat_lines(seven), Err(TOO_MANY_DASHES_NOTICE.to_owned()));
    }

    /// `.pat` text for a horizontal line every `spacing` inches, as the plug-in saves it.
    fn library_text(spacing: f64) -> String {
        format!(";%UNITS=INCH\r\n*BRICK, x\r\n0, 0, 0, 0, {spacing}\r\n\r\n")
    }

    #[test]
    fn a_pattern_this_window_did_not_write_is_asked_about() {
        // Even when it is exactly what the drawing shows: another drawing may show it too.
        let mut guard = LibraryGuard::default();
        let library = library_text(8.0);
        assert_eq!(
            guard.on_name_taken("doc-1", "BRICK", library.clone(), false),
            ClashStep::Ask(name_taken_notice("BRICK"))
        );
        // Pressing Apply again is the yes, once, and only for that exact file.
        assert_eq!(guard.take_consent("doc-1", "brick"), Some(library));
        assert_eq!(guard.take_consent("doc-1", "BRICK"), None);
    }

    #[test]
    fn a_yes_does_not_carry_to_another_name_or_drawing() {
        let mut guard = LibraryGuard::default();
        guard.on_name_taken("doc-1", "BRICK", library_text(8.0), false);
        assert_eq!(guard.take_consent("doc-1", "TILE"), None);
        assert_eq!(
            guard.take_consent("doc-1", "BRICK"),
            None,
            "the offer is gone"
        );

        guard.on_name_taken("doc-1", "BRICK", library_text(8.0), false);
        assert_eq!(guard.take_consent("doc-2", "BRICK"), None);
    }

    #[test]
    fn a_second_edit_in_the_same_drawing_does_not_ask() {
        // This also covers an Apply after an UNDO: the file is still the one written here.
        let mut guard = LibraryGuard::default();
        guard.note_applied("doc-1", "BRICK", ";%UNITS=INCH\n*BRICK, x\n0, 0, 0, 0, 8\n");
        let on_disk = library_text(8.0);
        assert_eq!(
            guard.on_name_taken("doc-1", "brick", on_disk.clone(), false),
            ClashStep::Replace(on_disk.clone())
        );
        // A file that changed again during the retry is asked about, not chased.
        assert!(matches!(
            guard.on_name_taken("doc-1", "BRICK", on_disk, true),
            ClashStep::Ask(_)
        ));
    }

    #[test]
    fn a_pattern_two_drawings_share_is_asked_about_in_both() {
        let mut guard = LibraryGuard::default();
        let text = ";%UNITS=INCH\n*BRICK, x\n0, 0, 0, 0, 8\n";
        guard.note_applied("doc-1", "BRICK", text);
        guard.note_applied("doc-2", "BRICK", text);
        assert!(matches!(
            guard.on_name_taken("doc-1", "BRICK", library_text(8.0), false),
            ClashStep::Ask(_)
        ));
    }
}
