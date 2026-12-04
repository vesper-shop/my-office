//! Office: one window for documents, spreadsheets, presentations and PDF on the Craft engines.

mod assets;
mod editor;
#[cfg(feature = "snapshot")]
mod snapshot;
mod theme;
mod workspace;

use std::path::PathBuf;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use url::Url;

use crate::workspace::Workspace;

fn main() {
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    // Finder opens documents with an Apple Event, not arguments; it can arrive before the window.
    let (opened, requests) = async_channel::unbounded::<Vec<PathBuf>>();
    let app = gpui_kit::application().with_assets(assets::AppAssets);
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
        workspace::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(
                None,
                size(px(1280.0), px(840.0)),
                cx,
            )),
            window_min_size: Some(size(px(720.0), px(480.0))),
            ..TitleBar::window_options()
        };
        let opened = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Workspace::new(files, window, cx))
        });
        match opened {
            Ok((window, workspace)) => {
                cx.spawn(async move |cx| {
                    while let Ok(paths) = requests.recv().await {
                        let _ = window.update(cx, |_, window, cx| {
                            workspace.update(cx, |workspace, cx| {
                                for path in &paths {
                                    workspace.open(path, window, cx);
                                }
                            });
                            window.activate_window();
                        });
                    }
                })
                .detach();
                #[cfg(feature = "snapshot")]
                snapshot::schedule(window, cx);
            }
            Err(error) => {
                eprintln!("Office could not open its window: {error}");
                cx.quit();
            }
        }
        cx.activate(true);
    });
}

/// A headless window holding one view, with the app's key bindings installed.
#[cfg(test)]
fn test_window<V: Render + 'static>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) -> (AnyWindowHandle, Entity<V>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        workspace::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| build(window, cx))
        })
        .expect("test window")
    })
}
