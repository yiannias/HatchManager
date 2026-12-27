//! The drawn tile, kept inside its own `.pat` file as comments.
//!
//! A `.pat` file holds straight lines only, so a circle comes back as many short ones. With the
//! tile beside them, a pattern opens as it was drawn. AutoCAD skips whatever follows a `;`.
//!
//! ```text
//! ;%TILE 1 203.2 101.6 0.05        version, width, height, chord tolerance
//! ;%LINE x0 y0 x1 y1
//! ;%ARC center-x center-y radius start end
//! ;%SPLINE x0 y0 x1 y1             four control points
//! ;%+ x2 y2 x3 y3                  more numbers for the line above
//! ;%SKETCH x0 y0 x1 y1 ...
//! ;%POINT x y
//! ;%END 5 31                       how many elements, and how many numbers in all of them
//! ```
//!
//! Lengths are in millimetres, whatever unit the file is in, and angles in radians.
//!
//! **The lines above are what counts.** Someone may edit them by hand, or a program may drop
//! half of the comments. So a tile is used only when it still gives exactly those lines.

use spatial_hatch_kit::model::Coordinate;
use spatial_hatch_kit::model::editor::{PatternTile, TileElement};

/// Every line of a tile starts with this.
const MARK: &str = ";%";
const VERSION: &str = "1";
/// AutoCAD's longest line.
const MAX_LINE: usize = 80;

/// Whether `line` belongs to a kept tile, and says nothing about the hatch itself.
pub fn is_tile_line(line: &str) -> bool {
    line.trim()
        .strip_prefix(MARK)
        .and_then(|rest| rest.split_whitespace().next())
        .is_some_and(|word| {
            [
                "TILE", "LINE", "ARC", "SPLINE", "SKETCH", "POINT", "END", "+",
            ]
            .contains(&word)
        })
}

/// A number with at most `decimals` decimals, and no more of them than it needs.
fn number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

/// A millionth of a millimetre, and far below that for angles: a full circle must stay full.
fn length(value: f64) -> String {
    number(value, 9)
}

fn angle(value: f64) -> String {
    number(value, 12)
}

/// Adds `word` and its numbers to `out`, on as many lines as they need.
fn push(out: &mut String, word: &str, numbers: &[String]) {
    let mut line = format!("{MARK}{word}");
    for number in numbers {
        if line.len() + 1 + number.len() > MAX_LINE {
            out.push_str(&line);
            out.push('\n');
            line = format!("{MARK}+");
        }
        line.push(' ');
        line.push_str(number);
    }
    out.push_str(&line);
    out.push('\n');
}

/// The comment lines that keep `tile`. `None` for a tile with a line type, which these lines
/// have no word for yet, or with a number that is none.
pub fn tile_comments(tile: &PatternTile, chord_tolerance_mm: f64) -> Option<String> {
    let points = |points: &[Coordinate]| -> Vec<String> {
        points
            .iter()
            .flat_map(|p| [length(p.x()), length(p.y())])
            .collect()
    };
    let mut out = String::new();
    push(
        &mut out,
        "TILE",
        &[
            VERSION.into(),
            length(tile.width),
            length(tile.height),
            length(chord_tolerance_mm),
        ],
    );
    for (index, element) in tile.elements().iter().enumerate() {
        if !tile.style(index).elements.is_empty() {
            return None;
        }
        match element {
            TileElement::Line { p0, p1 } => push(&mut out, "LINE", &points(&[*p0, *p1])),
            TileElement::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => push(
                &mut out,
                "ARC",
                &[
                    length(center.x()),
                    length(center.y()),
                    length(*radius),
                    angle(*start_angle),
                    angle(*end_angle),
                ],
            ),
            TileElement::Spline { control } => push(&mut out, "SPLINE", &points(control)),
            TileElement::Sketch { points: all } => push(&mut out, "SKETCH", &points(all)),
            TileElement::Point { at } => push(&mut out, "POINT", &points(&[*at])),
        }
    }
    let numbers: usize = out
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().count() - 1)
        .sum();
    let count = [tile.elements().len(), numbers].map(|n| n.to_string());
    push(&mut out, "END", &count);
    (!out.contains("NaN") && !out.contains("inf")).then_some(out)
}

/// The tile kept in `text`, and its chord tolerance. `None` when there is none, or when any part
/// of it is missing or cannot be read. It is not compared with the file's own lines here.
pub fn read_tile(text: &str) -> Option<(PatternTile, f64)> {
    // Words with all their numbers, continuations joined.
    let mut parts: Vec<(&str, Vec<f64>)> = Vec::new();
    for line in text.lines().filter(|line| is_tile_line(line)) {
        let mut fields = line.trim().strip_prefix(MARK)?.split_whitespace();
        let word = fields.next()?;
        let numbers = fields
            .map(|field| field.parse().ok().filter(|n: &f64| n.is_finite()))
            .collect::<Option<Vec<f64>>>()?;
        if word == "+" {
            parts.last_mut()?.1.extend(numbers);
        } else {
            parts.push((word, numbers));
        }
    }
    let (first, rest) = parts.split_first()?;
    let (last, elements) = rest.split_last()?;
    let ("TILE", [version, width, height, tolerance]) = (first.0, &first.1[..]) else {
        return None;
    };
    let sound = *version == 1.0
        && *width > 0.0
        && *height > 0.0
        && *tolerance > 0.0
        && last.0 == "END"
        && last.1
            == [
                elements.len() as f64,
                elements.iter().map(|(_, n)| n.len()).sum::<usize>() as f64,
            ];
    if !sound {
        return None;
    }
    let points = |numbers: &[f64]| -> Option<Vec<Coordinate>> {
        numbers.len().is_multiple_of(2).then(|| {
            numbers
                .chunks(2)
                .map(|pair| Coordinate::new(pair[0], pair[1]))
                .collect()
        })
    };
    let mut tile = PatternTile::new_rectangular(*width, *height);
    for (word, numbers) in elements {
        let element = match (*word, &numbers[..]) {
            ("LINE", [x0, y0, x1, y1]) => TileElement::Line {
                p0: Coordinate::new(*x0, *y0),
                p1: Coordinate::new(*x1, *y1),
            },
            ("ARC", [x, y, radius, start, end]) => TileElement::Arc {
                center: Coordinate::new(*x, *y),
                radius: *radius,
                start_angle: *start,
                end_angle: *end,
            },
            ("SPLINE", numbers) => TileElement::Spline {
                control: points(numbers)?.try_into().ok()?,
            },
            ("SKETCH", numbers) if numbers.len() >= 4 => TileElement::Sketch {
                points: points(numbers)?,
            },
            ("POINT", [x, y]) => TileElement::Point {
                at: Coordinate::new(*x, *y),
            },
            _ => return None,
        };
        tile.try_add(element).ok()?;
    }
    Some((tile, *tolerance))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::kept_tile;
    use crate::session::pat_text_for_tile;
    use std::f64::consts::TAU;

    fn at(x: f64, y: f64) -> Coordinate {
        Coordinate::new(x, y)
    }

    /// One of everything the editor draws, on an 8 by 4 inch tile.
    fn everything() -> PatternTile {
        let mut tile = PatternTile::new_rectangular(203.2, 101.6);
        for element in [
            TileElement::Line {
                p0: at(0.0, 0.0),
                p1: at(203.2, 101.6),
            },
            TileElement::Arc {
                center: at(59.4, 63.5),
                radius: 27.94,
                start_angle: 0.0,
                end_angle: TAU,
            },
            TileElement::Arc {
                center: at(150.0, 50.0),
                radius: 10.0,
                start_angle: 1.0 / 3.0,
                end_angle: 2.5,
            },
            TileElement::Spline {
                control: [
                    at(10.123_456_789, 90.0),
                    at(30.0, 99.0),
                    at(50.0, 80.0 + 1.0 / 3.0),
                    at(70.0, 95.0),
                ],
            },
            TileElement::Sketch {
                points: (0..40)
                    .map(|i| {
                        at(
                            100.0 + f64::from(i) * 1.234_567_891,
                            20.0 + f64::from(i % 5),
                        )
                    })
                    .collect(),
            },
            TileElement::Point { at: at(20.0, 20.0) },
        ] {
            tile.try_add(element).unwrap();
        }
        tile
    }

    fn numbers_of(tile: &PatternTile) -> Vec<f64> {
        tile.elements()
            .iter()
            .flat_map(|element| match element {
                TileElement::Line { p0, p1 } => vec![p0.x(), p0.y(), p1.x(), p1.y()],
                TileElement::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                } => vec![center.x(), center.y(), *radius, *start_angle, *end_angle],
                TileElement::Spline { control } => {
                    control.iter().flat_map(|p| [p.x(), p.y()]).collect()
                }
                TileElement::Sketch { points } => {
                    points.iter().flat_map(|p| [p.x(), p.y()]).collect()
                }
                TileElement::Point { at } => vec![at.x(), at.y()],
            })
            .collect()
    }

    #[test]
    fn everything_drawn_comes_back_as_it_was_drawn() {
        let tile = everything();
        let comments = tile_comments(&tile, 0.05).unwrap();
        for line in comments.lines() {
            assert!(
                line.starts_with(';') && line.len() <= 80 && line.is_ascii(),
                "{line}"
            );
            assert!(is_tile_line(line), "{line}");
        }
        let (read, tolerance) = read_tile(&comments).unwrap();
        assert_eq!((read.width, read.height, tolerance), (203.2, 101.6, 0.05));
        assert_eq!(read.elements().len(), tile.elements().len());
        for (a, b) in read.elements().iter().zip(tile.elements()) {
            assert_eq!(std::mem::discriminant(a), std::mem::discriminant(b));
        }
        for (a, b) in numbers_of(&read).iter().zip(numbers_of(&tile)) {
            assert!((a - b).abs() <= 1e-9, "{a} is not {b}");
        }
        // A full circle is still one, with no ends.
        assert_eq!(read.elements()[1].endpoints(), None);
        // Written again, it is the same text: opening and saving does not wear it down.
        assert_eq!(tile_comments(&read, tolerance), Some(comments));
    }

    #[test]
    fn a_saved_file_opens_with_its_circle_in_every_unit() {
        let mut tile = PatternTile::new_rectangular(203.2, 101.6);
        for element in everything().elements()[..2].iter().cloned() {
            tile.try_add(element).unwrap();
        }
        for mm_per_unit in [25.4, 1.0, 304.8] {
            let text = pat_text_for_tile("CIRCLE", &tile, 0.05, mm_per_unit).unwrap();
            // Opened in a drawing of another unit, too.
            for drawing in [25.4, 1.0] {
                let kept = kept_tile(&text, drawing);
                let kept = kept.unwrap_or_else(|| panic!("{mm_per_unit} in {drawing}: {text}"));
                assert_eq!(kept.elements().len(), 2);
                assert!(matches!(kept.elements()[1], TileElement::Arc { .. }));
            }
        }
    }

    #[test]
    fn a_tile_that_does_not_give_the_files_lines_is_not_used() {
        let tile = everything();
        let mut simple = PatternTile::new_rectangular(203.2, 101.6);
        simple.try_add(tile.elements()[0].clone()).unwrap();
        simple
            .try_add(TileElement::Line {
                p0: at(0.0, 50.8),
                p1: at(203.2, 50.8),
            })
            .unwrap();
        let text = pat_text_for_tile("PLAIN", &simple, 0.05, 25.4).unwrap();
        assert!(kept_tile(&text, 25.4).is_some());
        // Someone changes one hatch line by hand, leaves one out, or adds one.
        let lines: Vec<&str> = text.lines().collect();
        let first = lines
            .iter()
            .position(|line| !line.starts_with([';', '*']))
            .unwrap();
        let with = |change: &dyn Fn(&mut Vec<String>)| {
            let mut lines: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
            change(&mut lines);
            lines.join("\n") + "\n"
        };
        let edited = with(&|lines| {
            let mut fields: Vec<String> = lines[first].split(',').map(str::to_owned).collect();
            fields[2] = "0.25".into();
            lines[first] = fields.join(",");
        });
        assert_eq!(kept_tile(&edited, 25.4), None);
        assert_eq!(
            kept_tile(&with(&|lines| drop(lines.remove(first))), 25.4),
            None
        );
        // At the end, so that the lines before it are all as they were.
        let end = lines.iter().position(|line| is_tile_line(line)).unwrap();
        let added = with(&|lines| lines.insert(end, "0,0,0,0,9".into()));
        assert_eq!(kept_tile(&added, 25.4), None);
    }

    #[test]
    fn a_tile_with_a_part_missing_or_unknown_is_not_read() {
        let text = tile_comments(&everything(), 0.05).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for left_out in 0..lines.len() {
            let mut some = lines.clone();
            some.remove(left_out);
            assert_eq!(
                read_tile(&some.join("\n")),
                None,
                "without {}",
                lines[left_out]
            );
        }
        for (from, to) in [
            (";%TILE 1 ", ";%TILE 2 "),
            (";%TILE 1 203.2", ";%TILE 1 -203.2"),
            (";%POINT 20", ";%POINT x"),
            (";%POINT 20", ";%POINT 900"),
            (";%END 6 ", ";%END 7 "),
        ] {
            assert!(text.contains(from), "{from}");
            assert_eq!(read_tile(&text.replace(from, to)), None, "{to}");
        }
        assert_eq!(read_tile("*A\n0,0,0,0,1\n"), None);
        assert_eq!(read_tile(""), None);
    }

    #[test]
    fn a_line_type_is_not_kept_wrongly() {
        use spatial_hatch_kit::model::line_pattern::{LinePattern, LinePatternElement};
        let mut tile = everything();
        tile.set_style(
            0,
            LinePattern {
                elements: vec![LinePatternElement::Dash { length_mm: 3.0 }],
                ..LinePattern::continuous()
            },
        );
        assert_eq!(tile_comments(&tile, 0.05), None);
    }

    #[test]
    fn other_comments_are_not_a_tile() {
        for line in [
            "; a note",
            ";%UNITS=INCH",
            ";%MM_PER_UNIT=304.8",
            "*TILE",
            "0,0,0,0,1",
            ";%",
        ] {
            assert!(!is_tile_line(line), "{line}");
        }
    }
}
