//! Engine shortcuts (`Mod+Shift+Left`, `Cmd+B`) matched against GPUI keystrokes, so each
//! editor keeps the key bindings its engine declares.

use gpui_kit::Keystroke;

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

    pub fn command(&self, keystroke: &Keystroke) -> Option<&'static str> {
        let m = &keystroke.modifiers;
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
            "mod" if cfg!(target_os = "macos") => chord.cmd = true,
            "mod" | "ctrl" | "control" => chord.ctrl = true,
            "cmd" | "command" | "meta" | "super" => chord.cmd = true,
            "alt" | "option" | "opt" => chord.alt = true,
            "shift" => chord.shift = true,
            "" => chord.key = "+".into(),
            key => chord.key = key_name(key),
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
    fn engine_shortcuts_match_keystrokes() {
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
}
