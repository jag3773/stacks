//! The size asked for a picture, on screen.

use super::*;

#[gpui::test]
fn a_picture_is_shown_at_the_size_written(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "picture-size");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20"/></svg>"#;
    fs::write(root.join("box.svg"), svg).unwrap();
    let lines = ["![[box.svg]]", "![[box.svg|80]]", "![x|10x30](box.svg)", "![[box.svg|9000]]"];
    fs::write(root.join("Sizes.md"), format!("# Sizes\n\n{}\n", lines.join("\n\n"))).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Sizes.md"), window, cx));
    settle(cx);
    // A figure is drawn off the interface thread, then the page is laid out again.
    settle(cx);
    let sizes = shell.read_with(cx, |s, cx| lines.map(|line| s.pane().editor.read(cx).decorations(line).1.unwrap()));
    assert_eq!(sizes[..3], [(40., 20.), (80., 40.), (10., 30.)]);
    assert!(sizes[3].0 < 2000. && (sizes[3].0 / sizes[3].1 - 2.).abs() < 0.01, "{sizes:?}");
}
