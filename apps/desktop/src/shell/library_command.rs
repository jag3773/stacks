use super::*;

const KEPT: usize = 50;

fn line(command: &str) -> String {
    command.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn is_allowed(command: &str) -> bool {
    config::load(config::File::Commands).lines().any(|known| known == line(command))
}

impl Shell {
    pub(super) fn allow_command(&mut self, command: &str, cx: &mut Context<Self>) {
        if !command.trim().is_empty() && !is_allowed(command) {
            let known = config::load(config::File::Commands);
            let new = line(command);
            let kept: Vec<&str> = std::iter::once(new.as_str()).chain(known.lines()).take(KEPT).collect();
            self.keep(config::File::Commands, &format!("{}\n", kept.join("\n")), cx);
        }
        self.library.auto.wake();
    }

    pub(super) fn with_command(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let command = shelf.library.settings().pre_extraction_command.trim().to_string();
        if command.is_empty() || is_allowed(&command) {
            return act(self, window, cx);
        }
        let lines = [
            tr(
                "The settings of this vault run this command on a PDF before its highlights are read:",
                "Les réglages de ce coffre lancent cette commande sur un PDF avant d'en lire les surlignages :",
            ),
            &command,
            tr(
                "Allow it only if you know what it does: it can do anything you can on this computer. You are asked once.",
                "Ne l'autorisez que si vous savez ce qu'elle fait : elle peut tout ce que vous pouvez sur cet ordinateur. La question n'est posée qu'une fois.",
            ),
        ];
        let title = tr("Run this vault's command?", "Lancer la commande de ce coffre ?");
        let allow = {
            let command = command.clone();
            move |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                this.close_dialog(window, cx);
                this.allow_command(&command, cx);
                act(this, window, cx);
            }
        };
        self.risky_question(title, &lines, allow, window, cx);
    }
}
