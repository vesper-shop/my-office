//! Editing the active cell, in place or in the formula bar. Both share one input, and the
//! engine's `cell.set` enters its text.

use std::ops::Range;

use gpui_kit::component::input::Textarea;
use gpui_kit::component::{ActiveTheme, Sizable, Size};
use gpui_kit::*;

use super::SpreadsheetView;
use super::paint::{LINE, TEXT};

const BORDER: Pixels = px(2.0);
/// The input scrolls its text to keep this much free behind the caret.
const CARET_ROOM: Pixels = px(12.0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Editing {
    Cell,
    Bar,
}

impl SpreadsheetView {
    pub(super) fn show_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.book.input(self.book.selection().0);
        self.input
            .update(cx, |input, cx| input.set_value(value, window, cx));
    }

    /// `text` takes the place of the cell's input.
    pub(super) fn begin_edit(
        &mut self,
        text: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing = Some(Editing::Cell);
        self.input.update(cx, |input, cx| {
            if let Some(text) = text {
                input.set_value("", window, cx);
                input.insert(text.to_string(), window, cx);
            } else {
                let end = input.value().len();
                input.set_selected_range(end..end, cx);
            }
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// False if the engine rejects the text, which stays open for correction.
    pub(super) fn finish_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.editing.is_none() {
            return true;
        }
        cx.notify();
        let (active, _) = self.book.selection();
        let value = self.input.read(cx).value();
        if value != self.book.input(active) {
            self.error = self.book.set(active, &value).err();
            if self.error.is_some() {
                return false;
            }
        }
        self.close_editor(window, cx);
        true
    }

    /// Drops the typed text.
    pub(super) fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.draft = None;
        self.error = None;
        self.show_input(window, cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn editor(&self, size: Size) -> Textarea {
        Textarea::new(&self.input).with_size(size).appearance(false)
    }

    /// Its border lies outside the cell.
    pub(super) fn render_editor(&self, window: &Window, cx: &App) -> impl IntoElement {
        let grid = self.grid();
        let bounds = grid.bounds(self.book.selection().0);
        let corner = grid.area((0.0, 0.0), (0.0, 0.0)).origin;
        let origin = bounds.origin - corner;
        let (text, line) = (px(TEXT * self.zoom), px(LINE * self.zoom));
        let value = self.input.read(cx).value();
        let mut run = window.text_style().to_run(0);
        let (mut width, mut lines) = (px(0.0), 0.0);
        for row in value.split('\n') {
            run.len = row.len();
            let row = SharedString::from(row.to_string());
            let row = window
                .text_system()
                .shape_line(row, text, &[run.clone()], None);
            width = width.max(row.width());
            lines += 1.0;
        }
        let height = line * lines;
        let input = Size::XSmall;
        let room = 2.0 * input.input_px() + CARET_ROOM;
        div()
            .absolute()
            .left(corner.x - BORDER)
            .top(corner.y - BORDER)
            .right_0()
            .bottom_0()
            .overflow_hidden()
            .child(
                div()
                    .occlude()
                    .absolute()
                    .left(origin.x)
                    .top(origin.y)
                    .w(bounds.size.width.max(width + room) + 2.0 * BORDER)
                    .h(bounds.size.height.max(height) + 2.0 * BORDER)
                    .flex()
                    .items_end()
                    .bg(white())
                    .border(BORDER)
                    .border_color(cx.theme().ring)
                    .child(
                        self.editor(input)
                            .h(height)
                            .text_color(black())
                            .text_size(text)
                            .line_height(line),
                    ),
            )
    }
}

/// Typing on the grid, also with an input method, starts editing the active cell. From then on
/// the cell's own input receives the text.
impl EntityInputHandler for SpreadsheetView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.begin_edit(Some(text), window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.begin_edit(Some(""), window, cx);
        self.input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, text, selected, window, cx)
        });
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(self.grid().bounds(self.book.selection().0) + bounds.origin)
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::TestInput;
    use serde_json::json;

    use super::super::tests::Sheet;
    use super::*;
    use ::spreadsheet::{Cell, Workbook};

    #[gpui_kit::test]
    fn typed_values_and_formulas(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.press("4 2 enter = a 1 * 2 enter up");
        assert_eq!(
            (sheet.text("A1"), sheet.text("A2")),
            ("42".into(), "84".into())
        );
        assert_eq!(sheet.selected(), "A2");
        assert_eq!(sheet.input_text(), "=A1*2");
    }

    #[gpui_kit::test]
    fn rejected_formula(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.press("= s u m ( enter");
        assert_eq!(sheet.selected(), "A1");
        assert_eq!(sheet.input_text(), "=sum(");
        assert!(sheet.view(|view| view.error.is_some()));
        sheet.press("1 ) enter");
        assert_eq!(sheet.text("A1"), "1");
        assert!(sheet.view(|view| view.error.is_none()));
    }

    #[gpui_kit::test]
    fn cancelled_edit(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.press("7 enter up 8 escape");
        assert_eq!(sheet.text("A1"), "7");
        assert_eq!(sheet.input_text(), "7");
        sheet.press("f2 9 enter");
        assert_eq!(sheet.text("A1"), "79");
    }

    #[gpui_kit::test]
    fn text_of_several_lines(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        book.set(Cell::default(), "one\ntwo").unwrap();
        let mut sheet = Sheet::open(book, cx);
        sheet.press("f2 ! enter");
        let input = sheet.view(|view| view.book.input(Cell::default()));
        assert_eq!(input, "one\ntwo!");
    }

    #[gpui_kit::test]
    fn spaces(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.press("space a space b tab");
        assert_eq!(sheet.text("A1"), " a b");
        assert_eq!(sheet.selected(), "B1");
    }

    #[gpui_kit::test]
    fn composed_text(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        let view = sheet.view.clone();
        sheet.step(|window, cx| {
            let handler = ElementInputHandler::new(Bounds::default(), view);
            TestInput::new(handler, window).compose_text(None, "n", None, cx);
        });
        assert!(sheet.view(|view| view.editing == Some(Editing::Cell)));
        assert_eq!(sheet.input_text(), "n");
        let input = sheet.view(|view| view.input.clone());
        sheet.step(|window, cx| {
            let handler = ElementInputHandler::new(Bounds::default(), input);
            let mut input = TestInput::new(handler, window);
            input.compose_text(None, "ni hao", None, cx);
            input.commit_text("你好", cx);
        });
        sheet.press("enter");
        assert_eq!(sheet.text("A1"), "你好");
    }

    #[gpui_kit::test]
    fn text_kept_by_other_actions(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.press("1");
        sheet.click(Cell::new(2, 1), Modifiers::default());
        assert_eq!(sheet.text("A1"), "1");
        sheet.press("2");
        sheet.run("home.bold", json!({}));
        assert_eq!(sheet.text("B3"), "2");
        sheet.press("3");
        sheet.run("home.insertSheet", json!({}));
        sheet.run("sheet.activate", json!({ "sheet": 0 }));
        assert_eq!(sheet.text("B3"), "3");
    }

    #[gpui_kit::test]
    fn entry_within_a_selection(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.press("shift-right shift-down 1 tab 2 tab 3 tab 4 tab");
        let texts = ["A1", "B1", "A2", "B2"].map(|cell| sheet.text(cell));
        assert_eq!(texts, ["1", "2", "3", "4"]);
        assert_eq!(sheet.selected(), "A1:B2");
    }
}
