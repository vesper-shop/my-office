use gpui_kit::component::ActiveTheme;
use gpui_kit::*;

pub struct Item {
    pub list: &'static str,
    pub axis: Axis,
    pub index: usize,
    pub name: SharedString,
}

/// `to` is the index after the item is moved.
pub struct Reordered {
    pub from: usize,
    pub to: usize,
}

struct Dragged {
    list: &'static str,
    index: usize,
}

struct DraggedName {
    name: SharedString,
    grip: Point<Pixels>,
}

impl Item {
    pub fn reorderable<E: StatefulInteractiveElement>(
        self,
        element: E,
        on_reorder: impl Fn(&Reordered, &mut Window, &mut App) + 'static,
    ) -> E {
        let Self {
            list,
            axis,
            index,
            name,
        } = self;
        element
            .on_drag(Dragged { list, index }, move |_, grip, _, cx| {
                let name = name.clone();
                cx.new(|_| DraggedName { name, grip })
            })
            .can_drop(move |dragged, _, _| {
                let dragged = dragged.downcast_ref::<Dragged>();
                dragged.is_some_and(|it| it.list == list && it.index != index)
            })
            .drag_over(move |style, dragged: &Dragged, _, cx| {
                let side = px(if dragged.index < index { -2.0 } else { 2.0 });
                style.rounded(px(0.0)).shadow(vec![BoxShadow {
                    color: cx.theme().drag_border,
                    offset: Point::default().apply_along(axis, |_| side),
                    blur_radius: px(0.0),
                    spread_radius: px(0.0),
                    inset: true,
                }])
            })
            .on_drop(move |dragged: &Dragged, window, cx| {
                let (from, to) = (dragged.index, index);
                on_reorder(&Reordered { from, to }, window, cx)
            })
    }
}

impl Render for DraggedName {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = div()
            .px_2()
            .py_1()
            .rounded(cx.theme().radius)
            .bg(cx.theme().background)
            .shadow_md()
            .text_sm()
            .text_color(cx.theme().foreground)
            .child(self.name.clone());
        let place = div().pl(self.grip.x + px(12.0)).pt(self.grip.y + px(8.0));
        place.child(name)
    }
}
