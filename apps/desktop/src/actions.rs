use gpui_kit::*;

actions!(
    office,
    [
        NewDocument,
        NewSpreadsheet,
        NewPresentation,
        ShowStart,
        Open,
        Save,
        SaveAs,
        CloseTab,
        NextTab,
        PreviousTab,
        ZoomIn,
        ZoomOut,
        CheckForUpdates,
        Quit
    ]
);

macro_rules! primary {
    ($keys:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $keys)
        } else {
            concat!("ctrl-", $keys)
        }
    };
}

const EDITORS: &str = "Document || Spreadsheet || Presentation";

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(primary!("n"), ShowStart, None),
        KeyBinding::new(primary!("t"), ShowStart, None),
        KeyBinding::new(primary!("o"), Open, None),
        KeyBinding::new(primary!("s"), Save, None),
        KeyBinding::new(primary!("shift-s"), SaveAs, None),
        KeyBinding::new(primary!("w"), CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        // Shift+] and Shift+[: the platform reports the symbol they type.
        KeyBinding::new(primary!("}"), NextTab, None),
        KeyBinding::new(primary!("{"), PreviousTab, None),
        KeyBinding::new(primary!("="), ZoomIn, None),
        KeyBinding::new(primary!("+"), ZoomIn, None),
        KeyBinding::new(primary!("-"), ZoomOut, None),
        KeyBinding::new(primary!("q"), Quit, None),
        // The editors take Tab, which moves the focus everywhere else.
        KeyBinding::new("tab", NoAction, Some(EDITORS)),
        KeyBinding::new("shift-tab", NoAction, Some(EDITORS)),
    ]);
    cx.set_menus(vec![
        Menu {
            name: "Office".into(),
            items: vec![
                MenuItem::action("Check for Updates…", CheckForUpdates),
                MenuItem::separator(),
                MenuItem::action("Quit Office", Quit),
            ],
            disabled: false,
        },
        Menu {
            name: "File".into(),
            items: vec![
                MenuItem::action("New Document", NewDocument),
                MenuItem::action("New Spreadsheet", NewSpreadsheet),
                MenuItem::action("New Presentation", NewPresentation),
                MenuItem::separator(),
                MenuItem::action("Open…", Open),
                MenuItem::action("Save", Save),
                MenuItem::action("Save As…", SaveAs),
                MenuItem::separator(),
                MenuItem::action("Close Tab", CloseTab),
            ],
            disabled: false,
        },
        Menu {
            name: "View".into(),
            items: vec![
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
                MenuItem::separator(),
                MenuItem::action("Next Tab", NextTab),
                MenuItem::action("Previous Tab", PreviousTab),
            ],
            disabled: false,
        },
    ]);
}
