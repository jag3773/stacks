use super::*;
use crate::views::library::report::Report;
use ::library::extract::notes_for;
use logic::lang::{number, plural};

impl Shell {
    fn documents_line(&self) -> Option<(String, bool)> {
        let reading = &self.indexing.documents;
        if let Some((at, total)) = reading.progress {
            let said = tr("Reading the documents: {} of {total}", "Lecture des documents : {} sur {total}");
            return Some((said.replace("{}", &number(at)).replace("{total}", &number(total)), false));
        }
        let search = self.vault_find.as_ref().and_then(|find| find.documents.trouble.as_ref());
        if let Some(why) = reading.trouble.as_ref().or(search) {
            let what = tr("The documents could not be searched", "Les documents n'ont pas pu être cherchés");
            return Some((logic::lang::colon(what, why), false));
        }
        if reading.left.no_pdfium {
            let said = tr(
                "PDFs cannot be searched: PDFium is missing",
                "Les PDF ne peuvent pas être cherchés : PDFium manque",
            );
            return Some((said.to_string(), true));
        }
        let left = reading.left.refused() + if reading.running { 0 } else { reading.left.waiting };
        let not_searched = plural(
            left,
            ("{} document cannot be searched", "{} document ne peut pas être cherché"),
            ("{} documents cannot be searched", "{} documents ne peuvent pas être cherchés"),
        );
        let partly = reading.left.partly.len();
        let in_part = plural(
            partly,
            ("{} document is searched only in part", "{} document n'est cherché qu'en partie"),
            ("{} documents are searched only in part", "{} documents ne sont cherchés qu'en partie"),
        );
        let said: Vec<String> = [(left, not_searched), (partly, in_part)]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, said)| said.replace("{}", &number(count)))
            .collect();
        (!said.is_empty()).then(|| (said.join(" · "), true))
    }

    pub(in crate::shell) fn render_documents_line(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let t = self.theme;
        let (said, more) = self.documents_line()?;
        let line = div()
            .id("vault-documents")
            .debug_selector(|| "vault-documents".into())
            .px_1()
            .truncate()
            .text_size(t.font_small())
            .text_color(t.soft)
            .child(said)
            .when(more, |d| {
                d.cursor_pointer()
                    .hover(|s| s.text_color(t.text))
                    .tooltip(ui::widgets::tip(tr("Which, and why", "Lesquels, et pourquoi"), String::new(), t))
                    .on_click(cx.listener(|this, _, window, cx| this.report_documents(window, cx)))
            });
        Some(line.into_any_element())
    }

    fn report_documents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let left = &self.indexing.documents.left;
        let section = |title: &str, files: &[VaultPath]| {
            (!files.is_empty()).then(|| (title.to_string(), files.iter().map(|path| path.to_string()).collect()))
        };
        let sections = [
            section(
                tr(
                    "No text in them: scans, to put through a text recognition program",
                    "Sans texte : des numérisations, à passer dans un logiciel de reconnaissance de texte",
                ),
                &left.no_text,
            ),
            section(tr("Protected by a password", "Protégés par un mot de passe"), &left.locked),
            section(
                tr(
                    "Damaged, encrypted, with a part too large to read, or not what their name says",
                    "Abîmés, chiffrés, avec une partie trop grande pour être lue, ou autre chose que ce que dit leur nom",
                ),
                &left.damaged,
            ),
            section(tr("Larger than 512 MB", "De plus de 512 Mo"), &left.too_large),
            section(
                tr(
                    "Read only in part: the rest is missing, damaged, encrypted or too large",
                    "Lus en partie seulement : le reste manque, est abîmé, chiffré ou trop grand",
                ),
                &left.partly,
            ),
        ];
        let line = match left.waiting {
            0 if left.refused() == 0 => tr(
                "The vault search sees only part of the text of these documents.",
                "La recherche du coffre ne voit qu'une partie du texte de ces documents.",
            )
            .to_string(),
            0 if !left.partly.is_empty() => tr(
                "The vault search does not see these documents, or sees only part of their text.",
                "La recherche du coffre ne voit pas ces documents, ou ne voit qu'une partie de leur texte.",
            )
            .to_string(),
            0 => tr(
                "The vault search does not see these documents.",
                "La recherche du coffre ne voit pas ces documents.",
            )
            .to_string(),
            waiting => {
                let said = plural(
                    waiting,
                    (
                        "{} document is not read yet, or could not be.",
                        "{} document n'est pas encore lu, ou n'a pas pu l'être.",
                    ),
                    (
                        "{} documents are not read yet, or could not be.",
                        "{} documents ne sont pas encore lus, ou n'ont pas pu l'être.",
                    ),
                );
                said.replace("{}", &number(waiting))
            }
        };
        let missing = left.no_pdfium.then(|| {
            tr(
                "PDFium, which reads PDFs, is missing from this installation: the PDFs will be read once it is there.",
                "PDFium, qui lit les PDF, manque dans cette installation : les PDF seront lus une fois qu'il y sera.",
            )
        });
        let line = [missing.map(str::to_string), Some(line)].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let title = tr("Documents", "Documents").to_string();
        self.show_report(Report { title, line, sections: sections.into_iter().flatten().collect() }, window, cx);
    }

    pub(in crate::shell) fn open_note_of(&mut self, document: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone() else { return };
        let Some(at) = index.vault().relative(document) else { return };
        let shelf = self.library.shelf.clone();
        let found = cx.background_executor().spawn(async move {
            let source = shelf.and_then(|shelf| notes_for(&shelf.library, &at).ok()?.into_iter().next());
            let note = source.or_else(|| index.read(|index| index.backlinks(&at)).into_iter().next().map(|l| l.from));
            note.map(|note| index.vault().absolute(&note))
        });
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            this.update_in(cx, |this, window, cx| match found {
                Some(note) => this.open(&note, window, cx),
                None => {
                    this.say(Tone::Info, tr("No note links to this document", "Aucune note ne mène à ce document"), cx)
                }
            })
            .ok();
        })
        .detach();
    }
}
