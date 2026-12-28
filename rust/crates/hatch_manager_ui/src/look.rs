//! Picture-test steps, separated by semicolons in `LOOK`:
//! - `x,y` clicks at a point.
//! - `at:name@x,y` saves a picture with the pointer at a point.
//! - `shot:name` saves a picture with the pointer away.
//! - `drag:x,y>x,y` drags from the first point to the second.
//! - `shift:x,y` shift-clicks at a point.
//! - `right:x,y` right-clicks at a point.
//! - `key:Name` presses an egui key by name.
//! - `type:text` types the text.
//! - `esc` presses Escape.
//! - `undo` and `redo` send the matching keyboard shortcut.
//! - `note:text` and `bad:text` show a list notice or error.
//!
//! `LOOK_SAVED` has names from the library, separated by commas. Then the window shows the whole
//! library, those patterns as saved ones, and the first of them in the editor.

use super::*;
use spatial_hatch_kit::model::Coordinate;
use spatial_hatch_kit::model::editor::TileElement;
use spatial_hatch_kit::ui::library::patterns_below;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug)]
enum Step<'a> {
    Click(egui::Pos2),
    Picture(&'a str, egui::Pos2),
    Shot(&'a str),
    Drag(egui::Pos2, egui::Pos2),
    Shift(egui::Pos2),
    Right(egui::Pos2),
    Key(&'a str),
    Type(&'a str),
    Escape,
    Undo,
    Redo,
    Note(&'a str),
    Bad(&'a str),
}

fn point(text: &str) -> Result<egui::Pos2, String> {
    let (x, y) = text.split_once(',').ok_or("expected x,y")?;
    Ok(egui::pos2(
        x.parse().map_err(|_| "invalid x coordinate")?,
        y.parse().map_err(|_| "invalid y coordinate")?,
    ))
}

fn parse_step(text: &str) -> Result<Step<'_>, String> {
    match text {
        "esc" => Ok(Step::Escape),
        "undo" => Ok(Step::Undo),
        "redo" => Ok(Step::Redo),
        _ if text.starts_with("at:") => {
            let (name, at) = text[3..].split_once('@').ok_or("expected at:name@x,y")?;
            Ok(Step::Picture(name, point(at)?))
        }
        _ if text.starts_with("shot:") => Ok(Step::Shot(&text[5..])),
        _ if text.starts_with("drag:") => {
            let (from, to) = text[5..].split_once('>').ok_or("expected drag:x,y>x,y")?;
            Ok(Step::Drag(point(from)?, point(to)?))
        }
        _ if text.starts_with("shift:") => Ok(Step::Shift(point(&text[6..])?)),
        _ if text.starts_with("right:") => Ok(Step::Right(point(&text[6..])?)),
        _ if text.starts_with("key:") => Ok(Step::Key(&text[4..])),
        _ if text.starts_with("type:") => Ok(Step::Type(&text[5..])),
        _ if text.starts_with("note:") => Ok(Step::Note(&text[5..])),
        _ if text.starts_with("bad:") => Ok(Step::Bad(&text[4..])),
        _ => point(text).map(Step::Click),
    }
}

fn size() -> egui::Vec2 {
    let values = std::env::var("LOOK_SIZE").unwrap_or_else(|_| "1280,792".into());
    point(&values)
        .expect("LOOK_SIZE must be width,height")
        .to_vec2()
}

fn unit() -> DrawingUnit {
    match std::env::var("LOOK_UNIT").as_deref() {
        Ok("inches") => DrawingUnit::Inches,
        _ => DrawingUnit::Millimeters,
    }
}

fn background() -> [u8; 3] {
    let values = std::env::var("LOOK_BG").unwrap_or_else(|_| "33,40,48".into());
    let channels: Vec<u8> = values
        .split(',')
        .map(|value| value.parse().expect("LOOK_BG must have three byte values"))
        .collect();
    channels
        .try_into()
        .expect("LOOK_BG must have three byte values")
}

fn cursor() -> Option<hatch_manager_protocol::CursorLook> {
    let value = std::env::var("LOOK_CURSOR").ok()?;
    let (size, rest) = value.split_once(',')?;
    let (pick_box, color) = rest.split_once(',')?;
    Some(hatch_manager_protocol::CursorLook {
        size: size.parse().ok()?,
        pick_box: pick_box.parse().ok()?,
        tint: color.ends_with("tint"),
        color: color
            .starts_with('#')
            .then(|| color.trim_end_matches("tint").to_owned()),
    })
}

fn picture_path(name: &str) -> PathBuf {
    Path::new(&std::env::var("LOOK_OUT").expect("LOOK_OUT must name an output folder"))
        .join(format!("{name}.bin"))
}

fn save_picture(
    context: &egui::Context,
    mut output: egui::FullOutput,
    textures: &mut std::collections::BTreeMap<u64, (usize, usize, Vec<u8>)>,
    path: Option<&Path>,
) {
    for (texture_id, deltas) in output.textures_delta.set.clone() {
        let egui::TextureId::Managed(id) = texture_id else {
            continue;
        };
        for delta in deltas {
            let egui::ImageData::Color(image) = &delta.image;
            let pixels: Vec<u8> = image
                .pixels
                .iter()
                .flat_map(|pixel| pixel.to_array())
                .collect();
            match delta.pos {
                None => {
                    textures.insert(id, (image.size[0], image.size[1], pixels));
                }
                Some([x, y]) => {
                    let texture = textures.get_mut(&id).expect("texture update has a base");
                    for row in 0..image.size[1] {
                        let start = ((y + row) * texture.0 + x) * 4;
                        let source = row * image.size[0] * 4;
                        let length = image.size[0] * 4;
                        texture.2[start..start + length]
                            .copy_from_slice(&pixels[source..source + length]);
                    }
                }
            }
        }
    }
    output.textures_delta.clear();
    let Some(path) = path else { return };
    let mut file = std::fs::File::create(path).expect("create picture file");
    let primitives = context.tessellate(output.shapes, output.pixels_per_point);
    for (id, (width, height, pixels)) in textures {
        file.write_all(&[1]).unwrap();
        for value in [*id as u32, *width as u32, *height as u32] {
            file.write_all(&value.to_le_bytes()).unwrap();
        }
        file.write_all(pixels).unwrap();
    }
    for primitive in primitives {
        let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
            continue;
        };
        let egui::TextureId::Managed(id) = mesh.texture_id else {
            continue;
        };
        file.write_all(&[2]).unwrap();
        file.write_all(&(id as u32).to_le_bytes()).unwrap();
        for value in [
            primitive.clip_rect.min.x,
            primitive.clip_rect.min.y,
            primitive.clip_rect.max.x,
            primitive.clip_rect.max.y,
        ] {
            file.write_all(&value.to_le_bytes()).unwrap();
        }
        file.write_all(&(mesh.vertices.len() as u32).to_le_bytes())
            .unwrap();
        file.write_all(&(mesh.indices.len() as u32).to_le_bytes())
            .unwrap();
        for vertex in &mesh.vertices {
            for value in [vertex.pos.x, vertex.pos.y, vertex.uv.x, vertex.uv.y] {
                file.write_all(&value.to_le_bytes()).unwrap();
            }
            file.write_all(&vertex.color.to_array()).unwrap();
        }
        for index in &mesh.indices {
            file.write_all(&index.to_le_bytes()).unwrap();
        }
    }
}

fn click(
    position: egui::Pos2,
    modifiers: egui::Modifiers,
    button: egui::PointerButton,
) -> Vec<egui::Event> {
    [true, false]
        .into_iter()
        .map(|pressed| egui::Event::PointerButton {
            pos: position,
            button,
            pressed,
            modifiers,
        })
        .collect()
}

#[test]
fn pictures() {
    let Ok(steps) = std::env::var("LOOK") else {
        return;
    };
    let output_folder = PathBuf::from(std::env::var("LOOK_OUT").expect("LOOK_OUT is required"));
    std::fs::create_dir_all(&output_folder).expect("create LOOK_OUT folder");
    let context = egui::Context::default();
    set_list_thumbnails(&context, std::env::var("LOOK_SAVED").is_ok());
    let dark = std::env::var("LOOK_LIGHT").is_err();
    context.set_visuals(if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    });
    let mut tile = PatternTile::new_rectangular(100.0, 100.0);
    tile.try_add(TileElement::Line {
        p0: Coordinate::new(18.0, 0.0),
        p1: Coordinate::new(18.0, 100.0),
    })
    .unwrap();
    let usage = hatch_manager_protocol::PatternUse {
        name: "Patt1".into(),
        count: 1,
        kind: hatch_manager_protocol::PatternKind::CustomDefined,
        solid: false,
    };
    let mut catalog = DrawingCatalog::from_listing(&[usage]);
    catalog.entries[0].source_tile = Some(tile);
    let mut request = HatchEditorRequest {
        editing: Some("Patt1".into()),
        copy: false,
        retargets: false,
    };
    if let Ok(names) = std::env::var("LOOK_SAVED") {
        let (library, _) = shipped::tests::ours();
        let mut all = Vec::new();
        for folder in &library {
            patterns_below(folder, &mut all);
        }
        let saved: Vec<SavedPattern> = names
            .split(',')
            .map(|name| {
                let found = all.iter().find(|pattern| pattern.data.name == name);
                let found = found.unwrap_or_else(|| panic!("no {name}"));
                let def = found.data.def.clone();
                let tile = catalog::editable_tile(&def);
                SavedPattern {
                    name: format!("{name}-copy"),
                    text: String::new(),
                    tile: SavedTile::Found(tile.unwrap_or_else(|| panic!("no tile for {name}"))),
                    def,
                }
            })
            .collect();
        catalog = DrawingCatalog::default();
        request.editing = Some(saved[0].name.clone());
        catalog.set_library(&saved);
        let root = |name: &str, folders| {
            Some(Arc::new(LibraryFolder {
                name: name.into(),
                folders,
                patterns: vec![],
            }))
        };
        let office = library[..1].to_vec();
        let built_in = Library {
            id: BUILT_IN.into(),
            heading: BUILT_IN_NAME.into(),
            root: root("Library", library),
            ..Default::default()
        };
        let added = |id: &str, heading: &str, root, message: Option<&str>| Library {
            id: id.into(),
            heading: heading.into(),
            root,
            message: message.map(str::to_owned),
            folder: Some(Path::new(r"C:\Patterns").join(heading)),
        };
        catalog.set_libraries(&Arc::new(vec![
            added("a", "Office Standards", root("a", office), None),
            built_in,
            added("b", "Project", None, Some("Cannot reach this folder.")),
        ]));
    }
    let cursor = cursor();
    let host = HmHost {
        unit: unit(),
        visuals_dark: dark,
        background: Some(background()),
        cursor: cursor.as_ref(),
        selection: None,
        catalog: &catalog,
        imported_comments: &Default::default(),
        menu: &Default::default(),
        rename: &|_, _| Ok(()),
    };
    let mut textures = Default::default();
    let mut time = 0.0;
    let mut chrome = chrome::Chrome::default();
    let mut frame = |events: Vec<egui::Event>, path: Option<&Path>| {
        time += 0.4;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size())),
            time: Some(time),
            events,
            focused: true,
            ..Default::default()
        };
        let output = context.run_ui(input, |ui| {
            let bar = chrome::Chrome::room(ui);
            edge_to_edge(ui).show(ui, |ui| {
                render_viewport(ui, &request, &host, &catalog, tile_unit(unit()));
            });
            chrome.title_bar(ui, bar, "Hatch Manager: Test Drawing.dwg");
            chrome.edges(&context);
        });
        save_picture(&context, output, &mut textures, path);
    };
    for _ in 0..4 {
        frame(vec![], None);
    }
    for raw_step in steps.split(';').filter(|step| !step.is_empty()) {
        let step = parse_step(raw_step).unwrap_or_else(|error| panic!("{raw_step}: {error}"));
        match step {
            Step::Click(position) => {
                frame(vec![egui::Event::PointerMoved(position)], None);
                frame(
                    click(position, Default::default(), egui::PointerButton::Primary),
                    None,
                );
            }
            Step::Picture(name, position) => {
                for _ in 0..3 {
                    frame(vec![egui::Event::PointerMoved(position)], None);
                }
                frame(vec![], Some(&picture_path(name)));
            }
            Step::Shot(name) => {
                for _ in 0..3 {
                    frame(vec![egui::Event::PointerGone], None);
                }
                frame(vec![], Some(&picture_path(name)));
            }
            Step::Drag(from, to) => {
                frame(vec![egui::Event::PointerMoved(from)], None);
                frame(
                    click(from, Default::default(), egui::PointerButton::Primary)[..1].to_vec(),
                    None,
                );
                for index in 1..=5 {
                    frame(
                        vec![egui::Event::PointerMoved(
                            from + (to - from) * (index as f32 / 5.0),
                        )],
                        None,
                    );
                }
                frame(
                    click(to, Default::default(), egui::PointerButton::Primary)[1..].to_vec(),
                    None,
                );
            }
            Step::Shift(position) | Step::Right(position) => {
                let (modifiers, button) = if matches!(step, Step::Shift(_)) {
                    (egui::Modifiers::SHIFT, egui::PointerButton::Primary)
                } else {
                    (Default::default(), egui::PointerButton::Secondary)
                };
                frame(vec![egui::Event::PointerMoved(position)], None);
                frame(click(position, modifiers, button), None);
                if modifiers.shift {
                    frame(
                        vec![egui::Event::ModifiersChanged(Default::default())],
                        None,
                    );
                }
            }
            Step::Type(text) => {
                for letter in text.chars() {
                    frame(vec![egui::Event::Text(letter.into())], None);
                }
            }
            Step::Key(name) => {
                let key =
                    egui::Key::from_name(name).unwrap_or_else(|| panic!("unknown key: {name}"));
                for pressed in [true, false] {
                    frame(
                        vec![egui::Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: Default::default(),
                        }],
                        None,
                    );
                }
            }
            Step::Escape => frame(
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                None,
            ),
            Step::Undo | Step::Redo => {
                let key = if matches!(step, Step::Undo) {
                    egui::Key::Z
                } else {
                    egui::Key::Y
                };
                frame(
                    vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers {
                            ctrl: true,
                            command: true,
                            ..Default::default()
                        },
                    }],
                    None,
                );
            }
            Step::Note(text) => set_list_notice(&context, Ok(text.to_owned())),
            Step::Bad(text) => set_list_notice(&context, Err(text.to_owned())),
        }
    }
}
