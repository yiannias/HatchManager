//! Ctrl+V with shapes that were copied in AutoCAD.
//!
//! winit keeps Ctrl+V for itself and passes on text and pictures, and what AutoCAD copies is
//! neither. So a hook here sees the key first. AutoCAD's side then reads
//! the shapes, and the kit hangs them on the pointer. SVG text goes through the kit alone.
//!
//! AutoCAD offers a picture of the shapes too, and draws it only when asked. winit would ask, and
//! the window would wait for a busy AutoCAD. So winit does not get that press.

use hatch_manager_protocol::{CopiedShape, LeftOut};
use spatial_hatch_kit::model::Coordinate;
use spatial_hatch_kit::model::editor::TileElement;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use winit::platform::windows::EventLoopBuilderExtWindows;

const WM_KEYDOWN: u32 = 0x100;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_ALT: i32 = 0x12;
const VK_INSERT: usize = 0x2D;
const V: usize = 0x56;
/// Set in a key message when the key was down already.
const REPEATED: isize = 1 << 30;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetKeyState(key: i32) -> i16;
    fn OpenClipboard(window: isize) -> i32;
    fn CloseClipboard() -> i32;
    fn EnumClipboardFormats(format: u32) -> u32;
    fn GetClipboardFormatNameW(format: u32, name: *mut u16, length: i32) -> i32;
}

/// A press to paste, with what was on the clipboard. `None` when another program kept using it.
type Pressed = Option<Copied>;

static PRESSED: Mutex<Option<Pressed>> = Mutex::new(None);
/// The window with the tile. The guide's window has none.
static MAIN: OnceLock<(isize, egui::Context)> = OnceLock::new();
/// Whether the press that a held key repeats was kept from winit.
static KEPT: AtomicBool = AtomicBool::new(false);

/// Names the window with the tile. Only the first call does something.
pub fn watch(window: isize, ctx: &egui::Context) {
    MAIN.get_or_init(|| (window, ctx.clone()));
}

/// Looks at the keys of every window here before winit gets them.
pub fn hook(events: &mut eframe::EventLoopBuilder<eframe::UserEvent>) {
    events.with_msg_hook(|message| {
        // SAFETY: winit gives the message that it just got from Windows.
        keep(unsafe { &*message.cast::<Message>() })
    });
}

/// The start of Windows' MSG, as far as it is read here.
#[repr(C)]
struct Message {
    window: isize,
    kind: u32,
    key: usize,
    details: isize,
}

/// Whether to keep this message from winit. Also notes a press to paste into the tile.
fn keep(message: &Message) -> bool {
    let key = message.key;
    if message.kind != WM_KEYDOWN || (key != V && key != VK_INSERT) {
        return false;
    }
    // SAFETY: GetKeyState takes any key, and only reads.
    let down = |key| unsafe { GetKeyState(key) } < 0;
    let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_ALT));
    if !winit_pastes(key, ctrl, shift, alt) {
        return false;
    }
    let (kept, pressed) = look(&KEPT, message.details & REPEATED != 0, copied);
    if let Some(copied) = pressed
        && let Some((window, ctx)) = MAIN.get()
        && *window == message.window
        && is_paste(key, ctrl, alt)
    {
        *PRESSED.lock().unwrap_or_else(PoisonError::into_inner) = Some(copied);
        ctx.request_repaint();
    }
    kept
}

/// Whether to keep a press from winit, and what was copied. A held key gets the answer of its first
/// press, and is no press of its own.
fn look(
    kept: &AtomicBool,
    held: bool,
    copied: impl FnOnce() -> Pressed,
) -> (bool, Option<Pressed>) {
    if held {
        return (kept.load(Ordering::Relaxed), None);
    }
    let copied = copied();
    let keep = is_kept(copied);
    kept.store(keep, Ordering::Relaxed);
    (keep, Some(copied))
}

/// The keys that make winit read the clipboard.
fn winit_pastes(key: usize, ctrl: bool, shift: bool, alt: bool) -> bool {
    match key {
        V => ctrl && !shift && !alt,
        VK_INSERT => shift,
        _ => false,
    }
}

/// Which of those keys are a paste here.
fn is_paste(key: usize, ctrl: bool, alt: bool) -> bool {
    !alt && (key == V || !ctrl)
}

/// winit gets a press only when it is known that there is more than shapes to read.
fn is_kept(copied: Pressed) -> bool {
    copied.is_none_or(|copied| copied.shapes && !copied.text)
}

/// The last press to paste since the last call.
pub fn take_press() -> Option<Pressed> {
    PRESSED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

pub const CLIPBOARD_BUSY: &str =
    "Another program is using the clipboard. If nothing was pasted, press Ctrl+V again.";

const CF_TEXT: u32 = 1;
const CF_UNICODETEXT: u32 = 13;

/// What is on the clipboard, as far as a paste needs to know.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Copied {
    /// Shapes from AutoCAD, or AutoCAD LT.
    pub shapes: bool,
    pub text: bool,
}

/// What a press to paste does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Shapes,
    /// Another program kept using the clipboard.
    Busy,
    /// Nothing here: a text box or the kit has it.
    Leave,
}

/// A text box, such as the name box after New, pastes text for itself. It cannot use shapes, so
/// those go to the tile from there too.
pub fn answer(copied: Option<Copied>, in_text_box: bool) -> Press {
    match copied {
        Some(copied) if copied.shapes && !(in_text_box && copied.text) => Press::Shapes,
        Some(_) => Press::Leave,
        None => Press::Busy,
    }
}

/// Looks at the clipboard. `None` when another program kept using it.
fn copied() -> Option<Copied> {
    // SAFETY: the clipboard is closed again whatever is found, and `name` is as long as is said.
    unsafe {
        let opened = (0..6).any(|tried| {
            if tried > 0 {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            OpenClipboard(0) != 0
        });
        if !opened {
            return None;
        }
        let mut format = 0;
        let mut found = Copied::default();
        loop {
            format = EnumClipboardFormats(format);
            if format == 0 {
                break;
            }
            let mut name = [0u16; 64];
            let length = GetClipboardFormatNameW(format, name.as_mut_ptr(), name.len() as i32);
            let name = String::from_utf16_lossy(&name[..length.max(0) as usize]);
            found.shapes |= is_autocad_format(&name);
            found.text |= matches!(format, CF_TEXT | CF_UNICODETEXT);
        }
        CloseClipboard();
        Some(found)
    }
}

/// As `CopiedFile.FormatsIn` in ClipboardFormat.cs.
fn is_autocad_format(name: &str) -> bool {
    ["AutoCAD.r", "AutoCAD-LT"]
        .iter()
        .any(|start| name.starts_with(start))
}

/// The shapes as the kit has them. Both are in millimetres, with Y up.
pub fn elements(shapes: Vec<CopiedShape>) -> Vec<TileElement> {
    let at = |[x, y]: [f64; 2]| Coordinate::new(x, y);
    shapes
        .into_iter()
        .map(|shape| match shape {
            CopiedShape::Line { from, to } => TileElement::Line {
                p0: at(from),
                p1: at(to),
            },
            CopiedShape::Arc {
                center,
                radius,
                start,
                end,
            } => TileElement::Arc {
                center: at(center),
                radius,
                start_angle: start,
                end_angle: end,
            },
            CopiedShape::Curve { control } => TileElement::Spline {
                control: control.map(at),
            },
            CopiedShape::Point { at: spot } => TileElement::Point { at: at(spot) },
        })
        .collect()
}

pub const WAITING: &str = "Getting the shapes from AutoCAD...";

/// What to say after a paste. An error when there was nothing a tile can hold.
/// The editor says when to click, because it may ask about the size first.
pub fn notice(any: bool, left_out: &[LeftOut]) -> Result<String, String> {
    let list: Vec<String> = left_out
        .iter()
        .map(|left| format!("{} ({})", left.kind, left.count))
        .collect();
    let list = list.join(", ");
    match (any, list.is_empty()) {
        (true, true) => Ok("Got the shapes from AutoCAD.".to_owned()),
        (true, false) => Ok(format!(
            "Got the shapes from AutoCAD. Left out, because a tile cannot hold it: {list}."
        )),
        (false, true) => Err("There was nothing to paste.".to_owned()),
        (false, false) => Err(format!(
            "Nothing was pasted. A tile cannot hold what was copied: {list}."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paste_keys_are_known() {
        // Ctrl, Shift, Alt.
        let reads = |key, [ctrl, shift, alt]: [bool; 3]| winit_pastes(key, ctrl, shift, alt);
        assert!(reads(V, [true, false, false]) && is_paste(V, true, false));
        assert!(!reads(V, [false, false, false]), "a plain v");
        assert!(!reads(V, [true, true, false]));
        assert!(!reads(V, [true, false, true]));
        assert!(reads(VK_INSERT, [false, true, false]) && is_paste(VK_INSERT, false, false));
        assert!(!reads(VK_INSERT, [false, false, false]));
        // winit pastes for these too, and we do not.
        assert!(reads(VK_INSERT, [true, true, false]) && !is_paste(VK_INSERT, true, false));
        assert!(reads(VK_INSERT, [false, true, true]) && !is_paste(VK_INSERT, false, true));
        assert!(!reads(0x43, [true, false, false]), "Ctrl+C");
    }

    #[test]
    fn a_held_key_is_kept_as_its_first_press_was() {
        let kept = AtomicBool::new(false);
        let first = |shapes, text| look(&kept, false, || Some(Copied { shapes, text }));
        let held = || look(&kept, true, || panic!("a held key does not look again"));
        assert!(first(true, false).0);
        assert_eq!(held(), (true, None), "no second paste");
        assert!(!first(false, true).0);
        assert_eq!(held(), (false, None));
    }

    #[test]
    fn a_text_box_keeps_text_and_lets_shapes_through() {
        let on = |shapes, text| Some(Copied { shapes, text });
        assert_eq!(answer(on(true, false), true), Press::Shapes);
        assert_eq!(answer(on(true, true), true), Press::Leave);
        assert_eq!(answer(on(false, true), true), Press::Leave);
        assert_eq!(answer(None, true), Press::Busy);
        assert_eq!(answer(on(true, false), false), Press::Shapes);
        assert_eq!(answer(on(true, true), false), Press::Shapes);
        assert_eq!(answer(on(false, true), false), Press::Leave);
        assert_eq!(answer(None, false), Press::Busy);
    }

    #[test]
    fn a_press_with_nothing_but_shapes_is_kept_from_winit() {
        let kept = |shapes, text| is_kept(Some(Copied { shapes, text }));
        assert!(kept(true, false));
        assert!(is_kept(None), "it may be shapes");
        assert!(!kept(true, true));
        assert!(!kept(false, true));
        assert!(!kept(false, false), "a picture, or nothing");
    }

    #[test]
    fn autocad_formats_are_known_by_their_start() {
        for name in ["AutoCAD.r22", "AutoCAD.r25", "AutoCAD-LT22"] {
            assert!(is_autocad_format(name), "{name}");
        }
        for name in ["", "HTML Format", "Embed Source"] {
            assert!(!is_autocad_format(name), "{name}");
        }
    }

    #[test]
    fn what_a_tile_cannot_hold_is_named() {
        let left = |kind: &str, count| LeftOut {
            kind: kind.into(),
            count,
        };
        let some = [left("text", 2), left("hatches", 1)];
        for said in [notice(true, &[]), notice(true, &some)] {
            assert!(said.is_ok_and(|said| !said.contains("Click")));
        }
        assert!(
            matches!(notice(true, &some), Ok(said) if said.ends_with("text (2), hatches (1)."))
        );
        assert!(notice(false, &some).is_err());
        assert!(notice(false, &[]).is_err());
    }
}
