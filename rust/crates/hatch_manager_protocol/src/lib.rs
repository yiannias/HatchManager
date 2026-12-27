//! Named-pipe protocol between HatchManager's Rust window and its AutoCAD plug-in.
//!
//! Every message is `{"type": "<Variant>", "payload": {...}}` (serde adjacent tagging).
//! Field names are snake_case and the C# side uses the same names.
//!
//! The change feed copies Layer Herder's `acad_layer_ipc` shapes: `PollEvents { since }`
//! answers with `Events { head, reset, events }`, and each event is a [`FeedEvent`]
//! (`seq`, `type`, `payload`). That is the page `acad_bridge::spawn_feed` expects, so
//! the window can hand it to the kit's poll loop without any mapping. The C# tracker
//! (`AcadBridgeKit/csharp/AcadBridge/ActiveDrawingTracker.cs`) publishes
//! `DrawingActivated { drawing_id, display_name }`; [`DrawingActivated`] matches it.
//! `DrawingClosed` and `LayersChanged` also arrive on the feed and are ignored here.
//!
//! Pattern geometry travels in the drawing's own unit, as AutoCAD reports it
//! (`RawSample`), and is turned into the kit's millimetre frame by [`to_kit_def`] and
//! [`merged_definition`].

use serde::{Deserialize, Serialize};
use spatial_hatch_kit::model::{
    Coordinate, acad,
    fill::{FillPatternDef, FillPatternLine},
};

pub const PROTOCOL_VERSION: u32 = 6;

/// Feed event type that the C# tracker publishes when AutoCAD activates a drawing.
pub const DRAWING_ACTIVATED: &str = "DrawingActivated";

/// Two normalized samples count as the same pattern when every number agrees within
/// this tolerance, in drawing units (radians for angles). Float noise from AutoCAD
/// sits far below it; a real difference sits far above it.
const DISAGREEMENT_TOLERANCE: f64 = 1e-6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum Request {
    Ping,
    GetActiveDrawing,
    ListDrawingPatterns {
        drawing_id: String,
    },
    GetPatternDefinitions {
        drawing_id: String,
        names: Vec<String>,
    },
    ApplyPattern {
        drawing_id: String,
        drawing_name: String,
        name: String,
        pat_text: String,
        /// The library file's exact text that this Apply may replace, taken from a
        /// [`Response::NameTaken`]. `None` allows a new file, or one that already says
        /// the same thing. The plug-in never replaces any other file.
        #[serde(default)]
        expected_library_text: Option<String>,
        /// Millimetres in one drawing unit, as the text was written for. The plug-in refuses
        /// the Apply when the drawing's unit is no longer that size.
        #[serde(default)]
        mm_per_unit: Option<f64>,
        /// The sample the edit started from, as [`Response::Definitions`] sent it. The plug-in
        /// compares every hatch with it, to find how far each one's pattern was moved. `None`
        /// for a new pattern.
        #[serde(default)]
        read_from: Option<RawSample>,
    },
    /// Asks for every pattern in the library, whether or not a drawing uses it.
    ListLibrary,
    /// Saves patterns in the library. No hatch changes.
    ImportPatterns {
        drawing_id: String,
        patterns: Vec<ImportItem>,
    },
    /// Removes one pattern from the library, and keeps its file as a backup. The plug-in
    /// refuses when the drawing uses it, or when the file is not `expected_library_text`.
    DeletePattern {
        drawing_id: String,
        name: String,
        expected_library_text: String,
    },
    /// Gives one saved pattern another name, and keeps its old file as a backup. No hatch
    /// changes. The plug-in refuses a name that is taken, and a file that is not
    /// `expected_library_text`. A busy AutoCAD refuses soon, and renames nothing later.
    RenamePattern {
        drawing_id: String,
        name: String,
        new_name: String,
        expected_library_text: String,
    },
    /// Asks for the shapes last copied in AutoCAD, in any drawing. Nothing changes.
    GetCopied,
    /// Asks for feed events after `since` (the `head` of the last page), as
    /// Layer Herder's `PollEvents` does. `None` asks for a fresh head.
    PollEvents {
        since: Option<u64>,
    },
}

/// One pattern to save in the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportItem {
    pub name: String,
    pub pat_text: String,
    /// The library file's exact text that this may replace. `None` allows a new file only.
    pub expected_library_text: Option<String>,
}

/// One pattern in the library, with the text of its file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryPattern {
    pub name: String,
    pub pat_text: String,
}

/// A pattern an import did not save, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Refused {
    pub name: String,
    pub reason: String,
}

/// The drawing AutoCAD has active.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawingInfo {
    pub drawing_id: String,
    pub drawing_name: String,
    /// Inches or millimetres, for showing sizes. It is not the drawing's own unit: a
    /// drawing in feet shows inches. Use [`DrawingInfo::mm_per_unit`] to convert.
    pub unit: DrawingUnit,
    /// Millimetres in one drawing unit, as sent. Read it through
    /// [`DrawingInfo::mm_per_unit`], which guards against a missing or bad value.
    #[serde(default, rename = "mm_per_unit")]
    pub raw_mm_per_unit: Option<f64>,
    /// AutoCAD's model space background as `#RRGGBB`. Read it through
    /// [`DrawingInfo::background_rgb`].
    #[serde(default)]
    pub background: Option<String>,
    /// AutoCAD's own cursor, when it could be read.
    #[serde(default)]
    pub cursor: Option<CursorLook>,
    /// AutoCAD's selection rectangle colors and fill strength.
    #[serde(default)]
    pub selection: Option<SelectionLook>,
    /// The colors of AutoCAD's title bar.
    #[serde(default)]
    pub title: Option<TitleLook>,
}

/// The colors of AutoCAD's title bar, each as `#RRGGBB`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleLook {
    /// While AutoCAD is the window in use.
    pub active: String,
    /// While another window is.
    pub inactive: String,
}

impl TitleLook {
    /// The two colors, active first, when both are colors.
    pub fn rgb(&self) -> Option<[[u8; 3]; 2]> {
        Some([hex_rgb(&self.active)?, hex_rgb(&self.inactive)?])
    }
}

/// How AutoCAD draws window and crossing selection rectangles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SelectionLook {
    /// Window rectangle color as `#RRGGBB`.
    #[serde(default)]
    pub window: Option<String>,
    /// Crossing rectangle color as `#RRGGBB`.
    #[serde(default)]
    pub crossing: Option<String>,
    /// Fill strength, from zero to one hundred.
    pub opacity: i32,
}

impl SelectionLook {
    /// The window rectangle color, when it was sent and is a color.
    pub fn window_rgb(&self) -> Option<[u8; 3]> {
        hex_rgb(self.window.as_deref()?)
    }

    /// The crossing rectangle color, when it was sent and is a color.
    pub fn crossing_rgb(&self) -> Option<[u8; 3]> {
        hex_rgb(self.crossing.as_deref()?)
    }
}

/// How AutoCAD draws its cursor in model space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CursorLook {
    /// CURSORSIZE: the length of the crosshair's lines, in percent of the screen.
    pub size: i32,
    /// PICKBOX: the size of the box, in pixels.
    pub pick_box: i32,
    /// The crosshair's color as `#RRGGBB`. Read it through [`CursorLook::rgb`].
    #[serde(default)]
    pub color: Option<String>,
    /// Whether AutoCAD tints the lines: the level one reddish, the upright one greenish.
    #[serde(default)]
    pub tint: bool,
}

impl CursorLook {
    /// The crosshair's color, when it was sent and is a color.
    pub fn rgb(&self) -> Option<[u8; 3]> {
        hex_rgb(self.color.as_deref()?)
    }
}

fn hex_rgb(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let part = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

impl DrawingInfo {
    /// AutoCAD's model space background, when it was sent and is a color.
    pub fn background_rgb(&self) -> Option<[u8; 3]> {
        hex_rgb(self.background.as_deref()?)
    }

    /// Whether patterns read for `other` still have the right size for this drawing.
    pub fn same_units(&self, other: &DrawingInfo) -> bool {
        self.unit == other.unit && self.mm_per_unit() == other.mm_per_unit()
    }

    /// Millimetres in one drawing unit. Falls back to the display unit when the value is
    /// missing or is not a positive number.
    ///
    /// A value that is the display unit but for float noise becomes exactly that unit:
    /// .NET Framework writes 25.4 as 25.399999999999999, and the last digit can be lost
    /// on the way.
    pub fn mm_per_unit(&self) -> f64 {
        let display = self.unit.mm_per_unit();
        self.raw_mm_per_unit
            .filter(|mm| mm.is_finite() && *mm > 0.0)
            .filter(|mm| (mm - display).abs() > display * 1e-9)
            .unwrap_or(display)
    }
}

/// The unit sizes are shown in for a drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawingUnit {
    Inches,
    Millimeters,
}

impl DrawingUnit {
    /// Millimetres in one of this unit.
    pub fn mm_per_unit(self) -> f64 {
        match self {
            DrawingUnit::Inches => 25.4,
            DrawingUnit::Millimeters => 1.0,
        }
    }
}

/// One pattern a drawing uses, with how many hatches use it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatternUse {
    pub name: String,
    pub count: u32,
    pub kind: PatternKind,
    /// True for SOLID fills, which have no pattern lines to edit.
    pub solid: bool,
}

/// Where a pattern comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternKind {
    Predefined,
    UserDefined,
    CustomDefined,
}

/// One pattern line as AutoCAD reports it, with the hatch's scale and angle applied.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawLine {
    /// Line direction in degrees.
    pub angle_deg: f64,
    /// Line origin `[x, y]` in drawing units.
    pub base: [f64; 2],
    /// Offset `[x, y]` between successive lines, in drawing units.
    pub offset: [f64; 2],
    /// Alternating dash and gap lengths in drawing units.
    pub dashes: Vec<f64>,
}

/// One hatch's pattern lines plus the scale and angle AutoCAD applied to them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawSample {
    pub scale: f64,
    /// Hatch pattern angle in degrees.
    pub angle_deg: f64,
    pub lines: Vec<RawLine>,
}

/// Every sample seen for one pattern name. A pattern used by several hatches with
/// different scales or angles yields one sample per distinct `(scale, angle)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatternDefinitions {
    pub name: String,
    /// Ordered; the first sample is the one the window shows.
    pub samples: Vec<RawSample>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum Response {
    Pong,
    /// `None` when AutoCAD has no active drawing.
    ActiveDrawing(Option<DrawingInfo>),
    DrawingPatterns {
        drawing_id: String,
        patterns: Vec<PatternUse>,
        /// Gradient hatches are not supported, so they are counted and left out.
        gradients_skipped: u32,
    },
    Definitions(Vec<PatternDefinitions>),
    Applied {
        applied: u32,
        skipped_locked: u32,
        /// Hatches that were left as they were. They keep their old pattern lines.
        #[serde(default)]
        failed: u32,
        /// Every different reason a hatch was left alone, when one was.
        #[serde(default)]
        failure_reasons: Option<String>,
    },
    Library(Vec<LibraryPattern>),
    Imported {
        saved: Vec<String>,
        refused: Vec<Refused>,
    },
    /// The pattern is gone from the library. `backup` is the file that was kept.
    Deleted {
        name: String,
        backup: String,
    },
    /// The pattern has its new `name`, and `library_text` is its file now. `backup` is the
    /// old file.
    Renamed {
        name: String,
        library_text: String,
        backup: String,
    },
    /// Shapes copied in AutoCAD, flat and in millimetres. 0, 0 is the point they hang on.
    Copied {
        shapes: Vec<CopiedShape>,
        /// What a tile cannot hold, such as text.
        left_out: Vec<LeftOut>,
    },
    /// The library already holds a different pattern under this name, so nothing was
    /// written. Send the Apply again with `library_text` to replace that file.
    NameTaken {
        name: String,
        library_text: String,
    },
    /// A page of the change feed, as Layer Herder's `Events` response.
    /// `head` is the `since` to send next. `reset` means the connector lost its
    /// history and the window must resync.
    Events {
        head: u64,
        reset: bool,
        events: Vec<FeedEvent>,
    },
    /// A plain-string error, as the kit's `BridgeServer.Error` sends it
    /// (wire: `{"type":"Error","payload":"<text>"}`).
    Error(String),
}

/// One shape copied in AutoCAD.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CopiedShape {
    Line {
        from: [f64; 2],
        to: [f64; 2],
    },
    /// Counterclockwise from `start` to `end`, in radians. A circle ends a full turn later.
    Arc {
        center: [f64; 2],
        radius: f64,
        start: f64,
        end: f64,
    },
    /// A cubic Bezier: its start, two handles, and its end.
    Curve {
        control: [[f64; 2]; 4],
    },
    Point {
        at: [f64; 2],
    },
}

/// A kind of copied object that was left out, and how many there were.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeftOut {
    pub kind: String,
    pub count: u32,
}

/// One change-feed entry, as Layer Herder's `acad_layer_ipc::FeedEvent` defines it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedEvent {
    pub seq: u64,
    #[serde(rename = "type")]
    pub kind: String,
    pub payload: serde_json::Value,
}

/// Payload of a `DrawingActivated` feed event, matching the C# tracker's fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawingActivated {
    pub drawing_id: String,
    pub display_name: String,
}

impl FeedEvent {
    /// The payload when this event is a `DrawingActivated`, otherwise `None`.
    pub fn drawing_activated(&self) -> Option<DrawingActivated> {
        if self.kind != DRAWING_ACTIVATED {
            return None;
        }
        serde_json::from_value(self.payload.clone()).ok()
    }
}

/// `def` with every length multiplied by `factor`. Angles have no unit and stay as they
/// are. The kit converts only between inches and millimetres, and a drawing can be in feet
/// or metres.
pub fn scaled_def(def: &FillPatternDef, factor: f64) -> FillPatternDef {
    let scale = |c: Coordinate| Coordinate::new(c.x() * factor, c.y() * factor);
    FillPatternDef {
        lines: def
            .lines
            .iter()
            .map(|line| FillPatternLine {
                angle: line.angle,
                origin: scale(line.origin),
                offset: scale(line.offset),
                dash_lengths: line.dash_lengths.iter().map(|d| d * factor).collect(),
            })
            .collect(),
    }
}

/// Bad AutoCAD data must not turn into NaN geometry, so non-finite numbers become 0.
fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

/// A scale AutoCAD cannot have (zero, negative or non-finite) is read as 1.0.
fn usable_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// One sample with the hatch scale and angle undone, still in drawing units.
fn normalized_sample(sample: &RawSample) -> FillPatternDef {
    let raw = FillPatternDef {
        lines: sample
            .lines
            .iter()
            .map(|line| FillPatternLine {
                angle: finite_or_zero(line.angle_deg).to_radians(),
                origin: Coordinate::new(finite_or_zero(line.base[0]), finite_or_zero(line.base[1])),
                offset: Coordinate::new(
                    finite_or_zero(line.offset[0]),
                    finite_or_zero(line.offset[1]),
                ),
                dash_lengths: line.dashes.iter().map(|d| finite_or_zero(*d)).collect(),
            })
            .collect(),
    };
    acad::normalize_hatch_lines(
        &raw,
        usable_scale(sample.scale),
        finite_or_zero(sample.angle_deg),
    )
}

/// Converts one AutoCAD sample into a kit pattern in millimetres.
///
/// The hatch's scale and angle are undone first, then the values are converted to
/// millimetres. `mm_per_unit` is the size of one drawing unit. A zero, negative or non-finite scale is read as 1.0, and a
/// non-finite angle or coordinate as 0.0.
pub fn to_kit_def(sample: &RawSample, mm_per_unit: f64) -> FillPatternDef {
    scaled_def(&normalized_sample(sample), mm_per_unit)
}

/// Picks the pattern to show for a definition's samples: the first sample, in millimetres.
///
/// The bool is true when a later sample's normalized pattern differs from the first
/// by more than 1e-6 drawing units. That means the same pattern name has drifted
/// between hatches. Zero samples give an empty definition and `false`.
pub fn merged_definition(defs: &PatternDefinitions, mm_per_unit: f64) -> (FillPatternDef, bool) {
    let Some((first, rest)) = defs.samples.split_first() else {
        return (FillPatternDef { lines: Vec::new() }, false);
    };
    let first_normalized = normalized_sample(first);
    let disagree = rest.iter().any(|sample| {
        !acad::defs_agree(
            &first_normalized,
            &normalized_sample(sample),
            DISAGREEMENT_TOLERANCE,
        )
    });
    (scaled_def(&first_normalized, mm_per_unit), disagree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Millimetres in an inch.
    const INCH: f64 = 25.4;

    fn line(angle_deg: f64, offset: [f64; 2]) -> RawLine {
        RawLine {
            angle_deg,
            base: [0.0, 0.0],
            offset,
            dashes: vec![],
        }
    }

    fn sample(scale: f64, angle_deg: f64, lines: Vec<RawLine>) -> RawSample {
        RawSample {
            scale,
            angle_deg,
            lines,
        }
    }

    fn assert_close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    /// The same text as `Copied_shapes_have_the_names_the_window_reads` in ProtocolTests.cs.
    #[test]
    fn copied_shapes_json_shape() {
        let json = r#"{"type":"Copied","payload":{"shapes":[{"kind":"line","from":[0,0],"to":[1,2]},{"kind":"arc","center":[3,4],"radius":5,"start":0,"end":1.5},{"kind":"curve","control":[[0,0],[1,1],[2,1],[3,0]]},{"kind":"point","at":[6,7]}],"left_out":[{"kind":"text","count":2}]}}"#;
        let Response::Copied { shapes, left_out } = serde_json::from_str(json).unwrap() else {
            panic!("not Copied");
        };
        assert_eq!(shapes.len(), 4);
        assert_eq!(
            shapes[1],
            CopiedShape::Arc {
                center: [3.0, 4.0],
                radius: 5.0,
                start: 0.0,
                end: 1.5
            }
        );
        assert_eq!((left_out[0].kind.as_str(), left_out[0].count), ("text", 2));
        assert_eq!(
            serde_json::to_string(&Request::GetCopied).unwrap(),
            r#"{"type":"GetCopied"}"#
        );
    }

    #[test]
    fn request_json_shape() {
        let json = serde_json::to_value(Request::ApplyPattern {
            drawing_id: "doc-1".into(),
            drawing_name: "A.dwg".into(),
            name: "ANSI31".into(),
            pat_text: "*ANSI31".into(),
            expected_library_text: None,
            mm_per_unit: Some(25.4),
            read_from: Some(sample(2.0, 30.0, vec![line(45.0, [0.0, 0.125])])),
        })
        .unwrap();
        assert_eq!(
            json,
            json!({"type": "ApplyPattern", "payload": {
                "drawing_id": "doc-1",
                "drawing_name": "A.dwg",
                "name": "ANSI31",
                "pat_text": "*ANSI31",
                "expected_library_text": null,
                "mm_per_unit": 25.4,
                "read_from": {"scale": 2.0, "angle_deg": 30.0, "lines": [
                    {"angle_deg": 45.0, "base": [0.0, 0.0], "offset": [0.0, 0.125], "dashes": []}
                ]},
            }})
        );
    }

    #[test]
    fn poll_events_matches_layer_herder_shape() {
        let json = serde_json::to_string(&Request::PollEvents { since: Some(7) }).unwrap();
        assert_eq!(json, r#"{"type":"PollEvents","payload":{"since":7}}"#);
    }

    #[test]
    fn every_request_round_trips() {
        let requests = vec![
            Request::Ping,
            Request::GetActiveDrawing,
            Request::ListDrawingPatterns {
                drawing_id: "doc-1".into(),
            },
            Request::GetPatternDefinitions {
                drawing_id: "doc-1".into(),
                names: vec!["ANSI31".into()],
            },
            Request::ApplyPattern {
                drawing_id: "doc-1".into(),
                drawing_name: "A.dwg".into(),
                name: "ANSI31".into(),
                pat_text: "*ANSI31".into(),
                expected_library_text: Some("*ANSI31, old".into()),
                mm_per_unit: None,
                read_from: None,
            },
            Request::ListLibrary,
            Request::ImportPatterns {
                drawing_id: "doc-1".into(),
                patterns: vec![ImportItem {
                    name: "BRICK".into(),
                    pat_text: "*BRICK".into(),
                    expected_library_text: None,
                }],
            },
            Request::DeletePattern {
                drawing_id: "doc-1".into(),
                name: "BRICK".into(),
                expected_library_text: "*BRICK".into(),
            },
            Request::RenamePattern {
                drawing_id: "doc-1".into(),
                name: "BRICK".into(),
                new_name: "PLANK".into(),
                expected_library_text: "*BRICK".into(),
            },
            Request::PollEvents { since: None },
        ];
        for request in requests {
            let text = serde_json::to_string(&request).unwrap();
            assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), request);
        }
    }

    #[test]
    fn every_response_round_trips() {
        let info = DrawingInfo {
            drawing_id: "doc-1".into(),
            drawing_name: "A.dwg".into(),
            unit: DrawingUnit::Inches,
            raw_mm_per_unit: Some(304.8),
            background: None,
            cursor: None,
            selection: None,
            title: None,
        };
        let responses = vec![
            Response::Pong,
            Response::ActiveDrawing(None),
            Response::ActiveDrawing(Some(info)),
            Response::DrawingPatterns {
                drawing_id: "doc-1".into(),
                patterns: vec![PatternUse {
                    name: "ANSI31".into(),
                    count: 2,
                    kind: PatternKind::Predefined,
                    solid: false,
                }],
                gradients_skipped: 1,
            },
            Response::Definitions(vec![PatternDefinitions {
                name: "ANSI31".into(),
                samples: vec![sample(1.0, 0.0, vec![line(45.0, [0.0, 0.125])])],
            }]),
            Response::Applied {
                applied: 3,
                skipped_locked: 1,
                failed: 1,
                failure_reasons: Some("eHatchTooDense".into()),
            },
            Response::NameTaken {
                name: "BRICK".into(),
                library_text: "*BRICK".into(),
            },
            Response::Library(vec![LibraryPattern {
                name: "BRICK".into(),
                pat_text: "*BRICK".into(),
            }]),
            Response::Deleted {
                name: "BRICK".into(),
                backup: r"C:\backups\BRICK.pat".into(),
            },
            Response::Renamed {
                name: "PLANK".into(),
                library_text: "*PLANK".into(),
                backup: r"C:\backups\BRICK.pat".into(),
            },
            Response::Imported {
                saved: vec!["A".into()],
                refused: vec![Refused {
                    name: "B".into(),
                    reason: "why".into(),
                }],
            },
            Response::Events {
                head: 5,
                reset: false,
                events: vec![FeedEvent {
                    seq: 5,
                    kind: DRAWING_ACTIVATED.into(),
                    payload: json!({"drawing_id": "doc-1", "display_name": "A.dwg"}),
                }],
            },
            Response::Error("no drawing".into()),
        ];
        for response in responses {
            let text = serde_json::to_string(&response).unwrap();
            assert_eq!(serde_json::from_str::<Response>(&text).unwrap(), response);
        }
    }

    #[test]
    fn error_is_a_plain_string_payload() {
        let text = serde_json::to_string(&Response::Error("no drawing".into())).unwrap();
        assert_eq!(text, r#"{"type":"Error","payload":"no drawing"}"#);
    }

    #[test]
    fn drawing_activated_reads_the_tracker_payload() {
        let event = FeedEvent {
            seq: 9,
            kind: "DrawingActivated".into(),
            payload: json!({"drawing_id": "doc-1", "display_name": "A.dwg"}),
        };
        assert_eq!(
            event.drawing_activated(),
            Some(DrawingActivated {
                drawing_id: "doc-1".into(),
                display_name: "A.dwg".into(),
            })
        );
        let other = FeedEvent {
            seq: 10,
            kind: "LayersChanged".into(),
            payload: json!({"drawing_id": "doc-1", "fingerprint": "ab"}),
        };
        assert_eq!(other.drawing_activated(), None);
    }

    #[test]
    fn to_kit_def_converts_inches_to_mm() {
        let inch_sample = sample(1.0, 0.0, vec![line(0.0, [0.125, 0.25])]);
        let def = to_kit_def(&inch_sample, INCH);
        assert_close(def.lines[0].offset.x(), 0.125 * 25.4);
        assert_close(def.lines[0].offset.y(), 0.25 * 25.4);
    }

    #[test]
    fn to_kit_def_treats_bad_scale_and_angle_as_neutral() {
        let bad = sample(
            f64::NAN,
            f64::INFINITY,
            vec![line(f64::NAN, [f64::NAN, 1.0])],
        );
        let neutral = sample(1.0, 0.0, vec![line(0.0, [0.0, 1.0])]);
        let def = to_kit_def(&bad, 1.0);
        let expected = to_kit_def(&neutral, 1.0);
        assert_eq!(def, expected);
        assert!(def.lines[0].angle.is_finite());
        assert!(def.lines[0].offset.x().is_finite());

        let zero_scale = sample(0.0, 0.0, vec![line(0.0, [0.0, 1.0])]);
        assert_eq!(to_kit_def(&zero_scale, 1.0), expected);
    }

    #[test]
    fn merged_definition_flags_disagreement() {
        let defs = PatternDefinitions {
            name: "ANSI31".into(),
            samples: vec![
                sample(1.0, 0.0, vec![line(45.0, [0.0, 0.125])]),
                sample(1.0, 0.0, vec![line(45.0, [0.0, 0.2])]),
            ],
        };
        let (def, disagree) = merged_definition(&defs, INCH);
        assert!(disagree);
        assert_eq!(def, to_kit_def(&defs.samples[0], INCH));
    }

    #[test]
    fn merged_definition_agrees_across_scale_and_angle() {
        // Hatch B has scale 2 and offset 0.25: undoing the scale gives the same pattern.
        let defs = PatternDefinitions {
            name: "ANSI31".into(),
            samples: vec![
                sample(1.0, 0.0, vec![line(45.0, [0.0, 0.125])]),
                sample(2.0, 0.0, vec![line(45.0, [0.0, 0.25])]),
            ],
        };
        let (_, disagree) = merged_definition(&defs, INCH);
        assert!(!disagree);
    }

    #[test]
    fn merged_definition_with_no_samples_is_empty() {
        let defs = PatternDefinitions {
            name: "NONE".into(),
            samples: vec![],
        };
        let (def, disagree) = merged_definition(&defs, 1.0);
        assert!(def.lines.is_empty());
        assert!(!disagree);
    }

    #[test]
    fn a_drawing_in_feet_is_read_at_its_real_size() {
        // An 8" brick in a drawing whose unit is the foot is 2/3 of a unit long.
        let info: DrawingInfo = serde_json::from_value(json!({
            "drawing_id": "doc-1", "drawing_name": "A.dwg", "unit": "Inches", "mm_per_unit": 304.8,
        }))
        .unwrap();
        let brick = sample(1.0, 0.0, vec![line(90.0, [8.0 / 12.0, 0.0])]);
        let def = to_kit_def(&brick, info.mm_per_unit());
        assert_close(def.lines[0].offset.x(), 203.2);
    }

    #[test]
    fn a_drawing_in_meters_is_read_at_its_real_size() {
        let brick = sample(1.0, 0.0, vec![line(90.0, [0.2, 0.0])]);
        assert_close(to_kit_def(&brick, 1000.0).lines[0].offset.x(), 200.0);
    }

    #[test]
    fn autocads_cursor_is_read_and_may_be_missing() {
        let read = |text: &str| serde_json::from_str::<DrawingInfo>(text).unwrap().cursor;
        let info = r#"{"drawing_id":"d","drawing_name":"A","unit":"Inches","mm_per_unit":25.4"#;
        assert_eq!(read(&format!("{info}}}")), None);
        assert_eq!(read(&format!(r#"{info},"cursor":null}}"#)), None);
        let sent = r##""cursor":{"size":24,"pick_box":5,"color":"#7FFFBF"}"##;
        let cursor = read(&format!("{info},{sent}}}")).unwrap();
        assert_eq!((cursor.size, cursor.pick_box), (24, 5));
        assert_eq!(cursor.rgb(), Some([0x7F, 0xFF, 0xBF]));
        assert!(!cursor.tint, "an older plug-in does not say");
        let sent = r#""cursor":{"size":5,"pick_box":3,"color":null,"tint":true}"#;
        assert!(read(&format!("{info},{sent}}}")).unwrap().tint);
    }

    #[test]
    fn autocads_selection_look_is_read_and_colors_may_be_missing() {
        let read = |text: &str| serde_json::from_str::<DrawingInfo>(text).unwrap().selection;
        let info = r#"{"drawing_id":"d","drawing_name":"A","unit":"Inches","mm_per_unit":25.4"#;
        assert_eq!(read(&format!("{info}}}")), None);
        assert_eq!(read(&format!(r#"{info},"selection":null}}"#)), None);
        let sent = r##""selection":{"window":"#7FFFBF","crossing":"#212830","opacity":25}"##;
        let selection = read(&format!("{info},{sent}}}")).unwrap();
        assert_eq!(selection.window_rgb(), Some([0x7F, 0xFF, 0xBF]));
        assert_eq!(selection.crossing_rgb(), Some([0x21, 0x28, 0x30]));
        let partial = read(&format!(
            r##"{info},"selection":{{"window":null,"crossing":"#010203","opacity":0}}}}"##
        ))
        .unwrap();
        assert_eq!(partial.window_rgb(), None);
        assert_eq!(partial.crossing_rgb(), Some([1, 2, 3]));
        assert_eq!(partial.opacity, 0);
        let high = read(&format!(r#"{info},"selection":{{"opacity":200}}}}"#)).unwrap();
        assert_eq!(high.opacity, 200);
    }

    #[test]
    fn the_model_background_is_read_when_it_is_a_color() {
        let read = |background: serde_json::Value| {
            let mut info = json!({
                "drawing_id": "doc-1", "drawing_name": "A.dwg", "unit": "Inches", "mm_per_unit": 25.4,
            });
            if !background.is_null() {
                info["background"] = background;
            }
            serde_json::from_value::<DrawingInfo>(info)
                .unwrap()
                .background_rgb()
        };
        assert_eq!(read(json!("#212830")), Some([0x21, 0x28, 0x30]));
        assert_eq!(read(json!("#FFFFFF")), Some([255; 3]));
        for other in [
            json!(null),
            json!(""),
            json!("212830"),
            json!("#2128"),
            json!("#GG0000"),
            json!("#\u{e9}\u{e9}\u{e9}"),
        ] {
            assert_eq!(read(other.clone()), None, "{other}");
        }
    }

    #[test]
    fn the_title_colors_are_read_when_both_are_colors() {
        let look = |active: &str, inactive: &str| {
            TitleLook {
                active: active.into(),
                inactive: inactive.into(),
            }
            .rgb()
        };
        let both = Some([[0x22, 0x29, 0x33], [0x45, 0x4F, 0x61]]);
        assert_eq!(look("#222933", "#454F61"), both);
        assert_eq!(look("#222933", ""), None);
    }

    #[test]
    fn a_missing_or_bad_unit_size_falls_back_to_the_display_unit() {
        let info = |mm: Option<f64>, unit| DrawingInfo {
            drawing_id: String::new(),
            drawing_name: String::new(),
            unit,
            raw_mm_per_unit: mm,
            background: None,
            cursor: None,
            selection: None,
            title: None,
        };
        assert_close(info(None, DrawingUnit::Inches).mm_per_unit(), 25.4);
        assert_close(info(Some(0.0), DrawingUnit::Millimeters).mm_per_unit(), 1.0);
        assert_close(info(Some(-3.0), DrawingUnit::Inches).mm_per_unit(), 25.4);
        assert_close(
            info(Some(f64::NAN), DrawingUnit::Inches).mm_per_unit(),
            25.4,
        );
    }

    #[test]
    fn a_new_unit_size_is_noticed_and_float_noise_is_not() {
        let info = |unit, mm| DrawingInfo {
            drawing_id: "d".into(),
            drawing_name: "A".into(),
            unit,
            raw_mm_per_unit: Some(mm),
            background: None,
            cursor: None,
            selection: None,
            title: None,
        };
        let inches = info(DrawingUnit::Inches, 25.4);
        assert!(inches.same_units(&info(DrawingUnit::Inches, 25.399999999999995)));
        assert!(!inches.same_units(&info(DrawingUnit::Inches, 304.8)));
        assert!(!inches.same_units(&info(DrawingUnit::Millimeters, 1.0)));
    }

    #[test]
    fn inches_stay_exactly_inches_whatever_the_last_digit() {
        for text in ["25.4", "25.399999999999999", "25.399999999999995"] {
            let info: DrawingInfo = serde_json::from_str(&format!(
                r#"{{"drawing_id":"d","drawing_name":"A","unit":"Inches","mm_per_unit":{text}}}"#
            ))
            .unwrap();
            assert!(info.mm_per_unit() == 25.4, "{text}");
        }
    }

    #[test]
    fn an_applied_reply_without_failures_still_reads() {
        let reply: Response = serde_json::from_value(
            json!({"type": "Applied", "payload": {"applied": 2, "skipped_locked": 0}}),
        )
        .unwrap();
        assert_eq!(
            reply,
            Response::Applied {
                applied: 2,
                skipped_locked: 0,
                failed: 0,
                failure_reasons: None,
            }
        );
    }
}
