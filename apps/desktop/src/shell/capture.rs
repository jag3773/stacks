//! Quick capture: a one-line window (`stacks --capture`) and its system shortcut.

use super::*;
use platform::{config, shortcut};

/// The capture window (`stacks --capture`, to bind to a desktop shortcut): one input
/// line, nothing else. Enter appends it to the daily note and closes; Escape closes. The vault
/// is not read, the window is up as fast as the app.
// ponytail: if Stacks is open on the daily note, its vault watcher reloads it;
// a keystroke pending there is saved 400 ms later (well before anything is typed here).
// Talk to the open instance if that delay ever grew longer.
pub(super) struct Capture {
    pub(super) root: PathBuf,
    pub(super) theme: Theme,
    pub(super) field: Entity<Palette>,
}

impl Capture {
    pub(super) fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = Prefs::parse(&config::load(config::File::Settings));
        let theme = Theme::of(&prefs, window.appearance());
        let field = Self::ask(tr("Add to today's note", "Ajouter à la note du jour").into(), "", theme, window, cx);
        Self { root, theme, field }
    }

    /// The input field: the palette's, announcing `label` and starting from `text`.
    pub(super) fn ask(
        label: String,
        text: &str,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Palette> {
        let field = cx.new(|cx| Palette::prompt(label, text, theme, cx).at_top());
        cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            PaletteEvent::Submit(text) if !text.is_empty() => {
                match vault::capture_in(&this.root, &platform::obsidian::habits(&this.root).daily, today(), text) {
                    Ok(_) => window.remove_window(),
                    // Nothing is lost: the line stays, with the reason.
                    Err(e) => {
                        let label = logic::lang::colon(tr("Not saved", "Non enregistré"), logic::lang::io_reason(&e));
                        this.field = Self::ask(label, text, this.theme, window, cx);
                        cx.notify();
                    }
                }
            }
            PaletteEvent::Submit(_) | PaletteEvent::Dismiss => window.remove_window(),
            _ => {}
        })
        .detach();
        window.focus(&field.focus_handle(cx), cx);
        field
    }
}

impl Render for Capture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().font_family(self.theme.sans).text_color(self.theme.text).child(self.field.clone())
    }
}

impl Shell {
    /// Binds capture to a desktop shortcut, and says which. Where Stacks cannot set it
    /// itself, the command to bind is copied: all that is left is to paste it.
    pub(super) fn capture_shortcut(&mut self, cx: &mut Context<Self>) {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async move { shortcut::capture_shortcut(&exe) }).await;
            this.update(cx, |this, cx| {
                let (tone, told) = told(&made);
                if let shortcut::Shortcut::Manual(command) = made {
                    cx.write_to_clipboard(ClipboardItem::new_string(command));
                }
                this.say(tone, told, cx);
            })
            .ok();
        })
        .detach();
    }
}

/// What the person is told of the shortcut asked for: done, or what is left to do, where it can be done.
fn told(made: &shortcut::Shortcut) -> (Tone, String) {
    match made {
        shortcut::Shortcut::Bound(keys) => (
            Tone::Done,
            logic::lang::colon(tr("Quick capture, from anywhere", "Capture rapide, depuis n'importe où"), keys),
        ),
        shortcut::Shortcut::Unbound(keys) => (
            Tone::Info,
            format!(
                "{keys} {}",
                tr(
                    "is taken: choose the keys of “Stacks: capture” in Settings › Keyboard",
                    "est pris : choisir les touches de « Stacks : capture » dans Réglages › Clavier"
                )
            ),
        ),
        // The settings of macOS give keys to menus and to its own services, not to a command: Shortcuts does.
        shortcut::Shortcut::Manual(_) if cfg!(target_os = "macos") => (
            Tone::Info,
            tr(
                "Command copied. In the Shortcuts app, make a shortcut with the action Run Shell Script, paste the command there, then give the shortcut its keys",
                "Commande copiée. Dans l'app Raccourcis, créer un raccourci avec l'action Exécuter un script Shell, y coller la commande, puis lui donner des touches",
            )
            .to_string(),
        ),
        shortcut::Shortcut::Manual(_) => (
            Tone::Info,
            tr(
                "Capture command copied: paste it into a new shortcut of your system settings",
                "Commande de capture copiée : la coller dans un nouveau raccourci des réglages du système",
            )
            .to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step left to the person is not said as a thing done, and on a Mac it is one that macOS allows.
    #[test]
    fn what_is_left_to_do_is_said_where_it_can_be_done() {
        assert_eq!(told(&shortcut::Shortcut::Bound("Super+N".into())).0, Tone::Done);
        assert_eq!(told(&shortcut::Shortcut::Unbound("Super+N".into())).0, Tone::Info);
        let (tone, text) = told(&shortcut::Shortcut::Manual("stacks --capture".into()));
        assert_eq!(tone, Tone::Info);
        assert_eq!(text.contains("Raccourcis"), cfg!(target_os = "macos"), "{text}");
        assert_eq!(text.contains("réglages du système"), !cfg!(target_os = "macos"), "{text}");
    }
}
