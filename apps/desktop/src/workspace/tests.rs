use core::prelude::v1::test;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::WindowExt;
use gpui_kit::test::{ElementSnapshot, TestWindowExt};
use tempfile::TempDir;

use super::*;

fn workspace(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>) {
    crate::test_window(cx, |window, cx| {
        Workspace::new(Recent::default(), window, cx)
    })
}

fn texts(count: usize) -> (TempDir, Vec<PathBuf>) {
    let dir = tempfile::tempdir().unwrap();
    // The workspace resolves links, and macOS keeps its temporary directory behind one.
    let root = dunce::canonicalize(dir.path()).unwrap();
    let files = (0..count)
        .map(|i| {
            let path = root.join(format!("quarterly report {i}.txt"));
            std::fs::write(&path, format!("file {i}")).unwrap();
            path
        })
        .collect();
    (dir, files)
}

fn open(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    workspace: &Entity<Workspace>,
    files: &[PathBuf],
) {
    cx.update_window(window, |_, window, cx| {
        workspace.update(cx, |workspace, cx| workspace.open(files, window, cx))
    })
    .unwrap();
    cx.run_until_parked();
    draw(cx, window);
}

fn draw(cx: &mut TestAppContext, window: AnyWindowHandle) {
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
}

fn act(cx: &mut TestAppContext, window: AnyWindowHandle, action: impl Action) {
    cx.update_window(window, |_, window, cx| {
        window.dispatch_action(Box::new(action), cx)
    })
    .unwrap();
    cx.run_until_parked();
    draw(cx, window);
}

fn input(cx: &mut TestAppContext, window: AnyWindowHandle, text: &str) {
    cx.update_window(window, |_, window, cx| window.input(text, cx))
        .unwrap();
}

fn notifications(cx: &mut TestAppContext, window: AnyWindowHandle) -> usize {
    cx.update_window(window, |_, window, cx| window.notifications(cx).len())
        .unwrap()
}

fn typing_on_a_pdf(cx: &mut TestAppContext) -> (TempDir, AnyWindowHandle, Entity<Workspace>) {
    let (dir, _) = texts(0);
    let path = dir.path().join("one.pdf");
    ::document::Document::new().save(&path).unwrap();
    let (window, workspace) = workspace(cx);
    open(cx, window, &workspace, std::slice::from_ref(&path));
    cx.update_window(window, |_, window, cx| {
        window.click("text", cx);
        window.render_frame(cx);
        let page = window.bounds().size.center();
        window.drag(page, page, cx);
    })
    .unwrap();
    input(cx, window, "Signed");
    draw(cx, window);
    (dir, window, workspace)
}

fn titles(cx: &mut TestAppContext, workspace: &Entity<Workspace>) -> Vec<SharedString> {
    cx.update(|cx| {
        let editors = &workspace.read(cx).editors;
        editors.iter().map(|e| e.title(cx)).collect()
    })
}

fn active(cx: &mut TestAppContext, workspace: &Entity<Workspace>) -> Option<usize> {
    cx.update(|cx| workspace.read(cx).active)
}

fn tab(window: &mut Window, index: usize) -> ElementSnapshot {
    window.within("files").find(index)
}

#[gpui_kit::test]
fn open_and_closed_tabs(cx: &mut TestAppContext) {
    let (window, workspace) = workspace(cx);
    draw(cx, window);
    act(cx, window, NewSpreadsheet);
    act(cx, window, NewDocument);
    assert_eq!(
        titles(cx, &workspace),
        ["Untitled spreadsheet", "Untitled document"]
    );
    assert_eq!(active(cx, &workspace), Some(1));
    for (step, tab) in [(PreviousTab.boxed_clone(), 1), (NextTab.boxed_clone(), 0)] {
        act(cx, window, ShowStart);
        cx.update_window(window, |_, window, cx| window.dispatch_action(step, cx))
            .unwrap();
        assert_eq!(active(cx, &workspace), Some(tab));
    }
    act(cx, window, NextTab);
    act(cx, window, CloseTab);
    assert_eq!(titles(cx, &workspace), ["Untitled spreadsheet"]);
    assert_eq!(active(cx, &workspace), Some(0));
    act(cx, window, CloseTab);
    assert_eq!(active(cx, &workspace), None);
}

#[gpui_kit::test]
fn many_tabs(cx: &mut TestAppContext) {
    let (_dir, files) = texts(14);
    let (window, workspace) = workspace(cx);
    open(cx, window, &workspace, &files);

    let expected: Vec<_> = (0..14)
        .map(|i| format!("quarterly report {i}.txt"))
        .collect();
    assert_eq!(titles(cx, &workspace), expected);
    assert_eq!(active(cx, &workspace), Some(0));
    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert_eq!(workspace.opening, 0);
        assert!(workspace.editors[0].path(cx) == Some(files[0].clone()));
    });

    cx.update_window(window, |_, window, cx| {
        let width = window.viewport_size().width;
        assert!(window.find("new").bounds().right() <= width);
        assert!(tab(window, 13).bounds().left() > width);
        window.dispatch_action(Box::new(PreviousTab), cx);
    })
    .unwrap();
    draw(cx, window);
    draw(cx, window);
    assert_eq!(active(cx, &workspace), Some(13));
    cx.update_window(window, |_, window, _| {
        let last = tab(window, 13).bounds();
        assert!(last.right() <= window.find("new").bounds().left());
    })
    .unwrap();
}

#[gpui_kit::test]
fn drifting_press(cx: &mut TestAppContext) {
    let (_dir, files) = texts(2);
    let (window, workspace) = workspace(cx);
    open(cx, window, &workspace, &files);
    cx.update_window(window, |_, window, cx| {
        let at = tab(window, 1).bounds().center();
        window.drag(at, at + point(px(1.0), px(0.0)), cx);
    })
    .unwrap();
    assert_eq!(active(cx, &workspace), Some(1));
}

#[gpui_kit::test]
fn dragged_tab(cx: &mut TestAppContext) {
    let (_dir, files) = texts(3);
    let (window, workspace) = workspace(cx);
    open(cx, window, &workspace, &files);
    cx.update_window(window, |_, window, cx| {
        let [first, last] = [0, 2].map(|index| tab(window, index).bounds().center());
        window.drag(first, last, cx);
    })
    .unwrap();
    draw(cx, window);
    let tabs = |cx: &mut TestAppContext| {
        let titles = titles(cx, &workspace).into_iter();
        let numbers = titles.map(|title| title.replace(|it: char| !it.is_ascii_digit(), ""));
        (numbers.collect::<String>(), active(cx, &workspace))
    };
    assert_eq!(tabs(cx), ("120".into(), Some(2)));
    act(cx, window, MoveTabRight);
    act(cx, window, MoveTabLeft);
    assert_eq!(tabs(cx), ("102".into(), Some(1)));
    act(cx, window, PreviousTab);
    act(cx, window, MoveTabLeft);
    act(cx, window, MoveTabRight);
    assert_eq!(tabs(cx), ("012".into(), Some(1)));
}

#[gpui_kit::test]
fn recent_files_in_a_small_window(cx: &mut TestAppContext) {
    let (_dir, files) = texts(12);
    let (window, workspace) = workspace(cx);
    cx.simulate_window_resize(window, size(px(720.0), px(480.0)));
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            files.iter().for_each(|file| workspace.recent.push(file));
            cx.notify();
        })
    });
    draw(cx, window);
    cx.update_window(window, |_, window, cx| {
        let scroll = ScrollEvent {
            position: window.bounds().size.center(),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-5000.0))),
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::Scroll(scroll), cx);
        window.render_frame(cx);
        // The space below the list, then half a row.
        let last = point(px(360.0), px(480.0 - 56.0 - 18.0));
        window.drag(last, last, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(titles(cx, &workspace), ["quarterly report 0.txt"]);
}

#[gpui_kit::test]
fn file_opened_twice(cx: &mut TestAppContext) {
    let (_dir, files) = texts(3);
    let (window, workspace) = workspace(cx);
    open(cx, window, &workspace, &files);
    open(cx, window, &workspace, &files[2..]);
    assert_eq!(titles(cx, &workspace).len(), 3);
    assert_eq!(active(cx, &workspace), Some(2));

    let twice = [files[1].clone(), files[1].clone()];
    act(cx, window, CloseTab);
    act(cx, window, CloseTab);
    open(cx, window, &workspace, &twice);
    assert_eq!(titles(cx, &workspace).len(), 2);
}

#[gpui_kit::test]
fn unreadable_file(cx: &mut TestAppContext) {
    let (dir, mut files) = texts(2);
    files.insert(0, dir.path().join("missing.docx"));
    files.insert(1, dir.path().join("photo.heic"));
    let (window, workspace) = workspace(cx);
    open(cx, window, &workspace, &files);
    assert_eq!(titles(cx, &workspace).len(), 2);
    assert_eq!(active(cx, &workspace), Some(0));
    assert_eq!(notifications(cx, window), 2);
}

#[gpui_kit::test]
fn unsaved_changes(cx: &mut TestAppContext) {
    let (_dir, files) = texts(1);
    let (window, workspace) = workspace(cx);
    open(cx, window, &workspace, &files);
    input(cx, window, "Edited ");

    act(cx, window, CloseTab);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(titles(cx, &workspace).len(), 1);

    act(cx, window, Quit);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();

    act(cx, window, CloseTab);
    cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    assert_eq!(titles(cx, &workspace).len(), 0);
    let saved = std::fs::read_to_string(&files[0]).unwrap();
    assert_eq!(saved.trim_end(), "Edited file 0");
}

#[gpui_kit::test]
fn new_file(cx: &mut TestAppContext) {
    let (dir, _) = texts(0);
    let path = dir.path().join("报告 2026.docx");
    let (window, workspace) = workspace(cx);
    draw(cx, window);
    act(cx, window, NewDocument);
    input(cx, window, "你好 Office");
    act(cx, window, Save);
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    cx.run_until_parked();
    assert_eq!(titles(cx, &workspace), ["报告 2026.docx"]);
    let document = ::document::Document::open(&path).unwrap();
    assert_eq!(document.text().trim_end(), "你好 Office");

    // macOS keeps its temporary directory behind a link: the file is still the same one.
    open(cx, window, &workspace, std::slice::from_ref(&path));
    assert_eq!(titles(cx, &workspace).len(), 1);
    let resolved = dunce::canonicalize(&path).unwrap();
    cx.update(|cx| assert_eq!(workspace.read(cx).recent.paths(), [resolved]));
}

#[gpui_kit::test]
fn copy_in_another_format(cx: &mut TestAppContext) {
    let (dir, _) = texts(0);
    let (window, workspace) = workspace(cx);
    draw(cx, window);
    act(cx, window, NewDocument);
    input(cx, window, "Notes");
    for (name, copies) in [("notes.docx", 0), ("notes.md", 1)] {
        act(cx, window, SaveAs);
        let path = dir.path().join(name);
        cx.simulate_new_path_selection(|_| Some(path.clone()));
        cx.run_until_parked();
        assert!(path.exists());
        assert_eq!(titles(cx, &workspace), ["notes.docx"]);
        assert_eq!(notifications(cx, window), copies);
    }
}

#[gpui_kit::test]
fn file_changed_elsewhere(cx: &mut TestAppContext) {
    let (_dir, files) = texts(1);
    let (window, workspace) = workspace(cx);
    open(cx, window, &workspace, &files);
    input(cx, window, "My ");
    act(cx, window, Save);
    let written = std::fs::read_to_string(&files[0]).unwrap();
    assert_eq!(written, "My file 0");

    std::fs::write(&files[0], "theirs").unwrap();
    let later = SystemTime::now() + Duration::from_secs(5);
    let file = std::fs::File::options().write(true).open(&files[0]);
    file.unwrap().set_modified(later).unwrap();
    for (answer, text) in [("Cancel", "theirs"), ("Replace", written.as_str())] {
        act(cx, window, Save);
        cx.simulate_prompt_answer(answer);
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), text);
    }
    act(cx, window, Save);
    assert!(!cx.has_pending_prompt());
}

#[gpui_kit::test]
fn read_only_format(cx: &mut TestAppContext) {
    let (dir, _) = texts(0);
    let (window, workspace) = workspace(cx);
    draw(cx, window);
    let path = dir.path().join("names.slk");
    std::fs::write(&path, "ID;P\nC;Y1;X1;K\"Name\"\nE\n").unwrap();
    for _ in 0..2 {
        open(cx, window, &workspace, std::slice::from_ref(&path));
        assert_eq!(titles(cx, &workspace), ["names.slk"]);
    }
    act(cx, window, Save);
    let saved = dir.path().join("names.xlsx");
    cx.simulate_new_path_selection(|_| Some(saved.clone()));
    cx.run_until_parked();
    assert_eq!(titles(cx, &workspace), ["names.xlsx"]);
    let book = ::spreadsheet::Workbook::open(&saved).unwrap();
    assert_eq!(book.input(::spreadsheet::Cell::new(0, 0)), "Name");
}

#[gpui_kit::test]
fn text_typed_on_a_pdf(cx: &mut TestAppContext) {
    let (dir, window, workspace) = typing_on_a_pdf(cx);
    act(cx, window, CloseTab);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    assert_eq!(titles(cx, &workspace).len(), 0);
    let mut saved = ::pdf::Pdf::open(&dir.path().join("one.pdf")).unwrap();
    let page = saved.render_page(0, 1.0).unwrap();
    assert!(page.pixels().any(|pixel| pixel.0[0] < 128));
}

#[gpui_kit::test]
fn commands_after_a_closed_input(cx: &mut TestAppContext) {
    let (_dir, window, _) = typing_on_a_pdf(cx);
    cx.update_window(window, |_, window, cx| window.click("select", cx))
        .unwrap();
    draw(cx, window);
    act(cx, window, CloseTab);
    assert!(cx.has_pending_prompt());
}

#[gpui_kit::test]
fn caret_of_a_hidden_tab(cx: &mut TestAppContext) {
    let (_dir, files) = texts(6);
    let (window, workspace) = workspace(cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    open(cx, window, &workspace, &files);
    let redraws = Rc::new(Cell::new(0));
    let count = redraws.clone();
    let _observer = cx.update(|cx| cx.observe(&workspace, move |_, _| count.set(count.get() + 1)));
    let in_five_seconds = |cx: &mut TestAppContext| {
        redraws.set(0);
        for _ in 0..10 {
            cx.executor().advance_clock(Duration::from_millis(500));
            cx.run_until_parked();
        }
        redraws.get()
    };
    assert_eq!(in_five_seconds(cx), 10);
    act(cx, window, ShowStart);
    assert_eq!(in_five_seconds(cx), 0);
}

#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
fn menu_button(cx: &mut TestAppContext) {
    let (window, workspace) = workspace(cx);
    draw(cx, window);
    cx.update_window(window, |_, window, cx| window.click("menu", cx))
        .unwrap();
    for key in ["down", "down", "right", "enter"] {
        cx.run_until_parked();
        draw(cx, window);
        cx.update_window(window, |_, window, cx| window.press(key, cx))
            .unwrap();
    }
    cx.run_until_parked();
    assert_eq!(titles(cx, &workspace), ["Untitled document"]);
}
