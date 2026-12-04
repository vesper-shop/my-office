//! The system clipboard, as every engine speaks it: Copy and Cut return `{text, …}`, and Paste
//! takes `{text}` (each engine keeps its own rich copy for pastes inside the same file).

use gpui_kit::{App, ClipboardItem};
use serde_json::Value;

/// Runs a command, carrying text to and from the system clipboard for the clipboard commands.
pub fn run<E>(
    id: &str,
    mut params: Value,
    cx: &mut App,
    run: impl FnOnce(&str, Value) -> Result<Value, E>,
) -> Result<Value, E> {
    if id.starts_with("edit.paste")
        && params.get("text").is_none()
        && let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
    {
        params["text"] = Value::String(text);
    }
    let result = run(id, params)?;
    if matches!(id, "edit.copy" | "edit.cut")
        && let Some(text) = result["text"].as_str().filter(|text| !text.is_empty())
    {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
    }
    Ok(result)
}
