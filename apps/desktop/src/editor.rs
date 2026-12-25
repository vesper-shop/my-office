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
    /// Another tab came to the front: frees what only a visible view needs.
    fn hide(&mut self) {}
}

#[derive(Clone)]
pub enum Editor {
    Document(Entity<DocumentView>),
    Spreadsheet(Entity<SpreadsheetView>),
    Presentation(Entity<PresentationView>),
    Pdf(Entity<PdfView>),
}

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

/// A file's contents without a view, so it can be read off the main thread.
pub enum File {
    Document(Box<::document::Document>),
    Spreadsheet(Box<::spreadsheet::Workbook>),
    Presentation(Box<::presentation::Presentation>),
    Pdf(Box<::pdf::Pdf>),
}

impl File {
    pub fn read(path: &Path) -> Result<File, String> {
        match Kind::of(path) {
            Some(Kind::Document) => {
                ::document::Document::open(path).map(|doc| File::Document(Box::new(doc)))
            }
            Some(Kind::Spreadsheet) => {
                ::spreadsheet::Workbook::open(path).map(|book| File::Spreadsheet(Box::new(book)))
            }
            Some(Kind::Presentation) => ::presentation::Presentation::open(path)
                .map(|deck| File::Presentation(Box::new(deck))),
            Some(Kind::Pdf) => ::pdf::Pdf::open(path).map(|pdf| File::Pdf(Box::new(pdf))),
            None => Err(format!("{} is not a format Office opens", path.display())),
        }
    }
}

impl Editor {
    pub fn new(file: File, window: &mut Window, cx: &mut App) -> Editor {
        match file {
            File::Document(doc) => {
                Editor::Document(cx.new(|cx| DocumentView::new(*doc, window, cx)))
            }
            File::Spreadsheet(book) => {
                Editor::Spreadsheet(cx.new(|cx| SpreadsheetView::new(*book, window, cx)))
            }
            File::Presentation(deck) => {
                Editor::Presentation(cx.new(|cx| PresentationView::new(*deck, window, cx)))
            }
            File::Pdf(pdf) => Editor::Pdf(cx.new(|cx| PdfView::new(*pdf, window, cx))),
        }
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

    /// Where saving writes without asking: nowhere for a format that the engine only reads.
    pub fn target(&self, cx: &App) -> Option<PathBuf> {
        let read_only = match self.kind() {
            Kind::Document => ::document::READ_ONLY,
            Kind::Spreadsheet => ::spreadsheet::READ_ONLY,
            Kind::Presentation => ::presentation::READ_ONLY,
            Kind::Pdf => &[],
        };
        self.path(cx).filter(|path| {
            let extension = path.extension().unwrap_or_default().to_string_lossy();
            !read_only.contains(&extension.to_ascii_lowercase().as_str())
        })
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

    pub fn hide(&self, cx: &mut App) {
        each!(self, view => view.update(cx, |view, _| view.hide()))
    }

    pub fn view(&self) -> AnyView {
        each!(self, view => view.clone().into())
    }

    pub fn entity_id(&self) -> EntityId {
        each!(self, view => view.entity_id())
    }
}

pub fn toolbar() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_0p5()
        .h(px(40.0))
        .px_3()
}

pub fn tool(id: &'static str, icon: IconName, tooltip: &'static str) -> Button {
    Button::new(id).icon(icon).ghost().small().tooltip(tooltip)
}

pub fn toggle(id: &'static str, icon: IconName, tooltip: &'static str, on: bool) -> Button {
    tool(id, icon, tooltip).selected(on)
}

pub fn separator(cx: &App) -> Div {
    div().mx_1p5().w_px().h(px(18.0)).bg(cx.theme().border)
}

pub fn status_bar(cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_4()
        .h(px(30.0))
        .px_4()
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
    fn engine_by_extension() {
        let kind = |name: &str| Kind::of(Path::new(name));
        assert_eq!(kind("a.DOCX"), Some(Kind::Document));
        assert_eq!(kind("notes.txt"), Some(Kind::Document));
        assert_eq!(kind("data.csv"), Some(Kind::Spreadsheet));
        assert_eq!(kind("deck.pptx"), Some(Kind::Presentation));
        assert_eq!(kind("scan.pdf"), Some(Kind::Pdf));
        assert_eq!(kind("photo.heic"), None);
    }
}
