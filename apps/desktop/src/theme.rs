//! Office's light and dark palettes, laid over GPUI Kit's default theme.

use gpui_kit::App;
use gpui_kit::component::{Theme, ThemeRegistry};

const THEMES: &str = include_str!("../themes/office.json");

pub fn init(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    if let Err(error) = registry.load_themes_from_str(THEMES) {
        eprintln!("Office could not read its theme, using the default: {error}");
        return;
    }
    let themes = registry.themes();
    let (Some(light), Some(dark)) = (
        themes.get("Office Light").cloned(),
        themes.get("Office Dark").cloned(),
    ) else {
        return;
    };
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
    let mode = theme.mode;
    Theme::change(mode, None, cx);
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::ThemeSet;

    #[test]
    fn both_palettes_parse() {
        let set: ThemeSet = serde_json::from_str(super::THEMES).unwrap();
        let names: Vec<_> = set.themes.iter().map(|t| t.name.to_string()).collect();
        assert_eq!(names, ["Office Light", "Office Dark"]);
    }
}
