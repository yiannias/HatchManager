//! The libraries in the list: the built-in one, and folders this person has added.
//!
//! A person can name them and put them in order. The name is a label here only.
//! Nothing in this file changes a folder.

use crate::shared::{self, Shared};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// The built-in library's id.
pub const BUILT_IN: &str = "built-in";
pub const BUILT_IN_NAME: &str = "Library";
/// Headings that are not libraries.
const OTHER_HEADINGS: [&str; 2] = ["My Patterns", "This Drawing"];
const MAX_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// Stays the same when the name or the folder changes.
    pub id: String,
    pub name: String,
    /// `None` for the built-in library.
    pub folder: Option<PathBuf>,
}

/// Every library, in the order of the list. The built-in one is always among them.
#[derive(Debug, Clone, PartialEq)]
pub struct Libraries {
    places: Vec<Place>,
}

impl Default for Libraries {
    fn default() -> Self {
        Self {
            places: vec![Place {
                id: BUILT_IN.into(),
                name: BUILT_IN_NAME.into(),
                folder: None,
            }],
        }
    }
}

impl Libraries {
    /// What [`Self::to_text`] kept. Whatever is wrong in it is left out.
    pub fn from_text(text: &str) -> Self {
        let kept: Vec<Place> = serde_json::from_str(text).unwrap_or_default();
        let mut all = Self { places: Vec::new() };
        for place in kept {
            let built_in = place.id == BUILT_IN;
            if all.get(&place.id).is_some() || built_in != place.folder.is_none() {
                continue;
            }
            if built_in {
                all.places.extend(Self::default().places);
            } else if place
                .folder
                .as_deref()
                .is_some_and(|folder| all.at(folder).is_none())
            {
                let name = all.free_name(&place.name, None);
                all.places.push(Place { name, ..place });
            }
        }
        if all.get(BUILT_IN).is_none() {
            all.places.splice(0..0, Self::default().places);
        }
        all
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(&self.places).unwrap_or_default()
    }

    pub fn places(&self) -> &[Place] {
        &self.places
    }

    pub fn get(&self, id: &str) -> Option<&Place> {
        self.places.iter().find(|place| place.id == id)
    }

    fn at(&self, folder: &Path) -> Option<&Place> {
        self.places
            .iter()
            .find(|place| place.folder.as_deref().is_some_and(|f| same(f, folder)))
    }

    /// Adds a folder at the end, under the folder's own name. `own` is where My Patterns are.
    pub fn add(&mut self, folder: PathBuf, own: Option<&Path>) -> Result<String, String> {
        self.check(&folder, own, None)?;
        let wanted = folder.file_name().map_or_else(
            || folder.display().to_string(),
            |name| name.display().to_string(),
        );
        let id = (1..)
            .map(|n| format!("folder-{n}"))
            .find(|id| self.get(id).is_none())
            .expect("some number is free");
        self.places.push(Place {
            id: id.clone(),
            name: self.free_name(&wanted, None),
            folder: Some(folder),
        });
        Ok(id)
    }

    /// Points an added library at another folder. Its name stays.
    pub fn change_folder(
        &mut self,
        id: &str,
        folder: PathBuf,
        own: Option<&Path>,
    ) -> Result<(), String> {
        self.check(&folder, own, Some(id))?;
        if let Some(place) = self.added(id) {
            place.folder = Some(folder);
        }
        Ok(())
    }

    fn check(&self, folder: &Path, own: Option<&Path>, id: Option<&str>) -> Result<(), String> {
        if own.is_some_and(|own| same(own, folder)) {
            return Err("That folder is already in the list, as My Patterns.".into());
        }
        match self.at(folder) {
            Some(place) if Some(place.id.as_str()) != id => Err(format!(
                "That folder is already in the list, as {}.",
                place.name
            )),
            _ => Ok(()),
        }
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        let name = tidy(name);
        if name.is_empty() {
            return Err("A library needs a name.".into());
        }
        if self.is_taken(&name, Some(id)) {
            return Err(format!("There is already a {name} in the list."));
        }
        if let Some(place) = self.added(id) {
            place.name = name;
        }
        Ok(())
    }

    /// Takes it off the list. The built-in one stays.
    pub fn remove(&mut self, id: &str) {
        self.places
            .retain(|place| place.id != id || place.folder.is_none());
    }

    /// Moves a library, so that it is at `to` afterwards.
    pub fn move_to(&mut self, id: &str, to: usize) {
        if let Some(from) = self.places.iter().position(|place| place.id == id) {
            let place = self.places.remove(from);
            self.places.insert(to.min(self.places.len()), place);
        }
    }

    fn added(&mut self, id: &str) -> Option<&mut Place> {
        self.places
            .iter_mut()
            .find(|place| place.id == id && place.folder.is_some())
    }

    fn is_taken(&self, name: &str, id: Option<&str>) -> bool {
        // The built-in library may be further down in a kept list, so its name always counts.
        OTHER_HEADINGS
            .iter()
            .chain([&BUILT_IN_NAME])
            .any(|other| other.eq_ignore_ascii_case(name))
            || self.places.iter().any(|place| {
                Some(place.id.as_str()) != id && place.name.to_lowercase() == name.to_lowercase()
            })
    }

    fn free_name(&self, wanted: &str, id: Option<&str>) -> String {
        let wanted = match tidy(wanted) {
            name if name.is_empty() => "Patterns".to_owned(),
            name => name,
        };
        if !self.is_taken(&wanted, id) {
            return wanted;
        }
        (2..)
            .map(|n| format!("{wanted} {n}"))
            .find(|name| !self.is_taken(name, id))
            .expect("some number is free")
    }
}

/// Where My Patterns are, as `PatternLibrary.cs` has it.
pub fn own_folder() -> Option<PathBuf> {
    let settings = std::env::var_os("APPDATA").filter(|path| !path.is_empty())?;
    Some(Path::new(&settings).join("HatchManager").join("patterns"))
}

fn tidy(name: &str) -> String {
    let one_line = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = one_line.chars().take(MAX_NAME).collect();
    short.trim_end().to_owned()
}

/// Whether two paths say the same folder. The drive is not asked: it may be slow or gone.
fn same(a: &Path, b: &Path) -> bool {
    let parts = |path: &Path| {
        path.components()
            .filter(|part| *part != Component::CurDir)
            .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
            .collect::<Vec<_>>()
    };
    parts(a) == parts(b)
}

/// What a read was for: the folder, and the drawing's unit.
type Asked = (PathBuf, f64);
type Answer = Result<Arc<Shared>, String>;

#[derive(Default)]
struct Shelf {
    /// The read on its way. There is never a second one, so a drive that does not answer cannot
    /// pile them up.
    reading: Option<Asked>,
    /// Another read was asked for since that one began.
    again: bool,
    /// The last answer, and what it was for.
    seen: Option<(Asked, Answer)>,
}

/// What is in each added folder. Each is read by itself, so that one slow drive holds up only its
/// own library.
pub struct Shelves {
    shelves: HashMap<String, Shelf>,
    done: Sender<(String, Asked, Answer)>,
    answers: Receiver<(String, Asked, Answer)>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

/// What to show for one library.
#[derive(Debug, Clone, PartialEq)]
pub enum Contents {
    Reading,
    Read(Arc<Shared>),
    Failed(String),
}

impl Shelves {
    /// `wake` is called, on another thread, when there is something for [`Self::take_answers`].
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (done, answers) = channel();
        Self {
            shelves: HashMap::new(),
            done,
            answers,
            wake: Arc::new(wake),
        }
    }

    /// Reads every added folder again, and forgets the ones no longer in the list.
    pub fn read_all(&mut self, libraries: &Libraries, mm_per_unit: f64) {
        self.shelves.retain(|id, _| libraries.get(id).is_some());
        for place in libraries.places() {
            if let Some(folder) = &place.folder {
                self.read(&place.id, folder, mm_per_unit);
            }
        }
    }

    pub fn read(&mut self, id: &str, folder: &Path, mm_per_unit: f64) {
        let shelf = self.shelves.entry(id.to_owned()).or_default();
        if shelf.reading.is_some() {
            shelf.again = true;
            return;
        }
        let asked = (folder.to_owned(), mm_per_unit);
        shelf.reading = Some(asked.clone());
        shelf.again = false;
        let (id, done, wake) = (id.to_owned(), self.done.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let answer = shared::read(&asked.0, asked.1).map(Arc::new);
            // The window may be closed by now.
            let _ = done.send((id, asked, answer));
            wake();
        });
    }

    /// Takes what has arrived. True when the list looks different now.
    pub fn take_answers(&mut self, libraries: &Libraries, mm_per_unit: f64) -> bool {
        let mut changed = false;
        while let Ok((id, asked, answer)) = self.answers.try_recv() {
            // An answer for a library that was removed, or for one since read anew under its id.
            let Some(shelf) = self
                .shelves
                .get_mut(&id)
                .filter(|shelf| shelf.reading.as_ref() == Some(&asked))
            else {
                continue;
            };
            shelf.reading = None;
            let Some(folder) = libraries.get(&id).and_then(|place| place.folder.clone()) else {
                continue;
            };
            let wanted = (folder, mm_per_unit);
            let again = shelf.again || asked != wanted;
            let now = Some((asked, answer));
            changed |= shelf.seen != now;
            shelf.seen = now;
            if again {
                self.read(&id, &wanted.0, wanted.1);
            }
        }
        changed
    }

    /// What is known of a library now. An answer for another folder or unit is not shown.
    pub fn contents(&self, place: &Place, mm_per_unit: f64) -> Contents {
        let seen = self.shelves.get(&place.id).and_then(|s| s.seen.as_ref());
        match seen {
            Some(((folder, mm), answer))
                if Some(folder) == place.folder.as_ref() && *mm == mm_per_unit =>
            {
                match answer {
                    Ok(shared) => Contents::Read(shared.clone()),
                    Err(why) => Contents::Failed(why.clone()),
                }
            }
            _ => Contents::Reading,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    fn names(libraries: &Libraries) -> Vec<&str> {
        libraries.places().iter().map(|p| p.name.as_str()).collect()
    }

    fn with(folders: &[&str]) -> (Libraries, Vec<String>) {
        let mut all = Libraries::default();
        let ids = folders
            .iter()
            .map(|folder| all.add(folder.into(), None).unwrap())
            .collect();
        (all, ids)
    }

    #[test]
    fn a_folder_is_added_under_its_own_name() {
        let (all, _) = with(&[r"C:\a\Office", r"C:\b\office", r"C:\c\Library", r"D:\"]);
        assert_eq!(
            names(&all),
            ["Library", "Office", "office 2", "Library 2", r"D:\"]
        );
    }

    #[test]
    fn the_same_folder_is_not_added_twice() {
        let (mut all, ids) = with(&[r"C:\a\Office", r"C:\b"]);
        let own = Path::new(r"C:\mine");
        for again in [r"c:\A\office\", r"C:/a/./Office"] {
            let why = all.add(again.into(), Some(own)).unwrap_err();
            assert!(why.ends_with("as Office."), "{why}");
        }
        assert!(all.add(own.into(), Some(own)).is_err());
        assert!(
            all.change_folder(&ids[1], r"C:\a\Office".into(), None)
                .is_err()
        );
        // Its own folder, and a new one, are fine. The name stays.
        assert!(
            all.change_folder(&ids[0], r"C:\a\Office".into(), None)
                .is_ok()
        );
        assert!(all.change_folder(&ids[0], r"C:\new".into(), None).is_ok());
        assert_eq!(names(&all), ["Library", "Office", "b"]);
    }

    #[test]
    fn names_are_checked() {
        let (mut all, ids) = with(&[r"C:\a", r"C:\b"]);
        all.rename(&ids[0], "  Office \n Standards ").unwrap();
        for taken in [
            "office standards",
            "My Patterns",
            "this drawing",
            "LIBRARY",
            " ",
        ] {
            assert!(all.rename(&ids[1], taken).is_err(), "{taken}");
        }
        assert!(
            all.rename(&ids[0], "OFFICE Standards").is_ok(),
            "its own name"
        );
        all.rename(BUILT_IN, "Mine").unwrap();
        assert_eq!(names(&all), ["Library", "OFFICE Standards", "b"]);
    }

    #[test]
    fn libraries_move_and_only_added_ones_are_removed() {
        let (mut all, ids) = with(&[r"C:\a", r"C:\b"]);
        all.move_to(&ids[1], 0);
        assert_eq!(names(&all), ["b", "Library", "a"]);
        all.move_to(BUILT_IN, 99);
        assert_eq!(names(&all), ["b", "a", "Library"]);
        all.remove(BUILT_IN);
        all.remove(&ids[1]);
        assert_eq!(names(&all), ["a", "Library"]);
    }

    #[test]
    fn the_list_is_kept_between_runs() {
        let (mut all, ids) = with(&[r"\\server\cad\Hatches", r"C:\b"]);
        all.rename(&ids[0], "Office").unwrap();
        all.move_to(BUILT_IN, 1);
        assert_eq!(Libraries::from_text(&all.to_text()), all);
        for broken in ["", "nonsense", "[]", r#"[{"id":"built-in"}]"#] {
            assert_eq!(Libraries::from_text(broken), Libraries::default());
        }
        let odd = r#"[{"id":"x","name":"Library","folder":"C:\\a"},{"id":"x","name":"b","folder":"C:\\b"},
            {"id":"y","name":"c","folder":"C:\\A"},{"id":"z","name":"d","folder":null}]"#;
        assert_eq!(names(&Libraries::from_text(odd)), ["Library", "Library 2"]);
    }

    /// Waits for the reads that are on their way.
    fn settle(shelves: &mut Shelves, libraries: &Libraries, mm: f64, woken: &Receiver<()>) {
        while shelves
            .shelves
            .values()
            .any(|shelf| shelf.reading.is_some())
        {
            woken.recv_timeout(Duration::from_secs(20)).unwrap();
            shelves.take_answers(libraries, mm);
        }
    }

    #[test]
    fn each_folder_is_read_by_itself() {
        let place = std::env::temp_dir().join(format!("hatch-libraries-{}", std::process::id()));
        fs::create_dir_all(&place).unwrap();
        fs::write(place.join("a.pat"), "*A\n0,0,0,0,2\n").unwrap();
        let mut all = Libraries::default();
        let here = all.add(place.clone(), None).unwrap();
        let gone = all.add(place.join("gone"), None).unwrap();
        let (tell, woken) = channel();
        let mut shelves = Shelves::new(move || tell.send(()).unwrap_or_default());
        shelves.read_all(&all, 1.0);
        let contents = |shelves: &Shelves, all: &Libraries, id: &str, mm| {
            shelves.contents(all.get(id).unwrap(), mm)
        };
        assert_eq!(contents(&shelves, &all, &here, 1.0), Contents::Reading);
        settle(&mut shelves, &all, 1.0, &woken);
        let Contents::Read(read) = contents(&shelves, &all, &here, 1.0) else {
            panic!("not read");
        };
        assert_eq!(read.root.patterns.len(), 1);
        assert!(matches!(
            contents(&shelves, &all, &gone, 1.0),
            Contents::Failed(_)
        ));
        // A drawing in another unit needs another read, and one on its way does not count for it.
        assert_eq!(contents(&shelves, &all, &here, 25.4), Contents::Reading);
        shelves.read_all(&all, 1.0);
        shelves.read_all(&all, 25.4);
        settle(&mut shelves, &all, 25.4, &woken);
        assert!(matches!(
            contents(&shelves, &all, &here, 25.4),
            Contents::Read(_)
        ));
        // Another folder never shows what was in the last one.
        all.change_folder(&here, place.join("other"), None).unwrap();
        assert_eq!(contents(&shelves, &all, &here, 25.4), Contents::Reading);
        // An answer for a library that was removed goes nowhere.
        shelves.read_all(&all, 25.4);
        all.remove(&gone);
        shelves.read_all(&all, 25.4);
        settle(&mut shelves, &all, 25.4, &woken);
        assert!(!shelves.shelves.contains_key(&gone));
        fs::remove_dir_all(&place).unwrap();
    }
}
