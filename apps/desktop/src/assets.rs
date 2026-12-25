//! Icons: the component bundle plus the Lucide icons the editors use, and nothing else.

use std::borrow::Cow;

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{AssetSource, Result, SharedString};

pub const LOGO: &str = "logo.svg";

icon_assets!(
    EditorIcons,
    [
        Bold,
        FileType,
        Highlighter,
        Italic,
        List,
        ListOrdered,
        MousePointer2,
        PenLine,
        Percent,
        Presentation,
        RotateCcw,
        Sheet,
        SquarePlus,
        Strikethrough,
        TableCellsMerge,
        TextAlignCenter,
        TextAlignEnd,
        TextAlignJustify,
        TextAlignStart,
        TextWrap,
        Trash,
        Type,
        Underline,
        X,
        ZoomIn,
        ZoomOut
    ]
);

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == LOGO {
            return Ok(Some(include_bytes!("../bundle/icon.svg").into()));
        }
        match EditorIcons.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(EditorIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
