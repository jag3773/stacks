//! One view of a base, read once and run as often as the vault changes.

use std::cmp::Ordering;

use logic::{
    base::{
        BaseConfig, BaseFilter, BaseSort, BaseView, Expr, MainFile, Operand, RowFacts, SortKey, base_folder, compile,
        unsupported,
    },
    front::PropertyValue,
    path::VaultPath,
};
use store::{
    Index,
    index::{Asked, Facts},
};

use crate::{Column, Group, Row, RowSet, Unsupported, columns::Source};

/// A value the rows are ordered by, its place in `Facts::values`, and whether it goes down.
type Key = (Source, Option<usize>, bool);

pub struct View {
    filter: Expr,
    asked: Asked,
    /// Each with the place of its property in `Facts::values`.
    columns: Vec<(Column, Option<usize>)>,
    group: Option<Key>,
    sort: Vec<Key>,
    limit: Option<usize>,
    /// The files to find, each with the places of its properties and the place it is put in.
    files: Vec<(MainFile, Vec<usize>, usize)>,
    unsupported: Vec<Unsupported>,
}

/// A note as the filters question it.
struct Asking<'a> {
    keys: &'a [String],
    note: &'a Facts,
}

impl RowFacts for Asking<'_> {
    fn property(&self, name: &str) -> Option<PropertyValue> {
        self.note.values[self.keys.iter().position(|key| key == name)?].clone()
    }

    fn path(&self) -> &VaultPath {
        &self.note.path
    }

    fn tags(&self) -> Vec<String> {
        self.note.tags.clone()
    }
}

impl View {
    /// The view number `which` of the base; one that does not exist lists every note the base keeps, by name.
    /// `sort` takes the place of the view's own.
    pub fn new(base: &BaseConfig, which: usize, sort: Option<&[BaseSort]>) -> View {
        let none = BaseView::default();
        let view = base.views.get(which).unwrap_or(&none);
        let filters = BaseFilter::And(base.filters.iter().chain(&view.filters).cloned().collect());
        let mut this = View {
            filter: compile(&filters),
            asked: Asked::default(),
            columns: Vec::new(),
            group: None,
            sort: Vec::new(),
            limit: view.limit,
            files: Vec::new(),
            unsupported: unsupported(&filters).into_iter().map(Unsupported::Filter).collect(),
        };
        // The batch view of the Stacks plugin is a table: any list has its actions here.
        if !matches!(view.kind.as_str(), "" | "table" | "stacks-batch") {
            this.unsupported.push(Unsupported::Kind(view.kind.clone()));
        }
        this.need(&this.filter.clone());
        let name = ["file.name".to_string()];
        for id in if view.order.is_empty() { &name[..] } else { &view.order } {
            let column = Column::new(base, id);
            let at = this.read(&column.source, id);
            this.columns.push((column, at));
        }
        let mut key = |by: &BaseSort| {
            let source = Source::of(base, &by.property);
            let at = this.read(&source, &by.property);
            (source, at, by.descending)
        };
        let group = view.group_by.as_ref().map(&mut key);
        let sort = sort.unwrap_or(&view.sort).iter().map(&mut key).collect();
        (this.group, this.sort) = (group, sort);
        this.asked.folder =
            base_folder(&BaseConfig { filters: Some(filters), ..Default::default() }).unwrap_or_default();
        this
    }

    /// Notes that the source is wanted, and gives the place of its property; names it when it is not known.
    fn read(&mut self, source: &Source, id: &str) -> Option<usize> {
        match source {
            Source::Unknown(formula) => {
                let what = Unsupported::Value { id: id.to_string(), formula: formula.clone() };
                if !self.unsupported.contains(&what) {
                    self.unsupported.push(what);
                }
            }
            Source::Tags => self.asked.tags = true,
            Source::File(file) => {
                // A place of its own, that no property fills: no name holds this character.
                let put = self.place(&format!("\0{id}"));
                if !self.files.iter().any(|(.., known)| *known == put) {
                    let read = file.properties.iter().map(|name| self.place(name)).collect();
                    self.files.push((file.clone(), read, put));
                }
                return Some(put);
            }
            _ => {}
        }
        source.key().map(|name| self.place(name))
    }

    fn place(&mut self, name: &str) -> usize {
        let keys = &mut self.asked.keys;
        keys.iter().position(|key| key == name).unwrap_or_else(|| {
            keys.push(name.to_string());
            keys.len() - 1
        })
    }

    /// What the filter reads.
    fn need(&mut self, filter: &Expr) {
        match filter {
            Expr::HasTag(_) => self.asked.tags = true,
            Expr::HasProperty(name) | Expr::IsEmpty(name) | Expr::Contains { property: name, .. } => {
                _ = self.place(name)
            }
            Expr::Compare { left: Operand::Property(name), .. } => _ = self.place(name),
            Expr::Not(inner) => self.need(inner),
            Expr::And(list) | Expr::Or(list) => list.iter().for_each(|expr| self.need(expr)),
            Expr::Compare { left: Operand::Extension, .. } | Expr::InFolder(_) | Expr::Unsupported(_) => {}
        }
    }

    /// The rows, as the index is now.
    pub fn rows(&self, index: &Index) -> RowSet {
        let mut notes = index.facts(&self.asked);
        notes.retain(|note| self.filter.keeps(&Asking { keys: &self.asked.keys, note }));
        if !self.files.is_empty() {
            let resolve = index.resolver();
            notes.iter_mut().for_each(|note| self.find_files(&resolve, note));
        }
        let kept = notes.iter().enumerate();
        let made = |note: &Facts, (source, at, _): &Key| SortKey::of(Some(&source.sorted(note, *at)));
        let mut found: Vec<Found> = kept
            .map(|(at, note)| Found {
                at,
                // Two values that read the same are still two groups: `Read` is not `read`.
                group: self.group.as_ref().map(|key| (made(note, key), key.0.value(note, key.1).text())),
                sort: self.sort.iter().map(|key| made(note, key)).collect(),
                name: SortKey::of(Some(&note.path.stem().into())),
            })
            .collect();
        found.sort_by(|a, b| self.order(a, b).then_with(|| notes[a.at].path.cmp(&notes[b.at].path)));
        let total = found.len();
        found.truncate(self.limit.unwrap_or(total));
        let mut groups: Vec<Group> = Vec::new();
        if let Some((source, at, _)) = &self.group {
            for (i, row) in found.iter().enumerate() {
                match groups.last_mut() {
                    Some(last) if row.group.as_ref().map(|(_, text)| text) == Some(&last.value.text()) => {
                        last.rows.end = i + 1;
                    }
                    _ => groups.push(Group { value: source.value(&notes[row.at], *at), rows: i..i + 1 }),
                }
            }
        }
        // A value one column shows is moved there: to copy those of a big vault takes longer than to sort it.
        let alone = |at: &Option<usize>| self.columns.iter().filter(|(_, other)| other == at).count() == 1;
        let moved: Vec<Option<usize>> =
            self.columns.iter().map(|(column, at)| at.filter(|_| column.property().is_some() && alone(at))).collect();
        let mut row = |found: &Found| {
            let note = &mut notes[found.at];
            let cell = |((column, at), moved): (&(Column, Option<usize>), &Option<usize>)| match moved {
                Some(at) => note.values[*at].take().unwrap_or(PropertyValue::Null),
                None => column.source.value(note, *at),
            };
            let cells = self.columns.iter().zip(&moved).map(cell).collect();
            Row { path: std::mem::take(&mut note.path), cells }
        };
        RowSet {
            columns: self.columns.iter().map(|(column, _)| column.clone()).collect(),
            rows: found.iter().map(&mut row).collect(),
            groups,
            total,
            unsupported: self.unsupported.clone(),
        }
    }

    /// Puts in its place a link to each file the view shows.
    fn find_files(&self, resolve: &impl Fn(&str, &VaultPath) -> Option<VaultPath>, note: &mut Facts) {
        for (file, read, put) in &self.files {
            let mut links = Vec::new();
            for value in read.iter().filter_map(|at| note.values[*at].as_ref()) {
                match value {
                    PropertyValue::List(items) => links.extend(items.iter().cloned()),
                    other => links.push(other.text()),
                }
            }
            links.retain(|link| !link.trim().is_empty());
            let format = |path: &VaultPath| path.extension().to_string();
            let found = file.choose(&links, |link| resolve(link, &note.path), format);
            note.values[*put] =
                found.map(|path| format!("[[{}|{}]]", path.as_str(), path.extension().to_uppercase()).into());
        }
    }

    /// By group, then by the sorts of the view, then by name.
    fn order(&self, a: &Found, b: &Found) -> Ordering {
        let down = self.group.as_ref().is_some_and(|key| key.2);
        let group = a
            .group
            .as_ref()
            .zip(b.group.as_ref())
            .map_or(Ordering::Equal, |((a, was), (b, is))| a.order(b, down).then_with(|| was.cmp(is)));
        let sorts = || {
            let mut each = self.sort.iter().zip(a.sort.iter().zip(&b.sort)).map(|(key, (a, b))| a.order(b, key.2));
            each.find(|order| order.is_ne()).unwrap_or(Ordering::Equal)
        };
        group.then_with(sorts).then_with(|| a.name.order(&b.name, false))
    }
}

/// A note that passed the filters, with what orders it, each value made once.
struct Found {
    /// Its place among the notes read.
    at: usize,
    group: Option<(SortKey, String)>,
    sort: Vec<SortKey>,
    name: SortKey,
}
