//! The blinking caret drawn over engine rasters. GPUI Kit's inputs keep their blinking to
//! themselves, so this follows the same app-wide policy, `Theme::cursor_blink`.

use gpui_kit::component::ActiveTheme;
use gpui_kit::*;

/// The caret's visible phase. Views observe it and draw their caret only while it is visible.
pub struct Blink {
    visible: bool,
    task: Task<()>,
}

impl Blink {
    /// Subscribes `view` to a new caret that blinks while `focus` is focused. It starts blinking at
    /// once: every editor takes focus as it opens, before focus events reach it.
    pub fn new<V: 'static>(
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Entity<Self> {
        let blink = cx.new(|cx| {
            let mut blink = Self {
                visible: true,
                task: Task::ready(()),
            };
            blink.restart(cx);
            blink
        });
        cx.observe(&blink, |_, _, cx| cx.notify()).detach();
        let on = blink.clone();
        cx.on_focus(focus, window, move |_, _, cx| on.update(cx, Self::restart))
            .detach();
        let off = blink.clone();
        cx.on_blur(focus, window, move |_, _, cx| off.update(cx, Self::stop))
            .detach();
        blink
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Shows the caret and starts a new blink cycle: call after every edit or caret move, so the
    /// caret stays visible while the user types.
    pub fn restart(&mut self, cx: &mut Context<Self>) {
        self.visible = true;
        cx.notify();
        let Some(interval) = cx.theme().cursor_blink.interval() else {
            self.task = Task::ready(());
            return;
        };
        self.task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                let toggled = this.update(cx, |this, cx| {
                    this.visible = !this.visible;
                    cx.notify();
                });
                if toggled.is_err() {
                    break;
                }
            }
        });
    }

    /// Leaves the caret visible and stops blinking, as when its view loses focus.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.visible = true;
        self.task = Task::ready(());
        cx.notify();
    }
}
