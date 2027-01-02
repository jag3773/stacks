use super::*;
use store::vault::stem;

#[derive(Default)]
pub(super) struct Backlinks {
    pub(super) of: Option<PathBuf>,
    pub(super) rows: Vec<(PathBuf, String)>,
    pub(super) out: Vec<Outgoing>,
    pub(super) list: linked::LinkList,
    asked: Option<(PathBuf, u64)>,
    task: Option<Task<()>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Outgoing {
    pub(super) target: String,
    pub(super) to: Option<PathBuf>,
}

#[derive(Default)]
pub(super) struct Fronts {
    known: std::collections::HashMap<PathBuf, (SystemTime, Arc<str>)>,
    reading: bool,
    pub(super) state: u64,
}

impl Fronts {
    pub(super) fn of(&self, path: &Path) -> &str {
        self.known.get(path).map_or("", |(_, front)| front)
    }
}

const FOUND: usize = 16;

fn said(line: &str) -> String {
    if embed::parse(line).is_some() {
        return format!("{} · {}", tr("embedded", "incorporé"), line.trim());
    }
    let mut words = String::new();
    let mut at = 0;
    for link in logic::markdown::read(line).references {
        if let Some(shown) = link.shown.filter(|_| !link.embed && link.range.start >= at) {
            words += &line[at..link.range.start];
            words += shown;
            at = link.range.end;
        }
    }
    words += &line[at..];
    logic::sharing::plain_text(&words).trim_start_matches(['-', '*', '+', '>', ' ', '\t']).trim().to_string()
}

impl Shell {
    pub(super) fn load_backlinks(&mut self, cx: &mut Context<Self>) {
        let Some((index, of)) = self.indexing.index.clone().zip(self.nav.anchor().clone()) else { return };
        let asked = (of.clone(), self.indexing.state);
        if self.backlinks.asked.as_ref() == Some(&asked) {
            return;
        }
        self.backlinks.asked = Some(asked);
        self.backlinks.task = Some(cx.spawn(async move |this, cx| {
            let note = of.clone();
            let work = async move {
                let Some(note) = index.vault().relative(&note) else { return Default::default() };
                let (back, forth) = index.read(|index| (index.backlinks(&note), index.outgoing(&note)));
                let mut rows: Vec<(PathBuf, String)> = Vec::new();
                for link in back {
                    let from = index.vault().absolute(&link.from);
                    if rows.last().is_none_or(|(last, _)| *last != from) {
                        rows.push((from, said(&link.text)));
                    }
                }
                rows.sort_by_cached_key(|(path, _)| stem(path).to_lowercase());
                let mut out: Vec<Outgoing> = Vec::new();
                let mut known = std::collections::HashSet::new();
                for link in forth.into_iter().filter(|link| link.to.as_ref() != Some(&note)) {
                    let once = link.to.as_ref().map_or_else(|| link.target.to_lowercase(), |to| format!("/{to}"));
                    if known.insert(once) {
                        out.push(Outgoing { to: link.to.map(|to| index.vault().absolute(&to)), target: link.target });
                    }
                }
                (rows, out)
            };
            let (rows, out) = cx.background_executor().spawn(work).await;
            this.update(cx, |this, cx| {
                (this.backlinks.of, this.backlinks.rows, this.backlinks.out) = (Some(of), rows, out);
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn search_for_palette(&mut self, query: String, cx: &mut Context<Self>) {
        let Some((index, palette)) = self.indexing.index.clone().zip(self.palette.clone()) else { return };
        self.palette_search = Some(cx.spawn(async move |_, cx| {
            let words = query.clone();
            let work = async move {
                let found = index.read(|index| index.search(&words, FOUND));
                found.into_iter().map(|hit| (index.vault().absolute(&hit.path), hit.snippet)).collect()
            };
            let found = cx.background_executor().spawn(work).await;
            palette.update(cx, |palette, cx| palette.set_found(&query, found, cx));
        }));
    }

    pub(super) fn load_fronts(&mut self, cx: &mut Context<Self>) {
        let lists: Vec<PathBuf> =
            self.panes.iter().filter_map(|pane| pane.listing()).map(|l| l.of().to_path_buf()).collect();
        if lists.is_empty() {
            if !self.fronts.known.is_empty() {
                self.fronts.known.clear();
                self.fronts.state += 1;
            }
            return;
        }
        if self.fronts.reading {
            return;
        }
        let old = |note: &&Note| self.fronts.known.get(&note.path).is_none_or(|(read, _)| *read != note.mtime);
        let shown = |note: &&Note| lists.iter().any(|of| listing::lists(of, note));
        let wanted: Vec<(PathBuf, SystemTime)> =
            self.notes.iter().filter(old).filter(shown).map(|note| (note.path.clone(), note.mtime)).collect();
        if wanted.is_empty() {
            return;
        }
        self.fronts.reading = true;
        cx.spawn(async move |this, cx| {
            let work = async move {
                let read = |(path, mtime): (PathBuf, SystemTime)| {
                    let text = fs::read_to_string(&path).unwrap_or_default();
                    (path, (mtime, Arc::from(&text[..markdown::front_matter(&text)])))
                };
                wanted.into_iter().map(read).collect::<Vec<_>>()
            };
            let read = cx.background_executor().spawn(work).await;
            this.update(cx, |this, cx| {
                this.fronts.reading = false;
                this.fronts.known.extend(read);
                this.fronts.state += 1;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
