//! Development aid behind the `snapshot` feature: renders the window offscreen to the PNG named
//! by `OFFICE_SNAPSHOT` once the first files have settled, then quits. No screen access needed.

use std::time::Duration;

use gpui_kit::test::TestWindowExt;
use gpui_kit::*;

pub fn schedule(window: AnyWindowHandle, cx: &mut App) {
    let Some(out) = std::env::var_os("OFFICE_SNAPSHOT") else {
        return;
    };
    cx.spawn(async move |cx| {
        for _ in 0..3 {
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
            let _ = window.update(cx, |_, window, cx| window.render_frame(cx));
        }
        let _ = window.update(cx, |_, window, _| {
            match window.render_to_image() {
                Ok(image) => image.save(&out).map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            }
            .unwrap_or_else(|e| eprintln!("snapshot: {e}"))
        });
        cx.update(|cx| cx.quit());
    })
    .detach();
}
