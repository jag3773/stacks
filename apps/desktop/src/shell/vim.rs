use super::*;
use crate::views::editor::VimKeys;
use logic::vim::{Vimrc, parse_vimrc};
use std::rc::Rc;

const VIMRC: &str = ".obsidian.vimrc";
const TOLD: usize = 5;

#[derive(Default)]
pub(super) struct Vim {
    keys: Rc<VimKeys>,
    warnings: Vec<String>,
    reading: Option<Task<()>>,
}

impl Shell {
    pub(super) fn vim_on(&self) -> bool {
        self.prefs.vim == "on"
    }

    pub(super) fn give_vim(&mut self, cx: &mut Context<Self>) {
        let keys = self.vim_on().then(|| self.vim.keys.clone());
        self.pane().editor.update(cx, |editor, cx| editor.set_vim(keys, cx));
    }

    pub(super) fn toggle_vim(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_prefs(|p| p.vim = if p.vim == "on" { "off" } else { "on" }.into(), window, cx);
        self.say_vimrc(cx);
    }

    pub(super) fn load_vimrc(&mut self, root: &Path, cx: &mut Context<Self>) {
        let path = root.join(VIMRC);
        self.vim.warnings.clear();
        self.vim.keys.configure(&Vimrc::default());
        self.vim.reading = Some(cx.spawn(async move |this, cx| {
            let read = cx.background_executor().spawn(async move {
                match fs::read(&path) {
                    Ok(bytes) => parse_vimrc(&String::from_utf8_lossy(&bytes)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vimrc::default(),
                    Err(e) => Vimrc { warnings: vec![e.to_string()], ..Vimrc::default() },
                }
            });
            let rc = read.await;
            this.update(cx, |this, cx| {
                this.vim.keys.configure(&rc);
                this.vim.warnings = rc.warnings;
                this.say_vimrc(cx);
            })
            .ok();
        }));
    }

    fn say_vimrc(&mut self, cx: &mut Context<Self>) {
        if !self.vim_on() || self.vim.warnings.is_empty() {
            return;
        }
        let warnings = std::mem::take(&mut self.vim.warnings);
        let more = warnings.len().saturating_sub(TOLD);
        let mut said =
            vec![format!("{VIMRC}{}", tr(": some lines were left out", " : des lignes ont été laissées de côté"))];
        said.extend(warnings.into_iter().take(TOLD));
        if more > 0 {
            said.push(format!("+ {more}"));
        }
        self.say(Tone::Failed, said.join("\n"), cx);
    }

    pub(super) fn run_ex(&mut self, save: bool, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        if save && !self.flush_one(cx) {
            return;
        }
        if close {
            self.close_tabs(&[self.active], None, window, cx);
        }
    }
}
