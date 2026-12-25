use std::error::Error;
use std::path::PathBuf;

use cargo_packager_updater::{Config, Update, check_update};
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::*;

use crate::actions::CheckForUpdates;
use crate::workspace::Workspace;

const MANIFEST: &str =
    "https://github.com/vesper-shop/my-office/releases/latest/download/latest.json";
const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU4ODI0QkVDNTAxOTNDRDIKUldUU1BCbFE3RXVDV01OSFNOaGw5VExmUklIbWtBL0hzUkptQXl2WkRVY0NVRm9MdDJjR0RBTmMK";

struct Progress;

pub fn init(workspace: &Entity<Workspace>, cx: &mut App) {
    let Some(app) = installed(cx) else { return };
    // Once replaced, the running app no longer knows its path.
    cx.set_restart_path(app);
    let asking = workspace.clone();
    cx.on_action(move |_: &CheckForUpdates, cx| check(true, asking.clone(), cx));
    check(false, workspace.clone(), cx);
}

/// What an update replaces, unless this was only built here.
fn installed(cx: &App) -> Option<PathBuf> {
    let app = cx.app_path().ok()?;
    if cfg!(target_os = "macos") {
        app.extension().is_some_and(|it| it == "app").then_some(app)
    } else if cfg!(windows) {
        app.with_file_name("uninstall.exe").exists().then_some(app)
    } else {
        std::env::var_os("APPIMAGE").map(PathBuf::from)
    }
}

fn check(asked: bool, workspace: Entity<Workspace>, cx: &mut App) {
    let release = cx.background_spawn(async {
        let config = Config {
            endpoints: vec![MANIFEST.parse()?],
            pubkey: PUBLIC_KEY.into(),
            ..Config::default()
        };
        let release = check_update(env!("CARGO_PKG_VERSION").parse()?, config)?;
        Ok::<_, Box<dyn Error + Send + Sync>>(release)
    });
    cx.spawn(async move |cx| {
        let note = match release.await {
            Ok(Some(update)) => offer(update, workspace),
            Ok(None) if asked => Notification::success("This is the latest version."),
            Ok(None) => return,
            Err(error) if asked => {
                Notification::error(error.to_string()).title("Could not check for updates")
            }
            Err(error) => return eprintln!("Office could not check for updates: {error}"),
        };
        cx.update(|cx| {
            let window = cx.active_window().or(cx.windows().first().copied());
            window?
                .update(cx, |_, window, cx| window.push_notification(note, cx))
                .ok()
        });
    })
    .detach();
}

fn offer(update: Update, workspace: Entity<Workspace>) -> Notification {
    Notification::new()
        .id::<Progress>()
        .message(format!("Office {} is available.", update.version))
        .autohide(false)
        .action(move |_, _, _| {
            let (update, workspace) = (update.clone(), workspace.clone());
            Button::new("update")
                .primary()
                .label("Update and Restart")
                .on_click(move |_, window, cx| {
                    install(update.clone(), workspace.clone(), window, cx)
                })
        })
}

fn install(update: Update, workspace: Entity<Workspace>, window: &mut Window, cx: &mut App) {
    let note = Notification::new()
        .id::<Progress>()
        .message(format!("Downloading Office {}…", update.version))
        .autohide(false);
    window.push_notification(note, cx);
    let downloaded = cx.background_spawn({
        let update = update.clone();
        async move { update.download() }
    });
    window
        .spawn(cx, async move |cx| {
            let downloaded = downloaded.await;
            cx.update(|window, cx| {
                window.remove_notification::<Progress>(cx);
                let bytes = match downloaded {
                    Ok(bytes) => bytes,
                    Err(error) => return fail(&error, window, cx),
                };
                let handle = window.window_handle();
                // On Windows the app ends as soon as its installer starts.
                let restart = move |cx: &mut App| match update.install(bytes) {
                    Ok(()) => cx.restart(),
                    Err(error) => {
                        handle
                            .update(cx, |_, window, cx| fail(&error, window, cx))
                            .ok();
                    }
                };
                workspace.update(cx, |workspace, cx| {
                    workspace.leave("Restart", restart, window, cx)
                });
            })
            .ok();
        })
        .detach();
}

fn fail(error: &cargo_packager_updater::Error, window: &mut Window, cx: &mut App) {
    let error = Notification::error(error.to_string()).title("Could not update");
    window.push_notification(error, cx);
}
