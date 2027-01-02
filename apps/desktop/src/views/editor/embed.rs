use std::time::{Instant, SystemTime};

use super::*;
use logic::embed::{self, Anchor, Target};

const BAR: Pixels = px(3.);
const PAD: Pixels = px(12.);
const HEAD: Pixels = px(24.);
const FOOT: Pixels = px(8.);
const GAP: Pixels = px(4.);
const DEPTH: usize = 3;
const LOOK: Duration = Duration::from_millis(500);

pub(super) struct EmbedRow {
    pub(super) target: Target,
    pub(super) child: Option<Entity<Editor>>,
    pub(super) message: Option<String>,
    pub(super) inner: Pixels,
    key: Option<(PathBuf, Anchor)>,
}

impl EmbedRow {
    pub(super) fn height(&self) -> Pixels {
        GAP + HEAD + self.inner + FOOT
    }
}

type Read = (Instant, Option<(SystemTime, u64)>, Rc<str>);

#[derive(Default)]
pub(super) struct Embeds {
    pub(super) trail: Vec<String>,
    texts: HashMap<PathBuf, Read>,
    slots: HashMap<(PathBuf, Anchor), Slot>,
    stale: bool,
    pub(super) recheck: bool,
}

struct Slot {
    child: Entity<Editor>,
    text: Rc<str>,
    seen: u64,
}

impl Embeds {
    fn text(&mut self, path: &Path) -> Option<Rc<str>> {
        let now = Instant::now();
        if let Some((looked, _, text)) = self.texts.get(path)
            && now.duration_since(*looked) < LOOK
        {
            return Some(text.clone());
        }
        self.look(path, now)
    }

    fn look(&mut self, path: &Path, now: Instant) -> Option<Rc<str>> {
        let stamp = fs::metadata(path).and_then(|m| Ok((m.modified()?, m.len()))).ok();
        if let Some((looked, known, text)) = self.texts.get_mut(path)
            && *known == stamp
        {
            *looked = now;
            return Some(text.clone());
        }
        let text: Rc<str> = fs::read_to_string(path).ok()?.into();
        if self.texts.len() > 64 {
            self.texts.clear();
        }
        self.stale |= self.texts.insert(path.to_path_buf(), (now, stamp, text.clone())).is_some();
        Some(text)
    }

    pub(super) fn poll(&mut self) -> bool {
        let (now, force) = (Instant::now(), std::mem::take(&mut self.recheck));
        let due: Vec<PathBuf> = self
            .texts
            .iter()
            .filter(|(_, (looked, ..))| force || now.duration_since(*looked) >= LOOK)
            .map(|(p, _)| p.clone())
            .collect();
        for path in due {
            self.look(&path, now);
        }
        std::mem::take(&mut self.stale)
    }

    fn path_of(host: &Editor, name: &str) -> Option<PathBuf> {
        host.vault.sources.get(&name.to_lowercase()).cloned()
    }

    fn section(&mut self, target: &Target, host: &Editor) -> Result<(PathBuf, Rc<str>), String> {
        let path =
            Self::path_of(host, &target.note).ok_or_else(|| tr("note not found", "note introuvable").to_string())?;
        let text = self.text(&path).ok_or_else(|| tr("note not found", "note introuvable").to_string())?;
        let shown = embed::section(&text, &target.anchor).ok_or_else(|| match &target.anchor {
            Anchor::Block(_) => tr("block not found", "bloc introuvable").to_string(),
            _ => tr("heading not found", "titre introuvable").to_string(),
        })?;
        Ok((path, shown.into()))
    }

    pub(super) fn row(
        &mut self,
        target: &Target,
        width: Pixels,
        host: &Editor,
        frame: u64,
        window: &mut Window,
        cx: &mut App,
    ) -> EmbedRow {
        let message = |why: String| EmbedRow {
            target: target.clone(),
            child: None,
            message: Some(why),
            inner: px(0.),
            key: None,
        };
        let name = target.note.to_lowercase();
        if self.trail.contains(&name) {
            return message(tr("circular embed", "incorporation circulaire").to_string());
        }
        if self.trail.len() > DEPTH {
            return message(tr("embedded too deep", "incorporation trop profonde").to_string());
        }
        let (path, text) = match self.section(target, host) {
            Ok(found) => found,
            Err(why) => return message(why),
        };
        let key = (path.clone(), target.anchor.clone());
        let slot = match self.slots.remove(&key) {
            Some(slot) => slot,
            None => {
                let (theme, trail, vault) =
                    (host.theme, self.trail.iter().cloned().chain([name]).collect::<Vec<_>>(), host.vault.clone());
                let child = cx.new(|cx| {
                    let mut child = Editor::new(theme, cx);
                    child.readonly = true;
                    child.embeds.trail = trail;
                    child.vault = vault;
                    child
                });
                Slot { child, text: "".into(), seen: 0 }
            }
        };
        let (dirs, vault, theme) = (
            vec![path.parent().map(Path::to_path_buf), host.dirs.last().cloned()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
            host.vault.clone(),
            host.theme,
        );
        let mut slot = slot;
        let inner = slot.child.update(cx, |child, cx| {
            if slot.text != text || child.dirs != dirs || !Rc::ptr_eq(&child.vault, &vault) || child.theme != theme {
                child.theme = theme;
                child.vault = vault;
                child.dirs = dirs;
                child.load(text.to_string(), 0, cx);
                slot.text = text.clone();
            }
            child.fit(width - BAR - PAD * 2., window, cx)
        });
        slot.seen = frame;
        let child = slot.child.clone();
        self.slots.insert(key.clone(), slot);
        EmbedRow { target: target.clone(), child: Some(child), message: None, inner, key: Some(key) }
    }

    pub(super) fn sweep(&mut self, rows: &[Row], frame: u64) {
        let kept: Vec<&(PathBuf, Anchor)> = rows.iter().filter_map(|r| r.embed.as_ref()?.key.as_ref()).collect();
        self.slots.retain(|key, slot| slot.seen == frame || kept.contains(&key));
    }

    fn has_slots(&self) -> bool {
        !self.slots.is_empty()
    }

    pub(super) fn loading(&self, cx: &App) -> bool {
        self.slots.values().any(|slot| slot.child.read(cx).loading)
    }
}

impl Editor {
    pub fn set_trail(&mut self, me: Option<String>) {
        self.embeds.trail = me.into_iter().map(|m| m.to_lowercase()).collect();
        self.epoch += 1;
        self.laid_out = None;
    }

    pub fn refresh_embeds(&mut self, cx: &mut Context<Self>) {
        if self.embeds.has_slots() {
            self.embeds.recheck = true;
            cx.notify();
        }
    }

    pub(super) fn fit(&mut self, width: Pixels, window: &mut Window, cx: &mut App) -> Pixels {
        let bounds = Bounds::new(point(px(0.), px(0.)), size(width + SIDE * 2., px(10_000.)));
        let key = LayoutKey {
            version: self.version,
            width: f32::from(bounds.size.width).to_bits(),
            size: self.theme.size.to_bits(),
            cursor: 0,
            marked: None,
            front: Default::default(),
        };
        if self.laid_out.as_ref() != Some(&key) {
            self.laid_out = None;
            self.relayout(bounds, window, cx);
            self.laid_out = (!self.loading).then_some(key);
        }
        self.total_y
    }

    pub(super) fn paint_embed(&self, row: &Row, embed: &EmbedRow, window: &mut Window, cx: &mut App) {
        let t = self.theme;
        let top = self.origin.y + row.y + row.height - embed.height() + GAP;
        let area = Bounds::new(point(self.origin.x, top), size(self.width, embed.height() - GAP));
        if area.bottom() < self.viewport.top() || area.top() > self.viewport.bottom() {
            return;
        }
        window.paint_quad(fill(area, t.code_bg.opacity(0.5)).corner_radii(px(4.)));
        window.paint_quad(fill(Bounds::new(area.origin, size(BAR, area.size.height)), t.accent));
        let label = embed.target.label();
        let run = |color| TextRun {
            len: label.len(),
            font: font(t.sans),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let hot = self.embed_label(row, embed).is_some_and(|b| b.contains(&self.pointer));
        let text = window.text_system().shape_line(
            SharedString::from(label.clone()),
            px(12.),
            &[run(if hot { t.accent } else { t.soft })],
            None,
        );
        text.paint(
            point(area.right() - PAD - text.width, area.top() + px(4.)),
            px(16.),
            TextAlign::Left,
            None,
            window,
            cx,
        )
        .ok();
        if let Some(why) = &embed.message {
            let run = TextRun {
                len: why.len(),
                font: font(t.sans),
                color: t.soft,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(SharedString::from(why.clone()), px(13.), &[run], None);
            line.paint(point(area.left() + BAR + PAD, area.top() + px(3.)), px(18.), TextAlign::Left, None, window, cx)
                .ok();
            return;
        }
        let Some(child) = &embed.child else { return };
        let inner = point(area.left() + BAR + PAD, area.top() + HEAD);
        let clip = Bounds::new(inner, size(self.width - BAR - PAD * 2., embed.inner)).intersect(&self.viewport);
        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
            child.update(cx, |child, cx| {
                child.place_embedded(inner, clip, window);
                child.paint(false, window, cx);
            });
        });
    }

    pub(super) fn embed_label(&self, row: &Row, embed: &EmbedRow) -> Option<Bounds<Pixels>> {
        let top = self.origin.y + row.y + row.height - embed.height() + GAP;
        let width = px(7.) * embed.target.label().chars().count() as f32 + PAD;
        Some(Bounds::new(point(self.origin.x + self.width - width - PAD, top), size(width + PAD, HEAD)))
    }

    pub(super) fn embed_at(&self, at: Point<Pixels>) -> Option<(&Row, &EmbedRow, bool)> {
        self.rows.iter().find_map(|row| {
            let embed = row.embed.as_ref()?;
            let top = self.origin.y + row.y + row.height - embed.height() + GAP;
            let area = Bounds::new(point(self.origin.x, top), size(self.width, embed.height() - GAP));
            area.contains(&at).then(|| (row, &**embed, self.embed_label(row, embed).is_some_and(|b| b.contains(&at))))
        })
    }

    pub(super) fn embed_target_at(&self, at: usize) -> Option<Target> {
        let line = self.line_range(self.clamp(at));
        (!self.in_code(line.start)).then(|| embed::parse(&self.content[line])).flatten()
    }

    pub(super) fn open_embed(&mut self, target: Target, aside: bool, cx: &mut Context<Self>) {
        cx.emit(EditorEvent::OpenAt(target, aside));
    }

    pub(super) fn open_embed_here(&mut self, cx: &mut Context<Self>) {
        if let Some(target) = self.embed_target_at(self.cursor()) {
            self.open_embed(target, false, cx);
        }
    }

    #[cfg(test)]
    pub fn embeds_shown(&self) -> Vec<(String, Option<String>, f32)> {
        self.rows
            .iter()
            .filter_map(|r| r.embed.as_ref())
            .map(|e| (e.target.written(), e.message.clone(), f32::from(e.inner)))
            .collect()
    }

    #[cfg(test)]
    pub fn embed_points(&self) -> Vec<(Point<Pixels>, Point<Pixels>)> {
        self.rows
            .iter()
            .filter_map(|row| {
                let embed = row.embed.as_ref()?;
                let top = self.origin.y + row.y + row.height - embed.height() + GAP;
                let body = Bounds::new(point(self.origin.x, top), size(self.width, embed.height() - GAP)).center();
                Some((body, self.embed_label(row, embed)?.center()))
            })
            .collect()
    }

    #[cfg(test)]
    pub fn first_child(&self, _: &App) -> Option<Entity<Editor>> {
        self.rows.iter().find_map(|r| r.embed.as_ref())?.child.clone()
    }

    #[cfg(test)]
    pub fn first_section(&self, cx: &App) -> Option<String> {
        let child = self.rows.iter().find_map(|r| r.embed.as_ref())?.child.as_ref()?;
        Some(child.read(cx).text().to_string())
    }
}
