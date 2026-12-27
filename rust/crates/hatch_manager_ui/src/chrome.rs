//! The window's own title bar, in place of Windows', and the program's icon.

use spatial_hatch_kit::ui::editor::has_unsaved_changes;
use spatial_ui_kit::title_bar::{TitleAlign, TitleBar, TitleBarStyle, title_bar_with_help};
use spatial_ui_kit::window_edges::{WindowEdgeStyle, resize_edges};
use std::sync::Arc;

/// 32 by 32 dots of four bytes, the same picture as `ribbon32.png`.
const ICON: &[u8] = include_bytes!("../assets/icon32.rgba");
const SIDE: usize = 32;

/// The title bar's own icons, four bytes a dot: one hatched cell for a screen at 100%, and the
/// bee where there are dots enough for it. `installer/make_assets.py` makes both.
const TITLE_CELL: (&[u8], usize) = (include_bytes!("../assets/title_cell_20.rgba"), 20);
const TITLE_BEE: (&[u8], usize) = (include_bytes!("../assets/title_bee_160.rgba"), 160);
const TITLE_POINTS: f32 = 20.0;

/// The title bar's icon with `side` dots, so that the screen has little or nothing to scale: at
/// some zooms egui rounds its place to one dot less. Each dot is the average of what it covers.
fn title_icon(side: usize) -> egui::ColorImage {
    let (picture, whole) = if side < 24 { TITLE_CELL } else { TITLE_BEE };
    let step = whole as f32 / side as f32;
    // The source dots under dot `of`, and how much of each.
    let under = |of: usize| {
        let (from, to) = (of as f32 * step, (of + 1) as f32 * step);
        (from as usize..whole.min(to.ceil() as usize))
            .map(move |at| (at, to.min(at as f32 + 1.0) - from.max(at as f32)))
    };
    let mut dots = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for x in 0..side {
            // Colors count by how solid they are, so that an edge does not darken.
            let mut sum = [0.0; 4];
            for (row, high) in under(y) {
                for (column, wide) in under(x) {
                    let at = (row * whole + column) * 4;
                    let solid = f32::from(picture[at + 3]) / 255.0 * high * wide;
                    for (total, part) in sum.iter_mut().zip(&picture[at..at + 3]) {
                        *total += f32::from(*part) * solid;
                    }
                    sum[3] += 255.0 * solid;
                }
            }
            dots.extend(sum.map(|total| (total / (step * step)).round() as u8));
        }
    }
    egui::ColorImage::from_rgba_premultiplied([side, side], &dots)
}

/// How much taller the window is than before, so that the drawing area keeps its size.
pub const HEIGHT: f32 = 32.0;

/// The icon for a window's button in the taskbar.
pub fn icon() -> Arc<egui::IconData> {
    Arc::new(egui::IconData {
        rgba: ICON.to_vec(),
        width: SIDE as u32,
        height: SIDE as u32,
    })
}

#[derive(Default)]
pub struct Chrome {
    /// The title bar's icon, and how many dots wide it was made.
    icon: Option<(usize, egui::TextureHandle)>,
    /// Which build this is, made once.
    build: std::cell::OnceCell<String>,
    /// AutoCAD's title bar colors: while it is the window in use, and while it is not.
    pub colors: Option<[[u8; 3]; 2]>,
}

/// The title bar's color, which is always the one AutoCAD's has at that moment: while this
/// window is in use, AutoCAD is not.
fn bar_color(colors: Option<[[u8; 3]; 2]>, in_use: bool) -> Option<egui::Color32> {
    let [r, g, b] = colors?[usize::from(in_use)];
    Some(egui::Color32::from_rgb(r, g, b))
}

/// Text that can be read on `color`, whether the rest of the window is dark or light.
fn readable_on(color: egui::Color32) -> egui::Visuals {
    let mut visuals = if color.intensity() < 0.5 {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let strong = visuals.strong_text_color();
    visuals.widgets.noninteractive.fg_stroke.color = strong.lerp_to_gamma(color, 0.1);
    visuals.weak_text_color = Some(strong.lerp_to_gamma(color, 0.35));
    visuals
}

impl Chrome {
    /// Keeps the top of the window free for the title bar.
    pub fn room(ui: &mut egui::Ui) -> egui::Rect {
        let all = ui.available_rect_before_wrap();
        egui::Panel::top("hatch_manager_title_room")
            .frame(egui::Frame::NONE)
            .exact_size(HEIGHT)
            .show_separator_line(false)
            .show(ui, |_| {});
        egui::Rect::from_min_size(all.min, egui::vec2(all.width(), HEIGHT))
    }

    /// Draws the title bar in `room`. True when the "i" was clicked.
    pub fn title_bar(&mut self, ui: &mut egui::Ui, room: egui::Rect, title: &str) -> bool {
        let ctx = ui.ctx().clone();
        let side = (TITLE_POINTS * ctx.pixels_per_point()).round() as usize;
        let side = side.clamp(1, TITLE_BEE.1);
        // Another screen, or another zoom, needs another size.
        self.icon.take_if(|(made, _)| *made != side);
        let (_, icon) = self.icon.get_or_insert_with(|| {
            let options = egui::TextureOptions::LINEAR;
            let made = ctx.load_texture("hatch_manager_icon", title_icon(side), options);
            (side, made)
        });
        let in_use = ctx.input(|input| input.viewport().focused) != Some(false);
        let color = bar_color(self.colors, in_use);
        let bar = TitleBar {
            id_salt: "hatch_manager",
            style: TitleBarStyle {
                height: HEIGHT,
                icon_size: TITLE_POINTS,
                icon_gap_before: 6.0,
                background: color,
                ..Default::default()
            },
            icon: Some(icon),
            title,
            unsaved: has_unsaved_changes(&ctx),
            secondary: self.build.get_or_init(crate::build_info::line),
            auto_hide: false,
            switches: None,
        };
        let draw = |ui: &mut egui::Ui| {
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(room));
            if let Some(color) = color {
                *ui.visuals_mut() = readable_on(color);
            }
            // Text that can be selected would take the drag that moves the window.
            ui.style_mut().interaction.selectable_labels = false;
            let no_menus = |ui: &mut egui::Ui, _| ui.cursor().left();
            title_bar_with_help(ui, bar, TitleAlign::AfterMenus, no_menus).help_clicked
        };
        // A question covers the whole window. Windows' own title bar would still work, so this
        // one is then drawn above the question.
        if ctx.memory(|memory| memory.top_modal_layer().is_some()) {
            return egui::Area::new(egui::Id::unique("hatch_manager_title_above"))
                .order(egui::Order::Tooltip)
                .fixed_pos(room.min)
                .constrain(false)
                .show(&ctx, draw)
                .inner;
        }
        draw(ui)
    }

    /// The edges that resize the window, and a line around it: Windows draws neither now.
    pub fn edges(&self, ctx: &egui::Context) {
        resize_edges(ctx, &WindowEdgeStyle::sketch_pad());
        if ctx.input(|input| input.viewport().maximized == Some(true)) {
            return;
        }
        let line = ctx.global_style().visuals.widgets.noninteractive.bg_stroke;
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("hatch_manager_border"),
        ))
        .rect_stroke(ctx.content_rect(), 0.0, line, egui::StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 1280.0;

    /// Clicks in the title bar, with or without a question open. Whether help was asked for, and
    /// what the window was told.
    fn click(at: egui::Pos2, question: bool) -> (bool, Vec<egui::ViewportCommand>) {
        drag(at, at, question)
    }

    /// The same, with the pointer moved while the button is down.
    fn drag(at: egui::Pos2, to: egui::Pos2, question: bool) -> (bool, Vec<egui::ViewportCommand>) {
        let ctx = egui::Context::default();
        let mut chrome = Chrome::default();
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let mut helped = false;
        let mut told = Vec::new();
        for events in [
            vec![egui::Event::PointerMoved(at)],
            vec![egui::Event::PointerMoved(at)],
            vec![egui::Event::PointerMoved(at)],
            vec![button(true)],
            vec![egui::Event::PointerMoved(to)],
            vec![button(false)],
        ] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(WIDTH, 792.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let room = Chrome::room(ui);
                egui::CentralPanel::default().show(ui, |_| {});
                if question {
                    let asked = egui::Modal::new(egui::Id::unique("question"))
                        .show(&ctx, |ui| ui.label("Save?"));
                    assert!(!asked.should_close());
                }
                helped |= chrome.title_bar(ui, room, "Hatch Manager");
                chrome.edges(&ctx);
            });
            output.textures_delta.clear();
            for viewport in output.viewport_output.into_values() {
                told.extend(viewport.commands.into_iter().filter(|command| {
                    // egui says this one by itself, in its first frame.
                    !matches!(command, egui::ViewportCommand::SetTheme(_))
                }));
            }
        }
        (helped, told)
    }

    #[test]
    fn the_i_opens_help_and_the_x_closes() {
        for question in [false, true] {
            let (helped, told) = click(egui::pos2(WIDTH - 158.0, 16.0), question);
            assert!(helped && told.is_empty(), "{question} {told:?}");
            let (helped, told) = click(egui::pos2(WIDTH - 22.0, 16.0), question);
            assert!(!helped);
            assert_eq!(told, [egui::ViewportCommand::Close], "{question}");
            // On the name, between, and on the build line.
            for x in [70.0, 500.0, 1000.0] {
                let (_, told) = drag(egui::pos2(x, 16.0), egui::pos2(x + 60.0, 60.0), question);
                assert_eq!(told, [egui::ViewportCommand::StartDrag], "{question} {x}");
            }
        }
    }

    #[test]
    fn the_title_icon_has_nothing_behind_it_at_every_size() {
        for side in [16, 20, 23, 25, 30, 40, 160] {
            let icon = title_icon(side);
            assert_eq!(icon.pixels[0], egui::Color32::TRANSPARENT, "{side}");
            let boldest = icon.pixels.iter().map(egui::Color32::a).max().unwrap();
            assert!(boldest > 240, "{side} {boldest}");
        }
    }

    #[test]
    fn the_title_icon_is_the_drawing_itself_at_100_percent() {
        let drawn = egui::ColorImage::from_rgba_unmultiplied([20, 20], TITLE_CELL.0);
        assert_eq!(title_icon(20).pixels, drawn.pixels);
        assert_eq!(TITLE_BEE.0.len(), TITLE_BEE.1 * TITLE_BEE.1 * 4);
    }

    #[test]
    fn the_bar_has_the_color_autocads_has_at_that_moment() {
        let colors = Some([[0x22, 0x29, 0x33], [0x45, 0x4F, 0x61]]);
        let color = |in_use| bar_color(colors, in_use).unwrap();
        assert_eq!(color(true), egui::Color32::from_rgb(0x45, 0x4F, 0x61));
        assert_eq!(color(false), egui::Color32::from_rgb(0x22, 0x29, 0x33));
        assert_eq!(
            bar_color(None, true),
            None,
            "its own color without AutoCAD's"
        );
    }

    #[test]
    fn text_on_the_bar_stands_out_on_dark_and_light() {
        for gray in [0x22, 0x45, 0xD9, 0xFF] {
            let bar = egui::Color32::from_gray(gray);
            let visuals = readable_on(bar);
            for text in [visuals.text_color(), visuals.weak_text_color()] {
                assert!(
                    (text.intensity() - bar.intensity()).abs() > 0.3,
                    "{gray} {text:?}"
                );
            }
        }
    }

    #[test]
    fn the_edge_resizes_the_window() {
        let (_, told) = click(egui::pos2(1.0, 400.0), false);
        let west = egui::ViewportCommand::BeginResize(egui::ResizeDirection::West);
        assert!(told.contains(&west), "{told:?}");
    }
}
