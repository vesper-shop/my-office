//! PDF documents on the PdfCraft engine.
//!
//! The engine owns parsing, rendering, edits with their history and incremental saving. This
//! crate exposes page sizes and rasters, page operations, comments, undo and saving to the shell.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use image::RgbaImage;
use pdfcraft_engine::{AddedText, DocId, Edit, NewAnnotation, Session, Shape, Style};
use pdfcraft_render::{PageRenderer, RenderRequest, RequestKind};

pub const EXTENSIONS: &[&str] = &["pdf"];

/// Size of typed text, in points.
pub const TEXT_SIZE: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Highlight,
    Ink,
}

impl Stroke {
    /// How the engine draws the mark: RGB in 0..1, opacity and line width in points.
    pub fn look(self) -> ([f64; 3], f64, f64) {
        let style = Style::default_for(&self.shape(Vec::new()));
        (style.color, style.opacity, style.width)
    }

    fn shape(self, strokes: Vec<Vec<[f64; 2]>>) -> Shape {
        match self {
            Stroke::Highlight => Shape::FreehandHighlight { strokes },
            Stroke::Ink => Shape::Ink { strokes },
        }
    }
}

pub struct Pdf {
    session: Session,
    id: DocId,
    /// Draws the document's display copy; rebuilt when an edit replaces that copy.
    renderer: Option<(Arc<Vec<u8>>, PageRenderer)>,
    /// An openly licensed font chosen for text the standard fonts can't draw.
    font: Option<Arc<Vec<u8>>>,
}

impl Pdf {
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut session = Session::new();
        let id = session
            .open(
                name,
                Some(path.to_string_lossy().into_owned()),
                Arc::new(bytes),
                None,
            )
            .map_err(|e| e.to_string())?;
        Ok(Self {
            session,
            id,
            renderer: None,
            font: None,
        })
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        let bytes = self
            .session
            .save_bytes(self.id)
            .map_err(|e| e.to_string())?;
        self.session
            .check_save(self.id, &bytes)
            .map_err(|e| e.to_string())?;
        // Replacing a file asks only for its folder's permission.
        if std::fs::metadata(path).is_ok_and(|file| file.permissions().readonly()) {
            return Err(format!("{}: the file is read-only", path.display()));
        }
        craft_atomic::atomic_write(path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        self.session
            .mark_saved(self.id, bytes, Some(path.to_string_lossy().into_owned()))
            .map_err(|e| e.to_string())
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.session.get(self.id)?.path.as_ref().map(PathBuf::from)
    }

    pub fn is_dirty(&self) -> bool {
        self.session.get(self.id).is_some_and(|doc| doc.dirty)
    }

    /// Changes whenever the rendered pages may differ.
    pub fn revision(&self) -> usize {
        self.session
            .get(self.id)
            .map_or(0, |doc| Arc::as_ptr(&doc.display) as usize)
    }

    /// Page sizes in points as displayed (cropped and rotated).
    pub fn page_sizes(&self) -> Vec<(f32, f32)> {
        let Some(doc) = self.session.get(self.id) else {
            return Vec::new();
        };
        doc.info
            .pages
            .iter()
            .map(|page| (page.width, page.height))
            .collect()
    }

    /// A page drawn at `scale` pixels per point.
    pub fn render_page(&mut self, index: usize, scale: f32) -> Option<RgbaImage> {
        let doc = self.session.get(self.id)?;
        let stale = self
            .renderer
            .as_ref()
            .is_none_or(|(bytes, _)| !Arc::ptr_eq(bytes, &doc.display));
        if stale {
            let config = self.session.render_config(self.id)?;
            self.renderer = Some((
                doc.display.clone(),
                PageRenderer::new(doc.display.clone(), config),
            ));
        }
        let (_, renderer) = self.renderer.as_mut()?;
        let page = renderer.render(RenderRequest {
            page: index,
            kind: RequestKind::Pixels,
            tile: None,
            scale,
            tag: 0,
            preview: false,
        });
        if page.error.is_some() {
            return None;
        }
        RgbaImage::from_raw(page.width, page.height, page.rgba.to_vec())
    }

    pub fn rotate(&mut self, page: usize, degrees: i64) -> Result<(), String> {
        self.apply(Edit::RotatePages {
            pages: vec![page],
            degrees,
        })
    }

    pub fn delete(&mut self, page: usize) -> Result<(), String> {
        self.apply(Edit::DeletePages { pages: vec![page] })
    }

    pub fn duplicate(&mut self, page: usize) -> Result<(), String> {
        self.apply(Edit::DuplicatePages {
            pages: vec![page],
            at: None,
        })
    }

    /// Adds a freehand mark through `points`, in displayed page points (y down).
    pub fn draw(&mut self, page: usize, stroke: Stroke, points: &[[f64; 2]]) -> Result<(), String> {
        let info = self.page_info(page)?;
        let strokes = vec![
            points
                .iter()
                .map(|[x, y]| info.view_to_user_f64(*x, *y))
                .collect(),
        ];
        self.comment(page, stroke.shape(strokes), String::new())
    }

    /// Adds `text` to the page's content with its top-left corner at `at`, in displayed page
    /// points, wrapping at the page's right edge. Without a chosen font ([`Pdf::use_font`]) the
    /// engine draws Latin, Greek and Cyrillic and refuses other scripts, rather than writing `?`.
    pub fn type_text(&mut self, page: usize, at: [f64; 2], text: &str) -> Result<(), String> {
        let (page_width, page_height) = *self
            .page_sizes()
            .get(page)
            .ok_or_else(|| format!("there is no page {}", page + 1))?;
        let font_resource = match self.font.clone() {
            Some(font) => Some(self.font_resource(page, &font)?),
            None => None,
        };
        // The engine's display space has y up from the page's bottom edge.
        let top = f64::from(page_height) - at[1];
        let right = f64::from(page_width).max(at[0] + TEXT_SIZE);
        let text = AddedText {
            rect: [at[0], top - TEXT_SIZE * 1.2, right, top],
            text: text.to_owned(),
            size: TEXT_SIZE,
            font_resource,
            ..AddedText::default()
        };
        self.apply(Edit::AddText { page, text })
    }

    /// Writes later text in `font` (TrueType or OpenType). The engine embeds only fonts whose
    /// licence allows it (OFL, Apache and the like) and says so when one doesn't.
    pub fn use_font(&mut self, page: usize, font: Vec<u8>) -> Result<(), String> {
        let font = Arc::new(font);
        self.font_resource(page, &font)?;
        self.font = Some(font);
        Ok(())
    }

    /// The page's resource name for `font`, registering the font on the page first if needed.
    fn font_resource(&mut self, page: usize, font: &Arc<Vec<u8>>) -> Result<String, String> {
        let find = |pdf: &Self| {
            pdf.session.get(pdf.id).and_then(|doc| {
                doc.text_editor_fonts(page)
                    .into_iter()
                    .find(|f| {
                        f.bytes == **font && !f.choice_only && !f.resource.starts_with("PCApproved")
                    })
                    .map(|f| f.resource)
            })
        };
        if let Some(resource) = find(self) {
            return Ok(resource);
        }
        self.apply(Edit::RegisterTextFont {
            page,
            bytes: font.clone(),
        })?;
        find(self).ok_or_else(|| "the font was not added to the page".to_owned())
    }

    fn comment(&mut self, page: usize, shape: Shape, contents: String) -> Result<(), String> {
        let style = Style::default_for(&shape);
        self.apply(Edit::AddAnnotation(NewAnnotation {
            page,
            shape,
            style,
            contents,
            author: std::env::var("USER").unwrap_or_default(),
        }))
    }

    fn page_info(&self, page: usize) -> Result<pdfcraft_render::PageInfo, String> {
        self.session
            .get(self.id)
            .and_then(|doc| doc.info.pages.get(page).cloned())
            .ok_or_else(|| format!("there is no page {}", page + 1))
    }

    pub fn undo(&mut self) -> Result<(), String> {
        self.session
            .undo(self.id)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    pub fn redo(&mut self) -> Result<(), String> {
        self.session
            .redo(self.id)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    fn apply(&mut self, edit: Edit) -> Result<(), String> {
        self.session.apply(self.id, edit).map_err(|e| e.to_string())
    }
}
