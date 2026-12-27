//! The hatch library that ships with HatchManager: its folders, and what each pattern is.
//!
//! `index.json` names the folders, titles, sizes, and notes. The lines come from the `.pat` files
//! beside it, which are the ones AutoCAD reads, so the picture and the hatch cannot differ.

use crate::library::library_def;
use serde::Deserialize;
use spatial_hatch_kit::model::catalog::{FillPatternDefData, LibraryFolder, LibraryPattern};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const INDEX: &str = "index.json";
/// The library's files all name their unit, so this one is never used for them.
const INCH: f64 = 25.4;

#[derive(Deserialize)]
struct Index {
    folders: Vec<Shelf>,
    patterns: Vec<Entry>,
}

/// A folder, and the names of the ones inside it.
#[derive(Deserialize)]
struct Shelf {
    name: String,
    folders: Vec<String>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    folder: Vec<String>,
    title: String,
    size: String,
    note: String,
    sized: Sized,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Sized {
    True,
    Paper,
}

impl Sized {
    fn words(&self) -> &'static str {
        match self {
            Sized::True => "True size",
            Sized::Paper => "Sized on paper: use the drawing's scale factor",
        }
    }
}

/// Where the library is: the folder named by `--library-folder=`, or else the one in the bundle.
/// This program is in `Contents\R26` there, and the library in `Contents\Library`.
pub fn folder(flags: &[String]) -> Option<PathBuf> {
    flags
        .iter()
        .find_map(|flag| flag.strip_prefix("--library-folder="))
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| in_bundle(&std::env::current_exe().ok()?))
}

fn in_bundle(program: &Path) -> Option<PathBuf> {
    Some(program.parent()?.parent()?.join("Library"))
}

/// The library in `folder`, in its own order. Empty when there is no such folder, as in a build
/// that was never installed. A pattern that cannot be read is left out, and named in the second list.
pub fn read(folder: &Path) -> Result<(Vec<LibraryFolder>, Vec<String>), String> {
    let text = match fs::read_to_string(folder.join(INDEX)) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound && !folder.is_dir() => {
            return Ok((vec![], vec![]));
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(format!("{INDEX} is missing."));
        }
        Err(error) => return Err(error.to_string()),
    };
    let index: Index = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let empty = |name: &str| LibraryFolder {
        name: name.to_owned(),
        folders: vec![],
        patterns: vec![],
    };
    let mut library: Vec<LibraryFolder> = index
        .folders
        .iter()
        .map(|shelf| LibraryFolder {
            folders: shelf.folders.iter().map(|name| empty(name)).collect(),
            ..empty(&shelf.name)
        })
        .collect();
    let mut missing = Vec::new();
    for entry in index.patterns {
        // A name from the file is part of a path here.
        let plain = crate::session::is_autocad_name(&entry.name);
        let def = plain
            .then(|| fs::read_to_string(folder.join(format!("{}.pat", entry.name))).ok())
            .flatten()
            .and_then(|text| library_def(&text, INCH));
        match (def, shelf_at(&mut library, &entry.folder)) {
            (Some(def), Some(shelf)) => shelf.patterns.push(LibraryPattern {
                data: FillPatternDefData {
                    name: entry.name,
                    def,
                    source_tile: None,
                    solid: false,
                    meta: Default::default(),
                },
                title: entry.title,
                size: entry.size,
                note: entry.note,
                scale: entry.sized.words().to_owned(),
            }),
            _ => missing.push(entry.name),
        }
    }
    Ok((library, missing))
}

fn shelf_at<'a>(
    folders: &'a mut [LibraryFolder],
    path: &[String],
) -> Option<&'a mut LibraryFolder> {
    let (name, inside) = path.split_first()?;
    let folder = folders.iter_mut().find(|folder| &folder.name == name)?;
    if inside.is_empty() {
        Some(folder)
    } else {
        shelf_at(&mut folder.folders, inside)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::catalog::DrawingCatalog;
    use crate::library::{plan_copy, sample_of};
    use spatial_hatch_kit::ui::library::{pattern_count, patterns_below};
    use std::sync::OnceLock;

    /// The library as it is in this repository.
    pub fn ours() -> (Vec<LibraryFolder>, Vec<String>) {
        static READ: OnceLock<(Vec<LibraryFolder>, Vec<String>)> = OnceLock::new();
        READ.get_or_init(|| read(&repository()).unwrap()).clone()
    }

    /// A folder laid out as the installed one: the index, with the patterns beside it.
    fn repository() -> PathBuf {
        static MADE: OnceLock<PathBuf> = OnceLock::new();
        MADE.get_or_init(|| {
            let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../library");
            let made = std::env::temp_dir().join(format!("hatch-library-{}", std::process::id()));
            fs::create_dir_all(&made).unwrap();
            fs::copy(library.join(INDEX), made.join(INDEX)).unwrap();
            for file in fs::read_dir(library.join("patterns")).unwrap() {
                let file = file.unwrap();
                fs::copy(file.path(), made.join(file.file_name())).unwrap();
            }
            made
        })
        .clone()
    }

    #[test]
    fn every_pattern_is_on_its_shelf() {
        let (library, missing) = ours();
        assert_eq!(missing, Vec::<String>::new());
        let files = fs::read_dir(repository()).unwrap().count() - 1;
        assert_eq!(library.iter().map(pattern_count).sum::<usize>(), files);
        assert_eq!(library[0].name, "Masonry");
        let inside: Vec<_> = library[0].folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(inside[..2], ["Brick", "Brick & Mortar"]);
        for top in &library {
            assert!(pattern_count(top) > 0, "{} is empty", top.name);
            for folder in &top.folders {
                assert!(pattern_count(folder) > 0, "{} is empty", folder.name);
            }
        }
        // An inch of the file is 25.4 mm, whatever the drawing is in.
        let brick = &library[0].folders[0].patterns[0];
        assert_eq!(brick.data.name, "BRICK-MOD-RUN");
        assert_eq!(brick.scale, "True size");
        let across = brick.data.def.lines[1].offset;
        assert!(
            (across.y().abs() - 8.0 / 3.0 * 25.4).abs() < 1e-3,
            "{across:?}"
        );
    }

    #[test]
    fn every_pattern_can_be_copied_in_inches_and_in_millimetres() {
        let (library, _) = ours();
        let mut all = Vec::new();
        library
            .iter()
            .for_each(|folder| patterns_below(folder, &mut all));
        for mm_per_unit in [25.4, 1.0, 304.8] {
            for pattern in &all {
                let name = &pattern.data.name;
                let copy = plan_copy(&pattern.data, &DrawingCatalog::default(), mm_per_unit)
                    .unwrap_or_else(|why| panic!("{name} at {mm_per_unit}: {why}"));
                assert!(crate::session::is_autocad_name(&copy.name), "{}", copy.name);
                assert!(copy.pat_text.is_ascii());
                let lines = sample_of(&copy.pat_text, mm_per_unit).unwrap().lines;
                assert_eq!(lines.len(), pattern.data.def.lines.len(), "{name}");
                for (new, old) in lines.iter().zip(&pattern.data.def.lines) {
                    let off = (new.base[0] * mm_per_unit - old.origin.x())
                        .abs()
                        .max((new.offset[1] * mm_per_unit - old.offset.y()).abs());
                    // A long line keeps as few as 4 decimals. A step of many meters then turns a
                    // little with its angle, and all of the family with it.
                    let turned = old.offset.x().hypot(old.offset.y()) * 0.00005f64.to_radians();
                    assert!(
                        off < 0.02 + turned,
                        "{name} at {mm_per_unit} is off by {off} mm"
                    );
                }
            }
        }
    }

    #[test]
    #[ignore = "a measurement, for release builds"]
    fn how_many_copies_open_for_editing() {
        let (library, _) = ours();
        let mut all = Vec::new();
        library
            .iter()
            .for_each(|folder| patterns_below(folder, &mut all));
        for pattern in all {
            let copy = plan_copy(&pattern.data, &DrawingCatalog::default(), 25.4).unwrap();
            let def = library_def(&copy.pat_text, 25.4).unwrap();
            let start = std::time::Instant::now();
            let found = crate::catalog::editable_tile(&def);
            let ms = start.elapsed().as_millis();
            let tile = found.map(|t| (t.elements().len(), t.width / 25.4, t.height / 25.4));
            println!("TILE {} {ms} {tile:?}", pattern.data.name);
        }
    }

    #[test]
    fn a_missing_or_broken_library_is_not_a_crash() {
        let folder = std::env::temp_dir().join(format!("hatch-broken-{}", std::process::id()));
        assert_eq!(read(&folder), Ok((vec![], vec![])));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(read(&folder), Err("index.json is missing.".to_owned()));
        fs::write(folder.join(INDEX), "{").unwrap();
        assert!(read(&folder).is_err());
        let entry = |name: &str, folder: &str| {
            format!(
                r#"{{"name":"{name}","folder":["{folder}"],"title":"","size":"","note":"","sized":"true"}}"#
            )
        };
        let patterns = [
            entry("GONE", "A"),
            entry("..", "A"),
            entry("LINE", "B"),
            entry("LINE", "A"),
        ];
        let index = format!(
            r#"{{"folders":[{{"name":"A","folders":[]}}],"patterns":[{}]}}"#,
            patterns.join(",")
        );
        fs::write(folder.join(INDEX), index).unwrap();
        fs::write(folder.join("LINE.pat"), "*LINE\n0,0,0,0,1\n").unwrap();
        let (library, missing) = read(&folder).unwrap();
        assert_eq!(missing, ["GONE", "..", "LINE"]);
        assert_eq!(library[0].patterns.len(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_folder_can_be_named() {
        let named = folder(&[r"--library-folder=D:\Try".to_owned()]);
        assert_eq!(named, Some(PathBuf::from(r"D:\Try")));
        let own = folder(&["--library-folder=".to_owned()]).unwrap();
        assert!(own.ends_with("Library"));
        assert_eq!(
            in_bundle(Path::new(r"C:\H.bundle\Contents\R26\hatch_manager_ui.exe")),
            Some(PathBuf::from(r"C:\H.bundle\Contents\Library"))
        );
    }
}
