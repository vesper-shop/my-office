use ::spreadsheet::Cell;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::SpreadsheetView;
use super::editing::Editing;
use super::grid::Part;
use super::paint::Painter;

impl SpreadsheetView {
    pub(super) fn render_grid(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        div()
            .flex_1()
            .relative()
            .overflow_hidden()
            .bg(white())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(container_query(move |size, window, cx| {
                view.update(cx, |view, cx| view.render_cells(size, window, cx))
            }))
    }

    fn render_cells(
        &mut self,
        size: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        self.scroll = self.grid().bounded(size);
        let view = cx.entity();
        div()
            .size_full()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        view.update(cx, |view, cx| view.paint(bounds, window, cx))
                    },
                )
                .size_full(),
            )
            .when(self.editing == Some(Editing::Cell), |d| {
                d.child(self.render_editor(window, cx))
            })
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.bounds = bounds;
        let painter = Painter {
            grid: self.grid(),
            origin: bounds.origin,
            font: window.text_style().font(),
            typed: self.editing.map(|editing| match editing {
                Editing::Cell => SharedString::default(),
                Editing::Bar => self.input.read(cx).value(),
            }),
        };
        painter.paint(bounds.size, window, cx);
        window.handle_input(
            &self.focus,
            ElementInputHandler::new(bounds, cx.entity()),
            cx,
        );
        if self.dragging.is_some() {
            let view = cx.entity();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() {
                    view.update(cx, |view, cx| view.on_drag(event, window, cx));
                }
            });
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The press decides itself whether the grid or the cell's editor has the focus.
        window.prevent_default();
        if !self.finish_edit(window, cx) {
            return;
        }
        window.focus(&self.focus, cx);
        let (part, cell) = self.grid().hit(event.position - self.bounds.origin);
        let active = match part {
            _ if event.modifiers.shift => self.book.selection().0,
            Part::Cells => cell,
            Part::Rows => Cell::new(cell.row, 0),
            Part::Columns => Cell::new(0, cell.col),
            Part::Sheet => self.book.selection().0,
        };
        self.select(part, active, cell, window, cx);
        let edit = part == Part::Cells && event.click_count == 2;
        self.dragging = (!edit).then_some(part);
        if edit {
            self.begin_edit(None, window, cx);
        }
    }

    /// Beyond the grid, the drag scrolls it.
    fn on_drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(part) = self
            .dragging
            .filter(|_| event.pressed_button == Some(MouseButton::Left))
        else {
            self.dragging = None;
            return;
        };
        let (_, cell) = self.grid().hit(event.position - self.bounds.origin);
        let (active, range) = self.book.selection();
        if part.range(active, cell) != range {
            self.select(part, active, cell, window, cx);
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(20.0));
        self.scroll.x -= f64::from(f32::from(delta.x) / self.zoom);
        self.scroll.y -= f64::from(f32::from(delta.y) / self.zoom);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use serde_json::json;

    use super::super::tests::Sheet;
    use super::*;
    use ::spreadsheet::{Range, Workbook};

    #[gpui_kit::test]
    fn last_cell(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        let last = Range::all().end;
        sheet.scroll(-1e9, -1e9);
        assert_eq!(sheet.click(last, Modifiers::default()), last);
        sheet.press("up");
        assert_eq!(sheet.view(|view| view.book.selection().0.row), last.row - 1);

        let top = |sheet: &Sheet| sheet.view(|view| view.grid().rows.start(last.row));
        let before = top(&sheet);
        sheet.scroll(0.0, 1.0);
        assert_eq!(top(&sheet) - before, 1.0);
    }

    #[gpui_kit::test]
    fn wheel(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.scroll(0.0, 200.0);
        assert_eq!(sheet.view(|view| view.scroll), Point::default());
        sheet.scroll(0.0, -200.0);
        assert_eq!(sheet.view(|view| view.scroll), point(0.0, 200.0));
    }

    #[gpui_kit::test]
    fn headers(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        let row = sheet.view(|view| view.grid().bounds(Cell::new(3, 0)).center().y);
        let column = sheet.view(|view| view.grid().bounds(Cell::new(0, 2)).center().x);
        sheet.click_at(point(px(10.0), row), Modifiers::default(), 1);
        assert_eq!(sheet.selected(), "4:4");
        sheet.click_at(point(column, px(10.0)), Modifiers::default(), 1);
        assert_eq!(sheet.selected(), "C:C");
        sheet.click_at(point(px(10.0), px(10.0)), Modifiers::default(), 1);
        assert_eq!(sheet.selected(), "A1:XFD1048576");
        assert_eq!(sheet.view(|view| view.scroll), Point::default());
    }

    #[gpui_kit::test]
    fn drag_past_the_edge(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        let start = sheet.window_position(Cell::new(4, 3));
        sheet.step(|window, cx| {
            window.pointer_down(start, MouseButton::Left, cx);
            window.pointer_move(point(start.x, px(5000.0)), Some(MouseButton::Left), cx);
        });
        let (active, range) = sheet.view(|view| view.book.selection());
        assert_eq!(active, Cell::new(4, 3));
        assert!(range.end.row > 200, "{range:?}");
        assert!(sheet.view(|view| view.scroll.y) > 0.0);

        // Back over the cell it started from, the selection turns around it.
        let end = sheet.window_position(Cell::new(0, 0));
        sheet.step(|window, cx| {
            window.render_frame(cx);
            window.pointer_move(end, Some(MouseButton::Left), cx);
            window.pointer_up(end, MouseButton::Left, cx);
        });
        assert_eq!(sheet.selected(), "A1:D5");
        assert_eq!(sheet.view(|view| view.book.selection().0), Cell::new(4, 3));
    }

    #[gpui_kit::test]
    fn frozen_panes(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        let split = Cell::new(2, 1);
        book.select(split, Range::cell(split)).unwrap();
        book.run("view.freezePanes", json!({})).unwrap();
        let mut sheet = Sheet::open(book, cx);
        sheet.scroll(-640.0, -400.0);
        let title = Cell::new(0, 0);
        assert_eq!(sheet.click(title, Modifiers::default()), title);
        let below = sheet.view(|view| view.grid().rows.end(1));
        let first = sheet.view(|view| view.grid().rows.at(below + 1.0));
        assert_eq!(first, 22);
        let cell = Cell::new(first + 3, 14);
        assert_eq!(sheet.click(cell, Modifiers::default()), cell);
    }

    #[gpui_kit::test]
    fn merged_cell(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        let merged = Range::parse("B2:D4").unwrap();
        book.select(merged.start, merged).unwrap();
        book.run("home.mergeCenter", json!({})).unwrap();
        let mut sheet = Sheet::open(book, cx);
        let corner = sheet.view(|view| {
            let last = view.grid().range_bounds(Range::cell(merged.end));
            last.center()
        });
        sheet.click_at(corner, Modifiers::default(), 1);
        assert_eq!(sheet.selected(), "B2:D4");
        sheet.press("x enter");
        assert_eq!(sheet.text("B2"), "x");
        assert_eq!(sheet.selected(), "B5");
    }

    #[gpui_kit::test]
    fn shift_click(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.click(Cell::new(5, 3), Modifiers::default());
        sheet.click(Cell::new(1, 1), Modifiers::shift());
        assert_eq!(sheet.selected(), "B2:D6");
        sheet.press("shift-up");
        assert_eq!(sheet.selected(), "B1:D6");
    }

    #[gpui_kit::test]
    fn resized_window(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.resize(size(px(500.0), px(300.0)));
        sheet.press("secondary-down");
        sheet.resize(size(px(900.0), px(700.0)));
        let last = Cell::new(Range::all().end.row, 0);
        let bottom = sheet.view(|view| view.grid().bounds(last).bottom());
        let height = sheet.view(|view| view.bounds.size.height);
        assert!((bottom - height).abs() < px(1.0), "{bottom} of {height}");
    }
}
