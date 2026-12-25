//! The library's tools: adding a source by its identifier, finding one, citing some. The library is the app's
//! own (`host`), so a note made here is the note the app would have made.

use std::{path::Path, sync::Arc};

use ::library::{
    citation::CslItem,
    citations::{Citations, library_sources, picker_refs, records},
    cite::{CiteRef, cite_ref, search_refs},
    csl::{BUNDLED_STYLE_TITLE, Cite, incomplete},
    identifiers::{Identifier, IdentifierKind, detect_identifier},
    library::{Added, Library, Sought},
    metadata::{lookup::SourceFailure, pubmed::pubmed_url},
    settings,
    traits::{Http, LibraryError},
};
use futures::executor::block_on;
use host::{IndexLinks, IndexedVault, LocalClock, Shelf, VaultIndex, Web};
use logic::path::VaultPath;
use platform::http::is_on_the_web;
use serde_json::{Value, json};

use super::Tool;
use crate::{
    Outcome, Server, arg_opt, arg_str, arg_usize,
    vault::{Vault, rel},
};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "library_add",
            title: "Add a source to the library",
            description: "Looks a source up on the web and makes its reference note, with its properties and its citekey, as Stacks does. identifier is a DOI, an ISBN, an arXiv number (arXiv:2303.08774), a PubMed number (PMID 123) or a web address. A source the library has is not added again: already_there is true and path is its note. failed names each service that did not answer, with the reason. When no service has the source, nothing is written and the error says why. Pass only an identifier the user or a source gave: it is sent to outside services.",
            properties: json!({
                "identifier": {"type": "string", "description": "A DOI, ISBN, arXiv number, PMID or web address"},
            }),
            required: &["identifier"],
            output: "path, citekey, title, authors, year, already_there, source (the service it came from), failed (service, reason)",
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: true,
        },
        Tool {
            name: "library_find",
            title: "Find a source in the library",
            description: "The sources of the library that hold every word of the query in their citekey, authors, year or title, best first: the start of a citekey, then the year and the authors, then the title. Notes without a citekey are left out. limit defaults to 20 (at most 50); total counts every source found.",
            properties: json!({
                "query": {"type": "string"},
                "limit": {"type": "integer", "minimum": 1, "maximum": 50},
            }),
            required: &["query"],
            output: "hits (citekey, title, authors, year, path) and total",
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
        Tool {
            name: "library_cite",
            title: "Cite sources",
            description: "The formatted citation or bibliography of sources, by citekey (library_find gives them), as text, Markdown and HTML. form is citation (default, as in (Quist 2020)), in_text (Quist (2020)) or bibliography. style is the path of a .csl file of the vault; without it, the style of the user's settings, or Chicago author-date. missing lists the citekeys that are not in the library: they are not in the text. incomplete lists what a source lacks for its type. footnote is true when the style writes its citations as footnotes. Changes nothing: put the text in a note with edit_note or append_to_note.",
            properties: json!({
                "citekeys": {"type": "array", "items": {"type": "string"}, "minItems": 1},
                "style": {"type": "string", "description": "A .csl file, relative to the vault"},
                "form": {"type": "string", "enum": ["citation", "in_text", "bibliography"]},
            }),
            required: &["citekeys"],
            output: "text, markdown, html, form, style (its title), footnote, missing, incomplete",
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
    ]
}

/// The library of the vault. Its index is the one the app keeps in the cache folder, which two programs may use
/// at the same time; this program opens it once.
pub struct Shelved {
    library: Library,
    /// `None` when the server is read-only: opening a `Shelf` may write in the vault.
    shelf: Option<Shelf>,
    /// The citation style, kept ready between two calls.
    citations: Citations,
}

impl Shelved {
    fn at(root: &Path, read_only: bool) -> Result<Shelved, String> {
        let index = VaultIndex::open(root).map_err(|e| e.to_string())?;
        Shelved::open(Arc::new(index), None, read_only)
    }

    /// `network` stands for the web in the tests.
    fn open(index: Arc<VaultIndex>, network: Option<Arc<dyn Http>>, read_only: bool) -> Result<Shelved, String> {
        // A read-only server leaves the clean-up of the vault to the programs that write in it.
        let ready = if read_only { index.write(|index| index.refresh().map(drop)) } else { index.catch_up() };
        ready.map_err(|e| e.to_string())?;
        let (library, shelf) = if read_only {
            let vault = IndexedVault::new(index.clone());
            let settings = settings::peek(&vault).map_err(say)?;
            let links = Arc::new(IndexLinks::new(index));
            (Library::new(Arc::new(vault), links, Arc::new(LocalClock), settings), None)
        } else {
            let shelf = Shelf::with_network(index, network.unwrap_or_else(|| Arc::new(Web::new()))).map_err(say)?;
            (shelf.library.clone(), Some(shelf))
        };
        Ok(Shelved { library, shelf, citations: Citations::default() })
    }
}

pub fn call(server: &mut Server, name: &str, args: &Value) -> Outcome {
    match answer(server, name, args) {
        Ok(value) => Outcome::ok(value),
        Err(message) => Outcome::err(message),
    }
}

fn answer(server: &mut Server, name: &str, args: &Value) -> Result<Value, String> {
    let Some(vault) = server.vault.as_mut() else { return Err(server.blind.clone()) };
    if server.shelf.is_none() {
        server.shelf = Some(Shelved::at(&vault.root, server.read_only)?);
    }
    let shelf = server.shelf.as_ref().ok_or("the library is not open")?;
    // The app or a sync may have changed them since the last call.
    shelf.library.set_settings(settings::peek(shelf.library.vault()).map_err(say)?);
    match name {
        "library_add" => {
            let added = add(shelf, args);
            // The other tools know the new note at once.
            vault.rescan();
            added
        }
        "library_find" => find(&shelf.library, args),
        "library_cite" => cite(shelf, vault, args),
        _ => Err(format!("unknown tool `{name}`")),
    }
}

fn add(shelf: &Shelved, args: &Value) -> Result<Value, String> {
    let given = arg_str(args, "identifier")?;
    let shelf = shelf.shelf.as_ref().ok_or("this server is read-only")?;
    let id = detect_identifier(given)
        .ok_or_else(|| format!("`{given}` is not a DOI, an ISBN, an arXiv number, a PMID or a web address"))?;
    if id.kind == IdentifierKind::Url && !is_on_the_web(&id.value) {
        return Err(format!("`{given}` is not on the web"));
    }
    let library = &shelf.library;
    if let Some(note) = already_there(library, &id).map_err(say)? {
        return Ok(added(library, &note, true, None, &[]));
    }
    let found = block_on(shelf.look_up(&id));
    let Some(data) = found.data else {
        let services: Vec<String> = found.failed.iter().map(|f| format!("{} ({})", f.source, f.why)).collect();
        return Err(match services.is_empty() {
            true => format!("nothing found for `{}`; nothing was written", id.value),
            false => format!(
                "the lookup of `{}` failed: {}; nothing was written, try again later",
                id.value,
                services.join(", ")
            ),
        });
    };
    let status = library.settings().default_status.clone();
    // Looked for again among the notes: what was found may have a DOI that the identifier does not say.
    let done = block_on(async { library.exclusive().await?.add(&data, &status) }).map_err(say)?;
    Ok(added(library, done.path(), matches!(done, Added::Existing(_)), Some(&data.source), &found.failed))
}

/// The note that has this identifier, before any request: it answers offline too.
fn already_there(library: &Library, id: &Identifier) -> Result<Option<VaultPath>, LibraryError> {
    let page = match id.kind {
        IdentifierKind::Arxiv => format!("https://arxiv.org/abs/{}", id.value),
        IdentifierKind::Pmid => pubmed_url(&id.value),
        _ => id.value.clone(),
    };
    let sought = match id.kind {
        IdentifierKind::Doi => Sought { doi: Some(&id.value), ..Sought::default() },
        IdentifierKind::Isbn => Sought { isbn: Some(&id.value), ..Sought::default() },
        _ => Sought { url: Some(&page), ..Sought::default() },
    };
    library.find_existing_on_disk(&sought, None)
}

fn added(library: &Library, note: &VaultPath, there: bool, source: Option<&str>, failed: &[SourceFailure]) -> Value {
    let known = cite_ref(library.properties(note).as_slice(), &library.settings().property_names, note);
    // A note of the user's may have no citekey yet.
    let mut row = known.map_or_else(|| json!({"path": note.as_str(), "citekey": null}), |known| row(&known));
    row["already_there"] = json!(there);
    row["source"] = json!(source);
    row["failed"] =
        failed.iter().map(|f| json!({"service": f.source, "reason": f.why.to_string()})).collect::<Vec<_>>().into();
    row
}

fn row(source: &CiteRef) -> Value {
    json!({
        "citekey": source.key,
        "title": source.title,
        "authors": source.creators,
        "year": source.year,
        "path": source.path.as_str(),
    })
}

fn find(library: &Library, args: &Value) -> Result<Value, String> {
    let query = arg_str(args, "query")?;
    let limit = arg_usize(args, "limit").unwrap_or(20).clamp(1, 50);
    let sources = library_sources(library).map_err(say)?;
    let refs = picker_refs(&sources, &library.settings().property_names);
    let found = search_refs(&refs, query, refs.len());
    let hits: Vec<Value> = found.iter().take(limit).map(|source| row(source)).collect();
    Ok(json!({"hits": hits, "total": found.len()}))
}

fn cite(shelf: &Shelved, vault: &Vault, args: &Value) -> Result<Value, String> {
    let list = args.get("citekeys").and_then(Value::as_array).filter(|list| !list.is_empty());
    let keys: Option<Vec<&str>> = list.and_then(|list| list.iter().map(Value::as_str).collect());
    let keys = keys.ok_or("`citekeys` must be a list of citekeys")?;
    let form = arg_opt(args, "form").unwrap_or("citation");
    if !matches!(form, "citation" | "in_text" | "bibliography") {
        return Err(format!("unknown form `{form}`"));
    }
    let library = &shelf.library;
    let mut settings = (*library.settings()).clone();
    if let Some(style) = arg_opt(args, "style") {
        settings.citation_style = style_file(vault, style)?;
    }
    let (all, _) = records(&library_sources(library).map_err(say)?, &settings.property_names);
    let (mut items, mut missing) = (Vec::<CslItem>::new(), Vec::new());
    for key in keys {
        // As a draft cites it: `@key`.
        let key = key.trim().trim_start_matches('@');
        match all.iter().find(|item| item.id == key) {
            Some(item) if items.contains(item) => {}
            Some(item) => items.push(item.clone()),
            None => missing.push(key),
        }
    }
    if items.is_empty() {
        return Err(format!(
            "no source has the citekey `{}`; library_find gives those there are",
            missing.join("`, `")
        ));
    }
    let processor = shelf.citations.processor(library.vault(), &settings).map_err(say)?;
    let cites: Vec<Cite> = items.iter().map(|item| Cite::new(&item.id)).collect();
    let made = match form {
        "citation" => processor.citation(&items, &cites),
        "in_text" => processor.citation_in_text(&items, &cites),
        _ => processor.bibliography(&items),
    };
    let made = made.map_err(|e| e.to_string())?;
    Ok(json!({
        "form": form,
        "style": processor.title().unwrap_or(BUNDLED_STYLE_TITLE),
        "footnote": processor.is_note(),
        "text": made.text,
        "markdown": made.markdown,
        "html": made.html,
        "missing": missing,
        "incomplete": incomplete(&items),
    }))
}

/// A style of the vault, as the settings name one.
fn style_file(vault: &Vault, style: &str) -> Result<String, String> {
    let path = vault.inside(style, false)?;
    if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("csl")) {
        return Err("`style` must be a .csl file".into());
    }
    path.is_file().then(|| rel(&vault.root, &path)).ok_or_else(|| format!("no style at `{style}`"))
}

fn say(e: LibraryError) -> String {
    e.to_string()
}

#[cfg(test)]
mod check;
