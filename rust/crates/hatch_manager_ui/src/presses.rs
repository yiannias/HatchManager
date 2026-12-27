//! A list of every mouse press the window receives, for a test build on another computer.
//!
//! Only a window started with `--data-folder` writes it, as `presses.txt` in that folder.
//! It holds times, spots, and focus, and nothing that was typed.

use std::fs::File;
use std::io::Write;
use std::path::Path;

/// The open list, or nothing when it is off or could not be made.
#[derive(Default)]
pub struct PressLog {
    file: Option<File>,
}

impl PressLog {
    /// Adds to the list in `folder`, so an earlier window's presses stay. A list that cannot
    /// be made never stops the window.
    pub fn new(folder: Option<&Path>) -> Self {
        let mut file = folder.and_then(|folder| {
            let path = folder.join("presses.txt");
            File::options().create(true).append(true).open(path).ok()
        });
        if let Some(file) = &mut file {
            let _ = writeln!(file, "--- window started ---");
        }
        Self { file }
    }

    /// Writes what one frame received, before the window handles it.
    pub fn note(&mut self, input: &egui::RawInput) {
        let Some(file) = &mut self.file else {
            return;
        };
        for line in lines(input) {
            // A full disk loses the list, not the drawing.
            let _ = writeln!(file, "{line}");
        }
    }
}

/// One line for each press, release, focus change, and time the mouse left the window.
fn lines(input: &egui::RawInput) -> Vec<String> {
    let time = input.time.unwrap_or_default();
    let focus = if input.focused {
        "focused"
    } else {
        "not focused"
    };
    input
        .events
        .iter()
        .filter_map(|event| {
            let what = match event {
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } => {
                    let way = if *pressed { "down" } else { "up" };
                    format!("{button:?} {way} at {:.0},{:.0}", pos.x, pos.y)
                }
                egui::Event::PointerGone => "mouse left the window".to_owned(),
                egui::Event::WindowFocused(true) => "window got the focus".to_owned(),
                egui::Event::WindowFocused(false) => "window lost the focus".to_owned(),
                _ => return None,
            };
            Some(format!("{time:.3} s, {focus}: {what}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_are_listed_and_typing_is_not() {
        let press = |pressed| egui::Event::PointerButton {
            pos: egui::pos2(897.4, 429.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let input = egui::RawInput {
            time: Some(12.5),
            focused: true,
            events: vec![
                egui::Event::PointerMoved(egui::pos2(1.0, 1.0)),
                press(true),
                egui::Event::Text("secret".into()),
                press(false),
                egui::Event::PointerGone,
            ],
            ..Default::default()
        };
        assert_eq!(
            lines(&input),
            [
                "12.500 s, focused: Primary down at 897,429",
                "12.500 s, focused: Primary up at 897,429",
                "12.500 s, focused: mouse left the window",
            ]
        );
    }

    #[test]
    fn a_second_window_keeps_the_first_ones_presses() {
        let folder = std::env::temp_dir().join(format!("hatch-presses-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for _ in 0..2 {
            PressLog::new(Some(&folder)).note(&egui::RawInput {
                events: vec![egui::Event::PointerGone],
                ..Default::default()
            });
        }
        let text = std::fs::read_to_string(folder.join("presses.txt")).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(text.matches("window started").count(), 2);
        assert_eq!(text.matches("mouse left").count(), 2);
    }

    #[test]
    fn without_a_folder_nothing_is_written() {
        assert!(PressLog::new(None).file.is_none());
    }
}
