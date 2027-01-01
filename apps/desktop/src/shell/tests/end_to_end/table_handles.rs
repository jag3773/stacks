use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    let flat = |cx: &mut gpui::VisualTestContext| {
        markdown::table(&text(cx).lines().filter(|l| l.starts_with('|')).collect::<Vec<_>>().join("\n"))
            .0
            .iter()
            .map(|r| r.iter().map(|c| if c.starts_with("--") { "---" } else { c }).collect::<Vec<_>>().join("|"))
            .collect::<Vec<_>>()
            .join("/")
    };
    let op = |cx: &mut gpui::VisualTestContext, op: editor::TableOp| {
        shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::Table(op), None, window, cx));
    };
    use editor::TableOp::*;
    let grid = "| Who | Öre |\n| --- | --- |\n| Lea | 31  |\n| Max | 7   |\n\nafter";
    j.load(cx, grid, grid.find("Lea").unwrap());
    op(cx, RowBelow);
    assert_eq!(flat(cx), "Who|Öre/---|---/Lea|31/|/Max|7");
    cx.simulate_input("Zoë");
    assert_eq!(flat(cx), "Who|Öre/---|---/Lea|31/Zoë|/Max|7");
    cx.simulate_keystrokes("alt-up");
    assert_eq!(flat(cx), "Who|Öre/---|---/Zoë|/Lea|31/Max|7");
    cx.simulate_keystrokes("alt-up");
    assert_eq!(flat(cx), "Who|Öre/---|---/Zoë|/Lea|31/Max|7", "the first line goes no higher");
    op(cx, ColRight);
    cx.simulate_input("Town");
    assert_eq!(flat(cx), "Who||Öre/---|---|---/Zoë|Town|/Lea||31/Max||7");
    op(cx, MoveColLeft);
    assert_eq!(flat(cx), "|Who|Öre/---|---|---/Town|Zoë|/|Lea|31/|Max|7");
    op(cx, DeleteCol);
    assert_eq!(flat(cx), "Who|Öre/---|---/Zoë|/Lea|31/Max|7");
    op(cx, SortDesc);
    assert_eq!(flat(cx), "Who|Öre/---|---/Zoë|/Max|7/Lea|31");
    j.load(cx, grid, grid.find("Lea").unwrap());
    cx.simulate_keystrokes("shift-down");
    cx.simulate_keystrokes("secondary-shift-backspace");
    assert_eq!(flat(cx), "Who|Öre/---|---");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(flat(cx), "Who|Öre/---|---/Lea|31/Max|7");
    op(cx, DeleteTable);
    assert_eq!(text(cx), "\nafter");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(flat(cx), "Who|Öre/---|---/Lea|31/Max|7");
    let indented = "  | a | b |\n  | - | - |\n  | 1 | 2 |";
    j.load(cx, indented, indented.find('1').unwrap());
    op(cx, RowBelow);
    assert!(text(cx).lines().all(|l| l.starts_with("  | ")) && text(cx).lines().count() == 4, "{:?}", text(cx));
    cx.simulate_keystrokes("secondary-z");
    j.load(cx, "| a |\n| - |\n| b |", 8);
    op(cx, DeleteTable);
    assert_eq!(text(cx), "");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), "| a |\n| - |\n| b |");
    j.load(cx, grid, grid.find("Lea").unwrap());
    cx.run_until_parked();
    let center = |cx: &mut gpui::VisualTestContext, part: editor::Part| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).part_center(part).unwrap())
    };
    let none = gpui::Modifiers::none();
    let at = center(cx, editor::Part::Col(1));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-c");
    assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some("| Öre |\n| --- |\n| 31  |\n| 7   |"));
    cx.simulate_keystrokes("delete");
    assert_eq!(flat(cx), "Who|/---|---/Lea|/Max|");
    cx.simulate_keystrokes("secondary-z");
    let at = center(cx, editor::Part::Col(0));
    cx.simulate_click(at, none);
    op(cx, DeleteCol);
    assert_eq!(flat(cx), "Öre/---/31/7");
    cx.simulate_keystrokes("secondary-z");
    cx.run_until_parked();
    let (from, to) = (center(cx, editor::Part::Row(2)), center(cx, editor::Part::JoinRow(1)));
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(flat(cx), "Who|Öre/---|---/Max|7/Lea|31");
    cx.simulate_keystrokes("secondary-z");
    cx.run_until_parked();
    let at = center(cx, editor::Part::JoinCol(1));
    cx.simulate_click(at, none);
    assert_eq!(flat(cx), "Who||Öre/---|---|---/Lea||31/Max||7");
    cx.simulate_keystrokes("secondary-z");
    cx.run_until_parked();
    let at = center(cx, editor::Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-c");
    assert_eq!(
        cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("| Who | Öre |\n| --- | --- |\n| Lea | 31  |\n| Max | 7   |")
    );
    j.load(cx, "start\n\n", 7);
    cx.simulate_keystrokes("secondary-v");
    assert_eq!(text(cx), "start\n\n| Who | Öre |\n| --- | --- |\n| Lea | 31  |\n| Max | 7   |");
    j.load(cx, grid, grid.find("Lea").unwrap());
    cx.run_until_parked();
    use editor::Part;
    let one = "start\n\n| a |\n| - |\n| b |\n\nafter";
    j.load(cx, one, one.find('b').unwrap());
    cx.run_until_parked();
    let at = center(cx, Part::Col(0));
    cx.simulate_click(at, none);
    op(cx, DeleteCol);
    assert!(!text(cx).contains('|') && text(cx).contains("after") && text(cx).starts_with("start"), "{:?}", text(cx));
    j.load(cx, grid, grid.find("Lea").unwrap());
    cx.run_until_parked();
    let before = flat(cx);
    let (head, below) = (center(cx, Part::Row(0)), center(cx, Part::JoinRow(2)));
    cx.simulate_mouse_down(head, MouseButton::Left, none);
    cx.simulate_mouse_move(below, MouseButton::Left, none);
    cx.simulate_mouse_up(below, MouseButton::Left, none);
    assert_eq!(flat(cx), before);
    for (row, to) in [(2, 3), (2, 2), (1, 1), (1, 2)] {
        let (from, to) = (center(cx, Part::Row(row)), center(cx, Part::JoinRow(to)));
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(to, MouseButton::Left, none);
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        assert_eq!(flat(cx), before, "row {row} dropped on line {to}");
    }
    let (from, to) = (center(cx, Part::Col(0)), center(cx, Part::JoinCol(2)));
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(flat(cx), "Öre|Who/---|---/31|Lea/7|Max");
    cx.simulate_keystrokes("secondary-z");
    cx.run_until_parked();
    let (from, to) = (center(cx, Part::Row(1)), center(cx, Part::JoinRow(3)));
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(flat(cx), before);
    let at = center(cx, Part::JoinRow(3));
    cx.simulate_click(at, none);
    assert_eq!(flat(cx), "Who|Öre/---|---/Lea|31/Max|7/|");
    cx.simulate_keystrokes("secondary-z");
    cx.run_until_parked();
    let at = center(cx, Part::JoinCol(0));
    cx.simulate_click(at, none);
    assert_eq!(flat(cx), "|Who|Öre/---|---|---/|Lea|31/|Max|7");
    cx.simulate_keystrokes("secondary-z");
    cx.run_until_parked();
    let at = center(cx, Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("delete");
    assert_eq!(flat(cx), "|/---|---/|/|");
    cx.simulate_keystrokes("secondary-z");
    let at = center(cx, Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("secondary-shift-backspace");
    assert_eq!(flat(cx), "Lea|31/---|---/Max|7");
    cx.simulate_keystrokes("secondary-z");
    let at = center(cx, Part::Col(0));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-shift-backspace");
    assert_eq!(flat(cx), "Öre/---/31/7");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(flat(cx), "Who|Öre/---|---/Lea|31/Max|7");
    j.load(cx, grid, grid.find("---").unwrap());
    cx.run_until_parked();
    let at = center(cx, Part::Col(1));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-c");
    assert_eq!(
        cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("| Öre |\n| --- |\n| 31  |\n| 7   |"),
        "with the caret in the line of dashes"
    );
    let wide = format!("|{}\n|{}\n|{}\n", " columns |".repeat(30), " --- |".repeat(30), " texts |".repeat(30));
    j.load(cx, &wide, 0);
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).part_center(Part::Col(0)).is_some()
        && s.pane().editor.read(cx).part_center(Part::Col(29)).is_none()));
    let big = format!("| a | b |\n| - | - |\n{}", "| 1 | 2 |\n".repeat(grid::BIG + 5));
    j.load(cx, &big, 0);
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).part_center(Part::Col(0)).is_none()
        && !s.pane().editor.read(cx).in_table()));
    j.load(cx, grid, grid.find("Lea").unwrap());
    assert!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).in_table()));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("a column to the right");
    cx.simulate_keystrokes("enter");
    assert_eq!(flat(cx), "Who||Öre/---|---|---/Lea||31/Max||7");
    cx.simulate_keystrokes("secondary-z");
    cx.run_until_parked();
    let at = center(cx, Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("a column to the right");
    cx.simulate_keystrokes("enter");
    assert_eq!(flat(cx), "Who|Öre|/---|---|---/Lea|31|/Max|7|");
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
}
