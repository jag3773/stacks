//! One action on many notes: what it changes in the properties of each, the preview of the whole, and a
//! runner that can be stopped and tells the error of each note. Which notes is the caller's choice, always
//! shown in the preview.

use logic::{
    front::PropertyValue,
    lang::{number, tr},
    path::VaultPath,
};

use crate::{
    js::{re, trim},
    library::{Properties, unlink},
    text::as_text,
    traits::LibraryError,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchAction {
    Status(String),
    /// Adds the link of a collection, as `collection_link` writes it.
    AddCollection(String),
    RemoveCollection(String),
    RegenerateCitekey,
    Complete,
}

impl BatchAction {
    pub fn label(&self) -> &'static str {
        match self {
            BatchAction::Status(_) => tr("Set status", "Changer le statut"),
            BatchAction::AddCollection(_) => tr("Add to collection", "Ajouter à une collection"),
            BatchAction::RemoveCollection(_) => tr("Remove from collection", "Retirer d'une collection"),
            BatchAction::RegenerateCitekey => tr("Regenerate citekeys", "Refaire les clés de citation"),
            BatchAction::Complete => tr("Complete metadata", "Compléter les métadonnées"),
        }
    }
}

/// The properties the actions change, as this vault names them.
#[derive(Clone, Copy, Debug)]
pub struct BatchProperties<'a> {
    pub status: &'a str,
    pub collections: &'a str,
}

/// The link of a collection as typed: `[[Climate]]` for "Climate" or "[[Climate]]". An alias is kept;
/// nothing gives nothing.
pub fn collection_link(input: &str) -> String {
    let s = trim(input);
    let s = s.strip_prefix("[[").unwrap_or(s);
    let name = trim(s.strip_suffix("]]").unwrap_or(s));
    if name.is_empty() { String::new() } else { format!("[[{name}]]") }
}

/// Where a link-like value leads: `Folder/Note` for `[[Folder/Note#Part|alias]]`.
pub fn link_target(value: &str) -> String {
    let path = unlink(trim(value)).split('#').next().unwrap_or_default();
    trim(&re!(r"(?i)\.md$").replace(path, "")).to_string()
}

/// Two links to notes of the same name, whatever the case and the folder.
pub fn same_link_target(a: &str, b: &str) -> bool {
    let name = |link: &str| link_target(link).rsplit('/').next().unwrap_or_default().to_lowercase();
    !name(a).is_empty() && name(a) == name(b)
}

/// The items of a property, one or a list, without the empty ones.
fn items(v: &PropertyValue) -> Vec<String> {
    match v {
        PropertyValue::List(items) => items.iter().filter(|i| !i.is_empty()).cloned().collect(),
        one => Some(as_text(one)).filter(|s| !s.is_empty()).into_iter().collect(),
    }
}

/// Does an action on properties; it says whether it changed them. The actions that need more than the
/// properties do nothing here. `same` tells whether two links lead to one note.
pub fn apply_to_properties(
    p: &mut Properties,
    action: &BatchAction,
    names: &BatchProperties,
    same: &dyn Fn(&str, &str) -> bool,
) -> bool {
    let mut list = items(p.get(names.collections));
    let before = list.len();
    match action {
        BatchAction::Status(status) => {
            let same = match p.get(names.status) {
                PropertyValue::Text(now) => trim(now) == status,
                PropertyValue::Number(now) => crate::js::number(*now) == *status,
                _ => false,
            };
            if !same {
                p.set(names.status, status.as_str().into());
            }
            return !same;
        }
        BatchAction::AddCollection(link) if !list.iter().any(|v| same(v, link)) => list.push(link.clone()),
        BatchAction::RemoveCollection(link) => list.retain(|v| !same(v, link)),
        _ => {}
    }
    let changed = list.len() != before;
    if changed {
        p.set(names.collections, list.into());
    }
    changed
}

/// Why an action would leave these properties as they are; `None` when it changes them, or needs more than
/// them to tell.
pub fn property_skip_reason(
    p: &Properties,
    action: &BatchAction,
    names: &BatchProperties,
    same: &dyn Fn(&str, &str) -> bool,
) -> Option<String> {
    if apply_to_properties(&mut p.clone(), action, names, same) {
        return None;
    }
    match action {
        BatchAction::Status(status) => Some(tr("already \"{}\"", "déjà « {} »").replace("{}", status)),
        BatchAction::AddCollection(link) => Some(format!("{} {}", tr("already in", "déjà dans"), link_target(link))),
        BatchAction::RemoveCollection(link) => Some(format!("{} {}", tr("not in", "pas dans"), link_target(link))),
        BatchAction::RegenerateCitekey | BatchAction::Complete => None,
    }
}

/// An item of a batch, and why it is left alone if it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedItem<T> {
    pub item: T,
    pub skip: Option<String>,
}

/// What a batch will do, for its preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchPlan<T> {
    pub items: Vec<PlannedItem<T>>,
}

impl<T> BatchPlan<T> {
    pub fn todo(&self) -> impl Iterator<Item = &T> {
        self.items.iter().filter(|p| p.skip.is_none()).map(|p| &p.item)
    }

    /// The items left alone, and why.
    pub fn skipped(&self) -> impl Iterator<Item = (&T, &str)> {
        self.items.iter().filter_map(|p| Some((&p.item, p.skip.as_deref()?)))
    }
}

/// Plans a batch: `check` gives the reason to leave an item alone.
pub fn plan_batch<T>(items: Vec<T>, check: impl Fn(&T) -> Option<String>) -> BatchPlan<T> {
    BatchPlan { items: items.into_iter().map(|item| PlannedItem { skip: check(&item), item }).collect() }
}

/// What a batch did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch<T> {
    pub changed: Vec<T>,
    /// The action ran and had nothing to change.
    pub unchanged: Vec<T>,
    pub failed: Vec<(T, LibraryError)>,
    /// Not reached: the batch was stopped.
    pub not_run: Vec<T>,
    pub cancelled: bool,
}

/// Runs `work` on each item in turn; it says whether it changed the item. An error is recorded and the
/// batch goes on, but `Cancelled` stops it, as `cancelled` does before the next item. `progress` gets the
/// number done, the number of all, and the item. `work` gets an item of its own: one that borrowed it could
/// not run on a background thread.
pub async fn run_batch<T: Clone, F: Future<Output = Result<bool, LibraryError>>>(
    items: Vec<T>,
    mut work: impl FnMut(T) -> F,
    cancelled: impl Fn() -> bool,
    mut progress: impl FnMut(usize, usize, &T),
) -> Batch<T> {
    let mut out =
        Batch { changed: Vec::new(), unchanged: Vec::new(), failed: Vec::new(), not_run: Vec::new(), cancelled: false };
    let total = items.len();
    let mut rest = items.into_iter().enumerate();
    while let Some((i, item)) = rest.next() {
        let done = if cancelled() { Err(LibraryError::Cancelled) } else { work(item.clone()).await };
        if done == Err(LibraryError::Cancelled) {
            out.cancelled = true;
            out.not_run = std::iter::once(item).chain(rest.map(|(_, item)| item)).collect();
            break;
        }
        progress(i + 1, total, &item);
        match done {
            Ok(true) => out.changed.push(item),
            Ok(false) => out.unchanged.push(item),
            Err(e) => out.failed.push((item, e)),
        }
    }
    out
}

/// What a batch did, on one line.
pub fn describe_result<T>(r: &Batch<T>) -> String {
    let mut parts = vec![format!("{} {}", number(r.changed.len()), tr("changed", "modifié(s)"))];
    if !r.unchanged.is_empty() {
        parts.push(format!("{} {}", number(r.unchanged.len()), tr("unchanged", "inchangé(s)")));
    }
    if !r.failed.is_empty() {
        parts.push(format!("{} {}", number(r.failed.len()), tr("failed", "en échec")));
    }
    if r.cancelled {
        let stopped = tr("cancelled with {} not done", "arrêté, {} non traité(s)");
        parts.push(stopped.replace("{}", &number(r.not_run.len())));
    }
    format!("{}.", parts.join(", "))
}

/// The files a note links to, each once, in the order of `links`: pairs of the note and the file it leads to.
pub fn linked_from(links: &[(VaultPath, VaultPath)], source: &VaultPath) -> Vec<VaultPath> {
    let mut out: Vec<VaultPath> = Vec::new();
    for (_, to) in links.iter().filter(|(from, _)| from == source) {
        if !out.contains(to) {
            out.push(to.clone());
        }
    }
    out
}

/// The other notes that link to this one, in path order.
pub fn linking_to(links: &[(VaultPath, VaultPath)], target: &VaultPath) -> Vec<VaultPath> {
    let to = |(from, to): &&(VaultPath, VaultPath)| to == target && from != target;
    let mut out: Vec<VaultPath> = links.iter().filter(to).map(|(from, _)| from.clone()).collect();
    out.sort();
    out.dedup();
    out
}
