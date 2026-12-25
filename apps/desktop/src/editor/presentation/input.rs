use std::ops::Range;

use gpui_kit::*;

use super::PresentationView;

impl PresentationView {
    /// The text being composed. Clicks and commands end a composition in the engine.
    fn composed(&self) -> Option<&str> {
        self.marked.as_deref().filter(|_| self.deck.is_composing())
    }

    fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        // Without a shape to type into the text goes nowhere.
        let _ = self.deck.insert(text);
        self.show_caret(cx);
        cx.notify();
    }
}

impl EntityInputHandler for PresentationView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        Some(self.composed().unwrap_or_default().to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self
            .composed()
            .map_or(0, |text| text.encode_utf16().count());
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.composed().map(|text| 0..text.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.composed().map(str::to_string) {
            self.insert(&text, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Without a shape to type into there is nothing to compose.
        let _ = self.deck.compose(text);
        self.marked = Some(text.to_string());
        self.show_caret(cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let [x, top, _, bottom] = self.deck.overlay().caret?;
        Some(Bounds::from_corners(
            self.in_window([x, top]),
            self.in_window([x, bottom]),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::TestInput;

    use super::super::tests::Deck;
    use super::*;
    use ::presentation::Presentation;

    #[gpui_kit::test]
    fn composed_text(cx: &mut TestAppContext) {
        let mut deck = Deck::open(Presentation::new(), cx);
        deck.edit_title();
        let view = deck.view.clone();
        let handler = |view| ElementInputHandler::new(Bounds::default(), view);
        deck.step(|window, cx| {
            TestInput::new(handler(view), window).compose_text(None, "ni", None, cx)
        });
        assert_eq!(deck.view(|view| view.deck.overlay().composition.len()), 1);
        assert_eq!(deck.view(|view| view.composed().map(str::len)), Some(2));
        let view = deck.view.clone();
        deck.step(|window, cx| TestInput::new(handler(view), window).commit_text("你好", cx));
        assert_eq!(deck.view(|view| view.composed().map(str::len)), None);
        assert_eq!(deck.title(), "你好");
    }

    #[gpui_kit::test]
    fn text_over_a_selection(cx: &mut TestAppContext) {
        let mut deck = Deck::open(Presentation::new(), cx);
        deck.edit_title();
        deck.input("Old title");
        deck.press("secondary-a");
        assert_eq!(deck.view(|view| view.deck.overlay().text.len()), 1);
        deck.input("New");
        assert_eq!(deck.title(), "New");
    }

    #[gpui_kit::test]
    fn input_method_window(cx: &mut TestAppContext) {
        let mut deck = Deck::open(Presentation::new(), cx);
        deck.edit_title();
        let caret = |deck: &mut Deck| {
            let (view, mut caret) = (deck.view.clone(), None);
            deck.step(|window, cx| {
                caret = view.update(cx, |view, cx| {
                    view.bounds_for_range(0..0, Bounds::default(), window, cx)
                });
            });
            caret.unwrap()
        };
        let before = caret(&mut deck);
        deck.input("Hello");
        let after = caret(&mut deck);
        let slide = deck.view(|view| view.bounds);
        assert!(slide.contains(&before.origin) && slide.contains(&after.origin));
        assert_ne!(after.origin.x, before.origin.x);
    }
}
