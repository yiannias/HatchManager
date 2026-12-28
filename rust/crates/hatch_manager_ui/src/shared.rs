//! A folder of patterns that others can use too, such as one on a network drive.
//!
//! This window only reads it, and adds a pattern when asked. Nobody edits a pattern there in
//! place, and AutoCAD never reads it: a pattern is saved to My Patterns first. Every call here can
//! take long when the drive is slow or gone, so none belongs on the window's own thread.

use crate::library::{file_unit_mm, free_name};
use crate::session::{UNIT_COMMENT, is_autocad_name};
use hatch_manager_protocol::scaled_def;
use spatial_hatch_kit::model::catalog::{FillPatternDefData, LibraryFolder, LibraryPattern};
use spatial_hatch_kit::model::editor::{ParsedPattern, parse_pat_text};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Far above any pattern this window can draw.
const MAX_FILE: u64 = 1024 * 1024;
const MAX_DEPTH: usize = 4;
const MAX_PATTERNS: usize = 5000;
/// Where replaced patterns go. Not shown.
const BACKUPS: &str = "backups";
/// AutoCAD's longest line.
const MAX_LINE: usize = 80;

/// One pattern as its file has it, for a copy.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// The folders from the shared one down.
    pub folder: Vec<String>,
    /// With its lines in the file's own numbers when the file names no unit, else in millimetres.
    pub pattern: ParsedPattern,
    /// The comments of this pattern: they may keep what was drawn.
    pub comments: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shared {
    /// The folder itself: its patterns, and the folders in it that have any.
    pub root: Arc<LibraryFolder>,
    pub sources: Vec<Source>,
    /// Files and folders that could not be read.
    pub unread: usize,
    /// There is more than is shown.
    pub cut: bool,
}

impl Shared {
    pub fn source(&self, folder: &[String], name: &str) -> Option<&Source> {
        self.sources
            .iter()
            .find(|s| s.folder == folder && s.pattern.name.eq_ignore_ascii_case(name))
    }

    /// What to say under the heading, if anything is missing.
    pub fn message(&self) -> Option<String> {
        if self.cut {
            return Some(format!(
                "This folder is too large to show in full. These are the first {}.",
                self.sources.len()
            ));
        }
        match self.unread {
            0 if self.sources.is_empty() => Some("No patterns in this folder yet.".to_owned()),
            0 => None,
            1 => Some("1 file or folder could not be read.".to_owned()),
            n => Some(format!("{n} files or folders could not be read.")),
        }
    }
}

/// Reads every pattern in `folder`. `mm_per_unit` is for files that name no unit: AutoCAD reads
/// their numbers as drawing units.
pub fn read(folder: &Path, mm_per_unit: f64) -> Result<Shared, String> {
    let mut shared = Shared {
        root: Arc::new(empty(String::new())),
        sources: Vec::new(),
        unread: 0,
        cut: false,
    };
    let root = read_folder(folder, &mut Vec::new(), mm_per_unit, &mut shared)
        .map_err(|error| cannot_reach(&error))?;
    shared.root = Arc::new(LibraryFolder {
        // The whole path: the list tells libraries apart by it. It is not shown.
        name: folder.display().to_string(),
        ..root
    });
    Ok(shared)
}

fn cannot_reach(error: &io::Error) -> String {
    match error.kind() {
        ErrorKind::PermissionDenied => "You are not allowed to open this folder.",
        _ => "Cannot reach this folder.",
    }
    .to_owned()
}

fn empty(name: String) -> LibraryFolder {
    LibraryFolder {
        name,
        folders: vec![],
        patterns: vec![],
    }
}

fn read_folder(
    folder: &Path,
    path: &mut Vec<String>,
    mm_per_unit: f64,
    shared: &mut Shared,
) -> io::Result<LibraryFolder> {
    let mut out = empty(path.last().cloned().unwrap_or_default());
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder)? {
        match entry.and_then(|entry| Ok((entry.file_type()?, entry))) {
            Ok((kind, entry)) => entries.push((entry.file_name(), kind, entry.path())),
            Err(_) => shared.unread += 1,
        }
    }
    // Without the file's ending, so that OAK comes before OAK-2.
    entries.sort_by_cached_key(|(name, _, at)| {
        let stem = at.file_stem().unwrap_or(name).to_ascii_lowercase();
        (stem, name.to_ascii_lowercase())
    });
    for (name, kind, at) in entries {
        if shared.cut {
            break;
        }
        let name = name.to_string_lossy().into_owned();
        // A link can lead back here, and around for ever.
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if name.eq_ignore_ascii_case(BACKUPS) || name.starts_with('.') {
                continue;
            }
            if path.len() == MAX_DEPTH {
                shared.unread += 1;
                continue;
            }
            path.push(name);
            match read_folder(&at, path, mm_per_unit, shared) {
                Ok(inside) if inside.folders.is_empty() && inside.patterns.is_empty() => {}
                Ok(inside) => out.folders.push(inside),
                Err(_) => shared.unread += 1,
            }
            path.pop();
        } else if at
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("pat"))
        {
            match read_text(&at) {
                Ok(text) => add(&text, path, mm_per_unit, &mut out, shared),
                Err(_) => shared.unread += 1,
            }
        }
    }
    Ok(out)
}

fn add(
    text: &str,
    path: &[String],
    mm_per_unit: f64,
    out: &mut LibraryFolder,
    shared: &mut Shared,
) {
    for (pattern, comments) in patterns_in(text) {
        // The first of a name counts, as it does for AutoCAD.
        if shared.source(path, &pattern.name).is_some() {
            continue;
        }
        if shared.sources.len() == MAX_PATTERNS {
            shared.cut = true;
            return;
        }
        let mm = file_unit_mm(&comments, pattern.unit).unwrap_or(mm_per_unit);
        out.patterns.push(LibraryPattern {
            data: FillPatternDefData {
                name: pattern.name.clone(),
                def: scaled_def(&pattern.def, mm),
                source_tile: None,
                solid: false,
                meta: Default::default(),
            },
            title: pattern.name.clone(),
            size: String::new(),
            note: pattern.description.clone(),
            scale: String::new(),
        });
        // As the kit gives an import: a file that names its unit is in millimetres already.
        let known = pattern.unit.map_or(1.0, |_| mm);
        shared.sources.push(Source {
            folder: path.to_vec(),
            pattern: ParsedPattern {
                def: scaled_def(&pattern.def, known),
                ..pattern
            },
            comments,
        });
    }
}

/// Every pattern in a file, each with the comments between its header and the next one. The first
/// has the ones above its header too: old files name their unit there.
fn patterns_in(text: &str) -> Vec<(ParsedPattern, String)> {
    let mut comments: Vec<(String, String)> = Vec::new();
    let mut above = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = header_name(line) {
            comments.push((name.to_owned(), std::mem::take(&mut above)));
        } else if line.starts_with(';') {
            let own = comments.last_mut().map_or(&mut above, |(_, own)| own);
            own.push_str(line);
            own.push('\n');
        }
    }
    parse_pat_text(text)
        .patterns
        .into_iter()
        .map(|pattern| {
            let own = comments
                .iter()
                .position(|(name, _)| *name == pattern.name)
                .map(|at| comments.remove(at).1);
            (pattern, own.unwrap_or_default())
        })
        .collect()
}

/// The name on a pattern's first line, `*NAME, description`.
fn header_name(line: &str) -> Option<&str> {
    let line = line.trim().strip_prefix('*')?;
    Some(line.split([',', ';']).next().unwrap_or(line).trim())
}

fn read_text(path: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    // The size is not asked for first: a file can grow while it is read.
    fs::File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(io::Error::other("too large"));
    }
    Ok(decode(&bytes))
}

/// Notepad may have saved the file with two bytes for each letter, or with a mark at the start.
fn decode(bytes: &[u8]) -> String {
    let wide = |from: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| from([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// What to do about a name that is taken in the shared folder.
#[derive(Debug, Clone, PartialEq)]
pub enum Taken {
    Ask,
    /// Replace the file, if this is still its exact text.
    Replace(String),
    KeepBoth,
}

#[derive(Debug, PartialEq)]
pub enum Added {
    /// Saved, under this name.
    Saved(String),
    /// The very same pattern is there already.
    Same,
    Taken {
        /// The file's exact text, for [`Taken::Replace`].
        text: String,
        /// More than this one pattern would be lost, or the name is in another file, so nothing
        /// is ever replaced.
        fixed: bool,
    },
}

/// Adds a saved pattern to the shared folder. `text` is its own file's text, and `mm_per_unit` the
/// unit of that text when it names none. `now` is the time for a backup's name.
pub fn add_to(
    folder: &Path,
    name: &str,
    text: &str,
    mm_per_unit: f64,
    taken: Taken,
    now: &str,
) -> Result<Added, String> {
    if !is_autocad_name(name) {
        return Err(format!("{name} is not a name that AutoCAD takes."));
    }
    // It never makes the shared folder itself: a drive that is gone must not turn into a new
    // folder somewhere else.
    fs::read_dir(folder).map_err(|error| cannot_reach(&error))?;
    let text = with_unit(text, mm_per_unit);
    let at = file_of(folder, name);
    let there = match read_text(&at) {
        Ok(there) => Some(there),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(_) => return Err(format!("The {name} there could not be read.")),
    };
    if there
        .as_ref()
        .is_some_and(|there| says_the_same(there, &text))
    {
        return Ok(Added::Same);
    }
    // The list shows the first of a name, so one in any other file counts as well.
    let others = names_in_other_files(folder, &at).map_err(|error| cannot_reach(&error))?;
    let elsewhere = others.contains(&name.to_ascii_uppercase());
    let Some(there) = there.or(elsewhere.then(String::new)) else {
        return write_new(&at, &text, name).map(|()| Added::Saved(name.to_owned()));
    };
    let fixed = elsewhere || !has_only(&there, name);
    match taken {
        Taken::Replace(expected) if expected == there && !fixed => {
            back_up(folder, name, &at, now)?;
            replace(&at, &text).map_err(|error| cannot_save(&error))?;
            Ok(Added::Saved(name.to_owned()))
        }
        Taken::Ask | Taken::Replace(_) => Ok(Added::Taken { text: there, fixed }),
        Taken::KeepBoth => {
            let own: Vec<String> = headers(&there);
            let free = free_name(name, |candidate| {
                let wanted = candidate.to_ascii_uppercase();
                others.contains(&wanted)
                    || own.contains(&wanted)
                    || file_of(folder, candidate).exists()
            });
            let text = with_name(&text, &free);
            write_new(&file_of(folder, &free), &text, &free).map(|()| Added::Saved(free))
        }
    }
}

/// The names in a file's headers, in capitals. Also of patterns that cannot be read.
fn headers(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(header_name)
        .map(str::to_ascii_uppercase)
        .collect()
}

/// Whether the file has this pattern and no other, not even one that cannot be read.
fn has_only(text: &str, name: &str) -> bool {
    headers(text) == [name.to_ascii_uppercase()]
}

/// The names of the patterns in the folder's files, but for the file `except`, in capitals.
fn names_in_other_files(folder: &Path, except: &Path) -> io::Result<HashSet<String>> {
    let mut names = HashSet::new();
    let same = |a: &Path| {
        a.file_name()
            .zip(except.file_name())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    };
    for entry in fs::read_dir(folder)? {
        let at = entry?.path();
        let is_pat = at
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("pat"));
        if is_pat
            && !same(&at)
            && let Ok(text) = read_text(&at)
        {
            names.extend(headers(&text));
        }
    }
    Ok(names)
}

fn file_of(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.pat"))
}

fn cannot_save(error: &io::Error) -> String {
    match error.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
            "You are not allowed to save in that folder.".to_owned()
        }
        ErrorKind::StorageFull => "That folder's drive is full.".to_owned(),
        _ => "That folder could not be written to.".to_owned(),
    }
}

/// Writes beside the place, then moves the whole file there, so nobody ever reads half of it.
/// Never writes over a file, not even one that somebody else made a moment ago.
fn write_new(at: &Path, text: &str, name: &str) -> Result<(), String> {
    let beside = beside(at);
    let done = write_through(&beside, text).and_then(|()| move_new(&beside, at));
    done.map_err(|error| {
        let _ = fs::remove_file(&beside);
        if error.kind() == ErrorKind::AlreadyExists {
            format!("Somebody just added a {name}. Try again.")
        } else {
            cannot_save(&error)
        }
    })
}

/// Not a `.pat`, so nobody takes it for a pattern.
fn beside(at: &Path) -> PathBuf {
    // Two copies can be on their way at once.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    at.with_extension(format!("{}-{n}.tmp", std::process::id()))
}

fn write_through(at: &Path, text: &str) -> io::Result<()> {
    let mut file = fs::File::create(at)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Rust's own rename would write over a file that is there.
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    // The folder's full form, which Windows takes at any length.
    let wide = |path: &Path| -> Vec<u16> {
        let full = path
            .parent()
            .zip(path.file_name())
            .and_then(|(folder, name)| Some(fs::canonicalize(folder).ok()?.join(name)));
        let path = full.as_deref().unwrap_or(path);
        path.as_os_str().encode_wide().chain([0]).collect()
    };
    // SAFETY: both texts end in a zero and outlive the call.
    match unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), MOVE_WRITE_THROUGH) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// Writes beside the file, then takes its place, so nobody ever reads half of it.
pub fn replace(at: &Path, text: &str) -> io::Result<()> {
    let beside = beside(at);
    let done = write_through(&beside, text).and_then(|()| fs::rename(&beside, at));
    if done.is_err() {
        let _ = fs::remove_file(&beside);
    }
    done
}

/// Keeps the shared file under `backups`, and reads it back to be sure.
fn back_up(folder: &Path, name: &str, at: &Path, now: &str) -> Result<(), String> {
    let failed = |_| format!("No backup could be made, so the {name} there was not replaced.");
    let backups = folder.join(BACKUPS);
    let old = fs::read(at).map_err(failed)?;
    fs::create_dir_all(&backups).map_err(failed)?;
    for copy in 1.. {
        let end = if copy == 1 {
            String::new()
        } else {
            format!("-{copy}")
        };
        let to = backups.join(format!("{name}_{now}{end}.pat"));
        match OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(mut file) => {
                file.write_all(&old).map_err(failed)?;
                drop(file);
                let kept = fs::read(&to).map_err(failed)?;
                return if kept == old {
                    Ok(())
                } else {
                    Err(failed(io::Error::other("not the same")))
                };
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(failed(error)),
        }
    }
    unreachable!("some number is free")
}

/// Line endings and blank lines say nothing.
fn says_the_same(a: &str, b: &str) -> bool {
    let lines = |text: &str| {
        text.lines()
            .map(|line| line.trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
    };
    lines(a) == lines(b)
}

/// The text with its unit named. Others may open it in a drawing with another unit.
fn with_unit(text: &str, mm_per_unit: f64) -> String {
    let known = patterns_in(text)
        .first()
        .is_none_or(|(pattern, comments)| file_unit_mm(comments, pattern.unit).is_some());
    if known {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut said = false;
    for line in text.lines() {
        out.push_str(line);
        out.push_str("\r\n");
        if !said && header_name(line).is_some() {
            out.push_str(&format!("{UNIT_COMMENT}{mm_per_unit}\r\n"));
            said = true;
        }
    }
    out
}

/// The text with its first pattern under another name. A description that no longer fits is cut.
fn with_name(text: &str, name: &str) -> String {
    let Some(line) = text.lines().find(|line| header_name(line).is_some()) else {
        return text.to_owned();
    };
    let after = line.find(',').map_or("", |comma| &line[comma..]);
    let new: String = format!("*{name}{after}").chars().take(MAX_LINE).collect();
    text.replacen(line, new.trim_end(), 1)
}

#[repr(C)]
#[derive(Default)]
struct Clock {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(now: *mut Clock);
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
}

const MOVE_WRITE_THROUGH: u32 = 8;

/// The time here, as the plug-in writes it in a backup's name.
pub fn now() -> String {
    let mut c = Clock::default();
    // SAFETY: Clock is laid out as Windows' SYSTEMTIME.
    unsafe { GetLocalTime(&mut c) };
    format!(
        "{:04}-{:02}-{:02}_{:02}{:02}{:02}",
        c.year, c.month, c.day, c.hour, c.minute, c.second
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test, gone afterwards.
    struct Place(PathBuf);

    impl Place {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let at = std::env::temp_dir().join(format!("hatch-shared-{}-{n}", std::process::id()));
            fs::create_dir_all(&at).unwrap();
            Self(at)
        }

        fn put(&self, file: &str, text: impl AsRef<[u8]>) {
            let at = self.0.join(file);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, text).unwrap();
        }

        fn text(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap()
        }

        fn files(&self, folder: &str) -> Vec<String> {
            let mut all: Vec<String> = fs::read_dir(self.0.join(folder))
                .into_iter()
                .flatten()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            all.sort();
            all
        }

        fn add(&self, name: &str, text: &str, taken: Taken) -> Result<Added, String> {
            add_to(&self.0, name, text, 25.4, taken, "2026-12-27_140000")
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const PLANK: &str = ";%UNITS=INCH\r\n*PLANK, Boards\r\n0,0,0,0,6\r\n\r\n";
    const WIDE: &str = ";%UNITS=INCH\r\n*PLANK, Boards\r\n0,0,0,0,8\r\n\r\n";

    fn names(folder: &LibraryFolder) -> Vec<&str> {
        folder
            .patterns
            .iter()
            .map(|p| p.data.name.as_str())
            .collect()
    }

    #[test]
    fn patterns_show_in_their_folders() {
        let place = Place::new();
        place.put("plank.pat", PLANK);
        place.put("Brick/two.PAT", "*A, First\n0,0,0,0,1\n*B\n0,0,0,0,2\n");
        place.put("Brick/Old/c.pat", "*C\n0,0,0,0,1\n");
        place.put("backups/PLANK_1.pat", PLANK);
        place.put("Empty/notes.txt", "*NO\n0,0,0,0,1\n");
        let shared = read(&place.0, 25.4).unwrap();
        assert_eq!(names(&shared.root), ["PLANK"]);
        assert_eq!(shared.root.patterns[0].note, "Boards");
        let [brick] = shared.root.folders.as_slice() else {
            panic!("{:?}", shared.root.folders);
        };
        assert_eq!(
            (brick.name.as_str(), names(brick)),
            ("Brick", vec!["A", "B"])
        );
        assert_eq!(names(&brick.folders[0]), ["C"]);
        assert_eq!(shared.message(), None);
        let old = ["Brick".to_owned(), "Old".to_owned()];
        assert!(shared.source(&old, "c").is_some());
        assert!(shared.source(&[], "c").is_none());
    }

    #[test]
    fn a_files_own_unit_counts_and_the_drawings_when_it_has_none() {
        let place = Place::new();
        place.put("a.pat", ";%UNITS=INCH\n*A\n0,0,0,0,2\n");
        place.put("b.pat", format!("*B\n{UNIT_COMMENT}304.8\n0,0,0,0,2\n"));
        place.put("c.pat", "*C\n0,0,0,0,2\n");
        let shared = read(&place.0, 10.0).unwrap();
        let step = |at: usize| shared.root.patterns[at].data.def.lines[0].offset.y();
        assert_eq!([step(0), step(1), step(2)], [50.8, 609.6, 20.0]);
        // A copy gets them as an import does.
        let source = |at: usize| shared.sources[at].pattern.def.lines[0].offset.y();
        assert_eq!([source(0), source(1), source(2)], [50.8, 2.0, 2.0]);
        assert!(shared.sources[1].comments.contains(UNIT_COMMENT));
    }

    #[test]
    fn a_folder_that_is_gone_is_said_and_never_made() {
        let place = Place::new();
        let gone = place.0.join("gone");
        assert_eq!(
            read(&gone, 1.0),
            Err("Cannot reach this folder.".to_owned())
        );
        let added = add_to(&gone, "PLANK", PLANK, 1.0, Taken::Ask, "now");
        assert_eq!(added, Err("Cannot reach this folder.".to_owned()));
        assert!(!gone.exists());
    }

    #[test]
    fn what_cannot_be_read_is_counted() {
        let place = Place::new();
        place.put("big.pat", vec![b' '; MAX_FILE as usize + 1]);
        place.put("1/2/3/4/5/deep.pat", PLANK);
        place.put("plank.pat", PLANK);
        let shared = read(&place.0, 1.0).unwrap();
        assert_eq!(names(&shared.root), ["PLANK"]);
        assert_eq!(shared.unread, 2);
        assert!(shared.message().unwrap().starts_with("2 files"));
    }

    #[test]
    fn a_folder_with_too_many_says_so() {
        let place = Place::new();
        let many: String = (0..MAX_PATTERNS + 1)
            .map(|n| format!("*P{n}\n0,0,0,0,1\n"))
            .collect();
        place.put("many.pat", many);
        let shared = read(&place.0, 1.0).unwrap();
        assert_eq!(shared.root.patterns.len(), MAX_PATTERNS);
        assert!(shared.message().unwrap().contains("too large"));
    }

    #[test]
    fn files_from_notepad_are_read() {
        let wide: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("*W\n0,0,0,0,1\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let place = Place::new();
        place.put("m.pat", "\u{feff}*M\n0,0,0,0,1\n");
        place.put("w.pat", wide);
        assert_eq!(names(&read(&place.0, 1.0).unwrap().root), ["M", "W"]);
    }

    #[test]
    fn a_new_pattern_is_added_as_it_is() {
        let place = Place::new();
        assert_eq!(
            place.add("PLANK", PLANK, Taken::Ask),
            Ok(Added::Saved("PLANK".into()))
        );
        assert_eq!(place.text("PLANK.pat"), PLANK);
        assert_eq!(place.add("PLANK", PLANK, Taken::Ask), Ok(Added::Same));
        assert_eq!(place.files(""), ["PLANK.pat"]);
        assert!(place.add("../OUT", PLANK, Taken::Ask).is_err());
    }

    #[test]
    fn a_second_one_is_listed_after_the_first() {
        let place = Place::new();
        for (taken, text) in [(Taken::Ask, PLANK), (Taken::KeepBoth, WIDE)] {
            add_to(&place.0, "PLANK", text, 25.4, taken, "now").unwrap();
        }
        let shared = read(&place.0, 25.4).unwrap();
        let names: Vec<_> = shared
            .root
            .patterns
            .iter()
            .map(|p| p.data.name.as_str())
            .collect();
        assert_eq!(names, ["PLANK", "PLANK-2"]);
    }

    #[test]
    fn a_long_path_is_no_problem() {
        let place = Place::new();
        let deep = (0..6).fold(place.0.clone(), |at, _| at.join("d".repeat(50)));
        fs::create_dir_all(&deep).unwrap();
        for (taken, name) in [(Taken::Ask, "PLANK"), (Taken::KeepBoth, "PLANK-2")] {
            let text = if name == "PLANK" { PLANK } else { WIDE };
            let done = add_to(&deep, "PLANK", text, 25.4, taken, "now");
            assert_eq!(done, Ok(Added::Saved(name.into())));
        }
        assert_eq!(fs::read_dir(&deep).unwrap().count(), 2);
    }

    #[test]
    fn a_text_without_a_unit_gets_one() {
        let place = Place::new();
        place.add("A", "*A\n0,0,0,0,2\n", Taken::Ask).unwrap();
        let shared = read(&place.0, 1.0).unwrap();
        let step = shared.root.patterns[0].data.def.lines[0].offset.y();
        assert_eq!(step, 50.8, "two inches, in a metric drawing too");
    }

    #[test]
    fn a_taken_name_is_asked_about_and_replaced_with_a_backup() {
        let place = Place::new();
        place.put("PLANK.pat", PLANK);
        let taken = |text: &str| {
            Ok(Added::Taken {
                text: text.into(),
                fixed: false,
            })
        };
        assert_eq!(place.add("PLANK", WIDE, Taken::Ask), taken(PLANK));
        // Somebody changed it while the question was open.
        let other = PLANK.replace(",6", ",7");
        place.put("PLANK.pat", &other);
        let replace = |text: &str| Taken::Replace(text.into());
        assert_eq!(place.add("PLANK", WIDE, replace(PLANK)), taken(&other));
        assert_eq!(place.text("PLANK.pat"), other);
        assert!(place.files("backups").is_empty());

        for (from, to) in [(&*other, WIDE), (WIDE, PLANK)] {
            let done = place.add("PLANK", to, replace(from));
            assert_eq!(done, Ok(Added::Saved("PLANK".into())));
            assert_eq!(place.text("PLANK.pat"), to);
        }
        let kept = place.files("backups");
        assert_eq!(
            kept,
            [
                "PLANK_2026-12-27_140000-2.pat",
                "PLANK_2026-12-27_140000.pat"
            ]
        );
        assert_eq!(place.text(&format!("backups/{}", kept[1])), other);
        assert_eq!(
            place.files(""),
            ["PLANK.pat", "backups"],
            "nothing is left over"
        );
    }

    #[test]
    fn keeping_both_takes_the_next_name() {
        let place = Place::new();
        place.put("PLANK.pat", PLANK);
        place.put("PLANK-2.pat", PLANK);
        let done = place.add("PLANK", WIDE, Taken::KeepBoth);
        assert_eq!(done, Ok(Added::Saved("PLANK-3".into())));
        assert_eq!(
            place.text("PLANK-3.pat"),
            WIDE.replace("*PLANK", "*PLANK-3")
        );
        assert_eq!(place.text("PLANK.pat"), PLANK);
    }

    #[test]
    fn a_file_with_several_patterns_is_never_replaced() {
        let place = Place::new();
        let two = format!("{PLANK}*OTHER\r\n0,0,0,0,1\r\n");
        place.put("PLANK.pat", &two);
        let done = place.add("PLANK", WIDE, Taken::Replace(two.clone()));
        assert!(matches!(done, Ok(Added::Taken { fixed: true, .. })));
        assert_eq!(place.text("PLANK.pat"), two);
    }

    #[test]
    fn a_file_with_another_pattern_is_never_replaced() {
        // The file's name says one thing and its pattern another, or a pattern cannot be read.
        for there in [
            "*PLANK-WIDE\r\n0,0,0,0,1\r\n".to_owned(),
            format!("{PLANK}*BROKEN\r\n0,0,0,\r\n"),
        ] {
            let place = Place::new();
            place.put("PLANK.pat", &there);
            let done = place.add("PLANK", WIDE, Taken::Replace(there.clone()));
            assert!(matches!(done, Ok(Added::Taken { fixed: true, .. })));
            assert_eq!(place.text("PLANK.pat"), there);
        }
    }

    #[test]
    fn a_name_in_any_file_of_the_folder_is_taken() {
        let place = Place::new();
        let office = format!("{PLANK}*PLANK-2\r\n0,0,0,0,1\r\n");
        place.put("office.pat", &office);
        for taken in [Taken::Ask, Taken::Replace(String::new())] {
            let done = place.add("PLANK", WIDE, taken);
            assert!(matches!(done, Ok(Added::Taken { fixed: true, .. })));
        }
        assert_eq!(place.files(""), ["office.pat"]);
        let done = place.add("PLANK", WIDE, Taken::KeepBoth);
        assert_eq!(done, Ok(Added::Saved("PLANK-3".into())));
        assert_eq!(place.text("office.pat"), office);
        assert_eq!(place.files(""), ["PLANK-3.pat", "office.pat"]);
    }

    #[test]
    fn a_new_file_never_takes_the_place_of_one_made_meanwhile() {
        let place = Place::new();
        place.put("PLANK.pat", PLANK);
        let done = write_new(&place.0.join("PLANK.pat"), WIDE, "PLANK");
        assert!(done.is_err_and(|why| why.contains("just added")));
        assert_eq!(place.text("PLANK.pat"), PLANK);
        assert_eq!(place.files(""), ["PLANK.pat"]);
    }

    /// Up to version 0.4.0 the unit was above the header.
    #[test]
    fn an_old_file_in_feet_keeps_its_size() {
        let place = Place::new();
        let old = format!("{UNIT_COMMENT}304.8\r\n*OLD\r\n0,0,0,0,2\r\n");
        place.put("OLD.pat", &old);
        place
            .add("COPY", &old.replace("OLD", "COPY"), Taken::Ask)
            .unwrap();
        assert_eq!(place.text("COPY.pat").matches(UNIT_COMMENT).count(), 1);
        let shared = read(&place.0, 25.4).unwrap();
        for at in 0..2 {
            let step = shared.root.patterns[at].data.def.lines[0].offset.y();
            assert_eq!(step, 609.6);
            assert!(shared.sources[at].comments.contains(UNIT_COMMENT));
        }
    }

    #[test]
    fn no_backup_means_no_replacing() {
        let place = Place::new();
        place.put("PLANK.pat", PLANK);
        // A file where the folder for backups should be.
        place.put("backups", "");
        let done = place.add("PLANK", WIDE, Taken::Replace(PLANK.into()));
        assert!(done.is_err_and(|why| why.contains("was not replaced")));
        assert_eq!(place.text("PLANK.pat"), PLANK);
    }

    #[test]
    fn a_file_that_cannot_be_written_stays_as_it_was() {
        let place = Place::new();
        place.put("PLANK.pat", PLANK);
        let at = place.0.join("PLANK.pat");
        let lock = |on| {
            let mut rights = fs::metadata(&at).unwrap().permissions();
            rights.set_readonly(on);
            fs::set_permissions(&at, rights).unwrap();
        };
        lock(true);
        let done = place.add("PLANK", WIDE, Taken::Replace(PLANK.into()));
        lock(false);
        assert!(done.is_err_and(|why| why.contains("not allowed")));
        assert_eq!(place.text("PLANK.pat"), PLANK);
        assert_eq!(place.files(""), ["PLANK.pat", "backups"]);
    }

    #[test]
    fn a_backups_name_has_the_time() {
        let now = now();
        assert_eq!(now.len(), 17);
        assert!(now.starts_with("20") && now.as_bytes()[10] == b'_', "{now}");
    }
}
