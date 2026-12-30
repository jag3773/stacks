//! What the user is told of a merge, before and after it.

use logic::{
    lang::{number, plural, tr},
    path::VaultPath,
};

use super::{MergeOutcome, MergePlan};
use crate::{duplicates::ChangeKind, traits::LibraryError};

fn links(n: usize) -> String {
    format!("{} {}", number(n), plural(n, ("link", "lien"), ("links", "liens")))
}

fn notes(n: usize) -> String {
    format!("{} {}", number(n), plural(n, ("note", "note"), ("notes", "notes")))
}

impl MergePlan {
    /// What the merge changes, one line each.
    pub fn preview(&self) -> Vec<String> {
        let (keep, drop) = (self.keep.stem(), self.drop.stem());
        let n = self.links.iter().map(|(_, n)| n).sum();
        let mut out = vec![if n == 0 {
            format!("{} {drop}.", tr("No links to", "Aucun lien vers"))
        } else {
            let lead = plural(n, ("will point to", "mènera à"), ("will point to", "mèneront à"));
            format!("{} {} {} {lead} {keep}.", links(n), tr("in", "dans"), notes(self.links.len()))
        }];
        for c in &self.changes {
            let what = match c.kind {
                ChangeKind::Fill => tr(": fills in", " : prend la valeur"),
                ChangeKind::Union => tr(": adds", " : ajoute"),
            };
            out.push(format!("{}{what} {}", c.property, c.added.text()));
        }
        for c in &self.take {
            let taken = tr("{}: takes {new} in place of {old}", "{} : prend {new} à la place de {old}");
            let taken = taken.replace("{}", &c.property).replace("{new}", &c.other.text());
            out.push(taken.replace("{old}", &c.kept.text()));
        }
        if self.annotations_copied {
            let copied = tr(
                "Its annotations are copied into {}, which has none.",
                "Ses annotations sont copiées dans {}, qui n'en a pas.",
            );
            out.push(copied.replace("{}", keep));
        }
        if self.paragraphs_added > 0 {
            let n = self.paragraphs_added;
            let what = plural(
                n,
                ("paragraph only it has goes under", "paragraphe qu'elle seule contient va sous"),
                ("paragraphs only it has go under", "paragraphes qu'elle seule contient vont sous"),
            );
            // The heading is the text written in the note, in English in every language.
            let heading = format!("Merged from {drop}");
            let quoted = tr("\"{}\"", "« {} »").replace("{}", &heading);
            out.push(format!("{} {what} {quoted}.", number(n)));
        }
        if !self.drop_citekey.is_empty() {
            let cited = tr(
                "Citations written as [@{}] in your drafts aren't changed.",
                "Les citations écrites [@{}] dans vos brouillons ne changent pas.",
            );
            out.push(cited.replace("{}", &self.drop_citekey));
        }
        out.push(format!("{drop} {}.", tr("moves to the trash", "va à la corbeille")));
        out
    }
}

impl MergeOutcome {
    /// What was done, on one line, into the note called `keep`.
    pub fn message(&self, keep: &VaultPath) -> String {
        if let Some(why) = &self.stopped {
            let stopped = tr("Merge stopped after {} of {all}.", "Fusion arrêtée après {} sur {all}.");
            let stopped = stopped.replace("{}", &number(self.merged)).replace("{all}", &number(self.planned));
            return format!("{stopped} {why}");
        }
        let merged = plural(self.merged, ("Merged", "fusionnée"), ("Merged", "fusionnées"));
        let merged = match tr("en", "fr") {
            "en" => format!("{merged} {}", notes(self.merged)),
            _ => format!("{} {merged}", notes(self.merged)),
        };
        let done = format!("{merged} {} {}", tr("into", "dans"), keep.stem());
        if self.links_changed == 0 {
            return format!("{done}.");
        }
        let lead = plural(
            self.links_changed,
            ("now points to it", "y mène désormais"),
            ("now point to it", "y mènent désormais"),
        );
        let (links, files) = (links(self.links_changed), notes(self.files_changed));
        format!("{done}{} {links} {} {files} {lead}.", tr(";", " ;"), tr("in", "dans"))
    }
}

/// An error that came once the kept note had everything, with what is left to do. A stop stays a stop.
pub(super) fn unfinished(keep: &VaultPath, drop: &VaultPath, left: usize, e: LibraryError) -> LibraryError {
    if e == LibraryError::Cancelled {
        return e;
    }
    let done = tr(
        "{keep} already has everything {drop} has, but {drop} is not in the trash",
        "{keep} contient déjà tout ce qu'a {drop}, mais {drop} n'est pas à la corbeille",
    );
    let done = done.replace("{keep}", keep.stem()).replace("{drop}", drop.stem());
    let links = match left {
        0 => String::new(),
        n => format!(" {} {}", tr("and still has links in", "et a encore des liens dans"), notes(n)),
    };
    let again = tr("Merge them again to finish.", "Fusionnez-les de nouveau pour finir.");
    LibraryError::Io(format!("{done}{links}. {again} ({e})"))
}
