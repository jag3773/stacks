use super::table_open::{frames, open, window};
use super::*;
use crate::views::sheet::Sheet;

type Cx = gpui::VisualTestContext;

fn sheet(shell: &Entity<Shell>, cx: &mut Cx) -> Entity<Sheet> {
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().unwrap().clone());
    cx.update(|window, cx| window.focus(&sheet.focus_handle(cx), cx));
    frames(cx);
    sheet
}

fn typed(sheet: &Entity<Sheet>, cx: &mut Cx) -> Option<String> {
    sheet.read_with(cx, |s, _| s.edit_text().map(str::to_string))
}

#[gpui::test]
fn a_click_in_the_cell_being_typed_places_the_caret(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = window(cx, "typing-click", &[("data.csv", b"name,city\ngoodbye world,X\n")]);
    open(&shell, cx, &root, "data.csv");
    let sheet = sheet(&shell, cx);
    let spot = sheet.read_with(cx, |s, _| s.spot(1, 0));
    let click = |cx: &mut Cx, at, click_count| {
        for event in [true, false] {
            let modifiers = gpui::Modifiers::none();
            match event {
                true => cx.simulate_event(gpui::MouseDownEvent {
                    position: at,
                    modifiers,
                    button: MouseButton::Left,
                    click_count,
                    ..Default::default()
                }),
                false => cx.simulate_event(gpui::MouseUpEvent {
                    position: at,
                    modifiers,
                    button: MouseButton::Left,
                    click_count,
                }),
            }
        }
        frames(cx);
    };
    click(cx, spot, 1);
    cx.simulate_keystrokes("f2");
    frames(cx);
    let start = cx.debug_bounds("sheet-edit").expect("the box of the cell");
    let first = point(start.left() + px(9.), start.center().y);
    click(cx, first, 1);
    cx.simulate_input("Z");
    assert_eq!(typed(&sheet, cx).as_deref(), Some("Zgoodbye world"));
    click(cx, first, 2);
    cx.simulate_input("hello");
    assert_eq!(typed(&sheet, cx).as_deref(), Some("hello world"));
    let other = sheet.read_with(cx, |s, _| s.spot(1, 1));
    click(cx, other, 1);
    assert_eq!(typed(&sheet, cx), None);
    assert_eq!(sheet.read_with(cx, |s, _| s.table().cell(1, 0).to_string()), "hello world");
}

#[gpui::test]
fn a_long_text_never_leaves_the_grid(cx: &mut TestAppContext) {
    let long = "map ".repeat(200);
    let text = format!("a,b,c,d,e\n{long},2,3,4,{long}\n");
    let (root, shell, cx, _config) = window(cx, "typing-long", &[("data.csv", text.as_bytes())]);
    cx.simulate_resize(size(px(860.), px(720.)));
    open(&shell, cx, &root, "data.csv");
    let sheet = sheet(&shell, cx);
    for column in [0, 4] {
        sheet.update(cx, |s, cx| s.set_view((1, column), (0., 0.), cx));
        cx.simulate_keystrokes("right left");
        cx.simulate_keystrokes(if column == 0 { "home f2" } else { "end f2" });
        frames(cx);
        let (grid, edit) = (cx.debug_bounds("sheet-body").unwrap(), cx.debug_bounds("sheet-edit").unwrap());
        assert!(edit.left() >= grid.left() && edit.right() <= grid.right() + px(0.5), "{column}: {edit:?} in {grid:?}");
        cx.simulate_click(point(edit.right() - px(4.), edit.center().y), gpui::Modifiers::none());
        cx.simulate_input("END");
        assert!(typed(&sheet, cx).unwrap().trim_end().ends_with("END"), "{column}");
        cx.simulate_keystrokes("home");
        frames(cx);
        cx.simulate_click(point(edit.left() + px(9.), edit.center().y), gpui::Modifiers::none());
        cx.simulate_input("START");
        assert!(typed(&sheet, cx).unwrap().starts_with("START"), "{column}");
        cx.simulate_keystrokes("escape");
        frames(cx);
    }
}

#[gpui::test]
fn a_long_text_slides_with_each_key(cx: &mut TestAppContext) {
    let text = format!("a,b\n{},2\n", "map ".repeat(200));
    let (root, shell, cx, _config) = window(cx, "typing-slide", &[("data.csv", text.as_bytes())]);
    cx.simulate_resize(size(px(860.), px(720.)));
    open(&shell, cx, &root, "data.csv");
    let sheet = sheet(&shell, cx);
    sheet.update(cx, |s, cx| s.set_view((1, 0), (0., 0.), cx));
    frames(cx);
    let hidden = |cx: &mut Cx| {
        let (edit, text) = (cx.debug_bounds("sheet-edit").unwrap(), cx.debug_bounds("sheet-edit-text").unwrap());
        text.right() - edit.right()
    };
    cx.simulate_keystrokes("f2");
    assert!(hidden(cx) <= px(0.), "opened: {:?}", hidden(cx));
    for _ in 0..3 {
        cx.simulate_input("W");
        assert!(hidden(cx) <= px(0.), "typed: {:?}", hidden(cx));
    }
    cx.simulate_keystrokes("home");
    let (edit, text) = (cx.debug_bounds("sheet-edit").unwrap(), cx.debug_bounds("sheet-edit-text").unwrap());
    assert!(text.left() >= edit.left(), "{text:?} in {edit:?}");
}

#[gpui::test]
fn a_table_that_only_reads_refuses_a_paste(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = window(cx, "typing-lossy", &[("data.csv", b"name,city\nZo\xeb,X\n")]);
    open(&shell, cx, &root, "data.csv");
    let sheet = sheet(&shell, cx);
    let utf8 = |s: &Sheet| table::Format { encoding: table::Encoding::Utf8, ..s.format() };
    sheet.update(cx, |s, cx| s.reformat(Some(utf8(s)), cx));
    frames(cx);
    cx.write_to_clipboard(ClipboardItem::new_string("a\tb\tc\td\n1\t2\t3\t4".into()));
    cx.simulate_keystrokes("secondary-end secondary-v");
    frames(cx);
    cx.simulate_keystrokes("secondary-enter");
    sheet.update(cx, |s, cx| {
        for op in [crate::views::editor::TableOp::ColRight, crate::views::editor::TableOp::DuplicateCol] {
            s.table_op(op, cx);
        }
    });
    frames(cx);
    cx.simulate_keystrokes("right down left up");
    let (rows, cols) = sheet.read_with(cx, |s, _| s.view_state().1);
    assert!(rows.end <= 2 && cols.end <= 2, "{rows:?} {cols:?}");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "can be read, not changed")));
}

#[gpui::test]
fn the_only_column_is_not_deleted_with_its_rows(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) =
        window(cx, "typing-one", &[("one.csv", b"name\none\ntwo\n"), ("b.csv", b"a,b\nx,y\n")]);
    open(&shell, cx, &root, "one.csv");
    let one = sheet(&shell, cx);
    let shape = |sheet: &Entity<Sheet>, cx: &mut Cx| sheet.read_with(cx, |s, _| (s.table().rows(), s.table().cols()));
    one.update(cx, |s, cx| s.pick("col", 0, cx));
    cx.simulate_keystrokes("secondary-delete");
    frames(cx);
    assert_eq!(shape(&one, cx), (3, 1));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "last column")));
    cx.simulate_keystrokes("down ctrl-space secondary-delete");
    assert_eq!(shape(&one, cx), (3, 1));
    one.update(cx, |s, cx| s.pick("row", 1, cx));
    cx.simulate_keystrokes("secondary-delete");
    assert_eq!(shape(&one, cx), (2, 1));
    open(&shell, cx, &root, "b.csv");
    let two = sheet(&shell, cx);
    cx.simulate_keystrokes("home ctrl-space shift-right ctrl-space secondary-delete");
    assert_eq!(shape(&two, cx), (2, 2));
    two.update(cx, |s, cx| s.pick("col", 0, cx));
    cx.simulate_keystrokes("secondary-delete");
    assert_eq!(shape(&two, cx), (2, 1));
}

#[gpui::test]
fn the_name_of_a_table_is_whole_where_it_has_room(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = window(cx, "typing-name", &[("contacts-2026.csv", b"name,city\none,two\n")]);
    open(&shell, cx, &root, "contacts-2026.csv");
    let mut wide = |to: f32| {
        cx.simulate_resize(size(px(to), px(720.)));
        frames(cx);
        cx.debug_bounds("sheet-table-title").unwrap().size.width
    };
    let whole = wide(1600.);
    for to in [860., 960., 1100., 720.] {
        assert!((wide(to) - whole).abs() < px(1.), "{to}: {:?} of {whole:?}", wide(to));
    }
}
