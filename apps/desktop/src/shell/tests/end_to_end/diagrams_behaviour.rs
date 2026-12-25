//! The canvas, continued: behaviour, components, Mermaid, dragging from the library, and the chrome of the canvas.

use super::*;

/// Runs in the session of `diagrams.rs`, which calls it before it puts its own files away.
pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let rows = |cx: &mut gpui::VisualTestContext, canvas: &Entity<Canvas>, from: (f32, f32), to: (f32, f32)| {
        let (from, to) = canvas.read_with(cx, |c, _| (c.spot(from.0, from.1), c.spot(to.0, to.1)));
        cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, gpui::Modifiers::none());
    };
    let saved = |file: &Path| fs::read_to_string(file).unwrap();
    // A state machine: states and pseudostates from the library, transitions with their label, one that loops.
    {
        use logic::library;
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        let (sm, canvas) =
            shell.read_with(cx, |s, _| (s.pane().file_path().cloned().unwrap(), s.pane().drawing().cloned().unwrap()));
        let drawn = |cx: &mut gpui::VisualTestContext| canvas.read_with(cx, |c, _| c.diagram().clone());
        let presets = library::presets();
        let pick = |form: diagram::Form, name: &str| {
            presets.iter().position(|p| p.form == form && (name.is_empty() || p.name == name)).unwrap()
        };
        let (initial, state, last) = (
            pick(diagram::Form::Dot, tr("Initial state", "État initial")),
            pick(diagram::Form::Round, ""),
            pick(diagram::Form::Final, ""),
        );
        for (preset, at) in [(initial, (20., 100.)), (state, (200., 100.)), (last, (460., 100.))] {
            let at = canvas.read_with(cx, |c, _| c.spot(at.0, at.1));
            canvas.update(cx, |c, cx| c.drop_preset(preset, at, cx));
        }
        cx.simulate_keystrokes("escape");
        let d = drawn(cx);
        assert_eq!(
            d.shapes.iter().map(|s| s.form).collect::<Vec<_>>(),
            [diagram::Form::Dot, diagram::Form::Round, diagram::Form::Final]
        );
        let at = |d: &diagram::Diagram, i: usize| d.shapes[i].center();
        for (from, to, label) in [(0, 1, ""), (1, 2, "stop [ready] / log()")] {
            cx.simulate_input("a");
            let ((x0, y0), (x1, y1)) = (at(&d, from), at(&d, to));
            rows(cx, &canvas, (x0, y0), (x1, y1));
            if !label.is_empty() {
                cx.simulate_keystrokes("enter");
                cx.simulate_input(label);
                cx.simulate_keystrokes("escape");
            }
            cx.simulate_keystrokes("escape");
        }
        // The state selected: a loop on it, its label written at once.
        let click = canvas.read_with(cx, |c, _| c.spot(at(&d, 1).0 - 40., at(&d, 1).1 + 20.));
        cx.simulate_click(click, gpui::Modifiers::none());
        canvas.update(cx, |c, cx| c.self_link(cx));
        cx.simulate_input("tick / n++");
        cx.simulate_keystrokes("escape");
        let d = drawn(cx);
        let own = d.links.last().unwrap();
        assert_eq!(
            (own.from, own.to, own.text.as_str()),
            (diagram::End::Shape(d.shapes[1].id), diagram::End::Shape(d.shapes[1].id), "tick / n++")
        );
        let svg = saved(&sm);
        assert!(
            svg.contains("version 6\n")
                && svg.contains("<tspan font-style=\"italic\">[ready]</tspan>")
                && svg.contains(">tick / n++</text>"),
            "{svg}"
        );
        assert!(
            svg.contains("fill=\"#7d8590\" stroke") || svg.matches(" fill=\"#").count() >= 2,
            "the dot is filled: {svg}"
        );
        // One step of undo takes the loop away; the label is not left behind.
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(drawn(cx).links.len(), 2);
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
        fs::remove_file(&sm).unwrap();
        // The starting point: a traffic light, with its loop.
        let (from, canvas) = shell.read_with(cx, |s, _| (s.pane().file_path().cloned(), s.pane().drawing().cloned()));
        assert!(from.is_none() && canvas.is_none());
    }
    // A sequence diagram: lifelines from the library, messages drawn between them, placed by their order; one dragged up
    // goes first, in one step of undo; a message to a lifeline itself loops; numbering is shown, not typed.
    {
        use logic::{library, relation::Relation};
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        let (sq, canvas) =
            shell.read_with(cx, |s, _| (s.pane().file_path().cloned().unwrap(), s.pane().drawing().cloned().unwrap()));
        let drawn = |cx: &mut gpui::VisualTestContext| canvas.read_with(cx, |c, _| c.diagram().clone());
        let life = library::presets().iter().position(|p| p.form == diagram::Form::Lifeline).unwrap();
        for x in [100., 350., 600.] {
            let at = canvas.read_with(cx, |c, _| c.spot(x, 150.));
            canvas.update(cx, |c, cx| c.drop_preset(life, at, cx));
        }
        cx.simulate_keystrokes("escape");
        let d = drawn(cx);
        assert_eq!(d.shapes.len(), 3);
        let lives: Vec<u32> = d.shapes.iter().map(|s| s.id).collect();
        let send = |cx: &mut gpui::VisualTestContext, keys: &str, from: f32, to: f32, text: &str| {
            cx.simulate_input("k");
            cx.simulate_input(keys);
            rows(cx, &canvas, (from, 100.), (to, 100.));
            if !text.is_empty() {
                cx.simulate_keystrokes("enter");
                cx.simulate_input(text);
                cx.simulate_keystrokes("escape");
            }
            cx.simulate_keystrokes("escape");
        };
        send(cx, "f", 100., 350., "login()");
        send(cx, "f", 350., 600., "find()");
        send(cx, "d", 600., 350., "user");
        send(cx, "d", 350., 100., "token");
        let d = drawn(cx);
        // They are between the lifelines, at 44 from each other from the first, under the heads (10 + 36).
        let ys: Vec<f32> = d.messages().iter().map(|id| d.message_y(*id).unwrap()).collect();
        assert_eq!(ys, [82., 126., 170., 214.]);
        assert!(
            d.links.iter().all(|l| matches!((l.from, l.to), (diagram::End::Life(_), diagram::End::Life(_)))),
            "{:?}",
            d.links.iter().map(|l| (l.from, l.to)).collect::<Vec<_>>()
        );
        assert_eq!(
            d.links.iter().map(Relation::of).collect::<Vec<_>>(),
            [Some(Relation::Sync), Some(Relation::Sync), Some(Relation::Dependency), Some(Relation::Dependency)]
        );
        // The lifelines go to the last message and a little more.
        assert!(d.shapes.iter().all(|s| s.y == 10. && s.y + s.h >= 214. + 44.), "{:?}", d.shapes);
        // The third message, dragged up above the first, takes the first place; one step of undo puts it back.
        let third = d.messages()[2];
        let at = (475., ys[2]);
        rows(cx, &canvas, at, (475., ys[0] - 10.));
        let moved = drawn(cx);
        assert_eq!(moved.messages()[0], third);
        assert_eq!(moved.message_y(third), Some(82.));
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(drawn(cx).messages(), d.messages());
        // A message from a lifeline back to it is a loop on its right.
        send(cx, "f", 350., 350., "check()");
        let d = drawn(cx);
        let own = d.links.last().unwrap();
        assert_eq!((own.from, own.to), (diagram::End::Life(lives[1]), diagram::End::Life(lives[1])));
        let path = d.trace(own).unwrap().points;
        assert_eq!(path.len(), 4, "{path:?}");
        // Numbered, the messages show their place and their text is untouched; the file says so.
        let before = saved(&sq);
        assert!(before.contains("version 7\n") && !before.contains("numbered") && !before.contains(">1: login()"));
        canvas.update(cx, |c, cx| c.toggle_numbers(cx));
        let numbered = saved(&sq);
        assert!(
            numbered.contains("numbered 1\n")
                && numbered.contains(">1: login()</text>")
                && numbered.contains(">5: check()</text>"),
            "{numbered}"
        );
        assert_eq!(drawn(cx).links[0].text, "login()");
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(saved(&sq), before);
        // Both lifelines of a message removed with their messages: nothing is left hanging.
        cx.simulate_keystrokes("secondary-a delete");
        assert_eq!((drawn(cx).shapes.len(), drawn(cx).links.len()), (0, 0));
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
        fs::remove_file(&sq).unwrap();
    }
    // Combined fragments: choosing one in the library with messages selected wraps them; a message inside is picked
    // through the fragment; let go inside or outside, it joins or leaves, in one step of undo; "else" is reached low.
    {
        use logic::library;
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        let (fr, canvas) =
            shell.read_with(cx, |s, _| (s.pane().file_path().cloned().unwrap(), s.pane().drawing().cloned().unwrap()));
        let drawn = |cx: &mut gpui::VisualTestContext| canvas.read_with(cx, |c, _| c.diagram().clone());
        let life = library::presets().iter().position(|p| p.form == diagram::Form::Lifeline).unwrap();
        for x in [100., 350., 600.] {
            let at = canvas.read_with(cx, |c, _| c.spot(x, 150.));
            canvas.update(cx, |c, cx| c.drop_preset(life, at, cx));
        }
        cx.simulate_keystrokes("escape");
        for (from, to) in [(100., 350.), (350., 600.), (600., 350.), (350., 100.)] {
            cx.simulate_input("k");
            cx.simulate_input(if from < to { "f" } else { "d" });
            rows(cx, &canvas, (from, 100.), (to, 100.));
            cx.simulate_keystrokes("escape");
        }
        let plain = drawn(cx);
        let m = plain.messages();
        let ys0: Vec<f32> = m.iter().map(|id| plain.message_y(*id).unwrap()).collect();
        assert_eq!(ys0, [82., 126., 170., 214.]);
        let pick = |cx: &mut gpui::VisualTestContext, x: f32, y: f32, mods: gpui::Modifiers| {
            let at = canvas.read_with(cx, |c, _| c.spot(x, y));
            cx.simulate_click(at, mods);
        };
        let choose = |cx: &mut gpui::VisualTestContext, name: &str| {
            cx.simulate_input("s");
            cx.simulate_input(name);
            cx.simulate_keystrokes("enter");
        };
        // Nothing selected: the fragment is a tool, drawn by hand, and nothing is wrapped.
        choose(cx, "ref");
        assert_eq!(
            canvas.read_with(cx, |c, _| c.tool()),
            canvas::Tool::Preset(library::presets().iter().position(|p| p.text.starts_with("ref")).unwrap())
        );
        cx.simulate_keystrokes("escape");
        assert!(drawn(cx).shapes.iter().all(|s| s.form != diagram::Form::Fragment));
        // The second and third messages selected, "alt" wraps them: room above the first, the frame around both.
        pick(cx, 475., 126., gpui::Modifiers::none());
        pick(cx, 475., 170., gpui::Modifiers { shift: true, ..Default::default() });
        assert_eq!(canvas.read_with(cx, |c, _| c.picked()), 2);
        choose(cx, "alt");
        let d = drawn(cx);
        let frag = d.shapes.iter().find(|s| s.form == diagram::Form::Fragment).unwrap().clone();
        assert_eq!(frag.text, tr("alt\n[condition]\n[else]", "alt\n[condition]\n[sinon]"));
        assert_eq!(canvas.read_with(cx, |c, _| c.picked()), 1);
        let ys: Vec<f32> = m.iter().map(|id| d.message_y(*id).unwrap()).collect();
        assert_eq!(ys, [82., 172., 216., 274.]);
        assert_eq!((frag.y, frag.y + frag.h), (132., 242.));
        assert!(
            m[1..3].iter().all(|id| d.link(*id).unwrap().holder == Some(frag.id))
                && d.link(m[0]).unwrap().holder.is_none()
                && d.link(m[3]).unwrap().holder.is_none()
        );
        // The lifelines go under the foot of the fragment and the last message.
        assert!(d.shapes.iter().filter(|s| s.form == diagram::Form::Lifeline).all(|s| s.y + s.h >= 274. + 44.));
        // A click on a message inside the fragment picks the message, not the fragment.
        pick(cx, 475., 172., gpui::Modifiers::none());
        assert_eq!(
            (canvas.read_with(cx, |c, _| c.picked()), canvas.read_with(cx, |c, _| c.selected_ids())),
            (1, vec![m[1]])
        );
        // The last message dragged up into the fragment joins it; one step of undo puts it back out.
        rows(cx, &canvas, (225., 274.), (225., 205.));
        let d = drawn(cx);
        assert_eq!(d.messages(), [m[0], m[1], m[3], m[2]]);
        assert_eq!(d.link(m[3]).unwrap().holder, Some(frag.id));
        cx.simulate_keystrokes("secondary-z");
        let d = drawn(cx);
        assert!(d.messages() == m && d.link(m[3]).unwrap().holder.is_none());
        // The first one dragged down between the two inside joins too; dragged down under everything, it leaves again.
        rows(cx, &canvas, (225., 82.), (225., 216.));
        let d = drawn(cx);
        assert_eq!(d.link(m[0]).unwrap().holder, Some(frag.id), "{:?}", d.messages());
        let at = d.message_y(m[0]).unwrap();
        rows(cx, &canvas, (225., at), (225., 330.));
        let d = drawn(cx);
        assert_eq!((d.messages().last().copied(), d.link(m[0]).unwrap().holder), (Some(m[0]), None));
        // The file carries it, and reads back the same.
        let text = saved(&fr);
        assert!(text.contains("version 8\n") && text.contains(&format!("held {} {} 0\n", m[1], frag.id)), "{text}");
        assert!(Diagram::from_svg(&text).unwrap() == d);
        // Removing the fragment lets its messages go; they stay, in order, in one step of undo.
        pick(cx, 290., frag.y + 10., gpui::Modifiers::none());
        assert_eq!(canvas.read_with(cx, |c, _| c.selected_ids()), vec![frag.id]);
        cx.simulate_keystrokes("delete");
        let gone = drawn(cx);
        assert!(
            gone.shapes.iter().all(|s| s.form != diagram::Form::Fragment)
                && gone.messages().len() == 4
                && gone.links.iter().all(|l| l.holder.is_none())
        );
        cx.simulate_keystrokes("secondary-z");
        assert!(drawn(cx).shapes.iter().any(|s| s.form == diagram::Form::Fragment));
        cx.simulate_keystrokes("secondary-a delete escape escape");
        cx.run_until_parked();
        fs::remove_file(&fr).unwrap();
    }
    // Activity diagrams: a row of the library holds an action; a pin dropped on the border of the action sits on it, is held by
    // it, follows it when it is moved or resized, and is let go when it is dragged far from every border; the starting point opens.
    {
        use logic::library;
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        let (act, canvas) =
            shell.read_with(cx, |s, _| (s.pane().file_path().cloned().unwrap(), s.pane().drawing().cloned().unwrap()));
        let drawn = |cx: &mut gpui::VisualTestContext| canvas.read_with(cx, |c, _| c.diagram().clone());
        let family = tr("Activity", "Activité");
        let preset =
            |form: diagram::Form| library::presets().iter().position(|p| p.family == family && p.form == form).unwrap();
        let drop = |cx: &mut gpui::VisualTestContext, form: diagram::Form, x: f32, y: f32| {
            let at = canvas.read_with(cx, |c, _| c.spot(x, y));
            canvas.update(cx, |c, cx| c.drop_preset(preset(form), at, cx));
        };
        drop(cx, diagram::Form::Row, 150., 100.);
        drop(cx, diagram::Form::Round, 180., 100.);
        let d = drawn(cx);
        let by = |d: &Diagram, form: diagram::Form| d.shapes.iter().find(|s| s.form == form).unwrap().clone();
        let (row, action) = (by(&d, diagram::Form::Row), by(&d, diagram::Form::Round));
        assert_eq!((action.parent, row.w, row.h), (Some(row.id), 520., 130.));
        // The pin, let go on the right border of the action: on it, whatever the side it was let go on, and held by it.
        drop(cx, diagram::Form::Pin, 255., 104.);
        let d = drawn(cx);
        let pin = by(&d, diagram::Form::Pin);
        assert_eq!((pin.parent, pin.center()), (Some(action.id), (250., 107.)), "{pin:?}");
        // Dragged with the action, it goes with it, and stays held; the action stays in its row. The bar over
        // the selected pin could cover the action: nothing is selected when the drag begins.
        cx.simulate_keystrokes("escape");
        rows(cx, &canvas, (150., 85.), (150., 125.));
        let d = drawn(cx);
        let (moved, pin) = (by(&d, diagram::Form::Round), by(&d, diagram::Form::Pin));
        assert_eq!(
            (moved.y, pin.center(), pin.parent, moved.parent),
            (action.y + 40., (250., 147.), Some(action.id), Some(row.id))
        );
        // Resized by its corner, the pin stays on the border.
        rows(cx, &canvas, (250., moved.y + moved.h), (210., moved.y + moved.h));
        let d = drawn(cx);
        let (resized, pin) = (by(&d, diagram::Form::Round), by(&d, diagram::Form::Pin));
        assert_eq!((resized.w, pin.center().0, pin.parent), (100., 210., Some(action.id)), "{resized:?} {pin:?}");
        // Dragged far from every border, it is let go; one step of undo puts it back on the border.
        rows(cx, &canvas, pin.center(), (210., 10.));
        let d = drawn(cx);
        let pin = by(&d, diagram::Form::Pin);
        assert!(pin.parent.is_none() && pin.center().0 == 210. && pin.center().1 < 20., "{pin:?}");
        cx.simulate_keystrokes("secondary-z");
        let pin = by(&drawn(cx), diagram::Form::Pin);
        assert_eq!((pin.parent, pin.center()), (Some(action.id), (210., 147.)));
        // Removing the action removes its pin with it; one step of undo brings back both.
        let before = drawn(cx);
        rows(cx, &canvas, (150., 125.), (150., 125.));
        cx.simulate_keystrokes("delete");
        let gone = drawn(cx);
        assert!(gone.shapes.iter().all(|s| s.form == diagram::Form::Row), "{:?}", gone.shapes);
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(drawn(cx).shapes.len(), before.shapes.len());
        // The file has them, and reads back the same.
        let text = saved(&act);
        assert!(text.contains("version 9\n") && text.contains(" pin ") && text.contains(" row "), "{text}");
        assert!(Diagram::from_svg(&text).unwrap() == drawn(cx));
        cx.simulate_keystrokes("secondary-a delete escape escape");
        cx.run_until_parked();
        fs::remove_file(&act).unwrap();
    }
    // Components and deployment: a device (a 3D box) holds the artifact dropped on it and takes it along; a port sits on the border of
    // a component; `K` then `J` draws a «deploy» arrow, and `V` makes it a «manifest».
    {
        use logic::{library, relation::Relation};
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        let (dep, canvas) =
            shell.read_with(cx, |s, _| (s.pane().file_path().cloned().unwrap(), s.pane().drawing().cloned().unwrap()));
        let drawn = |cx: &mut gpui::VisualTestContext| canvas.read_with(cx, |c, _| c.diagram().clone());
        let family = tr("Component", "Composant");
        let preset = |name: &str| library::presets().iter().position(|p| p.family == family && p.name == name).unwrap();
        let drop = |cx: &mut gpui::VisualTestContext, name: &str, x: f32, y: f32| {
            let at = canvas.read_with(cx, |c, _| c.spot(x, y));
            canvas.update(cx, |c, cx| c.drop_preset(preset(name), at, cx));
        };
        drop(cx, tr("Device", "Appareil"), 100., 120.);
        drop(cx, tr("Artifact", "Artefact"), 100., 160.);
        drop(cx, tr("Component", "Composant"), 360., 100.);
        let d = drawn(cx);
        let by = |d: &Diagram, form: diagram::Form| d.shapes.iter().find(|s| s.form == form).unwrap().clone();
        let (node, artifact, component) =
            (by(&d, diagram::Form::Node), by(&d, diagram::Form::Rect), by(&d, diagram::Form::Component));
        assert_eq!((artifact.parent, component.parent), (Some(node.id), None));
        assert!(node.text.starts_with("«device»") && artifact.text.starts_with("«artifact»"));
        // The port, let go a little inside the left border of the component, is on it.
        drop(
            cx,
            tr("Port (on the border of a component)", "Port (sur le bord d'un composant)"),
            component.x + 4.,
            component.y + component.h / 2.,
        );
        let port = by(&drawn(cx), diagram::Form::Pin);
        assert_eq!((port.parent, port.center().0), (Some(component.id), component.x));
        // `K` then `J`: a dashed arrow with its stereotype, from the artifact to the component; then `V` changes it.
        cx.simulate_input("k");
        cx.simulate_input("j");
        rows(cx, &canvas, (100., 160.), (400., 100.));
        let d = drawn(cx);
        let arrow = d.links.last().unwrap();
        assert_eq!(
            (Relation::of(arrow), arrow.text.as_str(), arrow.dashed),
            (Some(Relation::Deploy), "«deploy»", true)
        );
        cx.simulate_keystrokes("escape");
        let id = arrow.id;
        let (mx, my) = (262., 123.);
        rows(cx, &canvas, (mx, my), (mx, my));
        cx.simulate_input("k");
        cx.simulate_input("v");
        let arrow = drawn(cx).links.last().unwrap().clone();
        assert_eq!((arrow.id, Relation::of(&arrow), arrow.text.as_str()), (id, Some(Relation::Manifest), "«manifest»"));
        // The device dragged by its front face takes its artifact along, the 3D box and what it holds.
        cx.simulate_keystrokes("escape");
        rows(cx, &canvas, (-30., 60.), (10., 60.));
        let d = drawn(cx);
        let (moved, held) = (by(&d, diagram::Form::Node), by(&d, diagram::Form::Rect));
        assert_eq!((moved.x, held.x, held.parent), (node.x + 40., artifact.x + 40., Some(node.id)));
        let text = saved(&dep);
        assert!(text.contains("version 10\n") && text.contains(" node ") && text.contains(" component "), "{text}");
        assert!(Diagram::from_svg(&text).unwrap() == d);
        cx.simulate_keystrokes("secondary-a delete escape escape");
        cx.run_until_parked();
        fs::remove_file(&dep).unwrap();
    }
    // From Mermaid to the canvas: the diagram shown large becomes a diagram of the vault, next to the note, which is not touched.
    {
        use crate::views::viewer::Source;
        let note = shell.read_with(cx, |s, _| s.pane().path.clone());
        let before = note.as_ref().map(|n| fs::read_to_string(n).unwrap_or_default());
        let show = |cx: &mut gpui::VisualTestContext, text: &str| {
            shell.update_in(cx, |s, window, cx| s.show_figure(Source::Mermaid(text.to_string()), window, cx));
            cx.run_until_parked();
        };
        let ask = |cx: &mut gpui::VisualTestContext| {
            let figure = shell.read_with(cx, |s, _| s.pane().figure().cloned()).unwrap();
            figure.update(cx, |f, cx| f.edit_on_canvas(cx));
            cx.run_until_parked();
        };
        // A flowchart is not one of the three: nothing is made, and the figure stays.
        let files = |root: &Path| fs::read_dir(root).unwrap().count();
        let root = shell.read_with(cx, |s, _| s.vault.clone().unwrap());
        let count = files(&root);
        show(cx, "flowchart LR\nA --> B");
        ask(cx);
        assert!(shell.read_with(cx, |s, _| s.pane().figure().is_some() && s.pane().drawing().is_none()));
        assert_eq!(files(&root), count);
        // A sequence diagram, one line of which is not understood.
        show(cx, "sequenceDiagram\nA->>B: hi\nB-->>A: ho\nNote over A,B: x");
        ask(cx);
        let (path, canvas, figure) = shell.read_with(cx, |s, _| {
            (s.pane().file_path().cloned(), s.pane().drawing().cloned(), s.pane().figure().is_some())
        });
        let (path, canvas) = (path.unwrap(), canvas.unwrap());
        assert!(!figure, "the diagram takes the figure's place");
        let d = canvas.read_with(cx, |c, _| c.diagram().clone());
        assert_eq!((d.shapes.len(), d.messages().len()), (2, 2));
        assert_eq!(d.shapes[0].text, "A");
        assert!(
            path.starts_with(&root)
                && path.extension().is_some_and(|e| e == "svg")
                && path.file_name().unwrap().to_string_lossy().contains(tr("diagram", "schéma")),
            "{path:?}"
        );
        assert_eq!(Diagram::from_svg(&fs::read_to_string(&path).unwrap()).unwrap(), d);
        assert_eq!(files(&root), count + 1);
        // What was not understood is said: one line.
        assert!(shell.read_with(cx, |s, _| {
            s.toasts
                .iter()
                .any(|t| t.text.starts_with("1 ") && t.text.contains(tr("not understood", "pas été comprise")))
        }));
        // The same again makes a second file under another name: nothing is overwritten.
        show(cx, "sequenceDiagram\nA->>B: hi\nB-->>A: ho");
        ask(cx);
        let second = shell.read_with(cx, |s, _| s.pane().file_path().cloned()).unwrap();
        assert_ne!(second, path);
        assert_eq!(files(&root), count + 2);
        fs::remove_file(&second).unwrap();
        if let Some(note) = &note {
            assert_eq!(&fs::read_to_string(note).unwrap_or_default(), before.as_ref().unwrap());
        }
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
        fs::remove_file(&path).unwrap();
    }
    // A picture or a diagram selected in the tree is not a folder: what is created from the tree goes beside it, not "inside" it.
    {
        let root = shell.read_with(cx, |s, _| s.vault.clone().unwrap());
        let drawing = root.join("Dessin choisi.svg");
        fs::write(&drawing, Diagram::blank().to_svg(diagram::COLORS[0])).unwrap();
        let before: std::collections::HashSet<_> = fs::read_dir(&root).unwrap().flatten().map(|e| e.path()).collect();
        shell.update_in(cx, |s, window, cx| {
            s.nav.set_sel(Some(drawing.clone()));
            s.show_panel(crate::views::nav::Mode::Tree, crate::views::nav::Panel::Split, cx);
            s.new_diagram(window, cx);
        });
        cx.run_until_parked();
        let made: Vec<_> =
            fs::read_dir(&root).unwrap().flatten().map(|e| e.path()).filter(|p| !before.contains(p)).collect();
        assert!(made.len() == 1 && made[0].extension().is_some_and(|e| e == "svg") && made[0].is_file(), "{made:?}");
        // The same for a new note.
        shell.update_in(cx, |s, window, cx| {
            s.nav.set_sel(Some(drawing.clone()));
            s.new_note_in(s.nav.target_dir(), window, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
        fs::remove_file(&drawing).unwrap();
        fs::remove_file(&made[0]).unwrap();
        shell.update(cx, |s, _| s.nav.set_sel(None));
    }
    // Dragged from the bar or from the library, a shape lands centred on the pointer, and what is drawn under the pointer
    // while it is dragged is centred on it too.
    {
        use logic::library;
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        let (drag, canvas) =
            shell.read_with(cx, |s, _| (s.pane().file_path().cloned().unwrap(), s.pane().drawing().cloned().unwrap()));
        let centre =
            |cx: &mut gpui::VisualTestContext, selector: &'static str| cx.debug_bounds(selector).map(|b| b.center());
        // From the dock: the rectangle, in the menu of shapes.
        let opener = centre(cx, "d-shapes").expect("the shapes button");
        cx.simulate_click(opener, gpui::Modifiers::none());
        cx.run_until_parked();
        let from = centre(cx, "d-tool-r").expect("the rectangle row");
        let to = canvas.read_with(cx, |c, _| c.spot(250., 150.));
        cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(
            from + gpui::point(gpui::px(10.), gpui::px(10.)),
            MouseButton::Left,
            gpui::Modifiers::none(),
        );
        cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
        let ghost = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            cx.debug_bounds("d-placing").map(|b| b.center())
        };
        let bar_ghost = ghost(cx);
        cx.simulate_mouse_up(to, MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        let d = canvas.read_with(cx, |c, _| c.diagram().clone());
        let spot = |cx: &mut gpui::VisualTestContext, s: &diagram::Shape| {
            canvas.read_with(cx, |c, _| c.spot(s.x + s.w / 2., s.y + s.h / 2.))
        };
        let rect = spot(cx, &d.shapes[0]);
        let near = |a: gpui::Point<gpui::Pixels>, b: gpui::Point<gpui::Pixels>| {
            f32::from((a.x - b.x).abs()).max(f32::from((a.y - b.y).abs()))
        };
        assert!(near(rect, to) <= 5., "bar: the shape is at {rect:?}, the pointer at {to:?}");
        if let Some(g) = bar_ghost {
            assert!(
                near(g, to) <= 3.,
                "bar: the picture under the pointer is at {g:?}, the pointer at {to:?}, the button was at {from:?}, bounds {:?}",
                cx.debug_bounds("d-placing")
            );
        }
        // From the library: a class, from the middle of its row, and from the left end of it.
        cx.simulate_input("s");
        let class = library::presets()
            .iter()
            .position(|p| {
                p.form == diagram::Form::Rect && p.text.starts_with("NomDeClasse") || p.text.starts_with("ClassName")
            })
            .unwrap();
        for (k, grab) in [0.5f32, 0.05].into_iter().enumerate() {
            let selector: &'static str = Box::leak(format!("d-preset-{class}").into_boxed_str());
            let bounds = cx.debug_bounds(selector).expect("the class row");
            let from = gpui::point(bounds.origin.x + bounds.size.width * grab, bounds.center().y);
            let to = canvas.read_with(cx, |c, _| c.spot(250., 150. + 80. * (k as f32 + 1.)));
            cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
            cx.simulate_mouse_move(
                from + gpui::point(gpui::px(10.), gpui::px(10.)),
                MouseButton::Left,
                gpui::Modifiers::none(),
            );
            cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
            let library_ghost = ghost(cx);
            cx.simulate_mouse_up(to, MouseButton::Left, gpui::Modifiers::none());
            cx.run_until_parked();
            let d = canvas.read_with(cx, |c, _| c.diagram().clone());
            let shape = d.shapes.last().unwrap().clone();
            let at = spot(cx, &shape);
            assert!(near(at, to) <= 5., "library, grab {grab}: the shape is at {at:?}, the pointer at {to:?}");
            if let Some(g) = library_ghost {
                assert!(
                    near(g, to) <= 3.,
                    "library, grab {grab}: the picture under the pointer is at {g:?}, the pointer at {to:?}"
                );
            }
            // The library is still open for the next one.
            if k == 0 {
                cx.simulate_input("s");
            }
        }
        cx.simulate_keystrokes("escape secondary-a delete escape escape");
        cx.run_until_parked();
        fs::remove_file(&drag).unwrap();
    }
    // The chrome of the canvas: a dock at the bottom, menus that name what they hold, a bar over the selection.
    {
        use gpui::{Bounds, Pixels};
        use logic::relation::Relation;
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        let (chrome, canvas) =
            shell.read_with(cx, |s, _| (s.pane().file_path().cloned().unwrap(), s.pane().drawing().cloned().unwrap()));
        let window = cx.update(|w, _| w.viewport_size());
        let bounds = |cx: &mut gpui::VisualTestContext, selector: String| -> Option<Bounds<Pixels>> {
            let selector: &'static str = Box::leak(selector.into_boxed_str());
            // What is not drawn any more stays in the table until the next frame.
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            cx.debug_bounds(selector)
        };
        let inside = |b: Bounds<Pixels>| {
            b.origin.x >= gpui::px(0.)
                && b.origin.y >= gpui::px(0.)
                && b.origin.x + b.size.width <= window.width
                && b.origin.y + b.size.height <= window.height
        };
        let click = |cx: &mut gpui::VisualTestContext, selector: String| {
            let at = bounds(cx, selector.clone()).unwrap_or_else(|| panic!("{selector} is not on the screen")).center();
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
        };
        // The dock: one row, in the lower half of the window, nothing on anything else.
        let dock: Vec<Bounds<Pixels>> = ["d-tool-v", "d-shapes", "d-relations", "d-tool-t", "d-library"]
            .iter()
            .map(|s| bounds(cx, s.to_string()).unwrap_or_else(|| panic!("{s}: no button")))
            .collect();
        assert!(
            dock.iter().all(|b| inside(*b)
                && b.center().y > window.height / 2.
                && (b.center().y - dock[0].center().y).abs() < gpui::px(2.)),
            "{dock:?}"
        );
        assert!(dock.iter().enumerate().all(|(i, a)| dock.iter().skip(i + 1).all(|b| !a.intersects(b))), "{dock:?}");
        // The menu of shapes names ten, one under the other, inside the window, and picking one is the tool.
        click(cx, "d-shapes".into());
        let keys = ["r", "u", "o", "d", "c", "p", "n", "g", "f", "w"];
        let rows: Vec<Bounds<Pixels>> = keys
            .iter()
            .map(|k| bounds(cx, format!("d-tool-{k}")).unwrap_or_else(|| panic!("no row for {k}")))
            .collect();
        assert!(
            rows.iter().all(|b| inside(*b))
                && rows.windows(2).all(|w| w[0].origin.y + w[0].size.height <= w[1].origin.y + gpui::px(0.5)),
            "{rows:?}"
        );
        click(cx, "d-tool-o".into());
        assert_eq!(canvas.read_with(cx, |c, _| c.tool()), canvas::Tool::Shape(diagram::Form::Ellipse));
        // (The bounds of what is not drawn any more stay in the table: the state is what is read.)
        let chrome_of = |cx: &mut gpui::VisualTestContext| canvas.read_with(cx, |c, _| c.chrome());
        assert_eq!(chrome_of(cx), (false, false, false), "the menu closes once a shape is picked");
        // The menu of relationships: the 24 of them and the n-ary association, none on another, all in the window.
        cx.simulate_keystrokes("escape");
        click(cx, "d-relations".into());
        let all: Vec<Bounds<Pixels>> = Relation::ALL
            .iter()
            .map(|r| bounds(cx, format!("d-relation-{}", *r as usize)).unwrap_or_else(|| panic!("no row for {r:?}")))
            .collect();
        assert!(all.iter().all(|b| inside(*b)), "{all:?}");
        assert!(all.iter().enumerate().all(|(i, a)| all.iter().skip(i + 1).all(|b| !a.intersects(b))), "rows overlap");
        click(cx, format!("d-relation-{}", Relation::Generalization as usize));
        assert_eq!(canvas.read_with(cx, |c, _| c.tool()), canvas::Tool::Link(Relation::Generalization));
        assert_eq!(chrome_of(cx), (false, false, false));
        // Escape drops the tool; a menu that is open closes with it first.
        click(cx, "d-shapes".into());
        assert!(chrome_of(cx).0);
        cx.simulate_keystrokes("escape");
        assert_eq!(chrome_of(cx), (false, false, false));
        // Two shapes and an arrow between them: the arrow is selected, and a bar floats over it.
        let drag = |cx: &mut gpui::VisualTestContext, from: (f32, f32), to: (f32, f32)| {
            let (from, to) = canvas.read_with(cx, |c, _| (c.spot(from.0, from.1), c.spot(to.0, to.1)));
            cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
            cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
            cx.simulate_mouse_up(to, MouseButton::Left, gpui::Modifiers::none());
        };
        cx.simulate_input("r");
        drag(cx, (0., 0.), (120., 60.));
        cx.simulate_keystrokes("escape");
        cx.simulate_input("o");
        drag(cx, (300., 0.), (420., 80.));
        cx.simulate_keystrokes("escape");
        cx.simulate_input("a");
        drag(cx, (60., 30.), (350., 40.));
        let bar = bounds(cx, "d-selection-bar".into()).expect("a bar over the selected arrow");
        assert!(inside(bar) && dock.iter().all(|b| !bar.intersects(b)), "{bar:?} {dock:?}");
        let chip = bounds(cx, "d-relation-chip".into()).expect("the chip that names the relationship");
        assert!(bar.contains(&chip.center()));
        // Naming the relationship opens the menu; a row of it changes the arrow.
        click(cx, "d-relation-chip".into());
        click(cx, format!("d-relation-{}", Relation::Realization as usize));
        let link = canvas.read_with(cx, |c, _| c.diagram().links[0].clone());
        assert_eq!((link.start, link.end, link.dashed), Relation::Realization.look());
        assert_eq!(canvas.read_with(cx, |c, _| c.tool()), canvas::Tool::Select);
        // In a narrow window the bar wraps, and bar and dock stay inside it.
        for width in [420., 700.] {
            cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(600.)));
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let narrow = cx.update(|w, _| w.viewport_size());
            let (bar, dock) = (bounds(cx, "d-selection-bar".into()).unwrap(), bounds(cx, "d-library".into()).unwrap());
            let fits = |b: Bounds<Pixels>| {
                b.origin.x >= gpui::px(0.)
                    && b.origin.y >= gpui::px(0.)
                    && b.origin.x + b.size.width <= narrow.width
                    && b.origin.y + b.size.height <= narrow.height
            };
            assert!(fits(bar) && fits(dock), "{width}: bar {bar:?}, dock {dock:?}, window {narrow:?}");
            let menu = bounds(cx, "d-delete".into()).unwrap();
            assert!(
                bar.contains(&menu.center()) && fits(menu),
                "{width}: the last button of the bar is outside it: {menu:?}"
            );
            // The zoom is not on the dock.
            let zoom = [bounds(cx, "d-zoom-in".into()).unwrap(), bounds(cx, "d-zoom-out".into()).unwrap()];
            let row: Vec<_> = ["d-tool-v", "d-shapes", "d-relations", "d-tool-t", "d-library"]
                .iter()
                .map(|s| bounds(cx, s.to_string()).unwrap())
                .collect();
            assert!(
                zoom.iter().all(|z| fits(*z) && row.iter().all(|d| !z.intersects(d))),
                "{width}: the zoom {zoom:?} is on the dock {row:?}"
            );
        }
        cx.simulate_resize(window);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        // While a shape is dragged the bar is out of the way; let go, it comes back.
        let (from, to) = canvas.read_with(cx, |c, _| (c.spot(20., 52.), c.spot(20., 132.)));
        cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(!chrome_of(cx).2, "the bar hides while a shape is dragged");
        cx.simulate_mouse_up(to, MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(chrome_of(cx).2);
        // Nothing selected, no bar.
        cx.simulate_keystrokes("escape");
        assert!(!chrome_of(cx).2);
        // Pointing at a shape lights it and shows the handles an arrow is drawn from; dragging one to another shape
        // draws it, with the look of the last arrow picked (the key `A` made it a plain arrow).
        let (rect, ellipse) =
            canvas.read_with(cx, |c, _| (c.diagram().shapes[0].clone(), c.diagram().shapes[1].clone()));
        let (before, over) =
            canvas.read_with(cx, |c, _| (c.diagram().links.len(), c.spot(rect.x + rect.w / 2., rect.y + rect.h / 2.)));
        cx.simulate_mouse_move(over, None, gpui::Modifiers::none());
        assert_eq!(canvas.read_with(cx, |c, _| c.pointed().0), Some(rect.id));
        let handle = canvas.read_with(cx, |c, _| c.handle_spot(rect.id, 1)).unwrap();
        cx.simulate_mouse_move(handle, None, gpui::Modifiers::none());
        assert_eq!(
            canvas.read_with(cx, |c, _| c.pointed().0),
            Some(rect.id),
            "the handle is part of the shape it belongs to"
        );
        let target = canvas.read_with(cx, |c, _| c.spot(ellipse.x + ellipse.w / 2., ellipse.y + ellipse.h / 2.));
        cx.simulate_mouse_down(handle, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(target, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(target, MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        let drawn = canvas.read_with(cx, |c, _| c.diagram().clone());
        let made = drawn.links.last().unwrap();
        assert_eq!(drawn.links.len(), before + 1);
        assert_eq!((made.from, made.end), (diagram::End::Pin(rect.id, 1., 0.5), diagram::Head::Arrow), "{made:?}");
        assert_eq!(made.to.shape(), Some(ellipse.id));
        // A real pointer goes there step by step: from the middle of the shape out through its border to the handle,
        // the shape stays pointed at (there was a gap past the border where the handles went away).
        let (mid_y, edge) = (rect.y + rect.h / 2., rect.x + rect.w);
        for dx in (0..=18).step_by(2) {
            let at = canvas.read_with(cx, |c, _| c.spot(edge - 4. + dx as f32, mid_y));
            cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
            assert_eq!(canvas.read_with(cx, |c, _| c.pointed().0), Some(rect.id), "lost {dx} px past the border");
        }
        // Anywhere just outside an edge, not only at a handle: pressing there and dragging draws an arrow from the
        // nearest place of that edge. Coming from outside, toward the edge, lights the shape too.
        let far_above = canvas.read_with(cx, |c, _| c.spot(rect.x + rect.w / 4., rect.y - 120.));
        cx.simulate_mouse_move(far_above, None, gpui::Modifiers::none());
        let under = canvas.read_with(cx, |c, _| c.spot(rect.x + rect.w / 4., rect.y - 6.));
        cx.simulate_mouse_move(under, None, gpui::Modifiers::none());
        assert_eq!(canvas.read_with(cx, |c, _| c.pointed().0), Some(rect.id), "the edge is reached from outside");
        let before = canvas.read_with(cx, |c, _| c.diagram().links.len());
        cx.simulate_mouse_down(under, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(target, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(target, MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        let drawn = canvas.read_with(cx, |c, _| c.diagram().clone());
        let made = drawn.links.last().unwrap();
        assert_eq!(
            (drawn.links.len(), made.from, made.to.shape()),
            (before + 1, diagram::End::Pin(rect.id, 0.25, 0.), Some(ellipse.id)),
            "{made:?}"
        );
        // The shapes did not move: the gesture drew, it did not drag.
        assert_eq!((drawn.shapes[0].x, drawn.shapes[0].y), (rect.x, rect.y));
        // One step of undo takes it back.
        cx.simulate_keystrokes("secondary-z");
        cx.run_until_parked();
        assert_eq!(canvas.read_with(cx, |c, _| c.diagram().links.len()), before);
        // Just outside a corner is no place to draw from: that is where a selected shape is resized.
        let corner = canvas.read_with(cx, |c, _| c.spot(rect.x + rect.w + 3., rect.y + rect.h + 3.));
        cx.simulate_mouse_move(corner, None, gpui::Modifiers::none());
        assert!(canvas.read_with(cx, |c, _| c.drawable_at(corner)).is_none());
        // Nothing under the pointer: nothing is lit.
        let far = canvas.read_with(cx, |c, _| c.spot(430., 220.));
        cx.simulate_mouse_move(far, None, gpui::Modifiers::none());
        assert_eq!(canvas.read_with(cx, |c, _| c.pointed().0), None);
        // A right click on a shape selects it and opens its menu; a row of it acts, and the menu closes.
        let right = |cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>| {
            cx.simulate_mouse_down(at, MouseButton::Right, gpui::Modifiers::none());
            cx.simulate_mouse_up(at, MouseButton::Right, gpui::Modifiers::none());
            cx.run_until_parked();
        };
        let shapes = |cx: &mut gpui::VisualTestContext| canvas.read_with(cx, |c, _| c.diagram().shapes.len());
        let count = shapes(cx);
        right(cx, over);
        assert_eq!(canvas.read_with(cx, |c, _| (c.pointed().1, c.selected_ids())), (true, vec![rect.id]));
        let menu = bounds(cx, "d-context-menu".into()).expect("the menu of a right click");
        assert!(inside(menu));
        click(cx, "d-cm-duplicate".into());
        assert_eq!((shapes(cx), canvas.read_with(cx, |c, _| c.pointed().1)), (count + 1, false));
        // On an arrow: turn it around.
        let (link, mid) = canvas.read_with(cx, |c, _| {
            (c.diagram().links.last().unwrap().clone(), c.diagram().mid(c.diagram().links.last().unwrap().id).unwrap())
        });
        let on = canvas.read_with(cx, |c, _| c.spot(mid.0, mid.1));
        right(cx, on);
        click(cx, "d-cm-reverse".into());
        let turned = canvas.read_with(cx, |c, _| c.diagram().link(link.id).unwrap().clone());
        assert_eq!((turned.from, turned.to, turned.start, turned.end), (link.to, link.from, link.end, link.start));
        // On the empty canvas: a text, written at once, where the click was; Esc closes a menu.
        right(cx, far);
        assert!(bounds(cx, "d-cm-text".into()).is_some());
        cx.simulate_keystrokes("escape");
        assert!(!canvas.read_with(cx, |c, _| c.pointed().1));
        right(cx, far);
        click(cx, "d-cm-text".into());
        let text = canvas.read_with(cx, |c, _| c.diagram().shapes.last().unwrap().clone());
        assert_eq!(text.form, diagram::Form::Text);
        cx.simulate_keystrokes("escape");
        // The bar keeps clear of the handles of the shape it is over, so that an arrow can be drawn from it.
        click(cx, "d-tool-v".into());
        let on_rect = canvas.read_with(cx, |c, _| c.spot(rect.x + 10., rect.y + rect.h - 10.));
        cx.simulate_click(on_rect, gpui::Modifiers::none());
        cx.run_until_parked();
        let bar = bounds(cx, "d-selection-bar".into()).expect("the bar over the rectangle");
        for side in 0..4 {
            let handle = canvas.read_with(cx, |c, _| c.handle_spot(rect.id, side)).unwrap();
            assert!(!bar.contains(&handle), "the bar {bar:?} covers the handle of side {side} at {handle:?}");
        }
        // A click on a handle changes nothing, and is no step of undo.
        let handle = canvas.read_with(cx, |c, _| c.handle_spot(rect.id, 2)).unwrap();
        cx.simulate_mouse_move(on_rect, None, gpui::Modifiers::none());
        cx.simulate_mouse_move(handle, None, gpui::Modifiers::none());
        let (_, depth) = canvas.read_with(cx, |c, _| c.gesture());
        cx.simulate_click(handle, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(canvas.read_with(cx, |c, _| c.gesture()), (false, depth));
        // K opens and closes the menu of relationships, and opening one closes the other.
        cx.simulate_input("k");
        assert!(chrome_of(cx).1);
        cx.simulate_input("k");
        assert_eq!((chrome_of(cx).0, chrome_of(cx).1), (false, false));
        click(cx, "d-shapes".into());
        cx.simulate_input("k");
        assert_eq!((chrome_of(cx).0, chrome_of(cx).1), (false, true));
        // A click on the canvas closes the menus.
        cx.simulate_click(far, gpui::Modifiers::none());
        assert_eq!((chrome_of(cx).0, chrome_of(cx).1), (false, false));
        // With a menu open, the arrow keys are not for the selection.
        cx.simulate_click(on_rect, gpui::Modifiers::none());
        right(cx, on_rect);
        let x = canvas.read_with(cx, |c, _| c.diagram().shape(rect.id).unwrap().x);
        cx.simulate_keystrokes("right");
        assert_eq!(canvas.read_with(cx, |c, _| c.diagram().shape(rect.id).unwrap().x), x);
        cx.simulate_keystrokes("escape");
        // Fill and dashes agree on a mixed selection: on, unless all are on already.
        let fills = |cx: &mut gpui::VisualTestContext| {
            canvas.read_with(cx, |c, _| c.diagram().shapes.iter().map(|s| s.fill).collect::<Vec<_>>())
        };
        cx.simulate_keystrokes("secondary-a");
        click(cx, "d-fill".into());
        assert!(fills(cx).iter().all(|f| *f), "{:?}", fills(cx));
        cx.simulate_keystrokes("escape");
        cx.simulate_click(on_rect, gpui::Modifiers::none());
        click(cx, "d-fill".into());
        assert_eq!(fills(cx).iter().filter(|f| !**f).count(), 1);
        cx.simulate_keystrokes("secondary-a");
        click(cx, "d-fill".into());
        assert!(fills(cx).iter().all(|f| *f), "a mixed selection is all filled, not turned over: {:?}", fills(cx));
        // Let go over the dock, which hides the pointer from the canvas: the gesture ends there all the same.
        cx.simulate_keystrokes("escape");
        let dock = bounds(cx, "d-tool-v".into()).unwrap().center();
        let (from, to) = canvas.read_with(cx, |c, _| (c.spot(120., 250.), c.spot(240., 300.)));
        cx.simulate_input("r");
        cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(dock, MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(
            !canvas.read_with(cx, |c, _| c.gesture().0),
            "the drag is still on after the button was let go over the dock"
        );
        let last = canvas.read_with(cx, |c, _| c.diagram().shapes.last().unwrap().clone());
        assert_eq!((last.w, last.h), (120., 50.), "{last:?}");
        cx.simulate_keystrokes("escape");
        // The menus are walked with the keys: down, up and Enter pick the row the cursor is on.
        click(cx, "d-shapes".into());
        cx.simulate_keystrokes("down down enter");
        assert_eq!(canvas.read_with(cx, |c, _| c.tool()), canvas::Tool::Shape(diagram::Form::Ellipse));
        cx.simulate_keystrokes("escape");
        cx.simulate_input("k");
        cx.simulate_keystrokes("down enter");
        assert_eq!(canvas.read_with(cx, |c, _| c.tool()), canvas::Tool::Link(Relation::Navigable));
        cx.simulate_keystrokes("escape");
        cx.simulate_input("k");
        cx.simulate_keystrokes("up enter");
        assert_eq!(
            canvas.read_with(cx, |c, _| c.tool()),
            canvas::Tool::Link(Relation::Lost),
            "the cursor goes round: up from the first row is the last"
        );
        cx.simulate_keystrokes("escape");
        // In the menu of a right click: delete is the third row of a shape's.
        let count = shapes(cx);
        right(cx, on_rect);
        cx.simulate_keystrokes("down down enter");
        assert_eq!((shapes(cx), canvas.read_with(cx, |c, _| c.pointed().1)), (count - 1, false));
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(shapes(cx), count);
        // In the library, typing narrows it and the keys pick.
        cx.simulate_input("s");
        cx.simulate_input("interface");
        cx.simulate_keystrokes("enter");
        let first = match canvas.read_with(cx, |c, _| c.tool()) {
            canvas::Tool::Preset(i) => i,
            other => panic!("{other:?}"),
        };
        assert!(logic::library::presets()[first].name.to_lowercase().contains("interface"));
        cx.simulate_keystrokes("escape");
        cx.simulate_input("s");
        cx.simulate_input("interface");
        cx.simulate_keystrokes("down enter");
        let second = match canvas.read_with(cx, |c, _| c.tool()) {
            canvas::Tool::Preset(i) => i,
            other => panic!("{other:?}"),
        };
        let answers = logic::library::presets().iter().filter(|p| p.matches("interface")).count();
        assert!(answers < 2 || second != first, "down did not move to another row: {first} {second}");
        cx.simulate_keystrokes("escape");
        // 1 to 6 colour the selection.
        cx.simulate_click(on_rect, gpui::Modifiers::none());
        cx.simulate_input("3");
        assert_eq!(canvas.read_with(cx, |c, _| c.diagram().shape(rect.id).unwrap().color), 2);
        cx.simulate_input("1");
        assert_eq!(canvas.read_with(cx, |c, _| c.diagram().shape(rect.id).unwrap().color), 0);
        cx.simulate_keystrokes("escape");
        fs::remove_file(&chrome).unwrap();
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
    }
}
