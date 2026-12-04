//! Presentations on the DeckCraft engine.
//!
//! The engine owns slides, shapes, text layout, pointer tools and file formats. This crate
//! exposes what the shell draws and forwards: slide rasters, the selection and insertion point in
//! slide points, pointer events and command dispatch.

use std::path::{Path, PathBuf};

use deckcraft_engine::model::Shape;
use deckcraft_engine::{Mods, PointerEvent, PointerKind, Session};
use image::RgbaImage;
use serde_json::{Value, json};

pub const EXTENSIONS: &[&str] = &["pptx", "pptm", "potx", "ppsx", "ppt", "odp"];

/// A pointer gesture, in slide points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Down,
    Drag,
    Up,
    DoubleClick,
}

/// What the shell draws over a slide, in slide points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub selected: Vec<Frame>,
    /// The insertion point as a line from top to bottom, while editing text.
    pub caret: Option<[f64; 4]>,
}

/// A selected shape's frame, turned with the shape, as the engine hit-tests it.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Resize handles clockwise from the top-left corner; corners are at even indices.
    pub handles: [[f64; 2]; 8],
    /// Whether dragging the handles resizes the shape (a locked shape or a line has none).
    pub resizable: bool,
    /// The rotation handle above the top edge, when the shape can be turned.
    pub rotate: Option<[f64; 2]>,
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

    /// Identifies a slide's content: it changes whenever the slide is edited.
    pub fn slide_key(&self, index: usize) -> Option<usize> {
        let doc = self.session.doc().ok()?;
        doc.doc
            .slides
            .get(index)
            .map(|slide| std::sync::Arc::as_ptr(slide) as usize)
    }

    /// Slide size in points.
    pub fn slide_size(&self) -> (f64, f64) {
        self.session.doc().map_or((960.0, 540.0), |doc| {
            (doc.doc.slide_size.width, doc.doc.slide_size.height)
        })
    }

    /// A slide drawn at `scale` pixels per point, with empty placeholders' prompts when `edit`.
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
        let Some(slide) = doc.doc.slides.get(doc.selection.slide) else {
            return Overlay::default();
        };
        let selected = doc
            .selection
            .shapes
            .iter()
            .filter_map(|id| find(&slide.shapes, *id))
            .map(|shape| {
                let xfrm = deckcraft_engine::cmd::xfrm_of(&doc.doc, &doc.selection, shape);
                let (handles, rotate) = deckcraft_engine::tools::box_handles(&xfrm);
                let resizable = !shape.locked && !shape.is_line();
                Frame {
                    handles: handles.map(|p| [p.x, p.y]),
                    resizable,
                    rotate: (resizable && doc.selection.text.is_none())
                        .then_some([rotate.x, rotate.y]),
                }
            })
            .collect();
        let caret = doc
            .selection
            .text
            .as_ref()
            .and_then(|t| deckcraft_engine::cmd::text::caret_line(doc, t))
            .map(|(top, bottom)| [top.x, top.y, bottom.x, bottom.y]);
        Overlay { selected, caret }
    }

    pub fn insert(&mut self, text: &str) -> Result<(), String> {
        self.run("text.insert", json!({ "text": text })).map(drop)
    }

    pub fn run(&mut self, id: &str, params: Value) -> Result<Value, String> {
        self.session.execute(id, &params).map_err(|e| e.to_string())
    }

    /// Default shortcuts as the engine declares them (`Cmd+D`), with their command ids.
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

fn find(shapes: &[Shape], id: deckcraft_engine::model::ShapeId) -> Option<&Shape> {
    shapes.iter().find(|shape| shape.id == id)
}
