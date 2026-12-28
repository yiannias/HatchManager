#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

//! HatchManager's window. AutoCAD owns it (`--owner-hwnd`), and it shows the shared
//! hatch editor for the drawing AutoCAD has active.
//!
//! Threads: pipe requests run on one worker thread, and the change feed runs on the
//! kit's poll thread. The UI thread only sends jobs and reads replies, so a slow or
//! busy AutoCAD never freezes the window.

mod build_info;
mod catalog;
mod chrome;
mod help;
mod host;
mod libraries;
mod library;
#[cfg(test)]
mod look;
mod menu;
mod paste;
mod pointer;
mod presses;
mod session;
mod shared;
mod shipped;
mod tile_text;

use crate::presses::PressLog;
use acad_bridge::{FeedHandle, FeedMessage, FeedPoll, PipeClient};
use catalog::{DrawingCatalog, Library, PreparedDef, prepare_definition};
use hatch_manager_protocol::{
    DrawingInfo, DrawingUnit, FeedEvent, ImportItem, RawSample, Refused, Request, Response,
};
use host::{ADD_LIBRARY, CHANGE_FOLDER, EXPORT_NOTICE, HmHost, OPEN_FOLDER, tile_unit};
use libraries::{BUILT_IN, BUILT_IN_NAME, Contents, Libraries, Shelves, own_folder};
use library::{
    ImportReport, LibraryReader, SavedPattern, SavedTile, plan_copy, plan_import, sample_of,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use session::{
    ClashStep, DefinitionFlights, DraftSource, LIST_RECOVERED_NOTICE, LIST_RETRY_INTERVAL,
    LibraryGuard, ListRetry, NAME_RULE_NOTICE, NO_DRAWING_NOTICE, Pipe, apply_outcome,
    apply_request, delete_notice, is_autocad_name, pat_text_for_tile, unsupported_notice,
};
use shared::{Added, Taken};
use spatial_hatch_kit::model::catalog::{
    FillPatternDefData, ImportChoice, LibraryFolder, PatternCatalog,
};
use spatial_hatch_kit::model::editor::{ParsedPattern, PatternTile};
use spatial_hatch_kit::ui::editor::{
    HatchAngles, apply_result, finish_export, has_unsaved_changes, hatch_angles_mode,
    is_current_session, paste_into_tile, render_viewport, request_close, reset as reset_editor,
    set_hatch_angles_mode, set_list_notice, set_list_thumbnails,
};
use spatial_hatch_kit::ui::library as library_view;
use spatial_hatch_kit::ui::list::looking_at;
use spatial_hatch_kit::ui::{
    HatchEditorRequest, HatchEvent, ListHeading, MenuRequest, reply_to_pattern_menu,
};
use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const PIPE_NAME: &str = "HatchManager_IPC";
const TRACE_FILE: &str = "HatchManager-rust-ipc.log";
/// How often the window asks AutoCAD for its active drawing while it has none.
const PROBE_INTERVAL: Duration = Duration::from_secs(2);
/// How long the window waits for a pattern to open before it turns grey.
const WAIT_SHOWS_AFTER: Duration = Duration::from_millis(300);
/// How long it waits at the most, should the answer never come. Longer than a tile search and a
/// busy AutoCAD together.
const WAIT_LIMIT: Duration = Duration::from_secs(20);
/// How long a rename waits for AutoCAD's side: longer than the second it may take to connect and
/// RenameTimeout in HatchManagerHost.cs together, so that nothing is renamed after the window gave
/// up. The list needs the answer before it goes on.
const RENAME_WAIT: Duration = Duration::from_secs(4);
/// The name people see. Folders, the pipe, and the program's settings keep `HatchManager`.
const PRODUCT: &str = "Hatch Manager";
const UNEXPECTED_REPLY: &str = "AutoCAD sent an unexpected reply.";
const UNITS_CHANGED_NOTICE: &str = "The drawing's units changed, so its patterns were read again.";
const DRAFT_KEPT_NOTICE: &str = "Your unsaved pattern is still open.";
const NOT_FOR_PASTE_NOTICE: &str =
    "This pattern is only to look at. Save it to My Patterns, and paste into the copy.";
const PASTE_LATE_NOTICE: &str =
    "The shapes were not pasted, because another pattern opened. Press Ctrl+V again.";
const HELP: &str =
    "HatchManager window: the shared hatch editor for the drawing AutoCAD has active.

Usage: hatch_manager_ui [--owner-hwnd=<decimal>]

  --owner-hwnd=<decimal>  AutoCAD's main window. This window is owned by it.
  --data-folder=<path>    Where this window keeps its settings and log.
  --library-folder=<path> Where the hatch library is, if not beside this program.
  --help, -h              Show this text and exit.";

/// What a pipe request was for, so its reply is handled the right way.
enum Ticket {
    ActiveDrawing,
    Listing {
        drawing_id: String,
        /// True after a drawing switch, when the gradient count is worth announcing.
        announce: bool,
        /// Asked by the window itself, when it is clicked again. Nobody waits for the answer.
        quiet: bool,
    },
    Definitions {
        drawing_id: String,
        /// The drawing generation the request was sent in; see `DefinitionFlights`.
        generation: u64,
        names: Vec<String>,
        /// The size of the drawing unit the samples are in, for the worker's conversion.
        mm_per_unit: f64,
    },
    Apply(ApplyTicket),
    /// Patterns of an import to save in the library.
    Import {
        drawing_id: String,
    },
    /// A pattern of an import that replaces one the drawing uses.
    ImportOver(ReplaceTicket),
    Delete {
        drawing_id: String,
        name: String,
    },
    /// Shapes copied in AutoCAD, for the pattern that was open when they were asked for: what
    /// `opened` was then.
    Copied(u64),
    /// A copy of one of the drawing's patterns, to save in the library.
    SaveCopy {
        drawing_id: String,
        copy: Copying,
    },
}

/// A pattern to look at, and what a copy is made of.
#[derive(Debug, Clone, PartialEq)]
enum Original {
    /// One of the drawing's patterns, by name.
    Drawing(String),
    /// One in a library, by the library's id, the folder in it, and the name.
    Library(String, Vec<String>, String),
}

impl Original {
    /// What the window is showing in place of the editor.
    fn looked_at(ctx: &egui::Context) -> Option<Self> {
        library_view::looking_at_in(ctx)
            .map(|(library, folder, name)| Self::Library(library, folder, name))
            .or_else(|| looking_at(ctx).map(Self::Drawing))
    }

    fn name(&self) -> &str {
        match self {
            Self::Drawing(name) | Self::Library(_, _, name) => name,
        }
    }

    fn is(&self, other: &Self) -> bool {
        let same_place = match (self, other) {
            (Self::Drawing(_), Self::Drawing(_)) => true,
            (Self::Library(a, x, _), Self::Library(b, y, _)) => (a, x) == (b, y),
            _ => false,
        };
        same_place && key(self.name()) == key(other.name())
    }
}

/// A copy of a pattern that is only to look at, on its way to the editor.
#[derive(Debug, Clone, PartialEq)]
struct Copying {
    from: Original,
    /// The copy.
    name: String,
    /// The copy's file.
    pat_text: String,
    step: CopyStep,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum CopyStep {
    /// AutoCAD's side is saving it.
    Saving,
    /// It is saved, and the next list of the library has it.
    Listing,
}

/// One pattern of an import on its way to replace another, with all it takes to send it again.
struct ReplaceTicket {
    drawing_id: String,
    name: String,
    pat_text: String,
    /// True once the library's own version of the pattern has been named.
    retried: bool,
}

/// One Apply on its way to AutoCAD, with all it takes to send it a second time.
struct ApplyTicket {
    drawing_id: String,
    drawing_name: String,
    mm_per_unit: f64,
    session_id: u64,
    name: String,
    tile: PatternTile,
    tolerance: f64,
    pat_text: String,
    read_from: Option<RawSample>,
    /// True when this is the automatic second try after a library name clash.
    retried: bool,
}

struct Job {
    ticket: Ticket,
    request: Request,
}

struct Reply {
    ticket: Ticket,
    result: Result<Response, String>,
    /// For a definitions reply: each sample converted for the catalog. Built on the
    /// worker, so the tile search never runs on the UI thread.
    prepared: Vec<PreparedDef>,
}

/// Starts a request worker. Jobs go in one channel, replies come back on the other,
/// and each reply wakes the window.
fn spawn_worker(ctx: egui::Context, reply_tx: Sender<Reply>) -> Sender<Job> {
    let (jobs, job_rx) = channel::<Job>();
    thread::spawn(move || {
        let pipe = PipeClient::new(PIPE_NAME, TRACE_FILE);
        for Job { ticket, request } in job_rx {
            let result = pipe.request(&request);
            let prepared = match (&ticket, &result) {
                (Ticket::Definitions { mm_per_unit, .. }, Ok(Response::Definitions(defs))) => defs
                    .iter()
                    .map(|def| prepare_definition(def, *mm_per_unit))
                    .collect(),
                _ => Vec::new(),
            };
            if reply_tx
                .send(Reply {
                    ticket,
                    result,
                    prepared,
                })
                .is_err()
            {
                break;
            }
            ctx.request_repaint();
        }
    });
    jobs
}

/// What the library reader is asked.
enum LibraryAsk {
    /// Every pattern, for a drawing unit of this many millimetres.
    List(f64),
    /// The tile of one pattern it has listed.
    Tile(String),
}

/// Starts the library reader. It has a thread of its own, because finding a tile can take a
/// while, and an Apply must not wait for that.
fn spawn_library(ctx: egui::Context) -> (Sender<LibraryAsk>, Receiver<LibraryReply>) {
    let (asks, ask_rx) = channel::<LibraryAsk>();
    let (reply_tx, replies) = channel();
    thread::spawn(move || {
        let pipe = PipeClient::new(PIPE_NAME, TRACE_FILE);
        let mut reader = LibraryReader::default();
        for ask in ask_rx {
            let reply = match ask {
                LibraryAsk::List(mm_per_unit) => LibraryReply::List(
                    mm_per_unit,
                    match pipe.request(&Request::ListLibrary) {
                        Ok(Response::Library(patterns)) => Ok(reader.read(patterns, mm_per_unit)),
                        Ok(Response::Error(error)) | Err(error) => Err(error),
                        Ok(_) => Err(UNEXPECTED_REPLY.to_owned()),
                    },
                ),
                LibraryAsk::Tile(name) => LibraryReply::Tile(reader.find_tile(&name), name),
            };
            if reply_tx.send(reply).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (asks, replies)
}

/// Starts the change-feed poll loop. The kit runs the loop; this maps the connector's
/// answers onto it, as Layer Herder does.
fn spawn_feed(ctx: egui::Context) -> (FeedHandle, Receiver<FeedMessage<FeedEvent>>) {
    let (tx, rx) = channel();
    let pipe = PipeClient::new(PIPE_NAME, TRACE_FILE);
    // HatchManager keeps no pending report, so the feed's pending list is empty.
    let handle = acad_bridge::spawn_feed(
        Arc::new(Mutex::new(Vec::<()>::new())),
        move |since, _report: Vec<()>| match pipe.request(&Request::PollEvents { since }) {
            Ok(Response::Events {
                head,
                reset,
                events,
            }) => Ok(FeedPoll::Events {
                head,
                reset,
                events,
            }),
            Ok(Response::Error(error)) => Ok(FeedPoll::Error(error)),
            Ok(_) => Ok(FeedPoll::Other),
            Err(error) => Err(error),
        },
        move |message| {
            let _ = tx.send(message);
            ctx.request_repaint();
        },
    );
    (handle, rx)
}

fn key(name: &str) -> String {
    name.to_ascii_uppercase()
}

fn blank_request() -> HatchEditorRequest {
    HatchEditorRequest {
        editing: None,
        copy: false,
        retargets: false,
    }
}

/// Which of the shipped patterns could not be read, or `None` when all of them were.
fn missing_notice(missing: &[String]) -> Option<String> {
    let (first, more) = missing.split_first()?;
    Some(match more.len() {
        0 => format!("{first} in the hatch library could not be read."),
        more => format!("{first} and {more} more in the hatch library could not be read."),
    })
}

/// What to say about a copy that is saved, but that the editor cannot open.
fn not_editable_notice(name: &str) -> String {
    format!("{name} is in My Patterns, and AutoCAD can hatch with it. It cannot be edited here.")
}

/// Why a copy was not saved, or `None` when it was.
fn copy_failure(result: Result<Response, String>) -> Option<String> {
    match result {
        Ok(Response::Imported { saved, .. }) if !saved.is_empty() => None,
        Ok(Response::Imported { refused, .. }) => Some(
            refused
                .into_iter()
                .next()
                .map_or(UNEXPECTED_REPLY.to_owned(), |refused| refused.reason),
        ),
        Ok(Response::Error(reason)) | Err(reason) => Some(reason),
        Ok(_) => Some(UNEXPECTED_REPLY.to_owned()),
    }
}

const LIBRARY_CHANGED: &str = "The library was changed or removed meanwhile.";

/// A folder to pick for the list of libraries.
#[derive(Debug, Clone, PartialEq)]
enum Pick {
    Add,
    /// For the library with this id.
    Change(String),
}

/// A saved pattern on its way into a library's folder.
#[derive(Debug, Clone)]
struct ToLibrary {
    library: String,
    folder: PathBuf,
    name: String,
    /// The saved pattern's own file.
    text: String,
    mm_per_unit: f64,
}

/// A name that is taken in a library's folder, for the person to decide on.
struct TakenName {
    copy: ToLibrary,
    /// The text of the file that is there.
    there: String,
    /// It cannot be replaced; see [`Added::Taken`].
    fixed: bool,
}

/// What was done on a thread of its own, because a folder can be slow.
enum Done {
    /// A folder that could not be opened, and why.
    NotOpened(String),
    Added(ToLibrary, Result<Added, String>),
}

/// A button as in the kit's own questions.
fn answer_button(ui: &mut egui::Ui, text: &str, first: bool) -> bool {
    let fill = if first {
        egui::Color32::from_rgb(0x55, 0x7E, 0xAF)
    } else {
        egui::Color32::from_rgb(0x82, 0x82, 0x82)
    };
    let button = egui::Button::new(egui::RichText::new(text).color(egui::Color32::WHITE))
        .fill(fill)
        .stroke(egui::Stroke::NONE)
        .corner_radius(11)
        .min_size(egui::vec2(110.0, 30.0));
    ui.add(button).clicked()
}

/// Shows a folder in File Explorer.
fn open_in_explorer(folder: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // Explorer opens another folder, without a word, when it cannot find this one.
    if !folder.is_dir() {
        return Err(format!("Cannot reach {}.", folder.display()));
    }
    // In quotes always: Explorer takes a comma for the end of the path. No path has a quote in it.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("\"{}\"", folder.display()))
        .spawn()
        .map(drop)
        .map_err(|error| format!("The folder could not be opened. {error}"))
}

/// Where the Hatch Angles choice is kept between runs.
const HATCH_ANGLES_KEY: &str = "hatch_angles";

fn hatch_angles_word(mode: HatchAngles) -> &'static str {
    match mode {
        HatchAngles::Off => "off",
        HatchAngles::WhileDrawing => "while drawing",
        HatchAngles::AfterDrawing => "after drawing",
    }
}

/// The choice kept from the last run. `None` for none, or for one this version does not know.
fn kept_hatch_angles(storage: Option<&dyn eframe::Storage>) -> Option<HatchAngles> {
    let kept = storage?.get_string(HATCH_ANGLES_KEY)?;
    [
        HatchAngles::Off,
        HatchAngles::WhileDrawing,
        HatchAngles::AfterDrawing,
    ]
    .into_iter()
    .find(|mode| hatch_angles_word(*mode) == kept)
}

/// What the editor's own column says after a failed Apply. The reason is in the footer, and
/// saying it twice only made it look worse.
const NOT_SAVED: &str = "Not saved. The reason is at the bottom of the window.";

/// Shows an apply failure in the footer, and tells the editor, which clears its
/// in-flight state. Nothing is sent.
fn fail_apply(
    ctx: &egui::Context,
    session_id: u64,
    tile: &PatternTile,
    tolerance: f64,
    text: &str,
) {
    set_list_notice(ctx, Err(text.to_owned()));
    apply_result(ctx, session_id, tile, tolerance, Err(NOT_SAVED.to_owned()));
}

/// What the library reader answers.
enum LibraryReply {
    /// The library's patterns, sized for the drawing unit they were asked for.
    List(f64, Result<Vec<SavedPattern>, String>),
    /// One pattern after the search for its tile, or `None` when it is no longer there.
    Tile(Option<SavedPattern>, String),
}

struct HatchManagerApp {
    /// The Hatch Angles choice, kept between runs by `save`.
    hatch_angles: HatchAngles,
    jobs: Sender<Job>,
    quiet_jobs: Sender<Job>,
    /// For shapes copied in AutoCAD, which may take a while.
    paste_jobs: Sender<Job>,
    library_asks: Sender<LibraryAsk>,
    library_replies: Receiver<LibraryReply>,
    ask_and_wait: AskAndWait,
    /// The file of the pattern that was just renamed, until the kit's event for it.
    renamed_text: RefCell<Option<String>>,
    /// A right-click menu to show before the next frame.
    menu: RefCell<Option<MenuRequest>>,
    shipped_replies: Receiver<Shipped>,
    /// The library that ships with HatchManager, or what to say in its place.
    shipped: Result<Arc<LibraryFolder>, String>,
    /// The libraries in the list.
    libraries: Libraries,
    /// Where that list is kept. A test may have none.
    libraries_file: Option<PathBuf>,
    /// What is in the added ones.
    shelves: Shelves,
    /// The drawing unit they were read for: the last drawing's, when none is open.
    library_mm: Option<f64>,
    /// All of them as the list shows them.
    shown_libraries: Arc<Vec<Library>>,
    /// A folder to pick before the next frame.
    pick: Option<Pick>,
    /// The first is the one to ask about.
    taken_names: VecDeque<TakenName>,
    done: Sender<Done>,
    done_replies: Receiver<Done>,
    /// What could not be read of it. Waits for a drawing, since opening one clears the notice.
    shipped_notice: Option<String>,
    /// Every pattern in the library, as last read.
    saved: Vec<SavedPattern>,
    /// The import under way, until every answer is in.
    import: Option<ImportReport>,
    /// What the files being imported say in comments, by pattern name.
    imported_comments: RefCell<Vec<(String, String)>>,
    replies: Receiver<Reply>,
    feed_messages: Receiver<FeedMessage<FeedEvent>>,
    /// Kept so that the feed goes on. A test has none.
    _feed: Option<FeedHandle>,
    owner_hwnd: Option<isize>,
    owner_attached: bool,
    drawing: Option<DrawingInfo>,
    catalog: DrawingCatalog,
    /// Names whose definitions are in the catalog, in ASCII upper case.
    loaded: HashSet<String>,
    /// Definition requests in flight, keyed by drawing generation.
    flights: DefinitionFlights,
    /// Asks again for a pattern list that did not arrive.
    list_retry: ListRetry,
    active_in_flight: bool,
    /// Whether the window was the one in use in the last frame.
    in_use: bool,
    /// A quiet listing is on its way.
    looking_again: bool,
    /// Shapes copied in AutoCAD are on their way.
    pasting: bool,
    /// A feed change arrived while an active-drawing request was in flight.
    active_again: bool,
    retry_at: Option<Instant>,
    /// What the editor shows.
    request: HatchEditorRequest,
    /// How many times the editor has opened something.
    opened: u64,
    /// What the editor's draft was read from.
    draft_source: DraftSource,
    /// An Open waiting for its pattern's definition before the editor opens on it.
    awaiting_open: Option<HatchEditorRequest>,
    /// The copy that `awaiting_open` is for, if it was just saved.
    new_copy: Option<String>,
    /// Since when the window has waited for that, for a wait long enough to show.
    awaiting_since: Option<Instant>,
    /// A copy that is to open when it is ready. It is forgotten the moment its original is no
    /// longer looked at: someone may be drawing again, and would lose it.
    copying: Option<Copying>,
    /// Asks before an Apply replaces another drawing's pattern in the library.
    library: LibraryGuard,
    title: String,
    /// The window is closing for good, so its X is not asked about again.
    closing: bool,
    /// Every mouse press received, in a test build only.
    presses: PressLog,
    help: help::Help,
    chrome: chrome::Chrome,
}

/// Sends one request and waits for the answer.
type AskAndWait = Box<dyn Fn(Request) -> Result<Response, String>>;

/// Asks on a link of its own, so that it does not wait behind the others, and for `limit` at the
/// most.
fn ask_and_wait(limit: Duration) -> AskAndWait {
    Box::new(move |request| {
        let (tx, rx) = channel();
        thread::spawn(move || {
            let answer = PipeClient::new(PIPE_NAME, TRACE_FILE).request(&request);
            // Nobody may be waiting any more.
            let _ = tx.send(answer);
        });
        rx.recv_timeout(limit)
            .unwrap_or_else(|_| Err("AutoCAD did not answer. Try again.".to_owned()))
    })
}

/// The library that ships with HatchManager, and the patterns in it that could not be read.
type Shipped = Result<(Vec<LibraryFolder>, Vec<String>), String>;

/// The window's links to AutoCAD's side: what it asks, and what it hears.
struct Links {
    jobs: Sender<Job>,
    /// For what may wait half a minute on a busy AutoCAD, without holding up the rest.
    quiet_jobs: Sender<Job>,
    /// For shapes copied in AutoCAD, which may take a while.
    paste_jobs: Sender<Job>,
    replies: Receiver<Reply>,
    library_asks: Sender<LibraryAsk>,
    library_replies: Receiver<LibraryReply>,
    feed: Option<FeedHandle>,
    feed_messages: Receiver<FeedMessage<FeedEvent>>,
    shipped: Receiver<Shipped>,
    ask_and_wait: AskAndWait,
}

impl HatchManagerApp {
    fn new(
        ctx: &egui::Context,
        owner_hwnd: Option<isize>,
        presses: PressLog,
        library_folder: Option<PathBuf>,
        libraries_file: Option<PathBuf>,
    ) -> Self {
        accept_slow_clicks(ctx);
        // Pictures first, as in the drawing's section.
        set_list_thumbnails(ctx, true);
        let (reply_tx, replies) = channel();
        let jobs = spawn_worker(ctx.clone(), reply_tx.clone());
        let quiet_jobs = spawn_worker(ctx.clone(), reply_tx.clone());
        let paste_jobs = spawn_worker(ctx.clone(), reply_tx);
        let (library_asks, library_replies) = spawn_library(ctx.clone());
        let (feed, feed_messages) = spawn_feed(ctx.clone());
        let links = Links {
            jobs,
            quiet_jobs,
            paste_jobs,
            replies,
            library_asks,
            library_replies,
            feed: Some(feed),
            feed_messages,
            shipped: read_shipped(ctx.clone(), library_folder),
            ask_and_wait: ask_and_wait(RENAME_WAIT),
        };
        let mut app = Self::linked(ctx, links, owner_hwnd, presses);
        app.libraries_file = libraries_file;
        app.load_libraries(ctx);
        app
    }

    /// The window on the given links to AutoCAD's side.
    fn linked(
        ctx: &egui::Context,
        links: Links,
        owner_hwnd: Option<isize>,
        presses: PressLog,
    ) -> Self {
        let Links {
            jobs,
            quiet_jobs,
            paste_jobs,
            replies,
            library_asks,
            library_replies,
            feed,
            feed_messages,
            shipped,
            ask_and_wait,
        } = links;
        let (done, done_replies) = channel();
        let wake = ctx.clone();
        let mut app = Self {
            hatch_angles: hatch_angles_mode(ctx),
            jobs,
            quiet_jobs,
            paste_jobs,
            library_asks,
            library_replies,
            ask_and_wait,
            renamed_text: Default::default(),
            menu: Default::default(),
            shipped_replies: shipped,
            shipped: Err("Reading the library...".to_owned()),
            libraries: Libraries::default(),
            libraries_file: None,
            shelves: Shelves::new(move || wake.request_repaint()),
            library_mm: None,
            shown_libraries: Default::default(),
            pick: None,
            taken_names: Default::default(),
            done,
            done_replies,
            shipped_notice: None,
            saved: Vec::new(),
            import: None,
            imported_comments: Default::default(),
            replies,
            feed_messages,
            _feed: feed,
            owner_hwnd,
            owner_attached: false,
            drawing: None,
            catalog: DrawingCatalog::default(),
            loaded: HashSet::new(),
            flights: DefinitionFlights::default(),
            list_retry: ListRetry::default(),
            active_in_flight: false,
            in_use: true,
            looking_again: false,
            pasting: false,
            active_again: false,
            retry_at: None,
            request: blank_request(),
            opened: 0,
            draft_source: DraftSource::default(),
            awaiting_open: None,
            new_copy: None,
            awaiting_since: None,
            copying: None,
            library: LibraryGuard::default(),
            title: PRODUCT.to_owned(),
            closing: false,
            presses,
            help: Default::default(),
            chrome: Default::default(),
        };
        app.show_libraries();
        app.refresh_active();
        app
    }

    fn send(&self, ticket: Ticket, request: Request) {
        // The worker only stops when the window is closing, so a failed send is ignored.
        let _ = self.jobs.send(Job { ticket, request });
    }

    fn unit(&self) -> DrawingUnit {
        self.drawing
            .as_ref()
            .map_or(DrawingUnit::Millimeters, |drawing| drawing.unit)
    }

    /// Millimetres in one of the drawing's units.
    fn mm_per_unit(&self) -> f64 {
        self.drawing
            .as_ref()
            .map_or(1.0, |drawing| drawing.mm_per_unit())
    }

    fn is_current(&self, drawing_id: &str) -> bool {
        self.drawing
            .as_ref()
            .is_some_and(|drawing| drawing.drawing_id == drawing_id)
    }

    fn refresh_active(&mut self) {
        if self.active_in_flight {
            self.active_again = true;
            return;
        }
        self.active_in_flight = true;
        self.send(Ticket::ActiveDrawing, Request::GetActiveDrawing);
    }

    fn request_listing(&self, drawing_id: String, announce: bool) {
        self.send(
            Ticket::Listing {
                drawing_id: drawing_id.clone(),
                announce,
                quiet: false,
            },
            Request::ListDrawingPatterns { drawing_id },
        );
    }

    /// Reads the drawing's patterns again when the window is used after another one, such as
    /// AutoCAD: hatches may have been drawn or erased there, and AutoCAD does not say so.
    fn look_again(&mut self, ctx: &egui::Context) {
        let in_use = ctx.input(|input| input.focused);
        let came_back = !std::mem::replace(&mut self.in_use, in_use) && in_use;
        if came_back {
            // Others may have added patterns meanwhile, or another AutoCAD's window a library.
            self.load_libraries(ctx);
            self.read_libraries();
        }
        if came_back && !self.looking_again {
            self.refresh_active();
            if let Some(drawing) = &self.drawing {
                let drawing_id = drawing.drawing_id.clone();
                self.looking_again = true;
                let _ = self.quiet_jobs.send(Job {
                    ticket: Ticket::Listing {
                        drawing_id: drawing_id.clone(),
                        announce: false,
                        quiet: true,
                    },
                    request: Request::ListDrawingPatterns { drawing_id },
                });
            }
        }
    }

    fn on_paste_press(&mut self, ctx: &egui::Context, copied: Option<paste::Copied>) {
        match paste::answer(copied, ctx.text_edit_focused()) {
            paste::Press::Shapes => self.paste(ctx),
            paste::Press::Busy => {
                set_list_notice(ctx, Err(paste::CLIPBOARD_BUSY.to_owned()));
            }
            paste::Press::Leave => {}
        }
    }

    /// Asks for the shapes that were copied in AutoCAD.
    fn paste(&mut self, ctx: &egui::Context) {
        if self.pasting || self.awaiting_open.is_some() {
            return;
        }
        if self.only_to_look_at(ctx) {
            set_list_notice(ctx, Err(NOT_FOR_PASTE_NOTICE.to_owned()));
            return;
        }
        self.pasting = true;
        set_list_notice(ctx, Ok(paste::WAITING.to_owned()));
        let _ = self.paste_jobs.send(Job {
            ticket: Ticket::Copied(self.opened),
            request: Request::GetCopied,
        });
    }

    /// Whether the window shows a pattern in place of the editor.
    fn only_to_look_at(&self, ctx: &egui::Context) -> bool {
        match Original::looked_at(ctx) {
            // The drawing may have changed under it, and then the editor is back.
            Some(Original::Drawing(name)) => self.catalog.in_drawing(&name).is_some(),
            Some(Original::Library(..)) => true,
            None => false,
        }
    }

    fn on_copied(&mut self, ctx: &egui::Context, asked_for: u64, result: Result<Response, String>) {
        self.pasting = false;
        let (shapes, left_out) = match result {
            Ok(Response::Copied { shapes, left_out }) => (shapes, left_out),
            Ok(Response::Error(error)) | Err(error) => {
                set_list_notice(ctx, Err(error));
                return;
            }
            Ok(_) => {
                set_list_notice(ctx, Err(UNEXPECTED_REPLY.to_owned()));
                return;
            }
        };
        if asked_for != self.opened || self.only_to_look_at(ctx) {
            set_list_notice(ctx, Err(PASTE_LATE_NOTICE.to_owned()));
            return;
        }
        set_list_notice(ctx, paste::notice(!shapes.is_empty(), &left_out));
        paste_into_tile(ctx, paste::elements(shapes));
    }

    fn request_definitions(&mut self, names: Vec<String>) {
        let Some(drawing_id) = self
            .drawing
            .as_ref()
            .map(|drawing| drawing.drawing_id.clone())
        else {
            return;
        };
        for name in &names {
            self.flights.start(name);
        }
        let mm_per_unit = self.mm_per_unit();
        let generation = self.flights.generation();
        self.send(
            Ticket::Definitions {
                drawing_id: drawing_id.clone(),
                generation,
                names: names.clone(),
                mm_per_unit,
            },
            Request::GetPatternDefinitions { drawing_id, names },
        );
    }

    /// Names first, definitions after: one request for the lines of every listed pattern
    /// that is not loaded or already on its way. Solid entries have no lines to read.
    fn request_unloaded_definitions(&mut self) {
        let names: Vec<String> = self
            .catalog
            .entries
            .iter()
            .filter(|entry| !entry.solid)
            .filter(|entry| {
                let name_key = key(&entry.name);
                !self.loaded.contains(&name_key) && !self.flights.is_pending(&entry.name)
            })
            .map(|entry| entry.name.clone())
            .collect();
        if !names.is_empty() {
            self.request_definitions(names);
        }
    }

    /// Forgets everything that belonged to the previous drawing. Unsaved work stays open: it is
    /// in millimetres, and goes to My Patterns, which every drawing has. True when there is some.
    fn reset_drawing_state(&mut self, ctx: &egui::Context) -> bool {
        self.catalog = DrawingCatalog::default();
        self.catalog.set_libraries(&self.shown_libraries);
        self.loaded.clear();
        self.flights.reset();
        self.list_retry.reset();
        self.awaiting_open = None;
        self.copying = None;
        let unsaved = has_unsaved_changes(ctx);
        if !unsaved {
            self.show(ctx, blank_request());
        }
        unsaved
    }

    /// The lines of the saved pattern `name`, as its file has them now.
    fn saved_lines(&self, name: &str) -> Option<RawSample> {
        let saved = self
            .saved
            .iter()
            .find(|saved| saved.name.eq_ignore_ascii_case(name))?;
        sample_of(&saved.text, self.mm_per_unit())
    }

    /// Puts the editor on `req` with a fresh draft from the catalog. The kit asked about an
    /// unsaved draft before it sent the request, so nothing is lost here. The reset matters
    /// when the same pattern is opened again: the kit would keep the old draft, while its
    /// source below would be the new one.
    fn show(&mut self, ctx: &egui::Context, req: HatchEditorRequest) {
        self.copying = None;
        self.opened += 1;
        reset_editor(ctx);
        // The editor opens saved patterns only, so its draft comes from the file as it is now.
        let text = req.editing.as_deref().and_then(|name| {
            let saved = self
                .saved
                .iter()
                .find(|saved| saved.name.eq_ignore_ascii_case(name))?;
            Some(saved.text.as_str())
        });
        self.draft_source.on_open(&req, text);
        self.request = req;
    }

    fn switch_drawing(&mut self, ctx: &egui::Context, info: DrawingInfo) {
        let drawing_id = info.drawing_id.clone();
        self.drawing = Some(info);
        if self.reset_drawing_state(ctx) {
            set_list_notice(ctx, Ok(DRAFT_KEPT_NOTICE.to_owned()));
        }
        // The library's sizes follow the drawing's unit.
        self.saved.clear();
        self.request_library();
        self.size_libraries();
        self.request_listing(drawing_id, true);
    }

    fn request_library(&self) {
        // The reader only stops when the window is closing, so a failed send is ignored.
        let _ = self.library_asks.send(LibraryAsk::List(self.mm_per_unit()));
    }

    /// The library that ships with HatchManager arrives once, soon after the window opens.
    fn drain_shipped(&mut self, ctx: &egui::Context) {
        if let Ok(read) = self.shipped_replies.try_recv() {
            (self.shipped, self.shipped_notice) = match read {
                // A build that was never installed.
                Ok((folders, _)) if folders.is_empty() => {
                    (Err("The library is not installed.".to_owned()), None)
                }
                Ok((folders, missing)) => {
                    let root = LibraryFolder {
                        name: BUILT_IN_NAME.to_owned(),
                        folders,
                        patterns: vec![],
                    };
                    (Ok(Arc::new(root)), missing_notice(&missing))
                }
                Err(error) => (
                    Err("The library could not be read.".to_owned()),
                    Some(format!("The hatch library could not be read. {error}")),
                ),
            };
            self.show_libraries();
        }
        if self.drawing.is_some() {
            if let Some(notice) = self.shipped_notice.take() {
                set_list_notice(ctx, Err(notice));
            }
        }
    }

    /// Reads the added libraries again.
    fn read_libraries(&mut self) {
        if let Some(mm) = self.library_mm {
            self.shelves.read_all(&self.libraries, mm);
        }
    }

    /// The sizes in a file without a unit follow the drawing's. Without a drawing they stay as
    /// they are.
    fn size_libraries(&mut self) {
        let drawing = self.drawing.as_ref().map(DrawingInfo::mm_per_unit);
        let now = drawing.or(self.library_mm).or(Some(1.0));
        if self.library_mm != now {
            self.library_mm = now;
            self.read_libraries();
            self.show_libraries();
        }
    }

    fn contents(&self, place: &libraries::Place) -> Contents {
        self.library_mm
            .map_or(Contents::Reading, |mm| self.shelves.contents(place, mm))
    }

    /// Lists the libraries as they are now.
    fn show_libraries(&mut self) {
        let show = |place: &libraries::Place| {
            let (root, message) = if place.folder.is_none() {
                match &self.shipped {
                    Ok(root) => (Some(root.clone()), None),
                    Err(message) => (None, Some(message.clone())),
                }
            } else {
                match self.contents(place) {
                    Contents::Reading => (None, Some("Reading this folder...".to_owned())),
                    Contents::Read(shared) => (Some(shared.root.clone()), shared.message()),
                    Contents::Failed(why) => (None, Some(why)),
                }
            };
            Library {
                id: place.id.clone(),
                heading: place.name.clone(),
                root,
                message,
                folder: place.folder.clone(),
            }
        };
        self.shown_libraries = Arc::new(self.libraries.places().iter().map(show).collect());
        self.catalog.set_libraries(&self.shown_libraries);
    }

    fn drain_libraries(&mut self, ctx: &egui::Context) {
        if let Some(mm) = self.library_mm
            && self.shelves.take_answers(&self.libraries, mm)
        {
            self.show_libraries();
        }
        while let Ok(done) = self.done_replies.try_recv() {
            match done {
                Done::NotOpened(why) => set_list_notice(ctx, Err(why)),
                Done::Added(copy, result) => self.on_added(ctx, copy, result),
            }
        }
    }

    /// Takes the list of libraries as it is kept.
    fn load_libraries(&mut self, ctx: &egui::Context) {
        if let Some(file) = &self.libraries_file {
            match Libraries::load(file) {
                Ok(libraries) => self.libraries = libraries,
                Err(error) => {
                    let notice = format!("The list of libraries could not be read. {error}");
                    set_list_notice(ctx, Err(notice));
                }
            }
        }
        self.show_libraries();
    }

    /// Changes the list of libraries and keeps it, or says why not. True when it was changed.
    fn change_libraries(
        &mut self,
        ctx: &egui::Context,
        change: impl FnOnce(&mut Libraries) -> Result<(), String>,
    ) -> bool {
        let result = match &self.libraries_file {
            Some(file) => Libraries::change(file, change),
            None => {
                let mut libraries = self.libraries.clone();
                change(&mut libraries).map(|()| libraries)
            }
        };
        match result {
            Ok(libraries) => {
                self.libraries = libraries;
                self.show_libraries();
                true
            }
            Err(why) => {
                set_list_notice(ctx, Err(why));
                false
            }
        }
    }

    fn on_heading_menu(&mut self, ctx: &egui::Context, heading: &ListHeading, id: u32) {
        let library = match heading {
            ListHeading::Library(id) => self.libraries.get(id),
            _ => None,
        };
        match (id, library) {
            (ADD_LIBRARY, _) => self.pick = Some(Pick::Add),
            (CHANGE_FOLDER, Some(place)) => self.pick = Some(Pick::Change(place.id.clone())),
            (OPEN_FOLDER, _) => {
                let folder = match library {
                    Some(place) => place.folder.clone(),
                    None => own_folder(),
                };
                if let Some(folder) = folder {
                    self.aside(ctx, move || {
                        open_in_explorer(&folder).err().map(Done::NotOpened)
                    });
                }
            }
            _ => {}
        }
        // The folder is picked before the next frame.
        ctx.request_repaint();
    }

    /// Does `work` on a thread of its own.
    fn aside(&self, ctx: &egui::Context, work: impl FnOnce() -> Option<Done> + Send + 'static) {
        let (done, ctx) = (self.done.clone(), ctx.clone());
        thread::spawn(move || {
            if let Some(what) = work() {
                // The window may be closed by now.
                let _ = done.send(what);
                ctx.request_repaint();
            }
        });
    }

    /// Asks for the folder in Windows' own window. This one stands still meanwhile.
    fn pick_folder(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(pick) = self.pick.take() else {
            return;
        };
        let title = match pick {
            Pick::Add => "Add Library",
            Pick::Change(_) => "Change Folder",
        };
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if let Some(window) = frame.winit_window() {
            dialog = dialog.set_parent(window);
        }
        if let Some(folder) = dialog.pick_folder() {
            self.on_picked(ctx, pick, folder);
        }
    }

    fn on_picked(&mut self, ctx: &egui::Context, pick: Pick, folder: PathBuf) {
        let own = own_folder();
        let changed = self.change_libraries(ctx, |all| match pick {
            Pick::Add => all.add(folder, own.as_deref()).map(drop),
            Pick::Change(id) => all.change_folder(&id, folder, own.as_deref()),
        });
        if changed {
            self.read_libraries();
        }
    }

    /// "Copy to" a library, for a saved pattern.
    fn on_copy_to_library(&mut self, ctx: &egui::Context, library: &str, name: &str) {
        let folder = self
            .libraries
            .get(library)
            .and_then(|place| place.folder.clone());
        let saved = self
            .saved
            .iter()
            .find(|saved| saved.name.eq_ignore_ascii_case(name));
        let (Some(folder), Some(saved)) = (folder, saved) else {
            return;
        };
        let copy = ToLibrary {
            library: library.to_owned(),
            folder,
            name: saved.name.clone(),
            text: saved.text.clone(),
            mm_per_unit: self.mm_per_unit(),
        };
        self.add_to_library(ctx, copy, Taken::Ask);
    }

    fn add_to_library(&self, ctx: &egui::Context, copy: ToLibrary, taken: Taken) {
        self.aside(ctx, move || {
            let result = shared::add_to(
                &copy.folder,
                &copy.name,
                &copy.text,
                copy.mm_per_unit,
                taken,
                &shared::now(),
            );
            Some(Done::Added(copy, result))
        });
    }

    fn on_added(&mut self, ctx: &egui::Context, copy: ToLibrary, result: Result<Added, String>) {
        // Only while it is still the same folder.
        let place = self
            .libraries
            .get(&copy.library)
            .filter(|place| place.folder.as_ref() == Some(&copy.folder));
        let library = place.map_or("the library's folder".to_owned(), |place| {
            place.name.clone()
        });
        let name = &copy.name;
        let notice = match result {
            Ok(Added::Saved(saved)) => {
                self.read_libraries();
                Ok(if saved == *name {
                    format!("{name} is now in {library} too.")
                } else {
                    format!("{name} is now in {library} too, as {saved}.")
                })
            }
            Ok(Added::Same) => Ok(format!("The same {name} is in {library} already.")),
            Ok(Added::Taken { text, fixed }) if place.is_some() => {
                self.taken_names.push_back(TakenName {
                    copy,
                    there: text,
                    fixed,
                });
                return;
            }
            Ok(Added::Taken { .. }) => Err(format!("{name} was not copied. {LIBRARY_CHANGED}")),
            Err(why) => Err(format!("{name} was not copied to {library}. {why}")),
        };
        set_list_notice(ctx, notice);
    }

    /// The question about a name that is taken in a library.
    fn ask_about_taken_name(&mut self, ctx: &egui::Context) {
        let Some(TakenName { copy, fixed, .. }) = self.taken_names.front() else {
            return;
        };
        let place = self.libraries.get(&copy.library);
        let Some(place) = place.filter(|place| place.folder.as_ref() == Some(&copy.folder)) else {
            let notice = format!("{} was not copied. {LIBRARY_CHANGED}", copy.name);
            set_list_notice(ctx, Err(notice));
            self.taken_names.pop_front();
            return;
        };
        let question = format!("{} already has another '{}'.", place.name, copy.name);
        let choices = if *fixed {
            "It cannot be replaced from here, because its file has another name or other patterns. Keep both?"
        } else {
            "Replace it, or keep both? If you replace it, the old one is kept in the backups folder there."
        };
        // Some(None) is Cancel.
        let mut answer = None;
        let replace = !*fixed;
        let shown = egui::Modal::new(egui::Id::unique("taken_in_library")).show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.heading("Name already taken");
            ui.label(question);
            ui.label(choices);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if replace && answer_button(ui, "Replace", true) {
                    answer = Some(Some(true));
                }
                if answer_button(ui, "Keep Both", !replace) {
                    answer = Some(Some(false));
                }
                if answer_button(ui, "Cancel", false) {
                    answer = Some(None);
                }
            });
        });
        if answer.is_none() && shown.should_close() {
            answer = Some(None);
        }
        let Some(answer) = answer else {
            return;
        };
        if let (Some(TakenName { copy, there, .. }), Some(replace)) =
            (self.taken_names.pop_front(), answer)
        {
            let taken = if replace {
                Taken::Replace(there)
            } else {
                Taken::KeepBoth
            };
            self.add_to_library(ctx, copy, taken);
        }
        ctx.request_repaint();
    }

    fn drain_library(&mut self, ctx: &egui::Context) {
        while let Ok(reply) = self.library_replies.try_recv() {
            match reply {
                LibraryReply::List(mm_per_unit, patterns) => {
                    // An answer for the drawing before this one.
                    if self.drawing.is_none() || mm_per_unit != self.mm_per_unit() {
                        continue;
                    }
                    match patterns {
                        Ok(patterns) => {
                            self.saved = patterns;
                            self.catalog.set_library(&self.saved);
                            self.open_copy(ctx);
                        }
                        Err(error) => {
                            self.copying = None;
                            set_list_notice(
                                ctx,
                                Err(format!("Your saved patterns could not be read. {error}")),
                            );
                        }
                    }
                }
                LibraryReply::Tile(pattern, name) => self.on_tile(ctx, pattern, &name),
            }
        }
    }

    /// The search for a saved pattern's tile is over, and the editor may be waiting for it.
    fn on_tile(&mut self, ctx: &egui::Context, pattern: Option<SavedPattern>, name: &str) {
        if let Some(pattern) = pattern {
            // The same text means the same file, and the same unit the same size.
            if let Some(saved) = self
                .saved
                .iter_mut()
                .find(|saved| saved.text == pattern.text && saved.def == pattern.def)
            {
                *saved = pattern;
                self.catalog.set_library(&self.saved);
            }
        }
        let waiting = self.awaiting_open.take_if(|req| {
            req.editing
                .as_deref()
                .is_some_and(|open| key(open) == key(name))
        });
        let Some(req) = waiting else {
            return;
        };
        let is_new = self
            .new_copy
            .take()
            .is_some_and(|copy| key(&copy) == key(name));
        if is_new && self.has_no_tile(name) {
            // The editor would open blank, as if the copy were lost.
            set_list_notice(ctx, Ok(not_editable_notice(name)));
            return;
        }
        self.show(ctx, req);
    }

    /// "Save to My Patterns", for a pattern that is only to look at.
    fn on_save_copy(&mut self, ctx: &egui::Context, from: Original) {
        let Some(drawing) = &self.drawing else {
            set_list_notice(ctx, Err(NO_DRAWING_NOTICE.to_owned()));
            return;
        };
        // A second press while the first is on its way.
        if self
            .copying
            .as_ref()
            .is_some_and(|copy| copy.from.is(&from))
        {
            return;
        }
        let item = match self.copy_of(&from) {
            None => return,
            Some(Ok(item)) => item,
            Some(Err(reason)) => {
                set_list_notice(ctx, Err(reason));
                return;
            }
        };
        let copy = Copying {
            from,
            name: item.name.clone(),
            pat_text: item.pat_text.clone(),
            step: CopyStep::Saving,
        };
        self.copying = Some(copy.clone());
        let drawing_id = drawing.drawing_id.clone();
        self.send(
            Ticket::SaveCopy {
                drawing_id: drawing_id.clone(),
                copy,
            },
            Request::ImportPatterns {
                drawing_id,
                patterns: vec![item],
            },
        );
    }

    /// The copy to save of a pattern that is only to look at. `None` when it is gone.
    fn copy_of(&self, from: &Original) -> Option<Result<ImportItem, String>> {
        let original: &FillPatternDefData = match from {
            Original::Drawing(name) => self.catalog.in_drawing(name)?,
            Original::Library(library, folder, name) if library == BUILT_IN => {
                &library_view::find_in(&self.catalog, library, folder, name)?.data
            }
            Original::Library(library, folder, name) => {
                let Contents::Read(shared) = self.contents(self.libraries.get(library)?) else {
                    return None;
                };
                let source = shared.source(folder, name)?;
                // As an import of that one pattern: it keeps its name when that is free, and what
                // was drawn.
                let mut plan = plan_import(
                    vec![(source.pattern.clone(), ImportChoice::KeepBoth)],
                    &self.catalog,
                    &self.saved,
                    &[(source.pattern.name.clone(), source.comments.clone())],
                    self.mm_per_unit(),
                );
                let refused = plan.report.refused.pop();
                return plan.save.pop().map(Ok).or(refused.map(|r| Err(r.reason)));
            }
        };
        Some(plan_copy(original, &self.catalog, self.mm_per_unit()))
    }

    fn on_copy_saved(
        &mut self,
        ctx: &egui::Context,
        drawing_id: &str,
        copy: Copying,
        result: Result<Response, String>,
    ) {
        // Saved or not, the list shows what is there.
        self.request_library();
        let failure = copy_failure(result);
        if failure.is_none() {
            // This window wrote the file, so the first change to it needs no question.
            self.library
                .note_applied(drawing_id, &copy.name, &copy.pat_text);
        }
        // My Patterns is the same for every drawing, so the outcome is said in any of them.
        let current = self.is_current(drawing_id);
        let waiting = self
            .copying
            .take_if(|waiting| current && waiting.name == copy.name && waiting.from.is(&copy.from));
        match (failure, waiting) {
            (None, Some(waiting)) => {
                self.copying = Some(Copying {
                    step: CopyStep::Listing,
                    ..waiting
                });
            }
            (None, None) => {
                set_list_notice(ctx, Ok(format!("{} is in My Patterns.", copy.name)));
            }
            (Some(reason), _) => {
                set_list_notice(
                    ctx,
                    Err(format!("{} was not saved. {reason}", copy.from.name())),
                );
            }
        }
    }

    /// Opens a copy that was just saved, now that the library lists it.
    fn open_copy(&mut self, ctx: &egui::Context) {
        let Some(copy) = self.copying.take_if(|copy| {
            copy.step == CopyStep::Listing && self.catalog.find(&copy.name).is_some()
        }) else {
            return;
        };
        let req = HatchEditorRequest {
            editing: Some(copy.name.clone()),
            ..blank_request()
        };
        self.on_open(ctx, req);
        self.new_copy = Some(copy.name);
    }

    /// Calls off the opening of a copy once its original is not looked at any more. Runs at the
    /// start of each frame, before anything can open.
    fn watch_copy(&mut self, ctx: &egui::Context) {
        let looking = Original::looked_at(ctx);
        self.copying
            .take_if(|copy| !looking.as_ref().is_some_and(|shown| shown.is(&copy.from)));
    }

    /// Stops waiting for a pattern to open after `limit`, so that the window can be used again.
    fn give_up_waiting(&mut self, ctx: &egui::Context, limit: Duration) {
        let too_long = self
            .awaiting_since
            .is_some_and(|since| since.elapsed() >= limit);
        if let Some(req) = self.awaiting_open.take_if(|_| too_long) {
            let name = req.editing.unwrap_or_default();
            set_list_notice(
                ctx,
                Err(format!("{name} took too long to open. Click it again.")),
            );
        }
    }

    /// Whether a saved pattern is still to be searched for its tile.
    fn needs_tile(&self, name: &str) -> bool {
        self.saved.iter().any(|saved| {
            saved.name.eq_ignore_ascii_case(name) && saved.tile == SavedTile::NotLookedFor
        })
    }

    /// Whether a saved pattern was searched for its tile, and has none.
    fn has_no_tile(&self, name: &str) -> bool {
        self.saved
            .iter()
            .any(|saved| saved.name.eq_ignore_ascii_case(name) && saved.tile == SavedTile::None)
    }

    /// The user said yes to the kit's question. The file's text goes along, so the plug-in
    /// deletes only the pattern that is listed here.
    fn on_delete(&mut self, ctx: &egui::Context, name: &str) {
        let Some(drawing) = &self.drawing else {
            set_list_notice(ctx, Err(NO_DRAWING_NOTICE.to_owned()));
            return;
        };
        let Some(saved) = self
            .saved
            .iter()
            .find(|saved| saved.name.eq_ignore_ascii_case(name))
        else {
            set_list_notice(ctx, Err(format!("{name} is not in your saved patterns.")));
            return;
        };
        let drawing_id = drawing.drawing_id.clone();
        self.send(
            Ticket::Delete {
                drawing_id: drawing_id.clone(),
                name: saved.name.clone(),
            },
            Request::DeletePattern {
                drawing_id,
                name: saved.name.clone(),
                expected_library_text: saved.text.clone(),
            },
        );
    }

    fn on_deleted(
        &mut self,
        ctx: &egui::Context,
        drawing_id: &str,
        name: &str,
        result: Result<Response, String>,
    ) {
        let notice = delete_notice(name, result);
        // The library is the same for every drawing, so the list is read again either way.
        self.request_library();
        if !self.is_current(drawing_id) {
            return;
        }
        if notice.is_ok() {
            let is_it = |req: &HatchEditorRequest| {
                req.editing
                    .as_deref()
                    .is_some_and(|open| key(open) == key(name))
            };
            self.awaiting_open.take_if(|req| is_it(req));
            // An unsaved copy of it is a draft of its own, and stays.
            if self.draft_source.is_showing(name) {
                self.show(ctx, blank_request());
            }
        }
        // After the editor has changed, which clears the notice.
        set_list_notice(ctx, notice);
    }

    /// Has AutoCAD's side rename a saved pattern. The kit waits for this, so that the name field
    /// can say why a name was refused. The file's text goes along, as with a delete.
    fn rename(&self, old: &str, new: &str) -> Result<(), String> {
        let drawing = self.drawing.as_ref().ok_or(NO_DRAWING_NOTICE)?;
        let saved = self
            .saved
            .iter()
            .find(|saved| saved.name.eq_ignore_ascii_case(old))
            .ok_or_else(|| format!("{old} is not in your saved patterns."))?;
        let answer = (self.ask_and_wait)(Request::RenamePattern {
            drawing_id: drawing.drawing_id.clone(),
            name: saved.name.clone(),
            new_name: new.to_owned(),
            expected_library_text: saved.text.clone(),
        });
        let refusal = match answer {
            Ok(Response::Renamed { library_text, .. }) => {
                self.renamed_text.replace(Some(library_text));
                return Ok(());
            }
            Ok(Response::Error(error)) | Err(error) => error,
            Ok(_) => UNEXPECTED_REPLY.to_owned(),
        };
        // The list may be old.
        self.request_library();
        Err(refusal)
    }

    /// A saved pattern has its new name. All that called it by the old one follows, and the
    /// editor keeps what is drawn in it.
    fn on_renamed(&mut self, ctx: &egui::Context, old: &str, new: &str) {
        let Some(text) = self.renamed_text.take() else {
            return;
        };
        self.library.on_renamed(old, new, &text);
        self.draft_source.on_renamed(old, new);
        // An unsaved copy is a draft of its own, and stays as it is.
        for request in [Some(&mut self.request), self.awaiting_open.as_mut()] {
            if let Some(open) = request
                .filter(|request| !request.copy)
                .and_then(|request| request.editing.as_mut())
                .filter(|open| open.eq_ignore_ascii_case(old))
            {
                *open = new.to_owned();
            }
        }
        if let Some(saved) = self
            .saved
            .iter_mut()
            .find(|saved| saved.name.eq_ignore_ascii_case(old))
        {
            saved.name = new.to_owned();
            saved.text = text;
        }
        self.saved.sort_by_key(|saved| key(&saved.name));
        self.catalog.set_library(&self.saved);
        self.request_library();
        if !old.eq_ignore_ascii_case(new) && self.catalog.in_drawing(old).is_some() {
            let notice = format!(
                "{old} is now {new}. Hatches already drawn with it look the same, and keep the name {old}."
            );
            set_list_notice(ctx, Ok(notice));
        }
    }

    fn on_import(&mut self, ctx: &egui::Context, items: Vec<(ParsedPattern, ImportChoice)>) {
        let comments = self.imported_comments.take();
        let Some(drawing_id) = self.drawing.as_ref().map(|d| d.drawing_id.clone()) else {
            set_list_notice(ctx, Err(NO_DRAWING_NOTICE.to_owned()));
            return;
        };
        let mm = self.mm_per_unit();
        let plan = plan_import(items, &self.catalog, &self.saved, &comments, mm);
        if !plan.save.is_empty() {
            self.send(
                Ticket::Import {
                    drawing_id: drawing_id.clone(),
                },
                Request::ImportPatterns {
                    drawing_id: drawing_id.clone(),
                    patterns: plan.save,
                },
            );
        }
        for (name, pat_text) in plan.replace {
            self.send_replacement(
                ReplaceTicket {
                    drawing_id: drawing_id.clone(),
                    name,
                    pat_text,
                    retried: false,
                },
                None,
            );
        }
        self.import = Some(plan.report);
        self.finish_import(ctx);
    }

    fn send_replacement(&self, ticket: ReplaceTicket, expected_library_text: Option<String>) {
        let drawing_name = self
            .drawing
            .as_ref()
            .map(|drawing| drawing.drawing_name.clone())
            .unwrap_or_default();
        let request = apply_request(
            &ticket.drawing_id,
            &drawing_name,
            &ticket.name,
            ticket.pat_text.clone(),
            expected_library_text,
            self.mm_per_unit(),
            self.saved_lines(&ticket.name),
        );
        self.send(Ticket::ImportOver(ticket), request);
    }

    /// Notes one answer to an import, and tells the user when it was the last.
    fn note_import(&mut self, ctx: &egui::Context, note: impl FnOnce(&mut ImportReport)) {
        if let Some(report) = &mut self.import {
            report.waiting = report.waiting.saturating_sub(1);
            note(report);
        }
        self.finish_import(ctx);
    }

    fn finish_import(&mut self, ctx: &egui::Context) {
        let Some(notice) = self.import.as_ref().and_then(ImportReport::notice) else {
            return;
        };
        let replaced = self.import.take().is_some_and(|r| !r.replaced.is_empty());
        set_list_notice(ctx, notice);
        self.request_library();
        if let Some(drawing) = self.drawing.as_ref().filter(|_| replaced) {
            self.request_listing(drawing.drawing_id.clone(), false);
        }
    }

    fn on_imported(
        &mut self,
        ctx: &egui::Context,
        drawing_id: &str,
        result: Result<Response, String>,
    ) {
        if !self.is_current(drawing_id) {
            self.import = None;
            return;
        }
        self.note_import(ctx, |report| match result {
            Ok(Response::Imported { saved, refused }) => {
                report.saved.extend(saved);
                report.refused.extend(refused);
            }
            Ok(Response::Error(reason)) | Err(reason) => report.refused.push(Refused {
                name: "the new patterns".to_owned(),
                reason,
            }),
            Ok(_) => report.refused.push(Refused {
                name: "the new patterns".to_owned(),
                reason: UNEXPECTED_REPLY.to_owned(),
            }),
        });
    }

    fn on_replaced(
        &mut self,
        ctx: &egui::Context,
        ticket: ReplaceTicket,
        result: Result<Response, String>,
    ) {
        if !self.is_current(&ticket.drawing_id) {
            self.import = None;
            return;
        }
        // The user chose Replace, so the library's own version of it may go too. It is kept as
        // a backup.
        if let (Ok(Response::NameTaken { library_text, .. }), false) = (&result, ticket.retried) {
            let library_text = library_text.clone();
            self.send_replacement(
                ReplaceTicket {
                    retried: true,
                    ..ticket
                },
                Some(library_text),
            );
            return;
        }
        let ReplaceTicket { name, pat_text, .. } = ticket;
        let changed = match &result {
            Ok(Response::Applied { applied, .. }) => Some(*applied),
            _ => None,
        };
        if changed.is_some() {
            if let Some(drawing) = &self.drawing {
                self.library
                    .note_applied(&drawing.drawing_id, &name, &pat_text);
            }
        }
        let outcome = apply_outcome(&name, result);
        self.loaded.remove(&key(&name));
        self.note_import(ctx, |report| {
            if let Some(changed) = changed {
                report.replaced.push((name.clone(), changed));
            }
            if outcome.warn {
                report.refused.push(Refused {
                    name,
                    reason: outcome.notice,
                });
            }
        });
    }

    fn on_active(&mut self, ctx: &egui::Context, result: Result<Response, String>) {
        self.active_in_flight = false;
        match result {
            Ok(Response::ActiveDrawing(Some(info))) => {
                match &self.drawing {
                    Some(drawing) if drawing.drawing_id == info.drawing_id => {
                        if drawing.same_units(&info) {
                            self.drawing = Some(info);
                        } else {
                            // Everything on screen was read at the old size.
                            let unsaved = has_unsaved_changes(ctx);
                            self.switch_drawing(ctx, info);
                            let mut notice = UNITS_CHANGED_NOTICE.to_owned();
                            if unsaved {
                                notice = format!("{notice} {DRAFT_KEPT_NOTICE}");
                            }
                            set_list_notice(ctx, Ok(notice));
                        }
                    }
                    _ => self.switch_drawing(ctx, info),
                }
            }
            Ok(Response::ActiveDrawing(None)) => {
                // Asked every few seconds while there is none, and the library can be looked at
                // meanwhile.
                if self.drawing.take().is_some() {
                    self.reset_drawing_state(ctx);
                }
                set_list_notice(ctx, Err(NO_DRAWING_NOTICE.to_owned()));
            }
            Ok(Response::Error(error)) | Err(error) => {
                // Only shown while there is nothing on screen; a later probe retries.
                if self.drawing.is_none() {
                    set_list_notice(ctx, Err(error));
                }
            }
            Ok(_) => {
                if self.drawing.is_none() {
                    set_list_notice(ctx, Err(UNEXPECTED_REPLY.to_owned()));
                }
            }
        }
        // Also when there is no drawing, or no answer: the libraries can be looked at.
        self.size_libraries();
        if std::mem::take(&mut self.active_again) {
            self.refresh_active();
        }
    }

    fn on_listing(
        &mut self,
        ctx: &egui::Context,
        drawing_id: &str,
        announce: bool,
        result: Result<Response, String>,
    ) {
        if !self.is_current(drawing_id) {
            return;
        }
        match result {
            Ok(Response::DrawingPatterns {
                patterns,
                gradients_skipped,
                ..
            }) => {
                let old = std::mem::take(&mut self.catalog);
                let mut catalog = DrawingCatalog::from_listing(&patterns);
                let loaded = &self.loaded;
                catalog.carry_over(&old, |name| loaded.contains(&key(name)));
                self.loaded
                    .retain(|name| catalog.in_drawing(name).is_some());
                catalog.set_library(&self.saved);
                catalog.set_libraries(&self.shown_libraries);
                self.catalog = catalog;
                if self.list_retry.on_loaded() {
                    set_list_notice(ctx, Ok(LIST_RECOVERED_NOTICE.to_owned()));
                }
                if announce && gradients_skipped > 0 {
                    set_list_notice(
                        ctx,
                        Ok(format!(
                            "{gradients_skipped} gradient fills are not editable here."
                        )),
                    );
                }
                self.request_unloaded_definitions();
            }
            Ok(Response::Error(error)) | Err(error) => self.on_list_failed(ctx, announce, &error),
            Ok(_) => self.on_list_failed(ctx, announce, UNEXPECTED_REPLY),
        }
    }

    fn on_list_failed(&mut self, ctx: &egui::Context, announce: bool, reason: &str) {
        let notice = self.list_retry.on_failed(Instant::now(), announce, reason);
        set_list_notice(ctx, Err(notice));
    }

    /// Asks again for a pattern list that did not arrive.
    fn retry_list(&mut self, ctx: &egui::Context) {
        if let (Some(announce), Some(drawing)) =
            (self.list_retry.take_due(Instant::now()), &self.drawing)
        {
            self.request_listing(drawing.drawing_id.clone(), announce);
        }
        if self.list_retry.is_waiting() {
            ctx.request_repaint_after(LIST_RETRY_INTERVAL);
        }
    }

    fn on_definitions(
        &mut self,
        ctx: &egui::Context,
        drawing_id: &str,
        generation: u64,
        names: Vec<String>,
        prepared: Vec<PreparedDef>,
        result: Result<Response, String>,
    ) {
        for name in &names {
            self.flights.finish(generation, name);
        }
        let current = self.is_current(drawing_id);
        let mut notice = None;
        match result {
            Ok(Response::Definitions(_)) if current => {
                let mut warnings = Vec::new();
                for def in prepared {
                    let name_key = key(&def.name);
                    if let Some(warning) = self.catalog.set_prepared(def) {
                        warnings.push(warning);
                    }
                    self.loaded.insert(name_key);
                }
                // A name with no samples has nothing to load; it is still settled.
                for name in &names {
                    self.loaded.insert(key(name));
                }
                if !warnings.is_empty() {
                    notice = Some(warnings.join(" "));
                }
            }
            Ok(Response::Error(error)) | Err(error) if current => notice = Some(error),
            _ => {}
        }
        if let Some(notice) = notice {
            set_list_notice(ctx, Err(notice));
        }
    }

    fn on_applied(
        &mut self,
        ctx: &egui::Context,
        ticket: ApplyTicket,
        result: Result<Response, String>,
    ) {
        // The library has a different pattern under this name. Nothing was written, so
        // either try once more with leave to replace that file, or ask the user.
        if let Ok(Response::NameTaken { library_text, .. }) = result {
            self.on_name_taken(ctx, ticket, library_text);
            return;
        }
        let ApplyTicket {
            drawing_id,
            session_id,
            name,
            tile,
            tolerance,
            pat_text,
            ..
        } = ticket;
        if matches!(result, Ok(Response::Applied { .. })) {
            if is_current_session(ctx, session_id) {
                self.draft_source.on_saved(&name, &pat_text);
            }
            self.library.note_applied(&drawing_id, &name, &pat_text);
        }
        let outcome = apply_outcome(&name, result);
        let editor_result = if outcome.ok {
            Ok(name.clone())
        } else {
            Err(outcome.notice.clone())
        };
        apply_result(ctx, session_id, &tile, tolerance, editor_result);
        set_list_notice(
            ctx,
            if outcome.warn {
                Err(outcome.notice)
            } else {
                Ok(outcome.notice)
            },
        );
        // A timed-out Apply may still have finished, so the list is reloaded after any
        // result, and the name's lines are read again when next opened.
        self.loaded.remove(&key(&name));
        if !outcome.ok {
            // The drawing's units may have changed, which this picks up.
            self.refresh_active();
        }
        if self.is_current(&drawing_id) {
            self.request_library();
            self.request_listing(drawing_id, false);
        }
    }

    fn on_name_taken(&mut self, ctx: &egui::Context, ticket: ApplyTicket, library_text: String) {
        let step = self.library.on_name_taken(
            &ticket.drawing_id,
            &ticket.name,
            library_text,
            ticket.retried,
        );
        match step {
            ClashStep::Replace(expected) => self.send_apply(
                ApplyTicket {
                    retried: true,
                    ..ticket
                },
                Some(expected),
            ),
            ClashStep::Ask(notice) => fail_apply(
                ctx,
                ticket.session_id,
                &ticket.tile,
                ticket.tolerance,
                &notice,
            ),
        }
    }

    fn send_apply(&self, ticket: ApplyTicket, expected_library_text: Option<String>) {
        let request = apply_request(
            &ticket.drawing_id,
            &ticket.drawing_name,
            &ticket.name,
            ticket.pat_text.clone(),
            expected_library_text,
            ticket.mm_per_unit,
            ticket.read_from.clone(),
        );
        self.send(Ticket::Apply(ticket), request);
    }

    fn on_reply(&mut self, ctx: &egui::Context, reply: Reply) {
        let Reply {
            ticket,
            result,
            prepared,
        } = reply;
        match ticket {
            Ticket::ActiveDrawing => self.on_active(ctx, result),
            Ticket::Listing {
                drawing_id,
                announce,
                quiet,
            } => {
                if quiet {
                    self.looking_again = false;
                    if !matches!(result, Ok(Response::DrawingPatterns { .. })) {
                        return;
                    }
                }
                self.on_listing(ctx, &drawing_id, announce, result)
            }
            Ticket::Copied(asked_for) => self.on_copied(ctx, asked_for, result),
            Ticket::Definitions {
                drawing_id,
                generation,
                names,
                ..
            } => self.on_definitions(ctx, &drawing_id, generation, names, prepared, result),
            Ticket::Apply(ticket) => self.on_applied(ctx, ticket, result),
            Ticket::Import { drawing_id } => self.on_imported(ctx, &drawing_id, result),
            Ticket::ImportOver(ticket) => self.on_replaced(ctx, ticket, result),
            Ticket::Delete { drawing_id, name } => self.on_deleted(ctx, &drawing_id, &name, result),
            Ticket::SaveCopy { drawing_id, copy } => {
                self.on_copy_saved(ctx, &drawing_id, copy, result)
            }
        }
    }

    fn on_open(&mut self, ctx: &egui::Context, req: HatchEditorRequest) {
        // What is asked for last is what opens.
        self.copying = None;
        self.awaiting_open = None;
        self.new_copy = None;
        let name = req.editing.clone().unwrap_or_default();
        if self.needs_tile(&name) {
            let listed = self.catalog.find(&name).map(|entry| entry.name.clone());
            let _ = self
                .library_asks
                .send(LibraryAsk::Tile(listed.unwrap_or(name)));
            self.awaiting_open = Some(req);
            return;
        }
        self.show(ctx, req);
    }

    /// The drawing's patterns are read after each listing. This reads one again whose lines did
    /// not arrive.
    fn on_look(&mut self, name: &str) {
        let waits = self
            .catalog
            .in_drawing(name)
            .is_some_and(|entry| !entry.solid && entry.def.lines.is_empty());
        if waits && !self.flights.is_pending(name) {
            self.request_definitions(vec![name.to_owned()]);
        }
    }

    fn on_apply(
        &mut self,
        ctx: &egui::Context,
        session_id: u64,
        name: String,
        tile: PatternTile,
        tolerance: f64,
    ) {
        // An apply from an editor session that is no longer current is ignored.
        if !is_current_session(ctx, session_id) {
            return;
        }
        if !is_autocad_name(&name) {
            fail_apply(ctx, session_id, &tile, tolerance, NAME_RULE_NOTICE);
            return;
        }
        let Some(drawing) = self.drawing.clone() else {
            fail_apply(ctx, session_id, &tile, tolerance, NO_DRAWING_NOTICE);
            return;
        };
        // Only the drawing has it, so its hatches would be changed by a pattern that is not
        // theirs, or, as AutoCAD's side sees it, refused.
        if self.catalog.find(&name).is_none() && self.catalog.in_drawing(&name).is_some() {
            let notice = format!(
                "This drawing already has a pattern called {name}. Give yours another name. Nothing was changed."
            );
            fail_apply(ctx, session_id, &tile, tolerance, &notice);
            return;
        }
        let mm_per_unit = drawing.mm_per_unit();
        let pat_text = match pat_text_for_tile(&name, &tile, tolerance, mm_per_unit) {
            Ok(text) => text,
            Err(notice) => {
                fail_apply(ctx, session_id, &tile, tolerance, &notice);
                return;
            }
        };
        // Pressing Apply again after a name clash is the user's yes to replacing the file.
        let expected = self.library.take_consent(&drawing.drawing_id, &name);
        let read_from = self.draft_source.for_apply(&name, mm_per_unit);
        // A second Apply can end in the same words as the first. This shows that it ran.
        set_list_notice(ctx, Ok(format!("Applying {name}...")));
        self.send_apply(
            ApplyTicket {
                drawing_id: drawing.drawing_id,
                drawing_name: drawing.drawing_name,
                mm_per_unit,
                session_id,
                name,
                tile,
                tolerance,
                pat_text,
                read_from,
                retried: false,
            },
            expected,
        );
    }

    /// The window's X. With unsaved changes the kit asks Save, Discard, or Keep editing, and
    /// sends `HatchEvent::Close` when the answer is to close. A minimized window comes back, to
    /// show the question.
    fn guard_close(&self, ctx: &egui::Context) {
        let asked = ctx.input(|input| input.viewport().close_requested());
        if asked && !self.closing && !request_close(ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if ctx.input(|input| input.viewport().minimized == Some(true)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
    }

    fn on_event(&mut self, ctx: &egui::Context, event: HatchEvent) {
        match event {
            HatchEvent::Open(req) => self.on_open(ctx, req),
            HatchEvent::Close => {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            HatchEvent::Apply {
                session_id,
                name,
                tile,
                chord_tolerance_mm,
                ..
            } => self.on_apply(ctx, session_id, name, tile, chord_tolerance_mm),
            HatchEvent::Import { items } => self.on_import(ctx, items),
            HatchEvent::Delete { name } => self.on_delete(ctx, &name),
            HatchEvent::Renamed { old, new } => self.on_renamed(ctx, &old, &new),
            HatchEvent::SaveCopy { name } => self.on_save_copy(ctx, Original::Drawing(name)),
            HatchEvent::SaveFromLibrary {
                library,
                folder,
                name,
            } => self.on_save_copy(ctx, Original::Library(library, folder, name)),
            HatchEvent::CopyToLibrary { library, name } => {
                self.on_copy_to_library(ctx, &library, &name)
            }
            HatchEvent::HeadingMenu { heading, id } => self.on_heading_menu(ctx, &heading, id),
            HatchEvent::RenameLibrary { library, name } => {
                self.change_libraries(ctx, |all| all.rename(&library, &name));
            }
            HatchEvent::RemoveLibrary { library } => {
                self.change_libraries(ctx, |all| {
                    all.remove(&library);
                    Ok(())
                });
            }
            HatchEvent::MoveLibrary { library, index } => {
                self.change_libraries(ctx, |all| {
                    all.move_to(&library, index);
                    Ok(())
                });
            }
            HatchEvent::Look { name } => self.on_look(&name),
            HatchEvent::ExportDwg { .. } => finish_export(ctx, Err(EXPORT_NOTICE.to_owned())),
            other => {
                if let Some(notice) = unsupported_notice(&other) {
                    set_list_notice(ctx, Err(notice.to_owned()));
                }
            }
        }
    }

    fn drain_replies(&mut self, ctx: &egui::Context) {
        while let Ok(reply) = self.replies.try_recv() {
            self.on_reply(ctx, reply);
        }
    }

    fn drain_feed(&mut self) {
        while let Ok(message) = self.feed_messages.try_recv() {
            let changed = match &message {
                FeedMessage::Events(events) => events.iter().any(|event| {
                    feed_event_refreshes_active(&event.kind, event.drawing_activated().is_some())
                }),
                FeedMessage::Resync => true,
                FeedMessage::Down(_) | FeedMessage::Up => false,
            };
            if changed {
                self.refresh_active();
            }
        }
    }

    /// While no drawing is known, asks AutoCAD again every few seconds, so the window
    /// finds the drawing when AutoCAD becomes ready.
    fn probe_active(&mut self, ctx: &egui::Context) {
        if self.drawing.is_some() {
            return;
        }
        let now = Instant::now();
        if self.retry_at.is_none_or(|at| now >= at) {
            self.retry_at = Some(now + PROBE_INTERVAL);
            self.refresh_active();
        }
        ctx.request_repaint_after(PROBE_INTERVAL);
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match &self.drawing {
            Some(drawing) => format!("{PRODUCT}: {}", drawing.drawing_name),
            None => PRODUCT.to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn attach_to_owner_if_requested(&mut self, frame: &eframe::Frame, ctx: &egui::Context) {
        let Some(owner) = self.owner_hwnd else {
            return;
        };
        if self.owner_attached {
            return;
        }
        self.owner_attached = true;
        if let Err(message) = attach_native_window_to_owner(frame, owner) {
            set_list_notice(
                ctx,
                Err(format!("Could not attach window to AutoCAD: {message}")),
            );
        }
        // The root window starts hidden when an owner was requested, so it cannot
        // flash as an unrelated top-level window before attachment.
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    }
}

fn feed_event_refreshes_active(kind: &str, is_drawing_activated: bool) -> bool {
    is_drawing_activated || kind == "LayersChanged" || kind == "DrawingClosed"
}

/// The whole window, with no margin of its own: the kit's manager window has one, the same on
/// all sides. Two of them left the frames too far from the window's edges.
fn edge_to_edge(ui: &egui::Ui) -> egui::CentralPanel {
    let fill = ui.visuals().panel_fill;
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(fill))
}

impl eframe::App for HatchManagerApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        self.presses.note(input);
    }

    /// Runs before `ui`, and alone while the window is minimized. Then it is the only place that
    /// can stop a close, such as the one in the taskbar's menu.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.guard_close(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(
            HATCH_ANGLES_KEY,
            hatch_angles_word(self.hatch_angles).to_owned(),
        );
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.hatch_angles = hatch_angles_mode(&ctx);
        ctx.set_visuals(egui::Visuals::dark());
        if let Ok(window) = native_window(frame) {
            pointer::hook(window);
            paste::watch(window, &ctx);
        }
        self.attach_to_owner_if_requested(frame, &ctx);
        self.show_menu(&ctx, frame);
        self.pick_folder(&ctx, frame);
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            self.help.open();
        }
        if let Some(copied) = paste::take_press() {
            self.on_paste_press(&ctx, copied);
        }
        let bar = chrome::Chrome::room(ui);
        self.draw(ui);
        // Without a drawing, AutoCAD still has the colors it had.
        let title = self.drawing.as_ref().and_then(|d| d.title.as_ref()?.rgb());
        self.chrome.colors = title.or(self.chrome.colors);
        // After the rest, so that Tab comes to its buttons last.
        if self.chrome.title_bar(ui, bar, &self.title) {
            self.help.open();
        }
        self.chrome.edges(&ctx);
        self.help.show(&ctx, self.owner_hwnd);
    }
}

impl HatchManagerApp {
    /// One frame: what has arrived, the window, and what was asked for in it.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.watch_copy(&ctx);
        self.look_again(&ctx);
        self.drain_replies(&ctx);
        self.drain_shipped(&ctx);
        self.drain_library(&ctx);
        self.drain_libraries(&ctx);
        self.drain_feed();
        self.probe_active(&ctx);
        self.retry_list(&ctx);
        self.update_title(&ctx);
        self.give_up_waiting(&ctx, WAIT_LIMIT);

        // While a pattern is on its way to the editor, the window takes no clicks: a line drawn
        // now would go when it opens. That is a few milliseconds, or up to TILE_SEARCH_LIMIT.
        let waits = self.awaiting_open.is_some();
        let since = waits.then(|| *self.awaiting_since.get_or_insert_with(Instant::now));
        self.awaiting_since = since;

        let unit = self.unit();
        let rename = |old: &str, new: &str| self.rename(old, new);
        let host = HmHost {
            unit,
            visuals_dark: true,
            background: self.drawing.as_ref().and_then(DrawingInfo::background_rgb),
            cursor: self.drawing.as_ref().and_then(|d| d.cursor.as_ref()),
            selection: self.drawing.as_ref().and_then(|d| d.selection.as_ref()),
            catalog: &self.catalog,
            imported_comments: &self.imported_comments,
            menu: &self.menu,
            rename: &rename,
        };
        let mut events = Vec::new();
        edge_to_edge(ui).show(ui, |ui| {
            if let Some(since) = since {
                ui.disable();
                // Grey only when it takes long enough to notice.
                if since.elapsed() < WAIT_SHOWS_AFTER {
                    ui.set_opacity(1.0);
                    ctx.request_repaint_after(WAIT_SHOWS_AFTER);
                }
            }
            events = render_viewport(ui, &self.request, &host, &self.catalog, tile_unit(unit));
        });
        for event in events {
            self.on_event(&ctx, event);
        }
        self.ask_about_taken_name(&ctx);
        if self.menu.borrow().is_some() {
            ctx.request_repaint();
        }
    }

    /// Shows the menu that was asked for in the last frame, which is on the screen by now. The
    /// window stands still until the menu closes.
    fn show_menu(&self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(request) = self.menu.take() else {
            return;
        };
        let choice = native_window(frame)
            .and_then(|window| menu::show(window, ctx.pixels_per_point(), &request))
            .unwrap_or_else(|error| {
                set_list_notice(ctx, Err(error));
                None
            });
        reply_to_pattern_menu(ctx, request.id(), choice);
    }
}

/// Makes the window owned by AutoCAD's main window. The Win32 call lives in the
/// shared kit; this only gets the window's handle from eframe.
fn attach_native_window_to_owner(frame: &eframe::Frame, owner_hwnd: isize) -> Result<(), String> {
    acad_bridge::owner::attach_to_owner(native_window(frame)?, owner_hwnd)
}

/// Windows' own handle of this window.
fn native_window(frame: &eframe::Frame) -> Result<isize, String> {
    let window = frame
        .winit_window()
        .ok_or_else(|| "the native window handle is unavailable".to_string())?;
    let handle = window.window_handle().map_err(|error| error.to_string())?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err("the UI window does not have a Win32 handle".to_string());
    };
    Ok(handle.hwnd.get())
}

/// The folder from `--data-folder=<path>`. A test build of the plug-in sends it, so that the
/// window's settings and log stay in the test's own folder.
fn data_folder(flags: &[String]) -> Option<PathBuf> {
    flags
        .iter()
        .find_map(|flag| flag.strip_prefix("--data-folder="))
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

#[link(name = "user32")]
unsafe extern "system" {
    fn IsWindow(window: isize) -> i32;
}

/// Ends this program once AutoCAD's window is gone. Windows takes our window away with it, and
/// the program would keep running without one (seen on December 23, 2026).
fn exit_with_owner(owner_hwnd: isize) {
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(2));
            // SAFETY: IsWindow takes any value, and only says whether it is a window now.
            if unsafe { IsWindow(owner_hwnd) } == 0 {
                std::process::exit(0);
            }
        }
    });
}

fn main() -> eframe::Result<()> {
    let args = acad_bridge::parse_launch_args(std::env::args().skip(1));
    if args.has_flag("--help") || args.has_flag("-h") {
        println!("{HELP}");
        return Ok(());
    }
    let owner_hwnd = args.owner_hwnd;
    let data_folder = data_folder(&args.flags);
    let library_folder = shipped::folder(&args.flags);
    if let Some(folder) = &data_folder {
        // The kit writes its log to the temporary folder, and asks Windows where that is.
        // SAFETY: nothing else runs yet, so no other thread can be reading these.
        unsafe {
            std::env::set_var("TMP", folder);
            std::env::set_var("TEMP", folder);
        }
    }
    if let Some(owner) = owner_hwnd {
        exit_with_owner(owner);
    }
    let presses = PressLog::new(data_folder.as_deref());
    let libraries_file = libraries::list_file(data_folder.as_deref());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 760.0 + chrome::HEIGHT])
            .with_title(PRODUCT)
            .with_icon(chrome::icon())
            .with_decorations(false)
            .with_visible(owner_hwnd.is_none()),
        persist_window: false,
        persistence_path: data_folder.map(|folder| folder.join("app.ron")),
        event_loop_builder: Some(Box::new(paste::hook)),
        ..Default::default()
    };

    eframe::run_native(
        "HatchManager",
        options,
        Box::new(move |cc| {
            if let Some(mode) = kept_hatch_angles(cc.storage) {
                set_hatch_angles_mode(&cc.egui_ctx, mode);
            }
            Ok(Box::new(HatchManagerApp::new(
                &cc.egui_ctx,
                owner_hwnd,
                presses,
                library_folder,
                libraries_file,
            )))
        }),
    )
}

/// Reads the library that ships with HatchManager, on a thread of its own: it is a few hundred
/// files, and the window need not wait for them.
fn read_shipped(ctx: egui::Context, folder: Option<PathBuf>) -> Receiver<Shipped> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        if let Some(folder) = folder {
            // The window may have closed meanwhile.
            let _ = tx.send(shipped::read(&folder));
            ctx.request_repaint();
        }
    });
    rx
}

/// Counts a click however long the button is held, and if the mouse slips a little.
/// egui drops one held over 0.8 seconds or moved over 6 points, without a word: over a
/// remote connection, or on a busy PC, a drawing point was then lost.
fn accept_slow_clicks(ctx: &egui::Context) {
    ctx.options_mut(|options| {
        options.input_options.max_click_duration = f64::INFINITY;
        options.input_options.max_click_dist = 10.0;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_changes_refresh_the_active_drawing() {
        assert!(feed_event_refreshes_active("LayersChanged", false));
    }

    /// Opens BRICK, drawn as `tile`, clicks at each spot in turn, and answers with what the
    /// kit sent. Every Apply is answered at once, as saved.
    fn events_of_clicks(tile: PatternTile, spots: &[(f32, f32)]) -> Vec<HatchEvent> {
        let ctx = egui::Context::default();
        accept_slow_clicks(&ctx);
        let mut catalog = DrawingCatalog::default();
        catalog.set_library(&[SavedPattern {
            name: "BRICK".into(),
            text: String::new(),
            def: spatial_hatch_kit::model::fill::FillPatternDef { lines: vec![] },
            tile: SavedTile::Found(tile),
        }]);
        let request = HatchEditorRequest {
            editing: Some("BRICK".into()),
            ..blank_request()
        };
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
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let mut frames = vec![vec![]; 3];
        for &(x, y) in spots {
            let at = egui::pos2(x, y);
            frames.push(vec![egui::Event::PointerMoved(at)]);
            frames.push(vec![press(at, true)]);
            frames.push(vec![press(at, false)]);
            frames.push(vec![]);
        }
        let mut all = Vec::new();
        for (n, events) in frames.into_iter().enumerate() {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 720.0),
                )),
                time: Some(n as f64 * 0.05),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                edge_to_edge(ui).show(ui, |ui| {
                    let unit = tile_unit(DrawingUnit::Inches);
                    let events = render_viewport(ui, &request, &host, &catalog, unit);
                    for event in &events {
                        if let HatchEvent::Apply {
                            session_id,
                            name,
                            tile,
                            chord_tolerance_mm,
                            ..
                        } = event
                        {
                            let saved = Ok(name.clone());
                            apply_result(&ctx, *session_id, tile, *chord_tolerance_mm, saved);
                        }
                    }
                    all.extend(events);
                });
            });
            out.textures_delta.clear();
        }
        all
    }

    /// The line from the first AutoCAD run on another computer, which turned red.
    #[test]
    fn a_line_snapped_to_a_center_repeats_and_ends_exactly_there() {
        use spatial_hatch_kit::model::Coordinate;
        use spatial_hatch_kit::model::editor::{TileElement, validate_exportable};
        let center = Coordinate::new(47.31, 77.17);
        // Where the tile's lower left corner is on screen, and points in one of its millimetres.
        const TILE: (f64, f64, f64) = (593.0, 487.5, 2.269);
        let on_screen = |x: f64, y: f64| (TILE.0 + x * TILE.2, TILE.1 - y * TILE.2);
        for start in [(83.3, 24.4), (139.4, 24.9), (154.0, 68.2)] {
            let mut tile = PatternTile::new_rectangular(203.2, 101.6);
            tile.try_add(TileElement::Arc {
                center,
                radius: 16.0,
                start_angle: 0.0,
                end_angle: std::f64::consts::TAU,
            })
            .unwrap();
            // The line tool, the start, a spot near the center, and Apply.
            let near = on_screen(center.x(), center.y());
            let near = (near.0 + 3.0, near.1 + 3.0);
            let near = (near.0 as f32, near.1 as f32);
            let press = on_screen(start.0, start.1);
            let press = (press.0 as f32, press.1 as f32);
            let events = events_of_clicks(tile, &[(700.0, 97.0), press, near, (1000.0, 679.0)]);
            let [HatchEvent::Apply { tile, .. }] = events.as_slice() else {
                panic!("{events:?}");
            };
            assert_eq!(tile.elements().len(), 2);
            let TileElement::Line { p0, p1 } = &tile.elements()[1] else {
                panic!("not a line");
            };
            assert_eq!(*p1, center, "from {start:?}, start now {p0:?}");
            let red = validate_exportable(tile, tile.width, tile.height);
            assert!(red.is_empty(), "red from {start:?}, start now {p0:?}");
            let moved = (p0.x() - start.0).hypot(p0.y() - start.1);
            assert!(moved < 10.0, "the start moved {moved} mm from {start:?}");
        }
    }

    /// After UNDO in AutoCAD, the window still shows the pattern as saved. Apply must send it.
    #[test]
    fn apply_sends_the_pattern_again_when_nothing_changed() {
        let apply = (1000.0, 679.0);
        let tile = PatternTile::new_rectangular(203.2, 101.6);
        let events = events_of_clicks(tile, &[apply, apply]);
        let [
            HatchEvent::Apply { tile: a, .. },
            HatchEvent::Apply { tile: b, .. },
        ] = events.as_slice()
        else {
            panic!("{events:?}");
        };
        assert_eq!(a, b);
    }

    /// Where a real AutoCAD run pressed these buttons, in the window's standard size.
    #[test]
    fn close_closes_when_all_is_saved_and_apply_does_not() {
        let tile = || PatternTile::new_rectangular(203.2, 101.6);
        let close = events_of_clicks(tile(), &[(862.0, 679.0)]);
        assert!(close.contains(&HatchEvent::Close), "{close:?}");
        let apply = events_of_clicks(tile(), &[(1000.0, 679.0)]);
        assert!(
            matches!(apply.as_slice(), [HatchEvent::Apply { .. }]),
            "{apply:?}"
        );
    }

    /// Presses a button for `held` seconds, slips `slip` points, and lets go.
    fn click_counts(ctx: &egui::Context, held: f64, slip: f32) -> bool {
        let at = egui::pos2(50.0, 50.0);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let end = at + egui::vec2(slip, 0.0);
        let mut counted = false;
        for (time, events) in [
            (0.0, vec![egui::Event::PointerMoved(at)]),
            (0.1, vec![press(at, true)]),
            (
                0.1 + held,
                vec![egui::Event::PointerMoved(end), press(end, false)],
            ),
        ] {
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0));
                counted = ui
                    .interact(
                        area,
                        egui::Id::unique("canvas"),
                        egui::Sense::click_and_drag(),
                    )
                    .clicked();
            });
            out.textures_delta.clear();
        }
        counted
    }

    #[derive(Default)]
    struct Kept(std::collections::HashMap<String, String>);
    impl eframe::Storage for Kept {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    /// The whole window, with this test in AutoCAD's place.
    struct Rig {
        ctx: egui::Context,
        app: HatchManagerApp,
        jobs: Receiver<Job>,
        replies: Sender<Reply>,
        asks: Receiver<LibraryAsk>,
        library: Sender<LibraryReply>,
        reader: LibraryReader,
        /// The library's files.
        files: Vec<(String, String)>,
        time: f64,
    }

    const ORIGINAL: &str = "*BRICK\n0,0,0,0,2\n";

    impl Rig {
        /// A drawing that uses BRICK, and a library with PLANK.
        fn new() -> Self {
            let ctx = egui::Context::default();
            let (job_tx, jobs) = channel();
            let (replies, reply_rx) = channel();
            let (ask_tx, asks) = channel();
            let (library, library_rx) = channel();
            let (_, feed_messages) = channel();
            let links = Links {
                quiet_jobs: job_tx.clone(),
                paste_jobs: job_tx.clone(),
                jobs: job_tx,
                replies: reply_rx,
                library_asks: ask_tx,
                library_replies: library_rx,
                feed: None,
                feed_messages,
                shipped: channel().1,
                ask_and_wait: Box::new(|request| panic!("{request:?}")),
            };
            let mut app = HatchManagerApp::linked(&ctx, links, None, PressLog::default());
            let info: DrawingInfo = DrawingInfo {
                drawing_id: "doc-1".into(),
                drawing_name: "A.dwg".into(),
                unit: DrawingUnit::Inches,
                raw_mm_per_unit: Some(25.4),
                background: None,
                cursor: None,
                selection: None,
                title: None,
            };
            app.switch_drawing(&ctx, info);
            app.catalog = DrawingCatalog::from_listing(&[hatch_manager_protocol::PatternUse {
                name: "BRICK".into(),
                count: 1,
                kind: hatch_manager_protocol::PatternKind::CustomDefined,
                solid: false,
            }]);
            app.catalog.entries[0].def = hatch_manager_protocol::scaled_def(
                &spatial_hatch_kit::model::editor::parse_pat_text(ORIGINAL).patterns[0].def,
                25.4,
            );
            let mut rig = Self {
                ctx,
                app,
                jobs,
                replies,
                asks,
                library,
                reader: LibraryReader::default(),
                files: vec![("PLANK".into(), "*PLANK\n0,0,0,0,6\n".into())],
                time: 0.0,
            };
            rig.answer_library();
            for _ in 0..3 {
                rig.frame(vec![]);
            }
            rig
        }

        /// Answers what the library was asked, lists and tiles.
        fn answer_library(&mut self) {
            while let Ok(ask) = self.asks.try_recv() {
                let reply = match ask {
                    LibraryAsk::List(mm) => {
                        let files = self.files.iter().map(|(name, text)| {
                            hatch_manager_protocol::LibraryPattern {
                                name: name.clone(),
                                pat_text: text.clone(),
                            }
                        });
                        LibraryReply::List(mm, Ok(self.reader.read(files.collect(), mm)))
                    }
                    LibraryAsk::Tile(name) => {
                        LibraryReply::Tile(self.reader.find_tile(&name), name)
                    }
                };
                self.library.send(reply).unwrap();
            }
        }

        /// Saves each copy that was asked for, as the plug-in does. The names.
        fn answer_copies(&mut self) -> Vec<String> {
            let mut names = Vec::new();
            while let Ok(job) = self.jobs.try_recv() {
                let (Ticket::SaveCopy { .. }, Request::ImportPatterns { patterns, .. }) =
                    (&job.ticket, &job.request)
                else {
                    continue;
                };
                let item = patterns[0].clone();
                names.push(item.name.clone());
                self.files.push((item.name.clone(), item.pat_text));
                let result = Ok(Response::Imported {
                    saved: vec![item.name],
                    refused: vec![],
                });
                let reply = Reply {
                    ticket: job.ticket,
                    result,
                    prepared: vec![],
                };
                self.replies.send(reply).unwrap();
            }
            names
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
            self.time += 0.4;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 720.0),
                )),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
            fn texts(shape: &egui::Shape, all: &mut Vec<(String, egui::Pos2)>) {
                match shape {
                    egui::Shape::Text(t) => {
                        let at = t.visual_bounding_rect().center();
                        all.push((t.galley.text().to_owned(), at));
                    }
                    egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, all)),
                    _ => {}
                }
            }
            let mut all = Vec::new();
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut all));
            all
        }

        fn click_at(&mut self, at: egui::Pos2) {
            self.frame(vec![egui::Event::PointerMoved(at)]);
            for pressed in [true, false] {
                self.frame(vec![egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }]);
            }
        }

        fn click(&mut self, text: &str) {
            let all = self.frame(vec![]);
            let found = all.iter().find(|(t, _)| t == text);
            let at = found.unwrap_or_else(|| panic!("no {text} in {all:?}")).1;
            self.click_at(at);
        }

        fn looking(&self) -> bool {
            looking_at(&self.ctx).is_some()
        }

        fn editing(&self) -> Option<&str> {
            self.app.request.editing.as_deref()
        }
    }

    const SAVE_COPY: &str = "Save to My Patterns";

    #[test]
    fn a_saved_copy_opens_in_the_editor_and_leaves_the_drawing_alone() {
        let mut rig = Rig::new();
        rig.click("BRICK");
        assert!(rig.looking());
        rig.click(SAVE_COPY);
        rig.click(SAVE_COPY);
        assert_eq!(rig.answer_copies(), ["BRICK-copy"], "two presses, one copy");
        rig.frame(vec![]);
        assert!(rig.looking(), "it is not listed yet");
        rig.answer_library();
        rig.frame(vec![]);
        assert!(rig.looking(), "its tile is not found yet");
        rig.answer_library();
        rig.frame(vec![]);
        assert_eq!(rig.editing(), Some("BRICK-copy"));
        assert!(!rig.looking());
        assert_eq!(rig.app.copying, None);
        // It is this window's own file, so changing it needs no question.
        let text = rig.files[1].1.clone();
        let step = rig
            .app
            .library
            .on_name_taken("doc-1", "BRICK-copy", text.clone(), false);
        assert_eq!(step, ClashStep::Replace(text));
        // An Apply says what the draft came from.
        assert!(rig.app.draft_source.for_apply("BRICK-copy", 25.4).is_some());
    }

    #[test]
    fn a_copy_from_the_library_opens_in_the_editor() {
        let mut rig = Rig::new();
        let (tx, rx) = channel();
        tx.send(Ok(shipped::tests::ours())).unwrap();
        rig.app.shipped_replies = rx;
        let ctx = rig.ctx.clone();
        rig.app.drain_shipped(&ctx);
        let folder = vec!["Masonry".to_owned(), "Brick".to_owned()];
        let from = Original::Library(BUILT_IN.into(), folder.clone(), "BRICK-MOD-RUN".into());
        rig.app.on_event(
            &ctx,
            HatchEvent::SaveFromLibrary {
                library: BUILT_IN.into(),
                folder,
                name: "BRICK-MOD-RUN".into(),
            },
        );
        assert_eq!(rig.app.copying.as_ref().map(|c| &c.from), Some(&from));
        assert_eq!(rig.answer_copies(), ["BRICK-MOD-RUN-copy"]);
        // It is listed as saved, and still there after the drawing's own list arrives.
        assert!(has_built_in(&rig));
        rig.app.reset_drawing_state(&ctx);
        assert!(has_built_in(&rig));
        // Not a pattern of the drawing's, whatever its name.
        assert!(!from.is(&Original::Drawing("BRICK-MOD-RUN".into())));
    }

    fn has_built_in(rig: &Rig) -> bool {
        let library = rig.app.catalog.a_library(BUILT_IN);
        library.is_some_and(|library| library.root.is_some())
    }

    /// An empty folder on this computer for one test, gone when the test is over.
    struct TestFolder(PathBuf);
    impl TestFolder {
        fn new(name: &str) -> Self {
            let at = std::env::temp_dir().join(format!("hatch-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&at);
            std::fs::create_dir_all(&at).unwrap();
            Self(at)
        }
        fn write(&self, name: &str, text: &str) {
            std::fs::write(self.0.join(name), text).unwrap();
        }
        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.0.join(name)).unwrap()
        }
    }
    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Draws frames until `done`, for work on another thread.
    fn wait(rig: &mut Rig, mut done: impl FnMut(&mut Rig) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done(rig) {
            assert!(Instant::now() < end, "it never happened");
            thread::sleep(Duration::from_millis(5));
            rig.frame(vec![]);
        }
    }

    /// Adds the folder as a library, and waits until its patterns are listed. Its id.
    fn add_library(rig: &mut Rig, folder: &TestFolder) -> String {
        let ctx = rig.ctx.clone();
        rig.app.on_picked(&ctx, Pick::Add, folder.0.clone());
        let id = rig.app.libraries.places().last().unwrap().id.clone();
        wait(rig, |rig| {
            let library = rig.app.catalog.a_library(&id).unwrap();
            library.root.is_some()
        });
        id
    }

    const OAK: &str = "*OAK, Boards\n;%UNITS=INCH\n0,0,0,0,6\n";

    #[test]
    fn a_pattern_from_an_added_library_keeps_its_name_and_opens() {
        let folder = TestFolder::new("added");
        folder.write("OAK.pat", OAK);
        folder.write("PLANK.pat", "*PLANK\n0,0,0,0,9\n");
        let mut rig = Rig::new();
        let id = add_library(&mut rig, &folder);
        for (name, saved) in [("OAK", "OAK"), ("PLANK", "PLANK-2")] {
            // PLANK is in My Patterns too, further up.
            let all = rig.frame(vec![]);
            let at = all.iter().rfind(|(text, _)| text == name).unwrap().1;
            rig.click_at(at);
            let shown = library_view::looking_at_in(&rig.ctx);
            assert_eq!(shown, Some((id.clone(), vec![], name.to_owned())));
            assert!(rig.app.only_to_look_at(&rig.ctx.clone()));
            rig.click(SAVE_COPY);
            assert_eq!(rig.answer_copies(), [saved]);
            for _ in 0..3 {
                rig.answer_library();
                rig.frame(vec![]);
            }
            assert_eq!(rig.editing(), Some(saved));
        }
        assert_eq!(folder.read("OAK.pat"), OAK, "the library is only read");
    }

    #[test]
    fn a_saved_pattern_is_copied_to_a_library_and_a_taken_name_is_asked_about() {
        let folder = TestFolder::new("copied");
        let mut rig = Rig::new();
        let library = add_library(&mut rig, &folder);
        let ctx = rig.ctx.clone();
        let copy = |rig: &mut Rig| {
            let (library, name) = (library.clone(), "PLANK".to_owned());
            rig.app
                .on_event(&ctx, HatchEvent::CopyToLibrary { library, name });
        };
        copy(&mut rig);
        wait(&mut rig, |rig| {
            rig.app
                .catalog
                .a_library(&library)
                .is_some_and(|l| l.root.as_ref().is_some_and(|r| r.patterns.len() == 1))
        });
        let ours = folder.read("PLANK.pat");
        copy(&mut rig);
        wait(&mut rig, |rig| {
            notice_in(&rig.frame(vec![]), "The same PLANK is in")
        });

        const THEIRS: &str = "*PLANK\n0,0,0,0,9\n";
        for (button, file) in [
            ("Cancel", THEIRS),
            ("Keep Both", THEIRS),
            ("Replace", ours.as_str()),
        ] {
            folder.write("PLANK.pat", THEIRS);
            copy(&mut rig);
            wait(&mut rig, |rig| !rig.app.taken_names.is_empty());
            for _ in 0..2 {
                rig.frame(vec![]);
            }
            rig.click(button);
            assert!(rig.app.taken_names.is_empty(), "{button}");
            if button != "Cancel" {
                wait(&mut rig, |rig| {
                    notice_in(&rig.frame(vec![]), "PLANK is now in")
                });
                set_list_notice(&ctx, Ok(String::new()));
            }
            assert_eq!(folder.read("PLANK.pat"), file, "{button}");
            let second = folder.0.join("PLANK-2.pat").exists();
            assert_eq!(second, button != "Cancel", "{button}");
        }
        let backups = std::fs::read_dir(folder.0.join("backups")).unwrap();
        assert_eq!(backups.count(), 1);

        // Somebody else changes the file while the question is open: it is asked again.
        folder.write("PLANK.pat", THEIRS);
        copy(&mut rig);
        wait(&mut rig, |rig| !rig.app.taken_names.is_empty());
        folder.write("PLANK.pat", "*PLANK\n0,0,0,0,12\n");
        for _ in 0..2 {
            rig.frame(vec![]);
        }
        rig.click("Replace");
        wait(&mut rig, |rig| !rig.app.taken_names.is_empty());
        assert!(folder.read("PLANK.pat").contains("12"));
    }

    #[test]
    fn the_libraries_headings_do_what_their_menus_say() {
        let folder = TestFolder::new("headings");
        let mut rig = Rig::new();
        let ctx = rig.ctx.clone();
        let menu = |rig: &mut Rig, library: &str, id| {
            let heading = ListHeading::Library(library.to_owned());
            rig.app
                .on_event(&ctx, HatchEvent::HeadingMenu { heading, id });
        };
        menu(&mut rig, BUILT_IN, ADD_LIBRARY);
        assert_eq!(rig.app.pick.take(), Some(Pick::Add));
        let kept = TestFolder::new("headings-kept");
        let file = kept.0.join("libraries.json");
        rig.app.libraries_file = Some(file.clone());
        let library = add_library(&mut rig, &folder);
        menu(&mut rig, &library, CHANGE_FOLDER);
        assert_eq!(rig.app.pick.take(), Some(Pick::Change(library.clone())));

        let (id, name) = (library.clone(), "My Patterns".to_owned());
        rig.app
            .on_event(&ctx, HatchEvent::RenameLibrary { library: id, name });
        assert!(notice_in(&rig.frame(vec![]), "There is already a"));
        let (id, name) = (library.clone(), "Office".to_owned());
        rig.app
            .on_event(&ctx, HatchEvent::RenameLibrary { library: id, name });
        let id = library.clone();
        rig.app.on_event(
            &ctx,
            HatchEvent::MoveLibrary {
                library: id,
                index: 0,
            },
        );
        let headings = |rig: &Rig| -> Vec<String> {
            let sections = rig.app.catalog.library_sections().unwrap();
            sections.iter().map(|s| s.heading.to_owned()).collect()
        };
        assert_eq!(headings(&rig), ["Office", "Library"]);
        // Another drawing, and the drawing's own list, leave them as they are.
        rig.app.reset_drawing_state(&ctx);
        assert_eq!(headings(&rig), ["Office", "Library"]);
        assert_eq!(Libraries::load(&file).unwrap(), rig.app.libraries);
        // Another AutoCAD's window changes the list, and this one takes it when it is used again.
        Libraries::change(&file, |all| all.rename(&library, "Shared")).unwrap();
        rig.app.in_use = false;
        rig.frame(vec![egui::Event::WindowFocused(true)]);
        assert_eq!(headings(&rig), ["Shared", "Library"]);

        // The folder goes away, and comes back.
        let away = folder.0.with_extension("away");
        std::fs::rename(&folder.0, &away).unwrap();
        rig.app.read_libraries();
        wait(&mut rig, |rig| {
            notice_in(&rig.frame(vec![]), "Cannot reach this folder.")
        });
        menu(&mut rig, &library, OPEN_FOLDER);
        wait(&mut rig, |rig| {
            notice_in(&rig.frame(vec![]), "Cannot reach C:")
        });
        std::fs::rename(&away, &folder.0).unwrap();
        rig.app.read_libraries();
        wait(&mut rig, |rig| {
            let library = rig.app.catalog.a_library(&library).unwrap();
            library.root.is_some()
        });

        rig.app
            .on_event(&ctx, HatchEvent::RemoveLibrary { library });
        assert_eq!(headings(&rig), ["Library"]);
        assert!(folder.0.is_dir(), "the folder itself stays");
    }

    /// A window with the shipped library, looking at `name` in it.
    fn looking_in_the_library(name: &str, title: &str) -> Rig {
        let mut rig = Rig::new();
        let (tx, rx) = channel();
        tx.send(Ok(shipped::tests::ours())).unwrap();
        rig.app.shipped_replies = rx;
        rig.frame(vec![]);
        rig.click("Search all patterns");
        rig.frame(vec![egui::Event::Text(name.to_owned())]);
        rig.click(title);
        assert!(library_view::looking_at_in(&rig.ctx).is_some_and(|(_, _, shown)| shown == name));
        rig
    }

    /// Answers a press to paste as AutoCAD's side does, with a circle and a text left out.
    fn paste_circle(rig: &mut Rig) {
        let ctx = rig.ctx.clone();
        let copied = Some(paste::Copied {
            shapes: true,
            text: false,
        });
        rig.app.on_paste_press(&ctx, copied);
        rig.app.on_paste_press(&ctx, copied);
        let asked: Vec<Job> = rig.jobs.try_iter().collect();
        let mut asked = asked
            .into_iter()
            .filter(|job| job.request == Request::GetCopied);
        let job = asked.next().expect("the copied shapes are asked for");
        assert!(asked.next().is_none(), "two presses, one question");
        let result = Ok(Response::Copied {
            shapes: vec![hatch_manager_protocol::CopiedShape::Arc {
                center: [0.0, 0.0],
                radius: 10.0,
                start: 0.0,
                end: std::f64::consts::TAU,
            }],
            left_out: vec![hatch_manager_protocol::LeftOut {
                kind: "text".into(),
                count: 1,
            }],
        });
        let reply = Reply {
            ticket: job.ticket,
            result,
            prepared: vec![],
        };
        rig.replies.send(reply).unwrap();
    }

    fn another_drawing(rig: &Rig) -> DrawingInfo {
        DrawingInfo {
            drawing_id: "doc-2".into(),
            drawing_name: "B.dwg".into(),
            unit: DrawingUnit::Millimeters,
            raw_mm_per_unit: Some(1.0),
            ..rig.app.drawing.clone().unwrap()
        }
    }

    #[test]
    fn pasted_shapes_land_where_you_click_and_stay_when_the_drawing_changes() {
        let mut rig = Rig::new();
        assert!(!has_unsaved_changes(&rig.ctx));
        paste_circle(&mut rig);
        rig.frame(vec![]);
        let said = rig.frame(vec![]);
        assert!(notice_in(&said, "text (1)"), "{said:?}");
        assert!(!has_unsaved_changes(&rig.ctx), "it hangs on the pointer");
        rig.click_at(egui::pos2(800.0, 350.0));
        rig.frame(vec![]);
        assert!(has_unsaved_changes(&rig.ctx));

        let info = another_drawing(&rig);
        active(&mut rig, Some(info));
        rig.answer_library();
        let said = rig.frame(vec![]);
        assert!(notice_in(&said, DRAFT_KEPT_NOTICE), "{said:?}");
        assert!(has_unsaved_changes(&rig.ctx));
        // The last drawing closes.
        active(&mut rig, None);
        rig.frame(vec![]);
        rig.frame(vec![]);
        assert!(has_unsaved_changes(&rig.ctx));
    }

    #[test]
    fn shapes_paste_right_after_new_while_the_name_box_is_open() {
        // Without a paste, the same click changes nothing. So the change is the shape.
        for pasted in [false, true] {
            let mut rig = Rig::new();
            rig.click("New");
            for _ in 0..3 {
                rig.frame(vec![]);
            }
            assert!(rename_is_open(&rig) && rig.ctx.text_edit_focused());
            if pasted {
                paste_circle(&mut rig);
                rig.frame(vec![]);
                let said = rig.frame(vec![]);
                assert!(notice_in(&said, "Got the shapes"), "{said:?}");
            }
            assert!(rename_is_open(&rig), "the name can still be typed");
            assert!(!has_unsaved_changes(&rig.ctx), "it hangs on the pointer");
            rig.click_at(egui::pos2(800.0, 350.0));
            rig.frame(vec![]);
            assert!(!rename_is_open(&rig));
            assert_eq!(has_unsaved_changes(&rig.ctx), pasted);
        }
    }

    #[test]
    fn copied_text_goes_into_the_name_box_and_leaves_the_tile_alone() {
        let mut rig = Rig::new();
        rig.click("New");
        for _ in 0..3 {
            rig.frame(vec![]);
        }
        while rig.jobs.try_recv().is_ok() {}
        let ctx = rig.ctx.clone();
        let text = paste::Copied {
            shapes: false,
            text: true,
        };
        rig.app.on_paste_press(&ctx, Some(text));
        rig.frame(vec![egui::Event::Paste("OAK".into())]);
        assert!(rig.jobs.try_recv().is_err(), "AutoCAD is not asked");
        press(&mut rig, egui::Key::Enter);
        let said = rig.frame(vec![]);
        assert!(!rename_is_open(&rig));
        assert!(said.iter().any(|(text, _)| text == "OAK"), "{said:?}");
    }

    #[test]
    fn a_minimized_window_with_unsaved_work_does_not_just_close() {
        let mut rig = Rig::new();
        let close = |rig: &Rig| {
            let mut input = egui::RawInput::default();
            let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            viewport.minimized = Some(true);
            viewport.events.push(egui::ViewportEvent::Close);
            let out = rig.ctx.run_logic(&input, |ctx| rig.app.guard_close(ctx));
            out.viewport_commands
                .get(&egui::ViewportId::ROOT)
                .cloned()
                .unwrap_or_default()
        };
        assert!(close(&rig).is_empty());
        paste_circle(&mut rig);
        rig.frame(vec![]);
        rig.click_at(egui::pos2(800.0, 350.0));
        rig.frame(vec![]);
        assert!(has_unsaved_changes(&rig.ctx));
        let told = close(&rig);
        assert!(told.contains(&egui::ViewportCommand::CancelClose));
        assert!(told.contains(&egui::ViewportCommand::Minimized(false)));
    }

    #[test]
    fn a_late_paste_does_not_land_in_a_newer_pattern() {
        let mut rig = Rig::new();
        paste_circle(&mut rig);
        let ctx = rig.ctx.clone();
        rig.app.show(&ctx, blank_request());
        rig.frame(vec![]);
        let said = rig.frame(vec![]);
        assert!(notice_in(&said, "another pattern opened"), "{said:?}");
        rig.click_at(egui::pos2(800.0, 350.0));
        rig.frame(vec![]);
        assert!(!has_unsaved_changes(&rig.ctx));
    }

    #[test]
    fn nothing_is_pasted_into_a_pattern_to_look_at() {
        let mut rig = Rig::new();
        rig.click("BRICK");
        let ctx = rig.ctx.clone();
        while rig.jobs.try_recv().is_ok() {}
        rig.app.paste(&ctx);
        assert!(rig.jobs.try_recv().is_err());
        let said = rig.frame(vec![]);
        assert!(notice_in(&said, "only to look at"), "{said:?}");
    }

    #[test]
    fn a_window_that_is_used_again_reads_the_drawing_again() {
        let mut rig = Rig::new();
        while rig.jobs.try_recv().is_ok() {}
        let ctx = rig.ctx.clone();
        let mut use_window = |focused| {
            let input = egui::RawInput {
                focused,
                ..Default::default()
            };
            let app = &mut rig.app;
            let mut out = ctx.run_ui(input, |ui| app.look_again(ui.ctx()));
            out.textures_delta.clear();
        };
        use_window(true);
        use_window(false);
        use_window(true);
        use_window(false);
        use_window(true);
        let listings = rig
            .jobs
            .try_iter()
            .filter(|job| matches!(job.ticket, Ticket::Listing { quiet: true, .. }));
        assert_eq!(listings.count(), 1, "the second waits for the first");
    }

    fn save_and_wait(rig: &mut Rig) {
        rig.click(SAVE_COPY);
        assert_eq!(rig.answer_copies().len(), 1);
        for _ in 0..4 {
            rig.frame(vec![]);
            rig.answer_library();
        }
        rig.frame(vec![]);
    }

    fn notice_in(texts: &[(String, egui::Pos2)], part: &str) -> bool {
        texts.iter().any(|(text, _)| text.contains(part))
    }

    /// The window is told that no drawing is open, or which one is.
    fn active(rig: &mut Rig, info: Option<DrawingInfo>) {
        let ctx = rig.ctx.clone();
        rig.app.on_active(&ctx, Ok(Response::ActiveDrawing(info)));
    }

    #[test]
    fn a_damaged_library_is_mentioned_once_a_drawing_is_shown() {
        let mut rig = Rig::new();
        let info = rig.app.drawing.clone();
        active(&mut rig, None);
        let (tx, rx) = channel();
        tx.send(Err("broken".to_owned())).unwrap();
        rig.app.shipped_replies = rx;
        rig.frame(vec![]);
        active(&mut rig, info);
        rig.frame(vec![]);
        let said = rig.frame(vec![]);
        assert!(
            notice_in(&said, "library could not be read. broken"),
            "{said:?}"
        );
    }

    #[test]
    fn the_library_can_be_looked_at_with_no_drawing_open() {
        let mut rig = looking_in_the_library("BRICK-MOD-RUN", "Modular Brick, Running");
        active(&mut rig, None);
        rig.frame(vec![]);
        rig.click("Search all patterns");
        rig.frame(vec![egui::Event::Text("BRICK-MOD-RUN".to_owned())]);
        rig.click("Modular Brick, Running");
        let shown = library_view::looking_at_in(&rig.ctx);
        assert!(shown.is_some());
        // The next answer, a few seconds later, is the same.
        active(&mut rig, None);
        rig.frame(vec![]);
        assert_eq!(library_view::looking_at_in(&rig.ctx), shown);
    }

    #[test]
    fn the_library_stays_when_the_drawings_list_arrives() {
        let mut rig = looking_in_the_library("BRICK-MOD-RUN", "Modular Brick, Running");
        let listing = Response::DrawingPatterns {
            drawing_id: "doc-1".into(),
            patterns: vec![],
            gradients_skipped: 0,
        };
        let ctx = rig.ctx.clone();
        rig.app.on_listing(&ctx, "doc-1", false, Ok(listing));
        assert!(has_built_in(&rig));
    }

    #[test]
    fn a_copy_says_what_became_of_it_in_another_drawing_too() {
        for (failed, said) in [(true, "was not saved"), (false, "is in My Patterns")] {
            let mut rig = looking_in_the_library("BRICK-MOD-RUN", "Modular Brick, Running");
            rig.click(SAVE_COPY);
            let copy = rig.app.copying.clone().unwrap();
            let mut info = rig.app.drawing.clone().unwrap();
            info.drawing_id = "doc-2".into();
            active(&mut rig, Some(info));
            let result = match failed {
                true => Ok(Response::Error("Another drawing is active.".to_owned())),
                false => Ok(Response::Imported {
                    saved: vec![copy.name.clone()],
                    refused: vec![],
                }),
            };
            let ctx = rig.ctx.clone();
            rig.app.on_copy_saved(&ctx, "doc-1", copy, result);
            rig.frame(vec![]);
            let texts = rig.frame(vec![]);
            assert!(notice_in(&texts, said), "{said}: {texts:?}");
        }
    }

    #[test]
    fn a_saved_library_copy_takes_the_place_of_the_library() {
        let mut rig = looking_in_the_library("BRICK-MOD-RUN", "Modular Brick, Running");
        save_and_wait(&mut rig);
        assert_eq!(rig.editing(), Some("BRICK-MOD-RUN-copy"));
        assert!(library_view::looking_at_in(&rig.ctx).is_none());
    }

    #[test]
    fn a_copy_that_cannot_be_edited_says_so_and_leaves_the_library_open() {
        let mut rig = looking_in_the_library("HAND-CONTOURS", "Contours");
        save_and_wait(&mut rig);
        assert_ne!(rig.editing(), Some("HAND-CONTOURS-copy"));
        assert!(library_view::looking_at_in(&rig.ctx).is_some());
        assert!(rig.app.catalog.find("HAND-CONTOURS-copy").is_some());
        let said = rig.frame(vec![]);
        assert!(
            said.iter()
                .any(|(text, _)| text.contains("cannot be edited here")),
            "{said:?}"
        );
    }

    #[test]
    fn a_copy_never_opens_once_its_original_is_left() {
        // Left at each step: before it is saved, and before it is listed.
        for step in 0..2 {
            let mut rig = Rig::new();
            rig.click("BRICK");
            rig.click(SAVE_COPY);
            let leave = |rig: &mut Rig| {
                // Back to a pattern of one's own.
                rig.click("PLANK");
                assert!(!rig.looking());
            };
            if step == 0 {
                leave(&mut rig);
            }
            rig.answer_copies();
            rig.frame(vec![]);
            if step == 1 {
                leave(&mut rig);
            }
            for _ in 0..4 {
                rig.answer_library();
                rig.frame(vec![]);
            }
            assert_eq!(rig.editing(), Some("PLANK"), "left at step {step}");
            // Looking at the original again does not bring it back.
            rig.click("BRICK");
            for _ in 0..3 {
                rig.app.request_library();
                rig.answer_library();
                rig.frame(vec![]);
            }
            assert!(rig.looking(), "left at step {step}");
            assert_eq!(rig.app.copying, None);
            assert!(rig.app.catalog.find("BRICK-copy").is_some(), "it is saved");
        }
    }

    #[test]
    fn a_copy_on_its_way_never_takes_the_place_of_a_drawing_gone_back_to() {
        const UNSAVED: &str = "Unsaved changes: press Apply to save";
        for step in 0..2 {
            let mut rig = Rig::new();
            rig.click("PLANK");
            rig.answer_library();
            for _ in 0..3 {
                rig.frame(vec![]);
            }
            assert_eq!(rig.editing(), Some("PLANK"));
            rig.click("BRICK");
            rig.click(SAVE_COPY);
            // Back to PLANK, which the editor never left, and draw a line.
            let go_back = |rig: &mut Rig| {
                rig.click("PLANK");
                assert!(!rig.looking());
                rig.click("line");
                for x in [700.0, 800.0] {
                    rig.click_at(egui::pos2(x, 400.0));
                }
            };
            if step == 0 {
                go_back(&mut rig);
            }
            rig.answer_copies();
            rig.frame(vec![]);
            if step == 1 {
                go_back(&mut rig);
            }
            for _ in 0..4 {
                rig.answer_library();
                rig.frame(vec![]);
            }
            assert_eq!(rig.editing(), Some("PLANK"), "back at step {step}");
            // Also when the original is looked at again meanwhile.
            rig.click("BRICK");
            for _ in 0..4 {
                rig.app.request_library();
                rig.answer_library();
                rig.frame(vec![]);
            }
            rig.click("PLANK");
            let shown = rig.frame(vec![]);
            assert!(
                shown.iter().any(|(t, _)| t == UNSAVED),
                "step {step}: {shown:?}"
            );
        }
    }

    #[test]
    fn nothing_can_be_drawn_while_a_pattern_is_on_its_way_to_the_editor() {
        let mut rig = Rig::new();
        rig.click("line");
        rig.click("PLANK");
        rig.frame(vec![]);
        assert!(rig.app.awaiting_open.is_some(), "its tile is searched for");
        for x in [700.0, 800.0] {
            rig.click_at(egui::pos2(x, 400.0));
        }
        rig.click("BRICK");
        assert!(!rig.looking(), "nor can anything else be picked");
        let status = |rig: &mut Rig| {
            rig.frame(vec![])
                .iter()
                .any(|(t, _)| t.starts_with("Unsaved"))
        };
        assert!(!status(&mut rig));
        // Should the answer never come, the window does not stay shut.
        let (ctx, waiting) = (rig.ctx.clone(), rig.app.awaiting_open.clone());
        rig.app.give_up_waiting(&ctx, WAIT_LIMIT);
        assert_eq!(rig.app.awaiting_open, waiting, "not yet");
        rig.app.give_up_waiting(&ctx, Duration::ZERO);
        assert_eq!(rig.app.awaiting_open, None);
        rig.app.awaiting_open = waiting;
        rig.answer_library();
        rig.frame(vec![]);
        assert_eq!(rig.editing(), Some("PLANK"));
        // And then it works again.
        rig.click("line");
        for x in [700.0, 800.0] {
            rig.click_at(egui::pos2(x, 400.0));
        }
        assert!(status(&mut rig));
    }

    #[test]
    fn a_new_pattern_cannot_take_a_name_that_only_the_drawing_has() {
        let mut rig = Rig::new();
        while rig.jobs.try_recv().is_ok() {}
        // Draw something, name it BRICK, and press Apply.
        rig.click("line");
        for x in [700.0, 800.0] {
            rig.click_at(egui::pos2(x, 400.0));
        }
        let session = |ctx: &egui::Context| {
            ctx.data(|d| {
                d.get_temp::<(String, spatial_hatch_kit::ui::editor::PatternEditorState)>(
                    egui::Id::unique("hatch_kit_pattern_editor_session"),
                )
            })
            .unwrap()
        };
        let (open, mut state) = session(&rig.ctx);
        state.name = "BRICK".into();
        rig.ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("hatch_kit_pattern_editor_session"),
                (open, state),
            )
        });
        rig.click("Apply");
        assert!(
            rig.jobs
                .try_iter()
                .all(|job| !matches!(job.ticket, Ticket::Apply(_)))
        );
        let shown = rig.frame(vec![]);
        assert!(
            shown
                .iter()
                .any(|(t, _)| t.contains("already has a pattern called BRICK")),
            "{shown:?}"
        );
    }

    #[test]
    fn a_copy_that_was_not_saved_says_why() {
        let answer = |saved: &[&str], refused: &[&str]| {
            Ok(Response::Imported {
                saved: saved.iter().map(|name| (*name).to_owned()).collect(),
                refused: refused
                    .iter()
                    .map(|reason| Refused {
                        name: "BRICK-copy".into(),
                        reason: (*reason).to_owned(),
                    })
                    .collect(),
            })
        };
        assert_eq!(copy_failure(answer(&["BRICK-copy"], &[])), None);
        let why = |result| copy_failure(result).unwrap();
        assert_eq!(
            why(answer(&[], &["The disk is full."])),
            "The disk is full."
        );
        assert_eq!(why(answer(&[], &[])), UNEXPECTED_REPLY);
        assert_eq!(why(Err("No answer.".into())), "No answer.");
        assert_eq!(why(Ok(Response::Error("Busy.".into()))), "Busy.");
        assert_eq!(why(Ok(Response::Library(vec![]))), UNEXPECTED_REPLY);
    }

    #[test]
    fn the_hatch_angles_choice_is_kept_between_runs() {
        use eframe::Storage;
        assert_eq!(kept_hatch_angles(None), None);
        let mut kept = Kept::default();
        assert_eq!(kept_hatch_angles(Some(&kept)), None, "the first run");
        for mode in [
            HatchAngles::Off,
            HatchAngles::WhileDrawing,
            HatchAngles::AfterDrawing,
        ] {
            kept.set_string(HATCH_ANGLES_KEY, hatch_angles_word(mode).to_owned());
            assert_eq!(kept_hatch_angles(Some(&kept)), Some(mode));
        }
        kept.set_string(HATCH_ANGLES_KEY, "something newer".to_owned());
        assert_eq!(kept_hatch_angles(Some(&kept)), None);
    }

    #[test]
    fn a_slow_or_slipping_click_still_counts() {
        let plain = egui::Context::default();
        assert!(!click_counts(&plain, 2.0, 0.0), "egui alone drops it");
        for (held, slip) in [(0.1, 0.0), (2.0, 0.0), (0.1, 9.0), (2.0, 9.0)] {
            let ctx = egui::Context::default();
            accept_slow_clicks(&ctx);
            assert!(
                click_counts(&ctx, held, slip),
                "held {held}, slipped {slip}"
            );
        }
        let ctx = egui::Context::default();
        accept_slow_clicks(&ctx);
        assert!(!click_counts(&ctx, 0.1, 30.0), "a drag is not a click");
    }

    #[test]
    fn the_data_folder_is_used_only_when_it_is_named() {
        let flags = |flag: &str| vec!["--other".to_owned(), flag.to_owned()];
        assert_eq!(
            data_folder(&flags(r"--data-folder=D:\Test Folder\window")),
            Some(PathBuf::from(r"D:\Test Folder\window"))
        );
        assert_eq!(data_folder(&flags("--data-folder=")), None);
        assert_eq!(data_folder(&flags("--data")), None);
    }

    /// F2 on the open pattern, a name, and Enter. What the plug-in was asked, and whether the
    /// name field is still open.
    fn f2(rig: &mut Rig, name: &str, answer: Result<Response, String>) -> (Vec<Request>, bool) {
        let asked = std::rc::Rc::new(RefCell::new(Vec::new()));
        let seen = asked.clone();
        rig.app.ask_and_wait = Box::new(move |request| {
            seen.borrow_mut().push(request);
            answer.clone()
        });
        rig.frame(vec![egui::Event::PointerMoved(egui::pos2(60.0, 200.0))]);
        press(rig, egui::Key::F2);
        rig.frame(vec![egui::Event::Text(name.into())]);
        press(rig, egui::Key::Enter);
        let open = spatial_ui_kit::style_list::rename_is_open(
            &rig.ctx,
            // The kit's own name for its list.
            "hatch_pattern_list",
        );
        let asked = asked.borrow().clone();
        (asked, open)
    }

    fn press(rig: &mut Rig, key: egui::Key) {
        for pressed in [true, false] {
            rig.frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            }]);
        }
    }

    fn open_plank(rig: &mut Rig) {
        let plank = HatchEditorRequest {
            editing: Some("PLANK".into()),
            ..blank_request()
        };
        rig.app.on_open(&rig.ctx.clone(), plank);
        rig.answer_library();
        for _ in 0..3 {
            rig.frame(vec![]);
        }
        assert!(rig.app.draft_source.is_showing("PLANK"));
    }

    #[test]
    fn a_right_click_asks_for_the_windows_menu() {
        let mut rig = Rig::new();
        open_plank(&mut rig);
        let all = rig.frame(vec![]);
        let at = all
            .iter()
            .find(|(text, at)| text == "PLANK" && at.x < 300.0);
        let at = at.unwrap_or_else(|| panic!("no PLANK in {all:?}")).1;
        rig.frame(vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            rig.frame(vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Default::default(),
            }]);
        }
        let menu = rig.app.menu.take().expect("a menu to show");
        assert_eq!(menu.row, "PLANK");
        assert!((menu.position - at).length() < 1.0);
        let rename = spatial_hatch_kit::ui::MenuAction::Rename;
        assert!(reply_to_pattern_menu(&rig.ctx, menu.id(), Some(rename)));
        rig.frame(vec![]);
        assert!(rename_is_open(&rig));
    }

    fn rename_is_open(rig: &Rig) -> bool {
        // The kit's own name for its list.
        spatial_ui_kit::style_list::rename_is_open(&rig.ctx, "hatch_pattern_list")
    }

    #[test]
    fn f2_renames_a_saved_pattern_and_the_editor_follows() {
        let mut rig = Rig::new();
        open_plank(&mut rig);
        let new_file = "*OAK\n0,0,0,0,6\n";
        let renamed = Response::Renamed {
            name: "OAK".into(),
            library_text: new_file.into(),
            backup: "PLANK_1.pat".into(),
        };
        let (asked, open) = f2(&mut rig, "OAK", Ok(renamed));
        assert_eq!(
            asked,
            [Request::RenamePattern {
                drawing_id: "doc-1".into(),
                name: "PLANK".into(),
                new_name: "OAK".into(),
                expected_library_text: "*PLANK\n0,0,0,0,6\n".into(),
            }]
        );
        assert!(!open);
        // At once, and after the library is read again.
        for _ in 0..2 {
            assert_eq!(rig.app.saved.len(), 1);
            assert_eq!(rig.app.saved[0].name, "OAK");
            assert_eq!(rig.app.saved[0].text, new_file);
            assert_eq!(rig.editing(), Some("OAK"));
            assert!(rig.app.draft_source.is_showing("OAK"));
            rig.files = vec![("OAK".into(), new_file.into())];
            rig.answer_library();
            rig.frame(vec![]);
        }
    }

    #[test]
    fn a_refused_name_stays_open_for_another_try() {
        let mut rig = Rig::new();
        open_plank(&mut rig);
        // No name in AutoCAD, so it is not asked.
        let (asked, open) = f2(&mut rig, "two words", Err("not asked".into()));
        assert_eq!((asked.len(), open), (0, true));
        press(&mut rig, egui::Key::Escape);
        let (asked, open) = f2(&mut rig, "ANSI31", Ok(Response::Error("built-in".into())));
        assert_eq!((asked.len(), open), (1, true));
        let texts = rig.frame(vec![]);
        assert!(texts.iter().any(|(text, _)| text.contains("built-in")));
        assert_eq!(rig.app.saved[0].name, "PLANK");
        assert_eq!(rig.editing(), Some("PLANK"));
    }

    #[test]
    fn a_renamed_pattern_of_our_own_is_still_our_own() {
        let mut guard = LibraryGuard::default();
        guard.note_applied("doc-1", "PLANK", "*PLANK, a\n0,0,0,0,6\n");
        guard.on_renamed("plank", "OAK", "*OAK, a\r\n0,0,0,0,6\r\n");
        let text = "*OAK, a\r\n0,0,0,0,6\r\n".to_owned();
        assert_eq!(
            guard.on_name_taken("doc-1", "OAK", text.clone(), false),
            ClashStep::Replace(text.clone())
        );
        // Another pattern's file is not.
        guard.note_applied("doc-1", "PLANK", "*PLANK\n0,0,0,0,9\n");
        guard.on_renamed("PLANK", "ELM", "*ELM\n0,0,0,0,6\n");
        assert!(matches!(
            guard.on_name_taken("doc-1", "ELM", "*ELM\n0,0,0,0,6\n".into(), false),
            ClashStep::Ask(_)
        ));
    }
}
