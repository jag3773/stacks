//! The preview of a link: the first lines of the note it leads to, in a card under it, when the pointer rests on the
//! link or when the command asks for it. The index finds the note and the file is read off the UI thread.

use gpui::{Anchor as Corner, anchored, deferred};

use super::*;
use crate::views::editor::{Aimed, Glimpse};
use store::vault::stem;

/// How long the pointer rests on a link before the card shows, and is away before it goes.
const REST: Duration = Duration::from_millis(350);
const AWAY: Duration = Duration::from_millis(250);
/// The card, at scale 1: the width of its text, and the most it shows of it.
const WIDTH: f32 = 380.;
const HEIGHT: f32 = 240.;
/// What is read of the note.
const LINES: usize = 12;
const BYTES: usize = 2_000;

/// The card shown.
pub(super) struct Card {
    aimed: Aimed,
    /// The note, and its first lines; no note when nothing answers the link.
    pub(super) path: Option<PathBuf>,
    pub(super) title: String,
    pub(super) text: Option<Entity<Editor>>,
    /// The pointer opened it, and takes it away by leaving.
    pointed: bool,
}

#[derive(Default)]
pub(super) struct Glance {
    pub(super) card: Option<Card>,
    /// The link the pointer waits on.
    waits: Option<Bounds<Pixels>>,
    opens: Option<Task<()>>,
    closes: Option<Task<()>>,
    /// The pointer is on the card.
    pub(super) over: bool,
}

/// What was found of a link: the note and the text to show.
type Found = Option<(PathBuf, Option<String>)>;

impl Shell {
    /// The pointer came onto a link of the note, or left it.
    pub(super) fn aim_glance(&mut self, aimed: Option<Aimed>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(aimed) = aimed else { return self.leave_glance(cx) };
        if self.glance.card.as_ref().is_some_and(|card| card.aimed == aimed) {
            self.glance.closes = None;
            return;
        }
        self.glance.waits = Some(aimed.at);
        self.load_glance(aimed, REST, window, cx);
    }

    /// The pointer moved in the window, off the card: away from the link, the card goes.
    pub(super) fn move_glance(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let link = self.glance.waits.or(self.glance.card.as_ref().filter(|card| card.pointed).map(|c| c.aimed.at));
        if link.is_some_and(|link| !link.dilate(px(3.)).contains(&at)) {
            self.leave_glance(cx);
        }
    }

    fn leave_glance(&mut self, cx: &mut Context<Self>) {
        if self.glance.waits.take().is_some() {
            self.glance.opens = None;
        }
        if self.glance.closes.is_some() || self.glance.card.as_ref().is_none_or(|card| !card.pointed) {
            return;
        }
        self.glance.closes = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AWAY).await;
            this.update(cx, |this, cx| {
                this.glance.closes = None;
                if !this.glance.over {
                    this.close_glance(cx);
                }
            })
            .ok();
        }));
    }

    pub(super) fn close_glance(&mut self, cx: &mut Context<Self>) {
        if self.glance.card.is_some() || self.glance.opens.is_some() {
            self.glance = Glance::default();
            cx.notify();
        }
    }

    /// The command: previews the link the cursor is on, or closes the preview.
    pub(super) fn preview_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.glance.card.is_some() {
            return self.close_glance(cx);
        }
        let shown = self.pane().shows_note() && !self.board_shown(cx);
        match self.pane().editor.read(cx).link_here().filter(|_| shown) {
            Some(aimed) => self.load_glance(aimed, Duration::ZERO, window, cx),
            None => {
                let what =
                    tr("Put the cursor on a link to preview it", "Placez le curseur sur un lien pour l'afficher");
                self.say(Tone::Info, what, cx);
            }
        }
    }

    fn load_glance(&mut self, aimed: Aimed, after: Duration, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(index), Some(root)) = (self.indexing.index.clone(), self.vault.clone()) else { return };
        let (name, from) = (aimed.target.clone(), self.pane().path.clone().unwrap_or_else(|| root.join("x.md")));
        let title = name.split('#').next().and_then(|name| name.rsplit('/').next()).unwrap_or_default().to_string();
        self.glance.opens = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(after).await;
            let found = cx.background_executor().spawn(async move { find(&index, &name, &from) }).await;
            this.update(cx, |this, cx| this.show_glance(aimed, title, found, after > Duration::ZERO, cx)).ok();
        }));
    }

    fn show_glance(&mut self, aimed: Aimed, title: String, found: Found, pointed: bool, cx: &mut Context<Self>) {
        let (path, text) = found.unzip();
        // A picture or an attachment has no first lines, and is not waited for.
        if pointed && matches!(text, Some(None)) {
            return;
        }
        let title = path.as_deref().map_or(title, stem);
        let host = self.pane().editor.clone();
        let text = text.flatten().zip(path.as_ref()).map(|(text, path)| {
            let dirs = path.parent().into_iter().map(Path::to_path_buf).chain(self.vault.clone()).collect();
            // Made from the note under it: the same theme, the same vault.
            host.update(cx, |host, cx| host.glimpse(text, dirs, cx))
        });
        self.glance = Glance { card: Some(Card { aimed, path, title, text, pointed }), ..Glance::default() };
        cx.notify();
    }

    pub(super) fn render_glance(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let card = self.glance.card.as_ref()?;
        let t = self.theme;
        let (link, gap) = (card.aimed.at, px(4.));
        let room = window.viewport_size().height - link.bottom();
        let below = room > t.px(HEIGHT + 88.) || room > link.top();
        let (corner, at) = match below {
            true => (Corner::TopLeft, link.bottom_left() + point(px(0.), gap)),
            false => (Corner::BottomLeft, link.origin - point(px(0.), gap)),
        };
        let said = match (&card.path, &card.text) {
            (None, _) => Some(missing::not_there(&card.title)),
            (_, None) => Some(tr("Nothing to preview", "Aucun aperçu")),
            _ => None,
        };
        // The gesture that follows a link is not one to guess. A missing file has nothing to open.
        let does = match &card.path {
            Some(_) => Some(tr("on the link opens it", "sur le lien l'ouvre")),
            None if self.wiki_dir(&card.title).is_some() => Some(tr("on the link opens it", "sur le lien l'ouvre")),
            None if logic::files::is_file_shown(Path::new(&card.title)) => None,
            None => Some(tr("on the link creates it", "sur le lien la crée")),
        };
        let how = does.map(|does| format!("{MOD}+{} {does}", tr("click", "clic")));
        let path = card.path.clone();
        let sheet = crate::ui::widgets::floating(t)
            .id("glance")
            .debug_selector(|| "glance".into())
            .occlude()
            .w(t.px(WIDTH + 32.))
            .px(t.px(16.))
            .py(t.px(12.))
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(t.px(6.))
            .cursor_pointer()
            .on_hover(cx.listener(|this, over, _, cx| {
                this.glance.over = *over;
                if !*over {
                    this.leave_glance(cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_glance(cx);
                if let Some(path) = &path {
                    this.open(path, window, cx);
                }
            }))
            .child(div().text_size(t.font_small()).text_color(t.soft).truncate().child(card.title.clone()))
            .children(said.map(|said| div().text_size(t.font_body()).child(said)))
            .children(card.text.clone().map(|editor| Glimpse { editor, width: t.px(WIDTH), height: t.px(HEIGHT) }))
            .children(how.map(|how| {
                div()
                    .debug_selector(|| "glance-how".into())
                    .text_size(t.font_small())
                    .text_color(t.soft)
                    .truncate()
                    .child(how)
            }));
        Some(deferred(anchored().position(at).anchor(corner).snap_to_window_with_margin(px(8.)).child(sheet)))
    }
}

/// The note `name` leads to from the note `from`, and the first lines of what it points at.
fn find(index: &::host::VaultIndex, name: &str, from: &Path) -> Found {
    let from = index.vault().relative(from)?;
    let to = index.read(|index| index.resolve(name, &from))?;
    let path = index.vault().absolute(&to);
    if !to.is_note() {
        return Some((path, None));
    }
    let anchor = embed::link_target(name).map_or(embed::Anchor::Whole, |target| target.anchor);
    let text = index.vault().read_text(&to).ok()?;
    let text = embed::excerpt(&text, &anchor, LINES, BYTES)
        // The heading is gone: the note itself.
        .or_else(|| embed::excerpt(&text, &embed::Anchor::Whole, LINES, BYTES));
    Some((path, text))
}
