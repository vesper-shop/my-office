use std::path::{Path, PathBuf};

use ::spreadsheet::{Cell, Workbook};
use gpui_kit::component::input::{Enter, IndentInline, InputEvent, OutdentInline, TextareaState};
use gpui_kit::*;
use serde_json::{Value, json};

use self::editing::Editing;
use self::grid::{Grid, Part};
use super::FileView;
use super::keys::Shortcuts;
use crate::actions::{MoveBack, MoveForward};

mod axis;
mod bars;
mod blocks;
mod editing;
mod grid;
mod paint;
mod surface;

pub struct SpreadsheetView {
    book: Workbook,
    focus: FocusHandle,
    input: Entity<TextareaState>,
    keys: Shortcuts,
    /// In pixels at 100 % zoom; frozen lines stay in place.
    scroll: Point<f64>,
    zoom: f32,
    /// Of the grid, in the window.
    bounds: Bounds<Pixels>,
    tabs: ScrollHandle,
    editing: Option<Editing>,
    /// Text typed into a cell and not entered yet, which saving and closing must not lose.
    draft: Option<String>,
    dragging: Option<Part>,
    error: Option<String>,
    _subscription: Subscription,
}

impl SpreadsheetView {
    pub fn new(book: Workbook, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let input = cx.new(|cx| TextareaState::new(window, cx).rows(1).soft_wrap(false));
        let subscription =
            cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| {
                match event {
                    InputEvent::Focus => _ = this.editing.get_or_insert(Editing::Bar),
                    InputEvent::Change => this.draft = Some(input.read(cx).value().to_string()),
                    _ => {}
                }
                cx.notify();
            });
        let mut view = Self {
            book,
            focus,
            input,
            keys: Shortcuts::new(Workbook::shortcuts()),
            scroll: Point::default(),
            zoom: 1.0,
            bounds: Bounds::default(),
            tabs: ScrollHandle::new(),
            editing: None,
            draft: None,
            dragging: None,
            error: None,
            _subscription: subscription,
        };
        view.show_input(window, cx);
        view
    }

    fn grid(&self) -> Grid<'_> {
        Grid::new(&self.book, self.scroll, self.zoom)
    }

    fn run(&mut self, id: &str, params: Value, window: &mut Window, cx: &mut Context<Self>) {
        if !self.finish_edit(window, cx) {
            return;
        }
        let (shown, place) = (self.book.active_sheet_id(), self.book.active_sheet());
        let before = self.book.selection().0;
        self.error =
            super::clipboard::run(id, params, cx, |id, params| self.book.run(id, params)).err();
        let (sheet, active) = (self.book.active_sheet(), self.book.selection().0);
        let is_other_sheet = self.book.active_sheet_id() != shown;
        if is_other_sheet {
            self.scroll = Point::default();
        }
        if sheet != place {
            let sheets = self.book.sheets();
            if let Some(tab) = sheets.iter().position(|(index, _)| *index == sheet) {
                self.tabs.scroll_to_item(tab);
            }
        }
        if is_other_sheet || active != before {
            self.reveal(active);
        }
        self.show_input(window, cx);
        cx.notify();
    }

    fn move_sheet(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let (active, sheets) = (self.book.active_sheet(), self.book.sheets());
        let place = sheets.iter().position(|(index, _)| *index == active);
        let to = place.and_then(|place| sheets.get(place.checked_add_signed(step)?));
        if let Some((to, _)) = to {
            self.run("sheet.move", json!({ "to": to }), window, cx);
        }
    }

    fn reveal(&mut self, cell: Cell) {
        self.scroll = self.grid().reveal(cell, self.bounds.size);
    }

    fn move_by(
        &mut self,
        (rows, columns): (i64, i64),
        keys: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let params = json!({
            "dr": rows,
            "dc": columns,
            "jump": keys.platform || keys.control,
            "extend": keys.shift,
        });
        self.run("selection.move", params, window, cx);
        if keys.shift {
            self.reveal(self.book.moving_end());
        }
    }

    /// Several selected cells are filled in turn, without leaving the selection.
    fn advance(
        &mut self,
        (rows, columns): (i64, i64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.book.is_one_cell_selected() {
            let params = json!({ "dr": rows, "dc": columns });
            self.run("selection.move", params, window, cx);
        } else {
            let params = json!({ "forward": rows + columns > 0, "byRow": columns != 0 });
            self.run("selection.next", params, window, cx);
        }
    }

    /// Whole rows and columns are revealed without scrolling along them.
    fn select(
        &mut self,
        part: Part,
        active: Cell,
        to: Cell,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.error = self.book.select(active, part.range(active, to)).err();
        let scroll = self.grid().reveal(to, self.bounds.size);
        if matches!(part, Part::Cells | Part::Rows) {
            self.scroll.y = scroll.y;
        }
        if matches!(part, Part::Cells | Part::Columns) {
            self.scroll.x = scroll.x;
        }
        self.show_input(window, cx);
        cx.notify();
    }

    fn go_to(&mut self, to: Cell, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let active = if extend { self.book.selection().0 } else { to };
        self.select(Part::Cells, active, to, window, cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let keys = keystroke.modifiers;
        if self.editing.is_some() {
            if keystroke.key == "escape" {
                self.close_editor(window, cx);
                cx.stop_propagation();
            }
            return;
        }
        let jump = keys.platform || keys.control;
        let back = if keys.shift { -1 } else { 1 };
        let (active, _) = self.book.selection();
        match keystroke.key.as_str() {
            "up" => self.move_by((-1, 0), keys, window, cx),
            "down" => self.move_by((1, 0), keys, window, cx),
            "left" => self.move_by((0, -1), keys, window, cx),
            "right" => self.move_by((0, 1), keys, window, cx),
            "pageup" | "pagedown" if !jump => {
                let page = i64::from(self.grid().page(self.bounds.size));
                let rows = if keystroke.key == "pageup" {
                    -page
                } else {
                    page
                };
                self.move_by((rows, 0), keys, window, cx);
            }
            "home" => {
                let row = if jump { 0 } else { active.row };
                self.go_to(Cell::new(row, 0), keys.shift, window, cx);
            }
            "end" if jump => self.go_to(self.book.end(), keys.shift, window, cx),
            "enter" => self.advance((back, 0), window, cx),
            "tab" => self.advance((0, back), window, cx),
            "backspace" => self.run("edit.clearContents", json!({}), window, cx),
            "f2" => self.begin_edit(None, window, cx),
            // The engine's shortcut for checkboxes; in any other cell a space is text.
            "space" if !keys.modified() && !self.book.is_checkbox(active) => return,
            _ => match self.keys.command(keystroke) {
                Some(id) => self.run(id, json!({}), window, cx),
                None => return,
            },
        }
        cx.stop_propagation();
    }
}

impl Render for SpreadsheetView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .key_context("Spreadsheet")
            .on_key_down(cx.listener(Self::on_key))
            .on_action(
                cx.listener(|this, _: &MoveBack, window, cx| this.move_sheet(-1, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveForward, window, cx| this.move_sheet(1, window, cx)),
            )
            // The input would take these keys for line breaks and indents.
            .capture_action(cx.listener(|this, enter: &Enter, window, cx| {
                this.advance((if enter.shift { -1 } else { 1 }, 0), window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                this.advance((0, 1), window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &OutdentInline, window, cx| {
                this.advance((0, -1), window, cx);
                cx.stop_propagation();
            }))
            .child(self.render_toolbar(cx))
            .child(self.render_formula_bar(cx))
            .child(self.render_grid(cx))
            .child(self.render_status(cx))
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
        self.book.is_dirty() || self.draft.is_some()
    }

    fn save(&mut self, path: &Path) -> Result<(), String> {
        if let Some(draft) = &self.draft {
            self.book.set(self.book.selection().0, draft)?;
            self.draft = None;
        }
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
    use gpui_kit::InputEvent as _;
    use gpui_kit::test::TestWindowExt;

    use super::*;
    use ::spreadsheet::Range;

    pub struct Sheet<'a> {
        cx: &'a mut TestAppContext,
        window: AnyWindowHandle,
        pub view: Entity<SpreadsheetView>,
    }

    impl Sheet<'_> {
        pub fn open(book: Workbook, cx: &mut TestAppContext) -> Sheet<'_> {
            let (window, view) =
                crate::test_window(cx, |window, cx| SpreadsheetView::new(book, window, cx));
            let mut sheet = Sheet { cx, window, view };
            sheet.step(|_, _| {});
            sheet
        }

        /// One update for each step, as the platform delivers them: input events are handled
        /// when the update that emitted them ends.
        pub fn step(&mut self, act: impl FnOnce(&mut Window, &mut App)) {
            self.cx
                .update_window(self.window, |_, window, cx| {
                    act(window, cx);
                    window.render_frame(cx);
                })
                .unwrap()
        }

        pub fn press(&mut self, keys: &str) {
            for key in keys.split(' ') {
                self.step(|window, cx| window.press(key, cx));
            }
        }

        pub fn scroll(&mut self, x: f32, y: f32) {
            let event = ScrollEvent {
                position: self.view(|view| view.bounds.center()),
                delta: ScrollDelta::Pixels(point(px(x), px(y))),
                ..Default::default()
            };
            self.step(|window, cx| {
                window.dispatch_event(event.to_platform_input(), cx);
            });
        }

        pub fn click_at(&mut self, position: Point<Pixels>, modifiers: Modifiers, count: usize) {
            let down = MouseDownEvent {
                position: self.view(|view| view.bounds.origin) + position,
                modifiers,
                click_count: count,
                ..Default::default()
            };
            self.step(|window, cx| {
                window.dispatch_event(down.to_platform_input(), cx);
            });
        }

        /// Answers which cell is active then.
        pub fn click(&mut self, cell: Cell, modifiers: Modifiers) -> Cell {
            let middle = self.view(|view| view.grid().bounds(cell).center());
            self.click_at(middle, modifiers, 1);
            self.view(|view| view.book.selection().0)
        }

        pub fn window_position(&self, cell: Cell) -> Point<Pixels> {
            self.view(|view| view.bounds.origin + view.grid().bounds(cell).center())
        }

        pub fn resize(&mut self, size: Size<Pixels>) {
            self.cx.simulate_window_resize(self.window, size);
        }

        pub fn run(&mut self, id: &str, params: Value) {
            let view = self.view.clone();
            self.step(|window, cx| {
                view.update(cx, |view, cx| view.run(id, params, window, cx));
            });
        }

        pub fn view<R>(&self, read: impl FnOnce(&SpreadsheetView) -> R) -> R {
            self.view.read_with(self.cx, |view, _| read(view))
        }

        pub fn text(&self, cell: &str) -> String {
            let cell = Cell::parse(cell).unwrap();
            self.view(|view| view.book.cell(cell).unwrap_or_default().text)
        }

        pub fn input_text(&self) -> String {
            self.view
                .read_with(self.cx, |view, cx| view.input.read(cx).value().to_string())
        }

        pub fn selected(&self) -> String {
            self.view(|view| view.book.selection().1.a1())
        }
    }

    #[gpui_kit::test]
    fn copied_cells(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        sheet.press("7 enter up secondary-c down secondary-v");
        let copied = sheet.cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref().map(str::trim_end), Some("7"));
        assert_eq!(sheet.text("A2"), "7");
    }

    #[gpui_kit::test]
    fn text_from_another_app(cx: &mut TestAppContext) {
        let mut sheet = Sheet::open(Workbook::new(), cx);
        let table = "名称\t\"two\nlines\"\n1\t\"a \"\"b\"\"\"\n";
        sheet
            .cx
            .write_to_clipboard(ClipboardItem::new_string(table.into()));
        sheet.press("secondary-v");
        assert_eq!(sheet.selected(), "A1:B2");
        let inputs = ["A1", "B1", "A2", "B2"]
            .map(|cell| sheet.view(|view| view.book.input(Cell::parse(cell).unwrap())));
        assert_eq!(inputs, ["名称", "two\nlines", "1", "a \"b\""]);
    }

    #[gpui_kit::test]
    fn movement_keys(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        book.set(Cell::new(99, 5), "end").unwrap();
        let mut sheet = Sheet::open(book, cx);
        for (keys, cell) in [
            ("secondary-end", "F100"),
            ("home", "A100"),
            ("secondary-home", "A1"),
            ("pagedown pageup", "A1"),
            ("right secondary-right", "XFD1"),
        ] {
            sheet.press(keys);
            assert_eq!(sheet.selected(), cell, "{keys}");
        }
        sheet.press("secondary-home pagedown");
        assert!(sheet.view(|view| view.book.selection().0.row) > 10);
    }

    #[gpui_kit::test]
    fn hidden_rows_and_columns(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        let hidden = Range::parse("B2:C4").unwrap();
        book.select(hidden.start, hidden).unwrap();
        book.run("home.hideRows", json!({})).unwrap();
        book.run("home.hideColumns", json!({})).unwrap();
        book.select(Cell::default(), Range::default()).unwrap();
        let mut sheet = Sheet::open(book, cx);
        sheet.press("down right");
        assert_eq!(sheet.selected(), "D5");
        sheet.press("up left");
        assert_eq!(sheet.selected(), "A1");
    }

    #[gpui_kit::test]
    fn edited_file(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.xlsx");
        let mut book = Workbook::new();
        book.set(Cell::default(), "20").unwrap();
        book.set(Cell::new(0, 1), "=A1/2").unwrap();
        book.save(&path).unwrap();

        let mut sheet = Sheet::open(Workbook::open(&path).unwrap(), cx);
        assert_eq!(sheet.text("B1"), "10");
        // Saved before Enter, the typed text belongs to the file too.
        sheet.press("8 0");
        let view = sheet.view.clone();
        sheet.step(|_, cx| {
            view.update(cx, |view, _| {
                assert!(view.is_dirty());
                view.save(&path).unwrap();
                assert!(!view.is_dirty());
            })
        });
        let reopened = Workbook::open(&path).unwrap();
        assert_eq!(reopened.cell(Cell::new(0, 1)).unwrap().text, "40");
    }
}
