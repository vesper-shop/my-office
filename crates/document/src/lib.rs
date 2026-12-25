//! Word-processing documents on the WordCraft engine.
//!
//! The engine owns the document model, layout, editing commands and file formats. This crate
//! exposes the narrow surface the desktop shell needs: page rasters, caret and selection geometry
//! in page points, pointer placement and command dispatch.

use std::path::Path;

use image::RgbaImage;
use serde_json::{Value, json};
use wordcraft_engine::Region;
use wordcraft_engine::Session;
use wordcraft_render::RenderOptions;

pub use wordcraft_engine::io::OPEN_EXTS as EXTENSIONS;
pub const READ_ONLY: &[&str] = &["doc", "dot"];

/// A rectangle on one page, in page points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageRect {
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub style: String,
}

pub struct Document {
    session: Session,
}

impl Document {
    pub fn new() -> Self {
        let region = Region::from_locale_vars(|name| std::env::var(name).ok(), || None);
        let mut session = Session::new(wordcraft_engine::doc::Document::new());
        session.system_region = region;
        session.doc = session.normal_document();
        session.dirty = false;
        Self { session }
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let mut document = Self::new();
        document.run("file.open", json!({ "path": path.to_string_lossy() }))?;
        // Laid out here, off the main thread: it takes far longer than reading.
        document.session.layout();
        Ok(document)
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        self.run("file.save", json!({ "path": path.to_string_lossy() }))
            .map(drop)
    }

    pub fn path(&self) -> Option<&Path> {
        self.session.path.as_deref()
    }

    pub fn is_dirty(&self) -> bool {
        self.session.dirty
    }

    pub fn text(&self) -> String {
        let bytes =
            wordcraft_engine::io::save_bytes("text.txt", &self.session.doc).unwrap_or_default();
        String::from_utf8_lossy(&bytes).replace("\r\n", "\n")
    }

    /// Changes whenever the rendered pages may differ.
    pub fn revision(&self) -> (u64, u64) {
        (self.session.document_id(), self.session.rev())
    }

    /// Page sizes in points, in reading order.
    pub fn page_sizes(&mut self) -> Vec<(f32, f32)> {
        self.session
            .layout()
            .pages
            .iter()
            .map(|page| (page.w, page.h))
            .collect()
    }

    /// A page drawn at `scale` pixels per point.
    pub fn render_page(&mut self, index: usize, scale: f32) -> Option<RgbaImage> {
        let layout = self.session.layout();
        let page = layout.pages.get(index)?;
        // macOS-style glyph darkening suits Retina rasters; at 1× it reads as bold.
        let options = RenderOptions {
            text_darkening: if cfg!(target_os = "macos") && scale >= 2.0 {
                1.0
            } else {
                0.0
            },
            ..RenderOptions::default()
        };
        let raster = wordcraft_render::render_page(&self.session.doc, page, scale, &options);
        RgbaImage::from_raw(raster.width, raster.height, raster.pixels)
    }

    pub fn caret(&mut self) -> Option<PageRect> {
        let layout = self.session.layout();
        let caret = layout.caret_on(&self.session.sel.focus, self.session.page_hint)?;
        Some(PageRect {
            page: caret.page,
            x: caret.x,
            y: caret.top,
            width: caret.width.max(1.0),
            height: caret.height,
        })
    }

    pub fn selection(&mut self) -> Vec<PageRect> {
        let selection = self.session.sel_ends().clone();
        if selection.anchor == selection.focus {
            return Vec::new();
        }
        let layout = self.session.layout();
        layout
            .selection_rects(
                &self.session.doc,
                &selection.anchor,
                &selection.focus,
                self.session.page_hint,
            )
            .into_iter()
            .map(|(page, r)| PageRect {
                page,
                x: r.x,
                y: r.y,
                width: r.w,
                height: r.h,
            })
            .collect()
    }

    pub fn place(&mut self, page: usize, x: f32, y: f32, extend: bool) {
        // A point between paragraphs has no text under it; the caret stays where it was.
        let _ = self.run(
            "caret.set",
            json!({ "page": page, "x": x, "y": y, "extend": extend }),
        );
    }

    pub fn insert(&mut self, text: &str) -> Result<(), String> {
        self.run("text.insert", json!({ "text": text })).map(drop)
    }

    pub fn run(&mut self, id: &str, params: Value) -> Result<Value, String> {
        self.session.run(id, &params).map_err(|e| e.to_string())
    }

    pub fn format(&mut self) -> Format {
        let state = self.run("format.state", json!({})).unwrap_or_default();
        let flag = |key: &str| state[key].as_bool().unwrap_or(false);
        Format {
            bold: flag("bold"),
            italic: flag("italic"),
            underline: flag("underline"),
            strike: flag("strike"),
            style: state["styleName"].as_str().unwrap_or_default().to_string(),
        }
    }

    /// Shortcuts as the engine writes them (`Mod+B`), with their command ids.
    pub fn shortcuts() -> Vec<(&'static str, &'static str)> {
        let registry = wordcraft_engine::cmd::registry();
        registry
            .all()
            .iter()
            .flat_map(|spec| {
                spec.shortcut
                    .split(" / ")
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| {
                        if cfg!(target_os = "macos") {
                            Some(s)
                        } else {
                            word_arrows(s)
                        }
                    })
                    .map(move |s| (s, spec.id))
            })
            .collect()
    }
}

/// The engine's arrow keys are those of macOS. Elsewhere Word passes words with Ctrl, and moves
/// paragraphs with Alt+Shift.
fn word_arrows(shortcut: &'static str) -> Option<&'static str> {
    match shortcut {
        "Mod+Left" | "Mod+Right" => None,
        "Alt+Left" => Some("Mod+Left"),
        "Alt+Right" => Some("Mod+Right"),
        "Ctrl+Shift+Left" => Some("Alt+Shift+Left"),
        "Ctrl+Shift+Right" => Some("Alt+Shift+Right"),
        "Ctrl+Shift+Up" => Some("Alt+Shift+Up"),
        "Ctrl+Shift+Down" => Some("Alt+Shift+Down"),
        _ => Some(shortcut),
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}
