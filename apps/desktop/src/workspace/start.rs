use std::path::Path;

use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme, Icon, Theme};
use gpui_kit::*;

use super::Workspace;
use crate::actions::{NewDocument, NewPresentation, NewSpreadsheet, Open};
use crate::assets::LOGO;
use crate::editor::Kind;

impl Workspace {
    pub(super) fn render_start(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let blank_files = div().flex().justify_center().gap_10().children([
            blank_file(Kind::Document, "Blank document", &NewDocument, theme),
            blank_file(
                Kind::Spreadsheet,
                "Blank spreadsheet",
                &NewSpreadsheet,
                theme,
            ),
            blank_file(
                Kind::Presentation,
                "Blank presentation",
                &NewPresentation,
                theme,
            ),
        ]);
        div()
            .size_full()
            .overflow_y_scrollbar()
            .flex()
            .flex_col()
            .items_center()
            .gap_8()
            .py(px(56.0))
            .child(img(LOGO).size(px(72.0)).flex_none())
            .child(blank_files)
            .child(
                Button::new("open").label("Open…").outline().on_click(
                    cx.listener(|this, _, window, cx| this.prompt_open(&Open, window, cx)),
                ),
            )
            .child(self.render_recent(cx))
    }

    fn render_recent(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let files = self.recent.paths().iter().enumerate().map(|(i, path)| {
            let kind = Kind::of(path).unwrap_or(Kind::Document);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let folder = path.parent().map(tilde).unwrap_or_default();
            let path = path.clone();
            div()
                .id(("recent", i))
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .rounded_md()
                .cursor_pointer()
                .hover(|d| d.bg(theme.secondary_hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open(std::slice::from_ref(&path), window, cx)
                }))
                .child(
                    Icon::new(kind.icon())
                        .size_4()
                        .text_color(theme.muted_foreground),
                )
                .child(div().flex_1().truncate().text_sm().child(name))
                .child(
                    div()
                        .max_w(relative(0.5))
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(folder),
                )
        });
        div().w(px(560.0)).flex().flex_col().children(files)
    }
}

fn blank_file(
    kind: Kind,
    label: &'static str,
    action: &dyn Action,
    theme: &Theme,
) -> Stateful<Div> {
    let action = action.boxed_clone();
    let paper = paper(kind, theme).group_hover(label, |paper| paper.border_color(theme.ring));
    div()
        .id(label)
        .group(label)
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .cursor_pointer()
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
        .child(div().h(px(132.0)).flex().items_end().child(paper))
        .child(div().text_sm().child(label))
}

fn paper(kind: Kind, theme: &Theme) -> Div {
    // The paper is white in both palettes.
    let ink = black().opacity(0.1);
    let line = |width: f32| div().h(px(3.0)).w(relative(width)).rounded_full().bg(ink);
    let sheet = div()
        .bg(gpui_kit::white())
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius)
        .overflow_hidden();
    match kind {
        Kind::Spreadsheet => {
            sheet
                .w(px(168.0))
                .h(px(124.0))
                .flex()
                .flex_col()
                .children((0..8).map(|_| {
                    div()
                        .flex_1()
                        .flex()
                        .border_b_1()
                        .border_color(ink)
                        .children((0..5).map(|_| div().flex_1().border_r_1().border_color(ink)))
                }))
        }
        Kind::Presentation => sheet
            .w(px(196.0))
            .h(px(110.0))
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .gap_2()
            .child(line(0.5).h(px(5.0)))
            .child(line(0.3)),
        Kind::Document | Kind::Pdf => sheet
            .w(px(96.0))
            .h(px(124.0))
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children([0.55, 1.0, 1.0, 0.8, 1.0, 0.6].map(line)),
    }
}

fn tilde(path: &Path) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}
