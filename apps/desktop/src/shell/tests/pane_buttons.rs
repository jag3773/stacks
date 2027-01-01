use super::*;
use crate::views::viewer::Source;

type Cx = gpui::VisualTestContext;

const BOARD: &str = "---\nkanban: true\n---\n# Project\n\n## One\n\n- [ ] a\n\n## Two\n\n- [ ] b\n\n## Three\n";
const OTHER: &str = "# Other\n\ntext\n";

fn beside<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
    left: &str,
    text: &str,
) -> (TempDir, Entity<Shell>, &'a mut Cx, platform::config::Isolated) {
    let (root, shell, cx, config) = start(cx, name);
    fs::write(root.join(left), text).unwrap();
    fs::write(root.join("Other.md"), OTHER).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1600.), px(900.)));
    fold_panel(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join(left), window, cx));
    settle(cx);
    split(&root, &shell, cx);
    (root, shell, cx, config)
}

fn split(root: &Path, shell: &Entity<Shell>, cx: &mut Cx) {
    shell.update_in(cx, |s, window, cx| {
        assert!(s.add_pane(Side::Right, window, cx));
        s.open_note(&root.join("Other.md"), cx);
        s.focus_pane(s.active, window, cx);
    });
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| (s.groups.len(), s.group())), (2, 1));
}

fn click(name: &'static str, cx: &mut Cx) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
}

fn shown(shell: &Entity<Shell>, cx: &mut Cx) -> Vec<String> {
    shell.read_with(cx, |s, cx| s.groups.iter().map(|group| s.tab_name(group.shown, cx)).collect())
}

fn text(shell: &Entity<Shell>, group: usize, cx: &mut Cx) -> String {
    shell.read_with(cx, |s, cx| s.panes[s.groups[group].shown].editor.read(cx).text().to_string())
}

#[gpui::test]
fn the_board_button_turns_its_own_board(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = beside(cx, "own-board", "Project.md", BOARD);
    for board in [false, true] {
        shell.update_in(cx, |s, window, cx| s.focus_group(1, window, cx));
        settle(cx);
        click("board-toggle", cx);
        assert_eq!(cx.debug_bounds("column-0").is_some(), board, "the board of the left pane");
        assert_eq!(shell.read_with(cx, |s, _| s.group()), 0, "its pane has the keys");
        assert_eq!(text(&shell, 1, cx), OTHER);
    }
}

#[gpui::test]
fn the_comments_button_shows_those_of_its_note(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = beside(cx, "own-comments", "Said.md", "a {==word==}{>>to review<<} here\n");
    assert!(cx.debug_bounds("comments").is_none(), "the note with the keys has no comment");
    click("comments-toggle", cx);
    assert!(cx.debug_bounds("comments").is_some());
    click("comments-toggle", cx);
    assert!(cx.debug_bounds("comments").is_none());
    shell.update_in(cx, |s, window, cx| s.focus_group(1, window, cx));
    settle(cx);
    click("comments-toggle", cx);
    assert!(cx.debug_bounds("comments").is_some());
}

#[gpui::test]
fn a_column_goes_from_its_own_board(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = beside(cx, "own-column", "Project.md", BOARD);
    shell.update_in(cx, |s, _, cx| {
        s.pane().editor.update(cx, |e, cx| e.rewrite("---\nkanban: true\n---\n## A\n\n## B\n", cx))
    });
    settle(cx);
    let other = text(&shell, 1, cx);
    click("column-remove-2", cx);
    assert_eq!(text(&shell, 0, cx), BOARD.replace("## Three\n", ""));
    assert_eq!(text(&shell, 1, cx), other);
}

#[gpui::test]
fn a_column_is_added_to_its_own_board(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = beside(cx, "own-new-column", "Project.md", BOARD);
    click("column-add", cx);
    cx.simulate_input("Four");
    cx.simulate_keystrokes("enter");
    assert!(text(&shell, 0, cx).contains("## Four"), "{}", text(&shell, 0, cx));
    assert_eq!(text(&shell, 1, cx), OTHER);
}

#[gpui::test]
fn the_buttons_of_a_table_change_that_table(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = beside(cx, "own-table", "Table.csv", "a,b\n1,2\n");
    let sheet = shell.read_with(cx, |s, _| s.panes[s.groups[0].shown].sheet().cloned().unwrap());
    let header = sheet.read_with(cx, |s, _| s.format().header);
    click("sheet-header", cx);
    assert_eq!(sheet.read_with(cx, |s, _| s.format().header), !header, "the pill");
    shell.update_in(cx, |s, window, cx| s.focus_group(1, window, cx));
    sheet.update(cx, |sheet, cx| sheet.pick("col", 0, cx));
    settle(cx);
    click("sheet-span-editor::TableColRight", cx);
    assert_eq!(sheet.read_with(cx, |s, _| s.table().cols()), 3, "the gesture of a column");
    assert_eq!(text(&shell, 1, cx), OTHER);
}

#[gpui::test]
fn a_drawn_block_goes_to_the_canvas_in_its_own_pane(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "own-mermaid");
    fs::write(root.join("Note.md"), "text\n").unwrap();
    fs::write(root.join("Other.md"), OTHER).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1600.), px(900.)));
    fold_panel(&shell, cx);
    shell.update_in(cx, |s, window, cx| {
        s.open(&root.join("Note.md"), window, cx);
        s.show_figure(Source::Mermaid("classDiagram\nA <|-- B\n".into()), window, cx);
    });
    split(&root, &shell, cx);
    click("v-to-canvas", cx);
    assert_eq!(shown(&shell, cx), ["Note - diagram", "Other"]);
}

#[gpui::test]
fn the_library_of_a_diagram_works_in_its_own_pane(cx: &mut TestAppContext) {
    let svg = Diagram::blank().to_svg(diagram::COLORS[0]);
    let (_root, shell, cx, _config) = beside(cx, "own-library", "Plan.svg", &svg);
    let canvas = shell.read_with(cx, |s, _| s.panes[s.groups[0].shown].drawing().cloned().unwrap());
    click("d-library", cx);
    cx.simulate_input("cla");
    assert_eq!(text(&shell, 1, cx), OTHER);
    assert_eq!(canvas.read_with(cx, |c, _| c.library_query().map(str::to_string)).as_deref(), Some("cla"));
}

#[gpui::test]
fn a_starting_point_opens_in_the_pane_of_its_library(cx: &mut TestAppContext) {
    let svg = Diagram::blank().to_svg(diagram::COLORS[0]);
    let (_root, shell, cx, _config) = beside(cx, "own-start", "Plan.svg", &svg);
    click("d-library", cx);
    shell.update_in(cx, |s, window, cx| s.focus_group(1, window, cx));
    settle(cx);
    click("d-start-0", cx);
    let now = shown(&shell, cx);
    assert!(now[0] != "Plan" && now[1] == "Other", "{now:?}");
}

#[gpui::test]
fn the_rows_of_a_page_open_in_its_own_pane(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "own-rows");
    fs::write(root.join("Monday.md"), "# Monday\n\n[[Missing]]\n").unwrap();
    fs::write(root.join("Other.md"), OTHER).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1600.), px(900.)));
    fold_panel(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.open_health(window, cx));
    split(&root, &shell, cx);
    click("health-fix-BrokenLink-0-0", cx);
    assert_eq!(shell.read_with(cx, |s, _| s.group()), 0);
    assert_eq!(shown(&shell, cx)[1], "Other");
    shell.update_in(cx, |s, window, cx| s.tool_to_tab(Mode::Calendar, window, cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| s.focus_group(1, window, cx));
    settle(cx);
    let (y, m, d) = today();
    click(leak(format!("day-{y}-{m}-{d}")), cx);
    assert_eq!(shown(&shell, cx), [date_name(today()), "Other".into()]);
}
