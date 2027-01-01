use super::super::library::{Cx, settings, until};
use super::*;

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    let command = |name: &str, cx: &mut Cx| {
        cx.simulate_keystrokes("secondary-p");
        cx.simulate_input(&format!(">{name}"));
        cx.simulate_keystrokes("enter");
        settle(cx);
    };
    let copied = |cx: &mut Cx| cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    let said = |tone: Tone, part: &str, cx: &mut Cx| {
        until(part, cx, |cx| shell.read_with(cx, |s, _| s.told(tone, part)));
    };
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input(" et [@perdu2001]");
    let draft = j.text(cx);

    command("copier la bibliographie en markdown", cx);
    said(Tone::Info, "Absentes de votre bibliothèque : perdu2001", cx);
    let text = copied(cx);
    assert!(text.contains("Quiet Harbours") && text.contains("Vendel, Noé"), "{text}");

    command("insérer ou actualiser la bibliographie", cx);
    until("the bibliography", cx, |cx| j.text(cx) != draft);
    assert!(j.text(cx).starts_with(&draft) && j.text(cx).contains("Vendel, Noé. 1998."), "{}", j.text(cx));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(j.text(cx), draft);

    settings(
        root,
        r#"{"exportPath": "Export/refs.bib", "exportFormat": "biblatex", "exportFilter": "year: 1998"}"#,
        cx,
    );
    command("exporter la bibliographie", cx);
    said(Tone::Done, "1 référence écrite dans Export/refs.bib (BibLaTeX)", cx);
    let file = fs::read_to_string(root.join("Export/refs.bib")).unwrap();
    assert!(file.contains("{vendel1998,") && !file.contains("quist2020"), "{file}");
    fs::remove_dir_all(root.join("Export")).unwrap();
}
