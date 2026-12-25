//! Engine shortcuts (`Mod+Shift+Left`, `Cmd+B`) matched against GPUI keystrokes, so each
//! editor keeps the key bindings its engine declares.

use gpui_kit::Keystroke;

/// GPUI reports a symbol typed with Shift as that symbol without Shift, so `Shift+.` arrives as
/// `>`. The pairs are the US layout's, which the engines write their shortcuts in.
const PLAIN: &str = "`1234567890-=[]\\;',./";
const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Chord {
    cmd: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: String,
}

pub struct Shortcuts(Vec<(Chord, &'static str)>);

impl Shortcuts {
    /// Commands the shell owns (files, windows) are left out.
    pub fn new(table: Vec<(&'static str, &'static str)>) -> Self {
        let owned = |id: &str| {
            id.starts_with("file.") || id.starts_with("window.") || id.starts_with("app.")
        };
        Self(
            table
                .into_iter()
                .filter(|(_, id)| !owned(id))
                .filter_map(|(text, id)| Some((parse(text)?, id)))
                .collect(),
        )
    }

    /// The caret movement that `keystroke` makes when Shift, held to extend the selection, is let
    /// go: engines declare a movement once and take `{extend}`.
    pub fn extension(&self, keystroke: &Keystroke) -> Option<&'static str> {
        let mut movement = keystroke.clone();
        movement.modifiers.shift = false;
        self.command(&movement)
            .filter(|id| keystroke.modifiers.shift && id.starts_with("caret."))
    }

    pub fn command(&self, keystroke: &Keystroke) -> Option<&'static str> {
        let m = &keystroke.modifiers;
        // Option types characters on macOS (≠, Å).
        if cfg!(target_os = "macos")
            && m.alt
            && !m.platform
            && !m.control
            && keystroke.key.chars().count() == 1
        {
            return None;
        }
        let chord = Chord {
            cmd: m.platform,
            ctrl: m.control,
            alt: m.alt,
            shift: m.shift,
            key: key_name(&keystroke.key),
        };
        self.0.iter().find(|(c, _)| *c == chord).map(|(_, id)| *id)
    }
}

fn parse(text: &str) -> Option<Chord> {
    let mut chord = Chord {
        cmd: false,
        ctrl: false,
        alt: false,
        shift: false,
        key: String::new(),
    };
    for token in text.split('+').map(str::trim) {
        match token.to_ascii_lowercase().as_str() {
            // DeckCraft and GridCraft write Cmd for the main modifier of every system.
            "mod" | "cmd" | "command" if cfg!(target_os = "macos") => chord.cmd = true,
            "mod" | "cmd" | "command" | "ctrl" | "control" => chord.ctrl = true,
            "meta" | "super" => chord.cmd = true,
            "alt" | "option" | "opt" => chord.alt = true,
            "shift" => chord.shift = true,
            "" => chord.key = "+".into(),
            key => chord.key = key_name(key),
        }
    }
    if chord.shift
        && let Ok(symbol) = chord.key.parse::<char>()
        && !symbol.is_ascii_alphabetic()
    {
        chord.shift = false;
        if let Some(at) = PLAIN.find(symbol) {
            chord.key = SHIFTED[at..=at].into();
        }
    }
    (!chord.key.is_empty()).then_some(chord)
}

fn key_name(key: &str) -> String {
    let key = key.to_ascii_lowercase();
    match key.as_str() {
        "esc" => "escape",
        "del" => "delete",
        "return" => "enter",
        "arrowleft" => "left",
        "arrowright" => "right",
        "arrowup" => "up",
        "arrowdown" => "down",
        "pgup" => "pageup",
        "pgdn" => "pagedown",
        "plus" => "+",
        "minus" => "-",
        _ => return key,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_shortcuts() {
        let keys = Shortcuts::new(vec![
            ("Mod+B", "format.bold"),
            ("Shift+Enter", "text.lineBreak"),
            ("Cmd+S", "file.save"),
        ]);
        let bold = Keystroke::parse(if cfg!(target_os = "macos") {
            "cmd-b"
        } else {
            "ctrl-b"
        })
        .unwrap();
        assert_eq!(keys.command(&bold), Some("format.bold"));
        assert_eq!(
            keys.command(&Keystroke::parse("shift-enter").unwrap()),
            Some("text.lineBreak")
        );
        assert_eq!(keys.command(&Keystroke::parse("cmd-s").unwrap()), None);
    }

    #[test]
    fn symbols_with_shift() {
        let keys = Shortcuts::new(vec![
            ("Ctrl+Shift+8", "view.marks"),
            ("Ctrl+Shift+.", "format.growFont"),
            ("Ctrl+Shift+>", "format.growFont"),
            ("Ctrl+.", "plain"),
            ("Ctrl+Shift+K", "format.smallCaps"),
        ]);
        let command = |keystroke: &'static str| keys.command(&Keystroke::parse(keystroke).unwrap());
        assert_eq!(command("ctrl-*"), Some("view.marks"));
        assert_eq!(command("ctrl->"), Some("format.growFont"));
        assert_eq!(command("ctrl-."), Some("plain"));
        assert_eq!(command("ctrl-shift-k"), Some("format.smallCaps"));
    }

    #[test]
    fn option_characters() {
        let keys = Shortcuts::new(vec![("Alt+=", "insert.equation"), ("Alt+Up", "move.up")]);
        let command = |keystroke: &'static str| keys.command(&Keystroke::parse(keystroke).unwrap());
        let equation = (!cfg!(target_os = "macos")).then_some("insert.equation");
        assert_eq!(command("alt-="), equation);
        assert_eq!(command("alt-up"), Some("move.up"));
    }

    #[test]
    fn shift_with_movements() {
        let keys = Shortcuts::new(vec![
            ("Alt+Left", "caret.wordLeft"),
            ("F8", "select.extend"),
        ]);
        let extension =
            |keystroke: &'static str| keys.extension(&Keystroke::parse(keystroke).unwrap());
        assert_eq!(extension("alt-shift-left"), Some("caret.wordLeft"));
        assert_eq!(extension("alt-left"), None);
        assert_eq!(extension("shift-f8"), None);
    }
}
