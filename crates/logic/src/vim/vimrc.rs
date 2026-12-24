//! Reading `.obsidian.vimrc`. The caller reads the file; a line this build cannot follow gives a warning.

use super::mapping::{Mapping, Modes};
use super::read::StrText;
use super::state::VimState;
use super::{Key, KeyCode, Mode, feed, timeout};
use crate::lang::tr;

/// What the file asks for, for `VimState::configure`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vimrc {
    pub mappings: Vec<Mapping>,
    /// `set clipboard=unnamed`: every yank, deletion and put goes through the system clipboard.
    pub clipboard_unnamed: bool,
    /// One a line left out, to show once.
    pub warnings: Vec<String>,
}

/// Reads the whole file. Lines run in order: a later mapping of the same keys wins, and `unmap` drops one.
pub fn parse_vimrc(src: &str) -> Vimrc {
    let mut rc = Vimrc::default();
    let mut origins: Vec<(usize, &str)> = Vec::new();
    let mut warnings: Vec<(usize, String)> = Vec::new();
    for (i, raw) in src.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = raw.trim_start_matches([' ', '\t', ':']).trim_end();
        if line.is_empty() || line.starts_with('"') {
            continue;
        }
        match read_line(line) {
            Ok(Line::ClipboardUnnamed) => rc.clipboard_unnamed = true,
            Ok(Line::Unmap(lhs)) => {
                for m in rc.mappings.iter_mut().filter(|m| m.lhs == lhs) {
                    m.modes = Modes { insert: m.modes.insert, ..Modes::default() };
                }
            }
            Ok(Line::Map(new)) => {
                for m in rc.mappings.iter_mut().filter(|m| m.lhs == new.lhs) {
                    m.modes = m.modes.without(new.modes);
                }
                rc.mappings.push(new);
                origins.push((i, line));
            }
            Err(why) => warnings.push((i, warning(i, line, why))),
        }
    }
    // A mapping to keys this build does not know would only kill the keys it is on: `nmap j gj` must leave `j`.
    let mut trial = VimState::new();
    trial.configure(&rc);
    let all = std::mem::take(&mut rc.mappings);
    for (mapping, (i, line)) in all.into_iter().zip(origins) {
        if mapping.modes == Modes::default() {
            continue;
        }
        if understood(&mut trial, &mapping) {
            rc.mappings.push(mapping);
        } else {
            let why = tr("it leads to keys Stacks does not have", "elle mène à des touches que Stacks n'a pas");
            warnings.push((i, warning(i, line, why)));
        }
    }
    warnings.sort_by_key(|w| w.0);
    rc.warnings = warnings.into_iter().map(|w| w.1).collect();
    rc
}

impl Modes {
    fn without(self, other: Modes) -> Modes {
        Modes {
            normal: self.normal && !other.normal,
            visual: self.visual && !other.visual,
            operator: self.operator && !other.operator,
            insert: self.insert && !other.insert,
        }
    }
}

enum Line {
    Map(Mapping),
    Unmap(Vec<Key>),
    ClipboardUnnamed,
}

fn read_line(line: &str) -> Result<Line, &'static str> {
    let skipped = || tr("Stacks does not know this command", "Stacks ne connaît pas cette commande");
    let (word, rest) = line.split_once([' ', '\t']).unwrap_or((line, ""));
    let rest = rest.trim_start();
    let normal = Modes { normal: true, ..Modes::default() };
    let commands = Modes { normal: true, visual: true, operator: true, insert: false };
    let (modes, recursive) = match word {
        "nmap" => (normal, true),
        "nnoremap" => (normal, false),
        "imap" => (Modes { insert: true, ..Modes::default() }, true),
        "vmap" => (Modes { visual: true, ..Modes::default() }, true),
        "noremap" => (commands, false),
        "unmap" if !rest.is_empty() => return Ok(Line::Unmap(keys(rest).ok_or_else(unknown_key)?)),
        "set" if rest == "clipboard=unnamed" => return Ok(Line::ClipboardUnnamed),
        _ => return Err(skipped()),
    };
    let (lhs, rhs) = rest
        .split_once([' ', '\t'])
        .map(|(lhs, rhs)| (lhs, rhs.trim_start()))
        .filter(|(lhs, rhs)| !lhs.is_empty() && !rhs.is_empty())
        .ok_or_else(|| tr("the keys to map are missing", "il manque les touches à associer"))?;
    let rhs = if rhs.eq_ignore_ascii_case("<nop>") { Vec::new() } else { keys(rhs).ok_or_else(unknown_key)? };
    Ok(Line::Map(Mapping { modes, lhs: keys(lhs).ok_or_else(unknown_key)?, rhs, recursive }))
}

fn unknown_key() -> &'static str {
    tr("a key in it has a name Stacks does not know", "une touche y porte un nom que Stacks ne connaît pas")
}

fn warning(i: usize, line: &str, why: &str) -> String {
    let lead = tr("line", "ligne");
    let colon = tr(":", " :");
    format!("{lead} {} ({line}){colon} {why}", i + 1)
}

/// The keys written in Vim's notation: `jj`, `<Esc>`, `<C-r>`. None when a name is unknown.
fn keys(s: &str) -> Option<Vec<Key>> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        let name = rest.strip_prefix('<').and_then(|r| r.split_once('>')).map(|(name, _)| name);
        match name.filter(|n| !n.is_empty() && !n.contains([' ', '<'])) {
            Some(name) => {
                out.push(named(name)?);
                rest = &rest[name.len() + 2..];
            }
            None => {
                out.push(Key::char(c));
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    Some(out)
}

fn named(name: &str) -> Option<Key> {
    let mut key = Key::char(' ');
    let mut name = name;
    while let Some((modifier, rest)) = name.split_once('-').filter(|(m, rest)| m.len() == 1 && !rest.is_empty()) {
        match modifier {
            "C" | "c" => key.ctrl = true,
            "S" | "s" => key.shift = true,
            "A" | "a" | "M" | "m" => key.alt = true,
            "D" | "d" => key.cmd = true,
            _ => return None,
        }
        name = rest;
    }
    let mut chars = name.chars();
    key.code = match (chars.next()?, chars.next()) {
        (c, None) => {
            KeyCode::Char(if key.shift && !key.ctrl { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() })
        }
        _ => match name.to_ascii_lowercase().as_str() {
            "cr" | "enter" | "return" => KeyCode::Enter,
            "esc" => KeyCode::Escape,
            "tab" => KeyCode::Tab,
            "bs" | "backspace" => KeyCode::Backspace,
            "del" => KeyCode::Delete,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "pageup" => KeyCode::PageUp,
            "pagedown" => KeyCode::PageDown,
            "space" => KeyCode::Char(' '),
            "lt" => KeyCode::Char('<'),
            "bar" => KeyCode::Char('|'),
            "bslash" => KeyCode::Char('\\'),
            _ => return None,
        },
    };
    key.shift &= !matches!(key.code, KeyCode::Char(_));
    Some(key)
}

/// Tries the mapping on a small text: false when it types a command that does not exist, or never ends.
fn understood(trial: &mut VimState, mapping: &Mapping) -> bool {
    let text = StrText { text: "un (mot) \"a\" 'b'\ndeux [c] {d} mot\n\ntrois\n", cursor: 25 };
    let mut run = |mode: Mode| {
        trial.reset();
        trial.mode = mode;
        (trial.anchor, trial.head, trial.unknown) = (19, text.cursor, false);
        for key in &mapping.lhs {
            feed(trial, key, &text);
        }
        timeout(trial, &text);
        !trial.unknown
    };
    let modes = mapping.modes;
    modes.normal && run(Mode::Normal) || modes.visual && run(Mode::Visual) || modes.insert && run(Mode::Insert)
}
