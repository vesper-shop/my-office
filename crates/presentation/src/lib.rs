//! Presentations on the DeckCraft engine. Positions and sizes are in slide points.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use deckcraft_engine::cmd::text::{caret_line, text_frame};
use deckcraft_engine::geom::Point;
use deckcraft_engine::model::Slide;
use deckcraft_engine::{DocState, PointerEvent, PointerKind, Session};
use deckcraft_text::Pos;
use image::RgbaImage;
use serde_json::{Value, json};

pub use deckcraft_engine::Mods;

pub const EXTENSIONS: &[&str] = &["pptx", "pptm", "potx", "ppsx", "ppt"];
pub const READ_ONLY: &[&str] = &["pptm", "ppt"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Down,
    Drag,
    Up,
    DoubleClick,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub selected: Vec<Frame>,
    /// Left, top, right, bottom.
    pub marquee: Option<[f64; 4]>,
    /// The corners of each selected stretch, turned with its shape.
    pub text: Vec<[[f64; 2]; 4]>,
    /// Underlines of the text an input method is composing, from start to end.
    pub composition: Vec<[[f64; 2]; 2]>,
    /// From top to bottom.
    pub caret: Option<[f64; 4]>,
}

/// Turned with its shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Clockwise from the top-left corner; corners are at even indices.
    pub handles: [[f64; 2]; 8],
    /// A locked shape or a line is not.
    pub resizable: bool,
    pub rotate: Option<[f64; 2]>,
}

/// An edited slide has another key. The weak reference keeps the slide's address from being given
/// to a later one, but not its content.
#[derive(Clone, Debug)]
pub struct SlideKey(Weak<Slide>);

impl PartialEq for SlideKey {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl Eq for SlideKey {}

impl Hash for SlideKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.as_ptr().hash(state);
    }
}

pub struct Presentation {
    session: Session,
}

impl Presentation {
    pub fn new() -> Self {
        let mut session = Session::new();
        // A new session always accepts a blank presentation.
        let _ = session.execute("file.new", &json!({}));
        if let Ok(doc) = session.doc_mut() {
            doc.saved_doc = doc.doc.clone();
        }
        Self { session }
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let mut session = Session::new();
        session
            .execute("file.open", &json!({ "path": path.to_string_lossy() }))
            .map_err(|e| e.to_string())?;
        Ok(Self { session })
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        self.run("file.saveAs", json!({ "path": path.to_string_lossy() }))
            .map(drop)
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.session.doc().ok()?.path.as_ref().map(PathBuf::from)
    }

    pub fn is_dirty(&self) -> bool {
        self.session.doc().is_ok_and(|doc| doc.is_dirty())
    }

    pub fn revision(&self) -> u64 {
        self.session.doc().map_or(0, |doc| doc.revision)
    }

    pub fn slide_count(&self) -> usize {
        self.session.doc().map_or(0, |doc| doc.doc.slides.len())
    }

    pub fn current_slide(&self) -> usize {
        self.session.doc().map_or(0, |doc| doc.selection.slide)
    }

    pub fn go(&mut self, index: usize) {
        let _ = self.run("slide.go", json!({ "index": index }));
    }

    pub fn slide_key(&self, index: usize) -> Option<SlideKey> {
        let doc = self.session.doc().ok()?;
        let slide = doc.doc.slides.get(index)?;
        Some(SlideKey(Arc::downgrade(slide)))
    }

    pub fn slide_size(&self) -> (f64, f64) {
        self.session.doc().map_or((960.0, 540.0), |doc| {
            (doc.doc.slide_size.width, doc.doc.slide_size.height)
        })
    }

    /// `scale` is in pixels per point; `edit` shows the prompts of empty placeholders.
    pub fn render(&self, index: usize, scale: f64, edit: bool) -> Option<RgbaImage> {
        let doc = self.session.doc().ok()?;
        if index >= doc.doc.slides.len() {
            return None;
        }
        let options = deckcraft_engine::render::RenderOpts {
            scale,
            edit,
            ..Default::default()
        };
        let image = deckcraft_engine::render::render_slide(&doc.doc, index, &options);
        RgbaImage::from_raw(image.width, image.height, image.pixels)
    }

    pub fn pointer(&mut self, gesture: Gesture, x: f64, y: f64, shift: bool, tolerance: f64) {
        let kind = match gesture {
            Gesture::Down => PointerKind::Down,
            Gesture::Drag => PointerKind::Drag,
            Gesture::Up => PointerKind::Up,
            Gesture::DoubleClick => PointerKind::DoubleClick,
        };
        let mods = Mods {
            shift,
            ..Mods::default()
        };
        let _ = self.session.pointer(PointerEvent {
            kind,
            x,
            y,
            mods,
            tol: tolerance,
            pressure: None,
        });
    }

    pub fn is_editing_text(&self) -> bool {
        self.session
            .doc()
            .is_ok_and(|doc| doc.selection.text.as_ref().is_some_and(|t| !t.notes))
    }

    pub fn overlay(&self) -> Overlay {
        let Ok(doc) = self.session.doc() else {
            return Overlay::default();
        };
        let selected = doc
            .selected_shapes()
            .into_iter()
            .map(|shape| {
                let xfrm = deckcraft_engine::cmd::xfrm_of(&doc.doc, &doc.selection, shape);
                let (handles, rotate) = deckcraft_engine::tools::box_handles(&xfrm);
                let resizable = !shape.locked && !shape.is_line();
                Frame {
                    handles: handles.map(corner),
                    resizable,
                    rotate: (resizable && doc.selection.text.is_none()).then(|| corner(rotate)),
                }
            })
            .collect();
        let caret = doc
            .selection
            .text
            .as_ref()
            .and_then(|text| caret_line(doc, text))
            .map(|(top, bottom)| [top.x, top.y, bottom.x, bottom.y]);
        let marquee = self.session.tool.marquee;
        let (text, composition) = marked_text(doc).unwrap_or_default();
        Overlay {
            selected,
            marquee: marquee.map(|r| [r.x0, r.y0, r.x1, r.y1]),
            text,
            composition,
            caret,
        }
    }

    /// Only for keys that type no character.
    pub fn key(&mut self, key: &str, mods: Mods) -> Result<(), String> {
        self.session
            .key(key, mods)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Replaces the composed text, or all text of a shape that is selected as a whole.
    pub fn insert(&mut self, text: &str) -> Result<(), String> {
        if self.is_composing() || text.is_empty() {
            self.session.commit_text(text)
        } else {
            self.session.type_text(text)
        }
        .map(drop)
        .map_err(|e| e.to_string())
    }

    /// Empty text cancels the composition.
    pub fn compose(&mut self, text: &str) -> Result<(), String> {
        self.session
            .compose_text(text, None)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    pub fn is_composing(&self) -> bool {
        self.session
            .doc()
            .is_ok_and(|doc| doc.composition.is_some())
    }

    pub fn run(&mut self, id: &str, params: Value) -> Result<Value, String> {
        self.session.execute(id, &params).map_err(|e| e.to_string())
    }

    /// Shortcuts as the engine writes them (`Cmd+D`), with their command ids.
    pub fn shortcuts() -> Vec<(&'static str, &'static str)> {
        deckcraft_engine::command_specs()
            .iter()
            .filter_map(|spec| Some((spec.shortcut?, spec.id)))
            .collect()
    }
}

impl Default for Presentation {
    fn default() -> Self {
        Self::new()
    }
}

fn corner(point: Point) -> [f64; 2] {
    [point.x, point.y]
}

type Quads = Vec<[[f64; 2]; 4]>;
type Lines = Vec<[[f64; 2]; 2]>;

fn marked_text(doc: &DocState) -> Option<(Quads, Lines)> {
    let selection = doc.selection.text.as_ref()?;
    let (layout, to_slide) = text_frame(doc, selection)?;
    let at = |(para, ch): (usize, usize)| Pos { para, ch };
    let place = |(x, y): (f64, f64)| corner(to_slide * Point::new(x, y));
    let (start, end) = selection.ordered();
    let quads = layout
        .selection_rects(at(start), at(end))
        .into_iter()
        .map(|r| [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(place))
        .collect();
    let composed = doc.composition.iter().flat_map(|text| {
        let (para, ch) = text.start;
        layout.composition_underlines(at((para, ch)), at((para, ch + text.len)))
    });
    let lines = composed
        .map(|(from, to, y)| [(from, y), (to, y)].map(place))
        .collect();
    Some((quads, lines))
}
