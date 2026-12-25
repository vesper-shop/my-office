use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gpui_kit::component::WindowExt;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;

use super::Workspace;
use crate::actions::Open;
use crate::editor::{Editor, File};

impl Workspace {
    /// Files are read at the same time and off the main thread, so a large one holds up neither the
    /// window nor the rest.
    pub fn open(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let files: Vec<_> = paths
            .iter()
            .map(|path| {
                let path = dunce::canonicalize(path).unwrap_or_else(|_| path.clone());
                let file = self.tab(&path, cx).is_none().then(|| {
                    let path = path.clone();
                    cx.background_spawn(async move { (modified(&path), File::read(&path)) })
                });
                (path, file)
            })
            .collect();
        self.opening += files.len();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let mut front = true;
            for (path, file) in files {
                let file = match file {
                    Some(file) => Some(file.await),
                    None => None,
                };
                let shown = this.update_in(cx, |this, window, cx| {
                    this.opening -= 1;
                    let index = this.show(&path, file, window, cx);
                    if front && index.is_some() {
                        this.activate(index, window, cx);
                    }
                    index.is_some()
                });
                match shown {
                    Ok(shown) => front &= !shown,
                    Err(_) => return,
                }
            }
        })
        .detach();
    }

    /// The tab for a file that was just read, or that was already open and so was not.
    fn show(
        &mut self,
        path: &Path,
        file: Option<(Option<SystemTime>, Result<File, String>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        cx.notify();
        if let Some(index) = self.tab(path, cx) {
            return Some(index);
        }
        let (modified, file) = file?;
        match file {
            Ok(file) => {
                self.recent.push(path);
                self.modified.extend(modified.map(|at| (path.into(), at)));
                Some(self.add(file, window, cx))
            }
            Err(error) => {
                window.push_notification(
                    Notification::error(error).title("Could not open the file"),
                    cx,
                );
                None
            }
        }
    }

    pub(super) fn prompt_open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                this.update_in(cx, |this, window, cx| this.open(&paths, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Resolves to whether the file was written.
    pub(super) fn save(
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
        if let Some(path) = editor.target(cx).filter(|_| !ask) {
            let modified = modified(&path);
            if modified.is_none() || modified.as_ref() == self.modified.get(&path) {
                return Task::ready(self.write(&editor, &path, window, cx));
            }
            let answer = window.prompt(
                PromptLevel::Warning,
                &format!("“{}” was changed by another program.", editor.title(cx)),
                Some("Replace it with the version in this window?"),
                &["Replace", "Cancel"],
                cx,
            );
            return cx.spawn_in(window, async move |this, cx| {
                let write = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.write(&editor, &path, window, cx)
                };
                matches!(answer.await, Ok(0)) && this.update_in(cx, write).unwrap_or(false)
            });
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
            let Ok(Ok(Some(mut path))) = chosen.await else {
                return false;
            };
            // Links resolved, as when it is opened, so that opening it again finds this tab.
            if let (Some(folder), Some(name)) = (path.parent(), path.file_name())
                && let Ok(folder) = dunce::canonicalize(folder)
            {
                path = folder.join(name);
            }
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
                self.modified
                    .extend(modified(path).map(|at| (path.into(), at)));
                // An engine that can't keep everything in a format leaves the file as it was.
                if editor.path(cx).as_deref() != Some(path) {
                    let copy = format!("{} may not hold everything in this file.", path.display());
                    window.push_notification(Notification::info(copy).title("Saved a copy"), cx);
                }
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

    pub(super) fn close(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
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

    pub fn leave(
        &mut self,
        action: &'static str,
        exit: impl FnOnce(&mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unsaved = self.editors.iter().filter(|e| e.is_dirty(cx)).count();
        let message = match unsaved {
            0 => return cx.defer(exit),
            1 => "A file has unsaved changes.".to_string(),
            _ => format!("{unsaved} files have unsaved changes."),
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &message,
            Some(&format!("{action} and lose them?")),
            &[action, "Cancel"],
            cx,
        );
        cx.spawn(async move |_, cx| {
            if let Ok(0) = answer.await {
                cx.update(exit);
            }
        })
        .detach();
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}
