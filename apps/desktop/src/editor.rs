//! The four editors behind one file-tab contract, and the toolbar and status bar they share.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Selectable, Sizable};
use gpui_kit::*;

mod caret;
mod clipboard;
mod document;
mod keys;
mod pages;
mod pdf;
mod presentation;
mod raster;
mod spreadsheet;

use self::document::DocumentView;
use self::pdf::PdfView;
use self::presentation::PresentationView;
use self::spreadsheet::SpreadsheetView;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,
    Spreadsheet,
    Presentation,
    Pdf,
}

impl Kind {
    pub fn of(path: &Path) -> Option<Kind> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        let has = |list: &[&str]| list.contains(&ext.as_str());
        if has(::pdf::EXTENSIONS) {
            Some(Kind::Pdf)
        } else if has(::spreadsheet::EXTENSIONS) {
            Some(Kind::Spreadsheet)
        } else if has(::presentation::EXTENSIONS) {
            Some(Kind::Presentation)
        } else if has(::document::EXTENSIONS) {
            Some(Kind::Document)
        } else {
            None
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Kind::Document => IconName::FileText,
            Kind::Spreadsheet => IconName::Sheet,
            Kind::Presentation => IconName::Presentation,
            Kind::Pdf => IconName::FileType,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Document => "Document",
            Kind::Spreadsheet => "Spreadsheet",
            Kind::Presentation => "Presentation",
            Kind::Pdf => "PDF",
        }
    }

    /// The format a new file of this kind is saved in.
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Document => "docx",
            Kind::Spreadsheet => "xlsx",
            Kind::Presentation => "pptx",
            Kind::Pdf => "pdf",
        }
    }
}

pub trait FileView: Render + Focusable {
    fn path(&self) -> Option<PathBuf>;
    fn is_dirty(&self) -> bool;
    fn save(&mut self, path: &Path) -> Result<(), String>;
    fn zoom(&mut self, direction: i32, window: &mut Window, cx: &mut Context<Self>);
}

#[derive(Clone)]
pub enum Editor {
    Document(Entity<DocumentView>),
    Spreadsheet(Entity<SpreadsheetView>),
    Presentation(Entity<PresentationView>),
    Pdf(Entity<PdfView>),
}

/// Runs `$body` with `$view` bound to the editor's entity, whatever its kind.
macro_rules! each {
    ($editor:expr, $view:ident => $body:expr) => {
        match $editor {
            Editor::Document($view) => $body,
            Editor::Spreadsheet($view) => $body,
            Editor::Presentation($view) => $body,
            Editor::Pdf($view) => $body,
        }
    };
}

impl Editor {
    pub fn new(kind: Kind, window: &mut Window, cx: &mut App) -> Option<Editor> {
        Some(match kind {
            Kind::Document => Editor::Document(
                cx.new(|cx| DocumentView::new(::document::Document::new(), window, cx)),
            ),
            Kind::Spreadsheet => Editor::Spreadsheet(
                cx.new(|cx| SpreadsheetView::new(::spreadsheet::Workbook::new(), window, cx)),
            ),
            Kind::Presentation => {
                Editor::Presentation(cx.new(|cx| {
                    PresentationView::new(::presentation::Presentation::new(), window, cx)
                }))
            }
            Kind::Pdf => return None,
        })
    }

    pub fn open(path: &Path, window: &mut Window, cx: &mut App) -> Result<Editor, String> {
        let kind = Kind::of(path)
            .ok_or_else(|| format!("{} is not a format Office opens", path.display()))?;
        Ok(match kind {
            Kind::Document => {
                let doc = ::document::Document::open(path)?;
                Editor::Document(cx.new(|cx| DocumentView::new(doc, window, cx)))
            }
            Kind::Spreadsheet => {
                let book = ::spreadsheet::Workbook::open(path)?;
                Editor::Spreadsheet(cx.new(|cx| SpreadsheetView::new(book, window, cx)))
            }
            Kind::Presentation => {
                let deck = ::presentation::Presentation::open(path)?;
                Editor::Presentation(cx.new(|cx| PresentationView::new(deck, window, cx)))
            }
            Kind::Pdf => {
                let pdf = ::pdf::Pdf::open(path)?;
                Editor::Pdf(cx.new(|cx| PdfView::new(pdf, window, cx)))
            }
        })
    }

    pub fn kind(&self) -> Kind {
        match self {
            Editor::Document(_) => Kind::Document,
            Editor::Spreadsheet(_) => Kind::Spreadsheet,
            Editor::Presentation(_) => Kind::Presentation,
            Editor::Pdf(_) => Kind::Pdf,
        }
    }

    pub fn path(&self, cx: &App) -> Option<PathBuf> {
        each!(self, view => view.read(cx).path())
    }

    pub fn is_dirty(&self, cx: &App) -> bool {
        each!(self, view => view.read(cx).is_dirty())
    }

    pub fn title(&self, cx: &App) -> SharedString {
        match self.path(cx) {
            Some(path) => path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
                .into(),
            None => format!("Untitled {}", self.kind().label().to_lowercase()).into(),
        }
    }

    pub fn save(&self, path: &Path, cx: &mut App) -> Result<(), String> {
        each!(self, view => view.update(cx, |view, cx| {
            let saved = view.save(path);
            cx.notify();
            saved
        }))
    }

    pub fn zoom(&self, direction: i32, window: &mut Window, cx: &mut App) {
        each!(self, view => view.update(cx, |view, cx| view.zoom(direction, window, cx)))
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        each!(self, view => window.focus(&view.focus_handle(cx), cx))
    }

    pub fn view(&self) -> AnyView {
        each!(self, view => view.clone().into())
    }

    pub fn entity_id(&self) -> EntityId {
        each!(self, view => view.entity_id())
    }
}

pub fn toolbar(cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_0p5()
        .h(px(40.0))
        .px_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
}

pub fn tool(id: &'static str, icon: IconName, tooltip: &'static str) -> Button {
    Button::new(id).icon(icon).ghost().small().tooltip(tooltip)
}

/// A toolbar toggle that shows whether its formatting is on.
pub fn toggle(id: &'static str, icon: IconName, tooltip: &'static str, on: bool) -> Button {
    tool(id, icon, tooltip).selected(on)
}

pub fn separator(cx: &App) -> Div {
    div().mx_1p5().w_px().h(px(18.0)).bg(cx.theme().border)
}

/// The line of facts below an editor (page, selection, zoom).
pub fn status_bar(cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_4()
        .h(px(26.0))
        .px_3()
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
}

pub fn canvas_color(cx: &App) -> Hsla {
    cx.theme().muted
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn extensions_choose_the_engine() {
        let kind = |name: &str| Kind::of(Path::new(name));
        assert_eq!(kind("a.DOCX"), Some(Kind::Document));
        assert_eq!(kind("notes.txt"), Some(Kind::Document));
        assert_eq!(kind("data.csv"), Some(Kind::Spreadsheet));
        assert_eq!(kind("deck.pptx"), Some(Kind::Presentation));
        assert_eq!(kind("scan.pdf"), Some(Kind::Pdf));
        assert_eq!(kind("photo.heic"), None);
    }
}
