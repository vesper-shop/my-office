#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod assets;
mod editor;
mod reorder;
#[cfg(feature = "snapshot")]
mod snapshot;
mod theme;
mod update;
mod workspace;

use std::path::PathBuf;

use gpui_kit::component::{Theme, TitleBar};
use gpui_kit::*;
use url::Url;

use crate::workspace::{Recent, Workspace};

fn main() {
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    // Finder opens documents with an Apple Event, not arguments; it can arrive before the window.
    let (opened, requests) = async_channel::unbounded::<Vec<PathBuf>>();
    // The files live in the one window, so closing it is quitting, on macOS too.
    let app = gpui_kit::application()
        .with_assets(assets::AppAssets)
        .with_quit_mode(QuitMode::LastWindowClosed);
    app.on_open_urls(move |urls| {
        let paths = urls
            .iter()
            .filter_map(|url| Url::parse(url).ok()?.to_file_path().ok())
            .collect();
        let _ = opened.try_send(paths);
    });
    app.run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        actions::init(cx);
        let titlebar = TitlebarOptions {
            traffic_light_position: Some(point(px(13.0), px(13.0))),
            ..TitleBar::title_bar_options()
        };
        let options = WindowOptions {
            titlebar: Some(titlebar),
            window_bounds: Some(WindowBounds::centered(
                None,
                size(px(1280.0), px(840.0)),
                cx,
            )),
            window_min_size: Some(size(px(720.0), px(480.0))),
            app_id: Some(env!("CARGO_PKG_NAME").into()),
            ..TitleBar::window_options()
        };
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            window
                .observe_window_appearance(|window, cx| {
                    Theme::sync_system_appearance(Some(window), cx)
                })
                .detach();
            cx.new(|cx| {
                // Files opened for a snapshot are not ones the user opened.
                let recent = dirs::config_dir()
                    .filter(|_| !cfg!(feature = "snapshot"))
                    .map_or_else(Recent::default, |dir| {
                        Recent::load(dir.join("my-office").join("recent.json"))
                    });
                let mut workspace = Workspace::new(recent, window, cx);
                workspace.open(&files, window, cx);
                workspace
            })
        });
        cx.spawn(async move |cx| {
            let (window, workspace) = match opened.await {
                Ok(opened) => opened,
                Err(error) => {
                    eprintln!("Office could not open its window: {error}");
                    return cx.update(|cx| cx.quit());
                }
            };
            cx.update(|cx| update::init(&workspace, cx));
            #[cfg(feature = "snapshot")]
            cx.update(|cx| snapshot::schedule(window, cx));
            while let Ok(paths) = requests.recv().await {
                let _ = window.update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| workspace.open(&paths, window, cx));
                    window.activate_window();
                });
            }
        })
        .detach();
        cx.activate(true);
    });
}

#[cfg(test)]
fn test_window<V: Focusable + Render>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) -> (AnyWindowHandle, Entity<V>) {
    let opened = cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        actions::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| build(window, cx))
        })
    });
    let (window, view) = cx
        .foreground_executor()
        .block_test(opened)
        .expect("test window");
    cx.update_window(window, |_, window, cx| {
        window.focus(&view.focus_handle(cx), cx)
    })
    .unwrap();
    (window, view)
}
