//! The window: file tabs in the title bar, the start page, and the open, save and close flows
//! every editor shares.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, ThemeColor, TitleBar, WindowExt};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

mod recent;

use self::recent::Recent;
use crate::editor::{Editor, Kind};

actions!(
    office,
    [
        NewDocument,
        NewSpreadsheet,
        NewPresentation,
        ShowStart,
        Open,
        Save,
        SaveAs,
        CloseTab,
        NextTab,
        PreviousTab,
        ZoomIn,
        ZoomOut,
        Quit
    ]
);

/// `cmd-…` on macOS, `ctrl-…` elsewhere.
macro_rules! primary {
    ($keys:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $keys)
        } else {
            concat!("ctrl-", $keys)
        }
    };
}

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(primary!("n"), ShowStart, None),
        KeyBinding::new(primary!("t"), ShowStart, None),
        KeyBinding::new(primary!("o"), Open, None),
        KeyBinding::new(primary!("s"), Save, None),
        KeyBinding::new(primary!("shift-s"), SaveAs, None),
        KeyBinding::new(primary!("w"), CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new(primary!("shift-]"), NextTab, None),
        KeyBinding::new(primary!("shift-["), PreviousTab, None),
        KeyBinding::new(primary!("="), ZoomIn, None),
        KeyBinding::new(primary!("+"), ZoomIn, None),
        KeyBinding::new(primary!("-"), ZoomOut, None),
        KeyBinding::new(primary!("q"), Quit, None),
    ]);
    cx.set_menus(vec![
        Menu {
            name: "Office".into(),
            items: vec![MenuItem::action("Quit Office", Quit)],
            disabled: false,
        },
        Menu {
            name: "File".into(),
            items: vec![
                MenuItem::action("New Document", NewDocument),
                MenuItem::action("New Spreadsheet", NewSpreadsheet),
                MenuItem::action("New Presentation", NewPresentation),
                MenuItem::separator(),
                MenuItem::action("Open…", Open),
                MenuItem::action("Save", Save),
                MenuItem::action("Save As…", SaveAs),
                MenuItem::separator(),
                MenuItem::action("Close Tab", CloseTab),
            ],
            disabled: false,
        },
        Menu {
            name: "View".into(),
            items: vec![
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
                MenuItem::separator(),
                MenuItem::action("Next Tab", NextTab),
                MenuItem::action("Previous Tab", PreviousTab),
            ],
            disabled: false,
        },
    ]);
}

pub struct Workspace {
    editors: Vec<Editor>,
    /// The tab in front; `None` shows the start page.
    active: Option<usize>,
    recent: Recent,
    focus: FocusHandle,
    observers: HashMap<EntityId, Subscription>,
}

impl Workspace {
    pub fn new(files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| this.confirm_quit(window, cx))
                .unwrap_or(true)
        });
        let mut workspace = Self {
            editors: Vec::new(),
            active: None,
            recent: Recent::load(),
            focus,
            observers: HashMap::new(),
        };
        for path in files {
            workspace.open(&path, window, cx);
        }
        workspace
    }

    fn add(&mut self, editor: Editor, window: &mut Window, cx: &mut Context<Self>) {
        let observer = match &editor {
            Editor::Document(view) => cx.observe(view, |_, _, cx| cx.notify()),
            Editor::Spreadsheet(view) => cx.observe(view, |_, _, cx| cx.notify()),
            Editor::Presentation(view) => cx.observe(view, |_, _, cx| cx.notify()),
            Editor::Pdf(view) => cx.observe(view, |_, _, cx| cx.notify()),
        };
        self.observers.insert(editor.entity_id(), observer);
        self.editors.push(editor);
        self.activate(Some(self.editors.len() - 1), window, cx);
    }

    fn activate(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.active = index.filter(|i| *i < self.editors.len());
        match self.active {
            Some(i) => self.editors[i].focus(window, cx),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    fn create(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = Editor::new(kind, window, cx) {
            self.add(editor, window, cx);
        }
    }

    pub fn open(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if let Some(i) = self
            .editors
            .iter()
            .position(|e| e.path(cx).as_deref() == Some(path.as_path()))
        {
            return self.activate(Some(i), window, cx);
        }
        match Editor::open(&path, window, cx) {
            Ok(editor) => {
                self.recent.push(&path);
                self.add(editor, window, cx);
            }
            Err(error) => window.push_notification(
                Notification::error(error).title("Could not open the file"),
                cx,
            ),
        }
    }

    fn prompt_open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                this.update_in(cx, |this, window, cx| {
                    paths.iter().for_each(|p| this.open(p, window, cx))
                })
                .ok();
            }
        })
        .detach();
    }

    /// Saves the editor at `index` to its own file, or asks where when it has none or `ask`.
    /// Resolves to whether the file was written.
    fn save(
        &mut self,
        index: usize,
        ask: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let Some(editor) = self.editors.get(index).cloned() else {
            return Task::ready(false);
        };
        let current = editor.path(cx);
        if let Some(path) = current.clone().filter(|_| !ask) {
            return Task::ready(self.write(&editor, &path, window, cx));
        }
        let directory = current
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(dirs::document_dir)
            .unwrap_or_default();
        let stem = current
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| "Untitled".into(), |s| s.to_string_lossy().into_owned());
        let name = format!("{stem}.{}", editor.kind().extension());
        let chosen = cx.prompt_for_new_path(&directory, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return false;
            };
            this.update_in(cx, |this, window, cx| {
                this.write(&editor, &path, window, cx)
            })
            .unwrap_or(false)
        })
    }

    fn write(
        &mut self,
        editor: &Editor,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match editor.save(path, cx) {
            Ok(()) => {
                self.recent.push(path);
                cx.notify();
                true
            }
            Err(error) => {
                window.push_notification(
                    Notification::error(error).title("Could not save the file"),
                    cx,
                );
                false
            }
        }
    }

    /// Closes a tab, asking first when it has unsaved changes.
    fn close(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editors.get(index).cloned() else {
            return;
        };
        if !editor.is_dirty(cx) {
            return self.remove(&editor, window, cx);
        }
        let message = format!("Save changes to “{}” before closing?", editor.title(cx));
        let answer = window.prompt(
            PromptLevel::Warning,
            &message,
            None,
            &["Save", "Don't Save", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let close = match answer.await {
                Ok(0) => {
                    let saved = this.update_in(cx, |this, window, cx| {
                        let index = this
                            .editors
                            .iter()
                            .position(|e| e.entity_id() == editor.entity_id())?;
                        Some(this.save(index, false, window, cx))
                    });
                    match saved.ok().flatten() {
                        Some(task) => task.await,
                        None => false,
                    }
                }
                Ok(1) => true,
                _ => false,
            };
            if close {
                this.update_in(cx, |this, window, cx| this.remove(&editor, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn remove(&mut self, editor: &Editor, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self
            .editors
            .iter()
            .position(|e| e.entity_id() == editor.entity_id())
        else {
            return;
        };
        self.editors.remove(index);
        self.observers.remove(&editor.entity_id());
        let next = match self.active {
            Some(active) if active > index => Some(active - 1),
            Some(active) if active == index => {
                (!self.editors.is_empty()).then(|| index.min(self.editors.len() - 1))
            }
            other => other,
        };
        self.activate(next, window, cx);
    }

    /// Whether the window may close now; with unsaved files it asks and quits on confirmation.
    fn confirm_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let unsaved = self.editors.iter().filter(|e| e.is_dirty(cx)).count();
        if unsaved == 0 {
            return true;
        }
        let message = if unsaved == 1 {
            "A file has unsaved changes.".to_string()
        } else {
            format!("{unsaved} files have unsaved changes.")
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &message,
            Some("Quit and lose them?"),
            &["Quit", "Cancel"],
            cx,
        );
        cx.spawn(async move |_, cx| {
            if let Ok(0) = answer.await {
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        false
    }

    fn cycle(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.editors.is_empty() {
            return;
        }
        let count = self.editors.len() as isize;
        let current = self.active.map_or(-1, |i| i as isize);
        self.activate(
            Some((current + step).rem_euclid(count) as usize),
            window,
            cx,
        );
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let tabs = self.editors.iter().enumerate().map(|(i, editor)| {
            let active = self.active == Some(i);
            let dirty = editor.is_dirty(cx);
            div()
                .id(("tab", i))
                .group("tab")
                .flex()
                .items_center()
                .gap_2()
                .h(px(28.0))
                .max_w(px(220.0))
                .pl_3()
                .pr_1()
                .rounded_md()
                .text_sm()
                .cursor_pointer()
                .when(active, |d| {
                    d.bg(theme.background).text_color(theme.foreground)
                })
                .when(!active, |d| {
                    d.text_color(theme.muted_foreground)
                        .hover(|d| d.bg(theme.secondary))
                })
                .on_click(
                    cx.listener(move |this, _, window, cx| this.activate(Some(i), window, cx)),
                )
                .child(Icon::new(editor.kind().icon()).size_3p5())
                .child(div().flex_1().truncate().child(editor.title(cx)))
                .child(
                    div()
                        .relative()
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(dirty, |d| {
                            d.child(
                                div()
                                    .size(px(7.0))
                                    .rounded_full()
                                    .bg(theme.muted_foreground)
                                    .group_hover("tab", |d| d.invisible()),
                            )
                        })
                        .child(
                            Button::new(("close", i))
                                .icon(IconName::X)
                                .ghost()
                                .xsmall()
                                .absolute()
                                .invisible()
                                .group_hover("tab", |d| d.visible())
                                .when(active && !dirty, |b| b.visible())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close(i, window, cx);
                                })),
                        ),
                )
        });
        div()
            .flex()
            .items_center()
            .gap_1()
            .min_w_0()
            .children(tabs)
            .child({
                let focus = self.focus.clone();
                Button::new("new")
                    .icon(IconName::Plus)
                    .ghost()
                    .small()
                    .tooltip("New")
                    .dropdown_menu(move |menu, _, _| {
                        menu.action_context(focus.clone())
                            .menu_with_icon(
                                "Blank document",
                                Kind::Document.icon(),
                                Box::new(NewDocument),
                            )
                            .menu_with_icon(
                                "Blank spreadsheet",
                                Kind::Spreadsheet.icon(),
                                Box::new(NewSpreadsheet),
                            )
                            .menu_with_icon(
                                "Blank presentation",
                                Kind::Presentation.icon(),
                                Box::new(NewPresentation),
                            )
                            .separator()
                            .menu_with_icon("Open…", IconName::FolderOpen, Box::new(Open))
                    })
            })
    }

    fn render_start(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().colors;
        let new_card =
            |id: &'static str, kind: Kind, label: &'static str| {
                div()
                    .id(id)
                    .group(id)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.create(kind, window, cx)))
                    .child(div().h(px(132.0)).flex().items_end().child(
                        paper(kind, &theme).group_hover(id, |d| d.border_color(theme.primary)),
                    ))
                    .child(div().text_sm().child(label))
            };
        let recent = self.recent.paths().iter().enumerate().map(|(i, path)| {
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
                .on_click(cx.listener(move |this, _, window, cx| this.open(&path, window, cx)))
                .child(
                    Icon::new(kind.icon())
                        .size_4()
                        .text_color(theme.muted_foreground),
                )
                .child(div().text_sm().child(name))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(folder),
                )
        });
        div()
            .size_full()
            .flex()
            .justify_center()
            .overflow_hidden()
            .bg(theme.muted)
            .child(
                div()
                    .w_full()
                    .max_w(px(680.0))
                    .px_8()
                    .pt(px(88.0))
                    .flex()
                    .flex_col()
                    .gap_8()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Office"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Documents, spreadsheets, presentations and PDF."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_10()
                            .child(new_card("new-document", Kind::Document, "Blank document"))
                            .child(new_card(
                                "new-spreadsheet",
                                Kind::Spreadsheet,
                                "Blank spreadsheet",
                            ))
                            .child(new_card(
                                "new-presentation",
                                Kind::Presentation,
                                "Blank presentation",
                            )),
                    )
                    .child(
                        div().flex().child(
                            Button::new("open")
                                .icon(IconName::FolderOpen)
                                .label("Open…")
                                .ghost()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.prompt_open(&Open, window, cx)
                                })),
                        ),
                    )
                    .when(!self.recent.paths().is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .px_3()
                                        .pb_1()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.muted_foreground)
                                        .child("Recent"),
                                )
                                .children(recent),
                        )
                    }),
            )
    }
}

/// A blank page of `kind` in miniature: text lines, a grid or a 16:9 slide.
fn paper(kind: Kind, theme: &ThemeColor) -> Div {
    let line = |width: f32| div().h(px(3.0)).w(relative(width)).bg(theme.border);
    let sheet = div()
        .bg(gpui_kit::white())
        .border_1()
        .border_color(theme.border)
        .rounded(px(2.0))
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
                        .border_color(theme.border)
                        .children(
                            (0..5).map(|_| div().flex_1().border_r_1().border_color(theme.border)),
                        )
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

/// A folder as people read it: the home directory as `~`.
fn tilde(path: &Path) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match self.active {
            Some(i) => format!("{} — Office", self.editors[i].title(cx)),
            None => "Office".into(),
        };
        window.set_window_title(&title);
        let body = match self.active.and_then(|i| self.editors.get(i)) {
            Some(editor) => editor.view().into_any_element(),
            None => self.render_start(cx).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &NewDocument, window, cx| {
                this.create(Kind::Document, window, cx)
            }))
            .on_action(cx.listener(|this, _: &NewSpreadsheet, window, cx| {
                this.create(Kind::Spreadsheet, window, cx)
            }))
            .on_action(cx.listener(|this, _: &NewPresentation, window, cx| {
                this.create(Kind::Presentation, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ShowStart, window, cx| this.activate(None, window, cx)),
            )
            .on_action(cx.listener(Self::prompt_open))
            .on_action(cx.listener(|this, _: &Save, window, cx| {
                if let Some(i) = this.active {
                    this.save(i, false, window, cx).detach();
                }
            }))
            .on_action(cx.listener(|this, _: &SaveAs, window, cx| {
                if let Some(i) = this.active {
                    this.save(i, true, window, cx).detach();
                }
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                if let Some(i) = this.active {
                    this.close(i, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle(1, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| this.cycle(-1, window, cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| {
                if let Some(editor) = this.active.and_then(|i| this.editors.get(i)) {
                    editor.zoom(1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                if let Some(editor) = this.active.and_then(|i| this.editors.get(i)) {
                    editor.zoom(-1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                if this.confirm_quit(window, cx) {
                    cx.quit();
                }
            }))
            .child(
                TitleBar::new()
                    .bg(cx.theme().secondary)
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(self.render_tabs(cx)),
            )
            .child(div().flex_1().min_h_0().child(body))
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt;

    use super::*;

    #[gpui_kit::test]
    fn tabs_open_and_close(cx: &mut TestAppContext) {
        let (window, workspace) =
            crate::test_window(cx, |window, cx| Workspace::new(Vec::new(), window, cx));
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.dispatch_action(Box::new(NewSpreadsheet), cx);
            window.dispatch_action(Box::new(NewDocument), cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.update(|cx| {
            let workspace = workspace.read(cx);
            assert_eq!(workspace.editors.len(), 2);
            assert_eq!(workspace.active, Some(1));
            assert_eq!(workspace.editors[1].title(cx).as_ref(), "Untitled document");
        });
        cx.update_window(window, |_, window, cx| {
            window.dispatch_action(Box::new(CloseTab), cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.update(|cx| {
            let workspace = workspace.read(cx);
            assert_eq!(workspace.editors.len(), 1);
            assert_eq!(workspace.active, Some(0));
        });
    }
}
