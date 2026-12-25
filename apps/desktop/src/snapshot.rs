//! Development aid behind the `snapshot` feature: once the first files have settled, renders the
//! window offscreen in both palettes to `$OFFICE_SNAPSHOT-light.png` and `-dark.png`, then quits.
//! No screen access needed.

use std::time::Duration;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::test::TestWindowExt;
use gpui_kit::*;

pub fn schedule(window: AnyWindowHandle, cx: &mut App) {
    let Ok(out) = std::env::var("OFFICE_SNAPSHOT") else {
        return;
    };
    cx.spawn(async move |cx| {
        for (name, mode) in [("light", ThemeMode::Light), ("dark", ThemeMode::Dark)] {
            for _ in 0..3 {
                let _ = window.update(cx, |_, window, cx| {
                    Theme::change(mode, Some(window), cx);
                    window.render_frame(cx)
                });
                cx.background_executor()
                    .timer(Duration::from_millis(600))
                    .await;
            }
            let path = format!("{out}-{name}.png");
            let _ = window.update(cx, |_, window, _| {
                match window.render_to_image() {
                    Ok(image) => image.save(&path).map_err(|e| e.to_string()),
                    Err(e) => Err(e.to_string()),
                }
                .unwrap_or_else(|e| eprintln!("snapshot: {e}"))
            });
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}
