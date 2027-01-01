use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    let flat = |cx: &mut gpui::VisualTestContext| {
        text(cx)
            .lines()
            .filter(|l| l.starts_with('|') && !l.contains("---"))
            .map(|l| markdown::cells(l).into_iter().map(|r| l[r].to_string()).collect::<Vec<_>>().join("|"))
            .collect::<Vec<_>>()
            .join("/")
    };
    let aligned = |cx: &mut gpui::VisualTestContext| {
        let t = text(cx);
        let w: Vec<usize> = t.lines().filter(|l| l.starts_with('|')).map(|l| l.chars().count()).collect();
        w.windows(2).all(|p| p[0] == p[1])
    };
    let center = |cx: &mut gpui::VisualTestContext, part: editor::Part| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).part_center(part).unwrap())
    };
    let styles =
        |cx: &mut gpui::VisualTestContext| shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, _| e.styles()));
    let none = gpui::Modifiers::none();
    use editor::Part;
    let grid = "| Who | Öre |\n| --- | --- |\n| Noë | 31  |\n| Sam | 7   |\n\nafter";
    let start = |cx: &mut gpui::VisualTestContext, table: &str| {
        j.load(cx, table, table.find("Noë").unwrap_or(0));
        cx.run_until_parked();
    };

    start(cx, grid);
    let at = center(cx, Part::Col(1));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(flat(cx), "Who|**Öre**/Noë|**31**/Sam|**7**");
    assert!(aligned(cx), "{:?}", text(cx));
    assert_eq!(styles(cx) & markdown::BOLD, markdown::BOLD, "the bar lights the button when every cell has it");
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(flat(cx), "Who|Öre/Noë|31/Sam|7");
    assert!(aligned(cx));
    cx.simulate_keystrokes("secondary-b");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(flat(cx), "Who|Öre/Noë|31/Sam|7", "one undo for the whole gesture");
    cx.run_until_parked();
    let at = center(cx, Part::Row(2));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-i");
    assert_eq!(flat(cx), "Who|Öre/Noë|31/*Sam*|*7*");
    let at = center(cx, Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-shift-x");
    assert_eq!(flat(cx), "~~Who~~|~~Öre~~/~~Noë~~|~~31~~/~~*Sam*~~|~~*7*~~");
    assert!(aligned(cx));
    start(cx, grid);
    cx.simulate_keystrokes("shift-down shift-right shift-right shift-right");
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(flat(cx), "Who|Öre/**Noë**|**31**/**Sam**|7", "{:?}", text(cx));
    assert!(aligned(cx));
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(flat(cx), "Who|Öre/Noë|31/Sam|7");
    let marked = "| Who | Öre |\n| --- | --- |\n| **Noë** | 31  |\n| Sam | 7   |";
    j.load(cx, marked, 2);
    cx.run_until_parked();
    let at = center(cx, Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(flat(cx), "**Who**|**Öre**/**Noë**|**31**/**Sam**|**7**", "{:?}", text(cx));
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(flat(cx), "Who|Öre/Noë|31/Sam|7");
    let holes = "| a |  |\n| - | - |\n|  | d |";
    j.load(cx, holes, 2);
    cx.run_until_parked();
    let at = center(cx, Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(flat(cx), "**a**|/|**d**", "{:?}", text(cx));
    assert!(aligned(cx));
    let odd = "| x \\| y | é |\n| - | - |\n| 日本 | 😀 |";
    j.load(cx, odd, 2);
    cx.run_until_parked();
    let at = center(cx, Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-shift-h");
    assert_eq!(flat(cx), "==x \\| y==|==é==/==日本==|==😀==", "{:?}", text(cx));
    cx.simulate_keystrokes("secondary-shift-h");
    cx.simulate_keystrokes("secondary-shift-k");
    assert_eq!(flat(cx), "`x \\| y`|`é`/`日本`|`😀`", "{:?}", text(cx));
    let signs = "| a | b |\n| --- | --- |\n| ==Noë== | ==31== |\n| ==Sam== | 7 |";
    j.load(cx, signs, signs.find("==").unwrap());
    cx.run_until_parked();
    cx.simulate_keystrokes(
        "shift-right shift-right secondary-d secondary-d secondary-d secondary-d secondary-d delete",
    );
    assert_eq!(flat(cx), "a|b/Noë|31/Sam|7", "{:?}", text(cx));
    assert!(aligned(cx));
    cx.simulate_keystrokes("backspace");
    assert_eq!(flat(cx), "a|b/No|3/Sa|7", "{:?}", text(cx));
    cx.simulate_keystrokes("secondary-z secondary-z");
    assert_eq!(text(cx), signs);
    start(cx, grid);
    cx.simulate_keystrokes("shift-down shift-down shift-down shift-down shift-down shift-right shift-right");
    cx.simulate_keystrokes("secondary-b");
    let t = text(cx);
    assert!(t.contains("**after**") || t.contains("**af**ter"), "{t:?}");
    assert!(t.lines().filter(|l| l.starts_with('|')).all(|l| l.matches('|').count() == 3), "{t:?}");
    start(cx, grid);
    cx.simulate_keystrokes("secondary-b");
    cx.simulate_input("x");
    assert_eq!(flat(cx), "Who|Öre/**x**Noë|31/Sam|7", "{:?}", text(cx));
    assert!(aligned(cx));

    start(cx, grid);
    cx.simulate_keystrokes("secondary-shift-m");
    cx.simulate_input("a|b");
    assert_eq!(flat(cx), "Who|Öre/{==Noë==}{>>a\\|b<<}|31/Sam|7", "{:?}", text(cx));
    assert!(aligned(cx));
    assert_eq!(markdown::all_comments(&text(cx)).len(), 1);
    cx.simulate_keystrokes("secondary-shift-m");
    assert_eq!(flat(cx), "Who|Öre/Noë|31/Sam|7");
    cx.simulate_keystrokes("secondary-z");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), grid, "typing and the comment are undone");
    cx.simulate_keystrokes("shift-down shift-right shift-right shift-right");
    cx.simulate_keystrokes("secondary-shift-m");
    assert_eq!(flat(cx), "Who|Öre/{==Noë==}{>><<}|{==31==}{>><<}/{==Sam==}{>><<}|7", "{:?}", text(cx));
    assert!(aligned(cx));
    for (table, at) in [(grid, grid.find("---").unwrap()), (holes_table(), 6)] {
        j.load(cx, table, at);
        cx.simulate_keystrokes("secondary-shift-m");
        assert_eq!(text(cx), table);
    }
    start(cx, grid);
    let at = center(cx, Part::Col(1));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-shift-m");
    cx.simulate_input("in coins");
    assert_eq!(
        text(cx),
        format!("{}\n\n{{>>Column \"Öre\": in coins<<}}\n\nafter", grid.trim_end_matches("\n\nafter"))
    );
    let note = text(cx);
    let said = markdown::all_comments(&note);
    assert_eq!(
        (said[0].noted, said[0].scope.as_ref().map(ToString::to_string), said[0].said),
        ("", Some("Column Öre".to_string()), "in coins")
    );
    cx.simulate_keystrokes("secondary-shift-m");
    assert_eq!(text(cx), grid, "resolving a comment on its own removes its line");
    start(cx, grid);
    let at = center(cx, Part::Row(2));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-shift-m");
    assert!(text(cx).contains("\n\n{>>Row \"Sam\": <<}\n\nafter"), "{:?}", text(cx));
    cx.simulate_keystrokes("secondary-z");
    let at = center(cx, Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-shift-m");
    assert!(text(cx).contains("\n\n{>>Table: <<}\n\nafter") && flat(cx) == "Who|Öre/Noë|31/Sam|7", "{:?}", text(cx));
    let twins = "| a | b |\n| - | - |\n| x | 1 |\n| x | 2 |";
    j.load(cx, twins, 2);
    cx.run_until_parked();
    let at = center(cx, Part::Row(2));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-shift-m");
    assert_eq!(text(cx), format!("{twins}\n\n{{>>Row \"x\" (2): <<}}"));
    let note = "| Who | Öre |\n| --- | --- |\n| Noë | 31  |\n| Sam | 7   |\n\n{>>Row \"Noë\": a<<}\n\n{>>Column \"Öre\": b<<}\n\n{>>Table: c<<}\n\n{>>loose<<}\n\nafter";
    let comments = |cx: &mut gpui::VisualTestContext| {
        text(cx).lines().filter(|l| l.starts_with("{>>")).collect::<Vec<_>>().join(" ")
    };
    j.load(cx, note, note.find("Noë").unwrap());
    cx.simulate_keystrokes("shift-right shift-right shift-right");
    cx.simulate_input("Zoë");
    assert_eq!(
        comments(cx),
        "{>>Row \"Zoë\": a<<} {>>Column \"Öre\": b<<} {>>Table: c<<} {>>loose<<}",
        "{:?}",
        text(cx)
    );
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note, "typing and the renaming are one undo");
    j.load(cx, note, note.find("Noë").unwrap());
    cx.simulate_keystrokes("shift-right shift-right shift-right");
    cx.simulate_keystrokes("backspace");
    assert!(comments(cx).starts_with("{>>Row 2: a<<}"), "{}", comments(cx));
    j.load(cx, note, note.find("Who").unwrap());
    cx.simulate_keystrokes("shift-right shift-right shift-right");
    cx.simulate_input("Person");
    assert!(comments(cx).contains("{>>Column \"Öre\": b<<}"), "another header leaves the column alone");
    j.load(cx, note, note.find("Öre").unwrap());
    cx.simulate_keystrokes("shift-right shift-right shift-right");
    cx.simulate_input("Décor");
    assert!(
        comments(cx).contains("{>>Column \"Décor\": b<<}") && comments(cx).contains("{>>Row \"Noë\": a<<}"),
        "{}",
        comments(cx)
    );
    j.load(cx, note, note.find("Noë").unwrap());
    cx.run_until_parked();
    let op = |cx: &mut gpui::VisualTestContext, op: editor::TableOp| {
        shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::Table(op), None, window, cx));
    };
    op(cx, editor::TableOp::SortDesc);
    assert_eq!(flat(cx), "Who|Öre/Sam|7/Noë|31");
    assert!(comments(cx).starts_with("{>>Row \"Noë\": a<<}"), "a sort leaves the comment with its row");
    j.load(cx, note, note.find("Noë").unwrap());
    cx.run_until_parked();
    op(cx, editor::TableOp::DeleteRow);
    assert_eq!(comments(cx), "{>>Column \"Öre\": b<<} {>>Table: c<<} {>>loose<<}", "{:?}", text(cx));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note, "one undo brings back the row and its comment");
    let at = center(cx, Part::Col(1));
    cx.simulate_click(at, none);
    op(cx, editor::TableOp::DeleteCol);
    assert_eq!(comments(cx), "{>>Row \"Noë\": a<<} {>>Table: c<<} {>>loose<<}", "{:?}", text(cx));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note);
    op(cx, editor::TableOp::DeleteTable);
    assert_eq!(comments(cx), "{>>loose<<}", "{:?}", text(cx));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note);
    j.load(cx, note, note.find("Noë").unwrap());
    cx.run_until_parked();
    let at = center(cx, Part::Col(1));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("delete");
    assert!(
        comments(cx).contains("{>>Column 2: b<<}") && comments(cx).contains("{>>Row \"Noë\": a<<}"),
        "{}",
        comments(cx)
    );
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note, "one undo for the clearing and the renaming");
    cx.run_until_parked();
    let at = center(cx, Part::Col(0));
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("delete");
    assert!(
        comments(cx).starts_with("{>>Row 3: a<<}") || comments(cx).starts_with("{>>Row 2: a<<}"),
        "{}",
        comments(cx)
    );
    cx.simulate_keystrokes("secondary-z");
    let at = center(cx, Part::Corner);
    cx.simulate_click(at, none);
    cx.simulate_keystrokes("secondary-k");
    assert_eq!(text(cx), note, "no link on a whole table");
    j.load(cx, note, note.find("Noë").unwrap());
    cx.simulate_keystrokes("shift-down shift-right");
    cx.simulate_keystrokes("secondary-k");
    assert_eq!(text(cx), note, "no link across two rows");
    j.load(cx, "| a | b |\n| - | - |\n| box | y |", 22);
    cx.simulate_keystrokes("shift-right shift-right shift-right");
    cx.simulate_keystrokes("secondary-k");
    assert!(text(cx).contains("[box]()"), "a link on one cell still works: {:?}", text(cx));
    j.load(cx, note, note.find("Noë").unwrap());
    cx.run_until_parked();
    op(cx, editor::TableOp::DuplicateRow);
    assert!(comments(cx).starts_with("{>>Row \"Noë\" (1): a<<} {>>Column \"Öre\": b<<}"), "{}", comments(cx));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note);
    j.load(cx, note, note.find("Noë").unwrap());
    cx.run_until_parked();
    op(cx, editor::TableOp::Transpose);
    assert_eq!(
        comments(cx),
        "{>>Column \"Noë\": a<<} {>>Row \"Öre\": b<<} {>>Table: c<<} {>>loose<<}",
        "{:?}",
        text(cx)
    );
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note);
    j.load(cx, note, note.find("Noë").unwrap());
    cx.run_until_parked();
    op(cx, editor::TableOp::RowAbove);
    assert!(comments(cx).starts_with("{>>Row \"Noë\": a<<}"), "{}", comments(cx));
    let twins = "| a | b |\n| - | - |\n| x | 1 |\n| x | 2 |\n\n{>>Row \"x\" (2): n<<}";
    j.load(cx, twins, twins.find('1').unwrap());
    cx.run_until_parked();
    op(cx, editor::TableOp::DeleteRow);
    assert_eq!(comments(cx), "{>>Row \"x\": n<<}", "{:?}", text(cx));
    use editor::Target::*;
    let notes =
        |cx: &mut gpui::VisualTestContext| shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, _| e.first_notes()));
    let marked = "| Who | {==Öre==}{>>a<<} | Place |\n| --- | --- | --- |\n| Noë | 31 | {==Rome==}{>>b<<} |\n| Sam | {==7==}{>>c<<} é | x |\n\n{>>Row \"Sam\": d<<}\n\n{>>Column \"Place\": e<<}\n\n{>>Table: f<<}\n\n{>>Row 9: g<<}\n\nafter";
    j.load(cx, marked, 0);
    cx.run_until_parked();
    let n = notes(cx);
    assert_eq!(n.found, [Row(2), Col(2), Table, Cell(0, 1), Cell(1, 2)], "{n:?}");
    assert_eq!(n.active, None);
    for (at, want) in [
        ("Row \"Sam\": d", Row(2)),
        ("Column \"Place\": e", Col(2)),
        ("Table: f", Table),
        ("Rome", Cell(1, 2)),
        ("Öre", Cell(0, 1)),
    ] {
        j.load(cx, marked, marked.find(at).unwrap() + 2);
        cx.run_until_parked();
        assert_eq!(notes(cx).active, Some(want), "cursor in {at:?}");
    }
    j.load(cx, marked, marked.find("after").unwrap());
    cx.run_until_parked();
    assert_eq!(notes(cx).active, None);
    j.load(cx, grid, 0);
    cx.run_until_parked();
    assert!(notes(cx).found.is_empty());
    for (note, at, left) in [
        ("{>>a<<}\nafter", 3, "after"),
        ("start\n\n{>>a<<}\n\nafter", 10, "start\n\nafter"),
        ("start\n\n{>>a<<}", 10, "start"),
        ("an {>>a<<} end", 6, "an  end"),
    ] {
        j.load(cx, note, at);
        cx.simulate_keystrokes("secondary-shift-m");
        assert_eq!(text(cx), left, "{note:?}");
    }
}

fn holes_table() -> &'static str {
    "| a |  |\n| - | - |\n|  | d |"
}
