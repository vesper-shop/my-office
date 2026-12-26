use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme, Sizable, TitleBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

mod files;
mod recent;
mod start;
#[cfg(test)]
mod tests;

pub use self::recent::Recent;
use crate::actions::*;
use crate::editor::{Editor, File, Kind};
use crate::reorder::{Item, Reordered};

pub struct Workspace {
    editors: Vec<Editor>,
    /// The tab in front; `None` shows the start page.
    active: Option<usize>,
    /// Files still being read.
    opening: usize,
    recent: Recent,
    focus: FocusHandle,
    tabs: ScrollHandle,
    observers: HashMap<EntityId, Subscription>,
    /// When the open files were last changed, as far as this window knows.
    modified: HashMap<PathBuf, SystemTime>,
}

impl Workspace {
    pub fn new(recent: Recent, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| {
                this.leave("Quit", |cx| cx.quit(), window, cx)
            })
            .is_err()
        });
        // Shortcuts reach the window through the focus, so it never stays on something closed.
        cx.on_focus_lost(window, |this, window, cx| {
            this.activate(this.active, window, cx)
        })
        .detach();
        Self {
            editors: Vec::new(),
            active: None,
            opening: 0,
            recent,
            focus,
            tabs: ScrollHandle::new(),
            observers: HashMap::new(),
            modified: HashMap::new(),
        }
    }

    fn add(&mut self, file: File, window: &mut Window, cx: &mut Context<Self>) -> usize {
        let editor = Editor::new(file, window, cx);
        let observer = match &editor {
            Editor::Document(view) => cx.observe(view, |_, _, cx| cx.notify()),
            Editor::Spreadsheet(view) => cx.observe(view, |_, _, cx| cx.notify()),
            Editor::Presentation(view) => cx.observe(view, |_, _, cx| cx.notify()),
            Editor::Pdf(view) => cx.observe(view, |_, _, cx| cx.notify()),
        };
        self.observers.insert(editor.entity_id(), observer);
        self.editors.push(editor);
        cx.notify();
        self.editors.len() - 1
    }

    fn activate(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.active = index.filter(|i| *i < self.editors.len());
        for (i, editor) in self.editors.iter().enumerate() {
            if Some(i) != self.active {
                editor.hide(cx);
            }
        }
        match self.active {
            Some(i) => {
                self.editors[i].focus(window, cx);
                self.tabs.scroll_to_item(i);
            }
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    fn create(&mut self, file: File, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.add(file, window, cx);
        self.activate(Some(index), window, cx);
    }

    fn tab(&self, path: &Path, cx: &App) -> Option<usize> {
        self.editors
            .iter()
            .position(|e| e.path(cx).as_deref() == Some(path))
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

    fn cycle(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.editors.is_empty() {
            return;
        }
        let count = self.editors.len() as isize;
        // The start page comes before the first tab and after the last.
        let next = match self.active {
            Some(active) => (active as isize + step).rem_euclid(count),
            None => step.min(0).rem_euclid(count),
        };
        self.activate(Some(next as usize), window, cx);
    }

    fn reorder(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let editor = self.editors.remove(from);
        self.editors.insert(to, editor);
        self.active = self.active.map(|active| match active {
            active if active == from => to,
            active if (from..=to).contains(&active) => active - 1,
            active if (to..from).contains(&active) => active + 1,
            active => active,
        });
        cx.notify();
    }

    fn move_tab(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(active) = self.active else { return };
        let to = active.checked_add_signed(step);
        if let Some(to) = to.filter(|to| *to < self.editors.len()) {
            self.reorder(active, to, cx);
            self.tabs.scroll_to_item(to);
        }
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().colors;
        let tabs = self.editors.iter().enumerate().map(|(i, editor)| {
            let dirty = editor.is_dirty(cx);
            let name = editor.title(cx);
            let tab = Tab::new().group("tab").label(name.clone()).suffix(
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
                            .when(self.active == Some(i) && !dirty, |b| b.visible())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close(i, window, cx);
                            })),
                    ),
            );
            let item = Item {
                list: "files",
                axis: Axis::Horizontal,
                index: i,
                name,
            };
            let reorder =
                cx.listener(|this, it: &Reordered, _, cx| this.reorder(it.from, it.to, cx));
            item.reorderable(tab, reorder)
        });
        let focus = self.focus.clone();
        TabBar::new("files")
            .segmented()
            .min_w_0()
            .menu(self.editors.len() > 1)
            .max_width(px(220.0))
            .track_scroll(&self.tabs)
            .when_some(self.active, |bar, i| bar.selected_index(i))
            .on_click(cx.listener(|this, i, window, cx| this.activate(Some(*i), window, cx)))
            .children(tabs)
            .suffix(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(self.opening > 0, |d| d.child(Spinner::new().small()))
                    .child(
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
                            }),
                    ),
            )
    }
}

/// Only macOS shows the menus of an application by itself.
fn menu() -> Option<impl IntoElement> {
    let button = Button::new("menu").icon(IconName::Menu).ghost().small();
    let button = button.dropdown_menu(|menu, window, cx| {
        // Actions go to what has the focus now, which then has it again.
        let menu = menu.when_some(window.focused(cx), PopupMenu::action_context);
        let sections = cx.get_menus().into_iter().flatten();
        sections.fold(menu, |menu, section| {
            menu.submenu(section.name, window, cx, move |menu, _, _| {
                section.items.iter().fold(menu, |menu, item| match item {
                    OwnedMenuItem::Action { name, action, .. } => {
                        menu.menu(name.clone(), action.boxed_clone())
                    }
                    _ => menu.separator(),
                })
            })
        })
    });
    (!cfg!(target_os = "macos")).then_some(button)
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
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
            Some(editor) => div()
                .size_full()
                .px_2()
                .pb_2()
                .child(
                    div()
                        .size_full()
                        .overflow_hidden()
                        .rounded(cx.theme().radius_lg)
                        .bg(cx.theme().background)
                        .child(editor.view()),
                )
                .into_any_element(),
            None => self.render_start(cx).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .bg(cx.theme().sidebar)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &NewDocument, window, cx| {
                this.create(
                    File::Document(Box::new(::document::Document::new())),
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(|this, _: &NewSpreadsheet, window, cx| {
                this.create(
                    File::Spreadsheet(Box::new(::spreadsheet::Workbook::new())),
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(|this, _: &NewPresentation, window, cx| {
                this.create(
                    File::Presentation(Box::new(::presentation::Presentation::new())),
                    window,
                    cx,
                )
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
            .on_action(cx.listener(|this, _: &MoveTabLeft, _, cx| this.move_tab(-1, cx)))
            .on_action(cx.listener(|this, _: &MoveTabRight, _, cx| this.move_tab(1, cx)))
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
                this.leave("Quit", |cx| cx.quit(), window, cx)
            }))
            .child(
                TitleBar::new()
                    .h(px(40.0))
                    .bg(transparent_black())
                    .children(menu())
                    // The title bar never shrinks below its content, so the tabs ask for no width.
                    .when(!self.editors.is_empty(), |bar| {
                        bar.child(div().w_0().flex_1().flex().child(self.render_tabs(cx)))
                    }),
            )
            .child(div().flex_1().min_h_0().child(body))
    }
}
