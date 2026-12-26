use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Sizable, Size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;

use super::SpreadsheetView;
use super::editing::Editing;
use crate::editor::{separator, status_bar, tool, toolbar};
use crate::reorder::{Item, Reordered};

impl SpreadsheetView {
    pub(super) fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let command = |id: &'static str| {
            cx.listener(move |this, _, window, cx| this.run(id, json!({}), window, cx))
        };
        toolbar()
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

    pub(super) fn render_formula_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (active, _) = self.book.selection();
        let input = Size::Small;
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
                    .child(active.a1()),
            )
            .child(
                div()
                    .text_sm()
                    .italic()
                    .text_color(cx.theme().muted_foreground)
                    .child("fx"),
            )
            .child(div().flex_1().min_w_0().map(|d| {
                match self.editing {
                    // The input is in the cell; the bar mirrors it.
                    Some(Editing::Cell) => d
                        .px(input.input_px())
                        .text_sm()
                        .truncate()
                        .child(self.input.read(cx).value().replace('\n', " ")),
                    _ => d.child(self.editor(input).h(px(24.0))),
                }
            }))
    }

    pub(super) fn render_status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        status_bar(cx)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .child(self.render_sheets(cx))
                    .child(
                        tool("add-sheet", IconName::Plus, "New sheet")
                            .xsmall()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run("home.insertSheet", json!({}), window, cx);
                            })),
                    ),
            )
            .map(|d| match &self.error {
                Some(error) => d.child(
                    div()
                        .flex_none()
                        .text_color(cx.theme().danger)
                        .child(error.clone()),
                ),
                None => d.when(!self.book.is_one_cell_selected(), |d| {
                    let cells = self.book.selection().1.count();
                    d.child(div().flex_none().child(format!("{cells} cells")))
                }),
            })
            .child(format!("{:.0}%", self.zoom * 100.0))
    }

    fn render_sheets(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.book.active_sheet();
        let theme = cx.theme();
        div()
            .id("sheets")
            .flex()
            .items_center()
            .gap_1()
            .overflow_x_scroll()
            .track_scroll(&self.tabs)
            .children(self.book.sheets().into_iter().map(|(index, name)| {
                let name = SharedString::from(name);
                let item = Item {
                    list: "sheets",
                    axis: Axis::Horizontal,
                    index,
                    name: name.clone(),
                };
                let sheet = div()
                    .id(("sheet", index))
                    .flex_none()
                    .px_3()
                    .py_0p5()
                    .rounded_md()
                    .text_sm()
                    .cursor_pointer()
                    .when(index == active, |d| {
                        d.bg(theme.secondary).font_weight(FontWeight::MEDIUM)
                    })
                    .when(index != active, |d| {
                        d.text_color(theme.muted_foreground)
                            .hover(|d| d.bg(theme.secondary))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run("sheet.activate", json!({ "sheet": index }), window, cx);
                    }))
                    .child(name);
                let reorder = cx.listener(|this, it: &Reordered, window, cx| {
                    let params = json!({ "sheet": it.from, "to": it.to });
                    this.run("sheet.move", params, window, cx)
                });
                item.reorderable(sheet, reorder)
            }))
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt;

    use super::super::tests::Sheet;
    use super::*;
    use ::spreadsheet::Workbook;

    #[gpui_kit::test]
    fn dragged_sheet(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        for _ in 0..3 {
            book.run("home.insertSheet", json!({})).unwrap();
        }
        let names: Vec<_> = book.sheets().into_iter().map(|(_, name)| name).collect();
        book.run("sheet.hide", json!({ "sheet": 1 })).unwrap();
        book.run("sheet.activate", json!({ "sheet": 0 })).unwrap();
        let mut sheet = Sheet::open(book, cx);
        let order = |sheet: &Sheet| {
            let sheets = sheet.view(|view| view.book.sheets()).into_iter();
            let places = sheets.map(|(_, name)| names.iter().position(|it| *it == name).unwrap());
            places.collect::<Vec<_>>()
        };
        sheet.scroll(0.0, -4000.0);
        let scroll = sheet.view(|view| view.scroll);
        assert!(scroll.y > 0.0);
        let tab = |sheet: &Sheet, i| {
            let bounds = sheet.view(|view| view.tabs.bounds_for_item(i));
            bounds.unwrap().center()
        };
        let (first, second) = (tab(&sheet, 0), tab(&sheet, 1));
        sheet.step(|window, cx| window.drag(first, second, cx));
        assert_eq!(order(&sheet), [2, 0, 3]);
        assert_eq!(sheet.view(|view| view.scroll), scroll);
        sheet.press("secondary-alt-pagedown secondary-alt-pagedown");
        assert_eq!(order(&sheet), [2, 3, 0]);
        sheet.press("secondary-alt-pageup secondary-alt-pageup secondary-alt-pageup");
        assert_eq!(order(&sheet), [0, 2, 3]);

        let last = tab(&sheet, 2);
        sheet.step(|window, cx| window.drag(last, last, cx));
        assert_eq!(sheet.view(|view| view.scroll), Point::default());
    }
}
