//! Spreadsheet view: a virtualised GridCraft sheet with a formula bar and sheet tabs.
//!
//! Only the rows and columns in view are laid out. Cells are edited in the formula bar, which
//! commits through the engine's `cell.set` so formulas, formats and undo stay the engine's.

use std::cell::Cell as Shared;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ::spreadsheet::{Align, CellView, Workbook, column_name};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;

use super::keys::Shortcuts;
use super::{FileView, separator, status_bar, tool, toolbar};

const HEADER_W: f32 = 48.0;
const HEADER_H: f32 = 22.0;
const MAX_ROW: u32 = 1_048_575;
const MAX_COL: u32 = 16_383;

pub struct SpreadsheetView {
    book: Workbook,
    focus: FocusHandle,
    input: Entity<InputState>,
    keys: Shortcuts,
    /// Scroll offset of the cell area in pixels at 100 %.
    scroll: Point<f32>,
    zoom: f32,
    /// Where the cell area was last painted.
    viewport: Rc<Shared<Bounds<Pixels>>>,
    editing: Option<Editing>,
    dragging: bool,
    error: Option<String>,
    _subscription: Subscription,
}

/// The rows (or columns) in view: index and pixel offset of each from the viewport's edge.
struct Span {
    items: Vec<(u32, f32, f32)>,
}

impl Span {
    /// The lines from `index`, which starts at `at`, that begin before `length`.
    fn new(mut index: u32, mut at: f32, length: f32, max: u32, size: impl Fn(u32) -> f32) -> Self {
        let mut items = Vec::new();
        while index <= max && at < length {
            let s = size(index);
            if s > 0.0 {
                items.push((index, at, s));
            }
            at += s;
            index += 1;
        }
        Self { items }
    }

    fn at(&self, offset: f32) -> Option<u32> {
        self.items
            .iter()
            .find(|(_, start, size)| offset >= *start && offset < start + size)
            .map(|(i, _, _)| *i)
    }

    fn range(&self, first: u32, last: u32) -> Option<(f32, f32)> {
        let visible: Vec<_> = self
            .items
            .iter()
            .filter(|(i, _, _)| (first..=last).contains(i))
            .collect();
        let (_, start, _) = visible.first()?;
        let (_, end, size) = visible.last()?;
        Some((*start, end + size - start))
    }
}

/// Where the active cell's input is being edited.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Editing {
    /// In the cell, after typing on the grid, F2 or a double-click.
    Cell,
    /// In the formula bar, after clicking it.
    Bar,
}

impl SpreadsheetView {
    pub fn new(book: Workbook, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let input = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Focus => _ = this.editing.get_or_insert(Editing::Bar),
                InputEvent::PressEnter { shift, .. } => {
                    this.commit(if *shift { -1 } else { 1 }, 0, window, cx)
                }
                _ => {}
            },
        );
        let mut view = Self {
            book,
            focus,
            input,
            keys: Shortcuts::new(Workbook::shortcuts()),
            scroll: Point::default(),
            zoom: 1.0,
            viewport: Rc::default(),
            editing: None,
            dragging: false,
            error: None,
            _subscription: subscription,
        };
        view.show_input(window, cx);
        view
    }

    /// Puts the active cell's input into the formula bar.
    fn show_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ((row, col), _) = self.book.selection();
        let value = self.book.input(row, col);
        self.input
            .update(cx, |input, cx| input.set_value(value, window, cx));
    }

    fn begin_edit(&mut self, text: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = Some(Editing::Cell);
        if let Some(text) = text {
            let text = text.to_string();
            self.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Enters the formula bar's text and moves the active cell by (rows, cols).
    fn commit(&mut self, rows: i64, cols: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.take().is_some() {
            let ((row, col), _) = self.book.selection();
            let value = self.input.read(cx).value().to_string();
            if value != self.book.input(row, col) {
                self.error = self.book.set(row, col, &value).err();
            }
        }
        self.move_by(rows, cols, false, window, cx);
        window.focus(&self.focus, cx);
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.show_input(window, cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn move_by(
        &mut self,
        rows: i64,
        cols: i64,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ((row, col), (top, left, bottom, right)) = self.book.selection();
        // Shift moves the far corner of the selection, not the active cell.
        let (from_row, from_col) = if extend {
            (
                if top == row { bottom } else { top },
                if left == col { right } else { left },
            )
        } else {
            (row, col)
        };
        let to_row = (from_row as i64 + rows).clamp(0, MAX_ROW as i64) as u32;
        let to_col = (from_col as i64 + cols).clamp(0, MAX_COL as i64) as u32;
        self.book.select(to_row, to_col, extend);
        self.reveal(to_row, to_col);
        self.show_input(window, cx);
        cx.notify();
    }

    fn reveal(&mut self, row: u32, col: u32) {
        let view = self.viewport.get().size;
        // Before the first layout there is no viewport to scroll within.
        if view.width <= px(HEADER_W) || view.height <= px(HEADER_H) {
            return;
        }
        let (w, h) = (
            f32::from(view.width) / self.zoom - HEADER_W,
            f32::from(view.height) / self.zoom - HEADER_H,
        );
        let (x, y) = (self.book.column_left(col), self.book.row_top(row));
        let (cw, rh) = (self.book.column_width(col), self.book.row_height(row));
        self.scroll.x = self.scroll.x.min(x).max(x + cw - w).max(0.0);
        self.scroll.y = self.scroll.y.min(y).max(y + rh - h).max(0.0);
    }

    fn run(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.error =
            super::clipboard::run(id, json!({}), cx, |id, params| self.book.run(id, params)).err();
        self.show_input(window, cx);
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let m = &keystroke.modifiers;
        if self.editing.is_some() {
            match keystroke.key.as_str() {
                "escape" => self.cancel_edit(window, cx),
                "tab" => self.commit(0, if m.shift { -1 } else { 1 }, window, cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        let shift = m.shift;
        // With Cmd/Ctrl an arrow goes to the edge of the data: the first or the last used line.
        let ((row, col), _) = self.book.selection();
        let (last_row, last_col) = self.book.extent();
        let edge = m.platform || m.control;
        let step = |n: i64, at: u32, last: u32| match (edge, n < 0) {
            (false, _) => n,
            (true, true) => -i64::from(at),
            (true, false) => i64::from(last.max(at)) - i64::from(at),
        };
        match keystroke.key.as_str() {
            "up" => self.move_by(step(-1, row, last_row), 0, shift, window, cx),
            "down" => self.move_by(step(1, row, last_row), 0, shift, window, cx),
            "left" => self.move_by(0, step(-1, col, last_col), shift, window, cx),
            "right" => self.move_by(0, step(1, col, last_col), shift, window, cx),
            "enter" => self.move_by(if shift { -1 } else { 1 }, 0, false, window, cx),
            "tab" => self.move_by(0, if shift { -1 } else { 1 }, false, window, cx),
            "backspace" => self.run("edit.clearContents", window, cx),
            "f2" => self.begin_edit(None, window, cx),
            _ => {
                if let Some(id) = self.keys.command(keystroke) {
                    self.run(id, window, cx);
                } else if let Some(text) = keystroke
                    .key_char
                    .as_deref()
                    .filter(|_| !m.platform && !m.control)
                {
                    self.begin_edit(Some(text), window, cx);
                } else {
                    return;
                }
            }
        }
        cx.stop_propagation();
    }

    /// The cell under a window position, from the last painted layout.
    fn cell_at(&self, position: Point<Pixels>, rows: &Span, cols: &Span) -> Option<(u32, u32)> {
        let local = position - self.viewport.get().origin;
        let x = f32::from(local.x) / self.zoom - HEADER_W;
        let y = f32::from(local.y) / self.zoom - HEADER_H;
        Some((rows.at(y)?, cols.at(x)?))
    }

    fn spans(&self) -> (Span, Span) {
        let size = self.viewport.get().size;
        let row = self.book.row_at(self.scroll.y);
        let rows = Span::new(
            row,
            self.book.row_top(row) - self.scroll.y,
            f32::from(size.height) / self.zoom,
            MAX_ROW,
            |r| self.book.row_height(r),
        );
        let col = self.book.column_at(self.scroll.x);
        let cols = Span::new(
            col,
            self.book.column_left(col) - self.scroll.x,
            f32::from(size.width) / self.zoom,
            MAX_COL,
            |c| self.book.column_width(c),
        );
        (rows, cols)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (rows, cols) = self.spans();
        let hit = self.cell_at(event.position, &rows, &cols);
        if let Some(editing) = self.editing {
            // A click inside the cell being edited moves the caret there.
            if editing == Editing::Cell && hit == Some(self.book.selection().0) {
                return;
            }
            self.commit(0, 0, window, cx);
        }
        window.focus(&self.focus, cx);
        let Some((row, col)) = hit else {
            return;
        };
        self.book.select(row, col, event.modifiers.shift);
        self.show_input(window, cx);
        if event.click_count == 2 {
            self.begin_edit(None, window, cx);
        } else {
            self.dragging = true;
        }
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.dragging || event.pressed_button != Some(MouseButton::Left) {
            self.dragging = false;
            return;
        }
        let (rows, cols) = self.spans();
        if let Some((row, col)) = self.cell_at(event.position, &rows, &cols)
            && self.book.selection().1 != self.corner_range(row, col)
        {
            self.book.select(row, col, true);
            cx.notify();
        }
    }

    fn corner_range(&self, row: u32, col: u32) -> (u32, u32, u32, u32) {
        let ((r, c), _) = self.book.selection();
        (r.min(row), c.min(col), r.max(row), c.max(col))
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(20.0));
        self.scroll.x = (self.scroll.x - f32::from(delta.x) / self.zoom).max(0.0);
        self.scroll.y = (self.scroll.y - f32::from(delta.y) / self.zoom).max(0.0);
        cx.notify();
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let command =
            |id: &'static str| cx.listener(move |this, _, window, cx| this.run(id, window, cx));
        toolbar(cx)
            .child(tool("undo", IconName::Undo2, "Undo").on_click(command("edit.undo")))
            .child(tool("redo", IconName::Redo2, "Redo").on_click(command("edit.redo")))
            .child(separator(cx))
            .child(tool("bold", IconName::Bold, "Bold").on_click(command("home.bold")))
            .child(tool("italic", IconName::Italic, "Italic").on_click(command("home.italic")))
            .child(
                tool("strike", IconName::Strikethrough, "Strikethrough")
                    .on_click(command("home.strikethrough")),
            )
            .child(separator(cx))
            .child(
                tool("left", IconName::TextAlignStart, "Align left")
                    .on_click(command("home.alignLeft")),
            )
            .child(
                tool("center", IconName::TextAlignCenter, "Center")
                    .on_click(command("home.alignCenter")),
            )
            .child(
                tool("right", IconName::TextAlignEnd, "Align right")
                    .on_click(command("home.alignRight")),
            )
            .child(separator(cx))
            .child(
                tool("merge", IconName::TableCellsMerge, "Merge and center")
                    .on_click(command("home.mergeCenter")),
            )
            .child(tool("wrap", IconName::TextWrap, "Wrap text").on_click(command("home.wrapText")))
            .child(separator(cx))
            .child(tool("percent", IconName::Percent, "Percent").on_click(command("home.percent")))
            .child(
                tool("decimals-up", IconName::Plus, "More decimals")
                    .on_click(command("home.increaseDecimal")),
            )
            .child(
                tool("decimals-down", IconName::Minus, "Fewer decimals")
                    .on_click(command("home.decreaseDecimal")),
            )
    }

    fn render_formula_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ((row, col), _) = self.book.selection();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(36.0))
            .px_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .w(px(72.0))
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{}{}", column_name(col), row + 1)),
            )
            .child(
                div()
                    .text_sm()
                    .italic()
                    .text_color(cx.theme().muted_foreground)
                    .child("fx"),
            )
            .child(div().flex_1().map(|d| match self.editing {
                // The input is in the cell; the bar mirrors it.
                Some(Editing::Cell) => d.text_sm().px_2().child(self.input.read(cx).value()),
                _ => d.child(Input::new(&self.input).small().appearance(false)),
            }))
    }

    fn render_grid(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (rows, cols) = self.spans();
        let theme = cx.theme();
        let z = self.zoom;
        let ((active_row, active_col), (top, left, bottom, right)) = self.book.selection();
        let line = theme.border;
        let header_bg = theme.secondary;
        let mut cells = Vec::new();
        let mut editor = None;

        for (row, y, h) in &rows.items {
            for (col, x, w) in &cols.items {
                let active = (*row, *col) == (active_row, active_col);
                let editing_here = active && self.editing.is_some();
                // An empty cell is drawn only while it is being edited.
                let Some(cell) = self
                    .book
                    .cell(*row, *col)
                    .or_else(|| editing_here.then(CellView::default))
                else {
                    continue;
                };
                // A cell being edited grows to the right to fit its text, as in other spreadsheets.
                let width = match self.editing {
                    Some(Editing::Cell) if active => {
                        let text = self.input.read(cx).value();
                        let run = window.text_style().to_run(text.len());
                        let size = px(13.0 * z);
                        let line = window.text_system().shape_line(text, size, &[run], None);
                        (f32::from(line.width) + 16.0 * z).max(w * z)
                    }
                    _ => w * z,
                };
                let content = match self.editing.filter(|_| active) {
                    Some(Editing::Cell) => Input::new(&self.input)
                        .xsmall()
                        .appearance(false)
                        .into_any_element(),
                    Some(Editing::Bar) => self.input.read(cx).value().into_any_element(),
                    None => cell.text.into_any_element(),
                };
                let element = div()
                    .absolute()
                    .left(px((HEADER_W + x) * z))
                    .top(px((HEADER_H + y) * z))
                    .w(px(width))
                    .h(px(h * z))
                    .px(px(4.0 * z))
                    .flex()
                    .items_end()
                    .pb(px(2.0 * z))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(13.0 * z))
                    .when_some(cell.fill, |d, [r, g, b]| {
                        d.bg(rgb(u32::from_be_bytes([0, r, g, b])))
                    })
                    .when_some(cell.color, |d, [r, g, b]| {
                        d.text_color(rgb(u32::from_be_bytes([0, r, g, b])))
                    })
                    .when(cell.bold, |d| d.font_weight(FontWeight::BOLD))
                    .when(cell.italic, |d| d.italic())
                    .when(cell.underline, |d| d.underline())
                    .map(|d| match cell.align {
                        Align::Left => d.justify_start(),
                        Align::Center => d.justify_center(),
                        Align::Right => d.justify_end(),
                    })
                    .when(active && self.editing == Some(Editing::Cell), |d| {
                        d.bg(white())
                            .px_0()
                            .pb_0()
                            .items_center()
                            .border_2()
                            .border_color(cx.theme().primary)
                    })
                    .child(content)
                    .into_any_element();
                // The cell being edited is painted last, over its neighbours and the selection.
                if active && self.editing == Some(Editing::Cell) {
                    editor = Some(element);
                } else {
                    cells.push(element);
                }
            }
        }

        let mut lines = Vec::new();
        for (_, y, h) in &rows.items {
            lines.push(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((HEADER_H + y + h) * z - 1.0))
                    .h_px()
                    .bg(line)
                    .into_any_element(),
            );
        }
        for (_, x, w) in &cols.items {
            lines.push(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px((HEADER_W + x + w) * z - 1.0))
                    .w_px()
                    .bg(line)
                    .into_any_element(),
            );
        }

        let mut headers = Vec::new();
        let selected_header = theme.accent;
        for (row, y, h) in &rows.items {
            let on = (top..=bottom).contains(row);
            headers.push(
                div()
                    .absolute()
                    .left_0()
                    .top(px((HEADER_H + y) * z))
                    .w(px(HEADER_W * z))
                    .h(px(h * z))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0 * z))
                    .bg(if on { selected_header } else { header_bg })
                    .border_r_1()
                    .border_b_1()
                    .border_color(line)
                    .child((row + 1).to_string())
                    .into_any_element(),
            );
        }
        for (col, x, w) in &cols.items {
            let on = (left..=right).contains(col);
            headers.push(
                div()
                    .absolute()
                    .top_0()
                    .left(px((HEADER_W + x) * z))
                    .w(px(w * z))
                    .h(px(HEADER_H * z))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0 * z))
                    .bg(if on { selected_header } else { header_bg })
                    .border_r_1()
                    .border_b_1()
                    .border_color(line)
                    .child(column_name(*col))
                    .into_any_element(),
            );
        }
        headers.push(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(HEADER_W * z))
                .h(px(HEADER_H * z))
                .bg(header_bg)
                .border_r_1()
                .border_b_1()
                .border_color(line)
                .into_any_element(),
        );

        let mut selection = Vec::new();
        if let (Some((sy, sh)), Some((sx, sw))) = (rows.range(top, bottom), cols.range(left, right))
        {
            selection.push(
                div()
                    .absolute()
                    .left(px((HEADER_W + sx) * z - 1.0))
                    .top(px((HEADER_H + sy) * z - 1.0))
                    .w(px(sw * z + 1.0))
                    .h(px(sh * z + 1.0))
                    .border_2()
                    .border_color(theme.primary)
                    .when(top != bottom || left != right, |d| {
                        d.bg(theme.primary.opacity(0.08))
                    })
                    .into_any_element(),
            );
        }

        let viewport = self.viewport.clone();
        div()
            .flex_1()
            .relative()
            .overflow_hidden()
            .bg(white())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .children(lines)
            .children(cells)
            .children(selection)
            .children(editor)
            .children(headers)
            .child(
                canvas(move |bounds, _, _| viewport.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
    }

    fn render_sheets(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.book.active_sheet();
        let theme = cx.theme();
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(30.0))
            .px_2()
            .gap_1()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.background)
            .children(self.book.sheets().into_iter().enumerate().map(|(i, name)| {
                div()
                    .id(("sheet", i))
                    .px_3()
                    .py_0p5()
                    .rounded_md()
                    .text_sm()
                    .cursor_pointer()
                    .when(i == active, |d| {
                        d.bg(theme.secondary).font_weight(FontWeight::MEDIUM)
                    })
                    .when(i != active, |d| {
                        d.text_color(theme.muted_foreground)
                            .hover(|d| d.bg(theme.secondary))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.book.activate_sheet(i);
                        this.scroll = Point::default();
                        this.show_input(window, cx);
                        cx.notify();
                    }))
                    .child(name)
            }))
            .child(
                tool("add-sheet", IconName::Plus, "New sheet")
                    .xsmall()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.book.add_sheet();
                        this.show_input(window, cx);
                        cx.notify();
                    })),
            )
    }
}

impl Render for SpreadsheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_, (top, left, bottom, right)) = self.book.selection();
        let cells = (bottom - top + 1) as u64 * (right - left + 1) as u64;
        let zoom = format!("{:.0}%", self.zoom * 100.0);
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .key_context("Spreadsheet")
            .on_key_down(cx.listener(Self::on_key))
            .child(self.render_toolbar(cx))
            .child(self.render_formula_bar(cx))
            .child(self.render_grid(window, cx))
            .child(self.render_sheets(cx))
            .child(
                status_bar(cx)
                    .when_some(self.error.clone(), |d, e| {
                        d.child(div().text_color(cx.theme().danger).child(e))
                    })
                    .when(self.error.is_none() && cells > 1, |d| {
                        d.child(format!("{cells} cells"))
                    })
                    .child(div().flex_1())
                    .child(zoom),
            )
    }
}

impl Focusable for SpreadsheetView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FileView for SpreadsheetView {
    fn path(&self) -> Option<PathBuf> {
        self.book.path()
    }

    fn is_dirty(&self) -> bool {
        self.book.is_dirty()
    }

    fn save(&mut self, path: &Path) -> Result<(), String> {
        self.book.save(path)
    }

    fn zoom(&mut self, direction: i32, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom = (self.zoom + 0.1 * direction as f32).clamp(0.5, 2.0);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt;

    use super::*;

    #[gpui_kit::test]
    fn the_last_row_is_reached_and_clicked_where_it_is_drawn(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            SpreadsheetView::new(Workbook::new(), window, cx)
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            view.update(cx, |view, cx| {
                view.book.select(MAX_ROW, MAX_COL, false);
                view.move_by(0, 0, false, window, cx);
            });
            window.render_frame(cx);
        })
        .unwrap();
        cx.update(|cx| {
            let view = view.read(cx);
            let (rows, cols) = view.spans();
            let last = |span: &Span| span.items.last().unwrap().0;
            assert_eq!((last(&rows), last(&cols)), (MAX_ROW, MAX_COL));
            let (top, height) = rows.range(MAX_ROW, MAX_ROW).unwrap();
            let (left, width) = cols.range(MAX_COL, MAX_COL).unwrap();
            let middle = point(
                px((left + width / 2.0 + HEADER_W) * view.zoom),
                px((top + height / 2.0 + HEADER_H) * view.zoom),
            );
            assert_eq!(
                view.cell_at(view.viewport.get().origin + middle, &rows, &cols),
                Some((MAX_ROW, MAX_COL))
            );
        });
    }

    #[gpui_kit::test]
    fn typing_on_the_grid_enters_values_and_formulas(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            SpreadsheetView::new(Workbook::new(), window, cx)
        });
        // One update per keystroke, as the platform delivers them: input events are handled
        // when the update that emitted them ends.
        let mut step = |f: &dyn Fn(&mut Window, &mut App)| {
            cx.update_window(window, |_, window, cx| f(window, cx))
                .unwrap()
        };
        step(&|window, cx| window.render_frame(cx));
        step(&|window, cx| window.press("4", cx));
        step(&|window, cx| window.input("2", cx));
        step(&|window, cx| window.press("enter", cx));
        step(&|window, cx| window.press("=", cx));
        step(&|window, cx| window.input("A1*2", cx));
        step(&|window, cx| window.press("enter", cx));
        step(&|window, cx| window.press("up", cx));
        cx.update(|cx| {
            let view = view.read(cx);
            assert_eq!(view.book.cell(0, 0).unwrap().text, "42");
            assert_eq!(view.book.cell(1, 0).unwrap().text, "84");
            assert_eq!(view.book.selection().0, (1, 0));
            assert_eq!(view.input.read(cx).value().as_ref(), "=A1*2");
        });
    }

    #[gpui_kit::test]
    fn copied_cells_reach_the_system_clipboard(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            SpreadsheetView::new(Workbook::new(), window, cx)
        });
        let key = |k: &str| {
            format!(
                "{}-{k}",
                if cfg!(target_os = "macos") {
                    "cmd"
                } else {
                    "ctrl"
                }
            )
        };
        let mut step = |f: &dyn Fn(&mut Window, &mut App)| {
            cx.update_window(window, |_, window, cx| f(window, cx))
                .unwrap()
        };
        step(&|window, cx| window.render_frame(cx));
        step(&|window, cx| window.press("7", cx));
        step(&|window, cx| window.press("enter", cx));
        step(&|window, cx| window.press("up", cx));
        step(&|window, cx| window.press(&key("c"), cx));
        step(&|window, cx| window.press("down", cx));
        step(&|window, cx| window.press(&key("v"), cx));
        cx.update(|cx| {
            assert_eq!(
                cx.read_from_clipboard()
                    .and_then(|item| item.text())
                    .as_deref()
                    .map(str::trim_end),
                Some("7")
            );
            assert_eq!(view.read(cx).book.cell(1, 0).unwrap().text, "7");
        });
    }
}
