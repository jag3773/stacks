use std::ops::Range;

use crate::{
    lang::{number, tr},
    markdown::{self, Kind},
};

#[derive(Debug, PartialEq)]
pub struct Card<'a> {
    pub text: &'a str,
    pub done: bool,
    pub line: Range<usize>,
}

#[derive(Debug, PartialEq)]
pub struct Column<'a> {
    pub title: &'a str,
    pub line: Range<usize>,
    pub end: usize,
    pub cards: Vec<Card<'a>>,
}

pub fn is_board(text: &str) -> bool {
    markdown::front_keys(text).iter().any(|key| matches!(*key, "kanban" | "kanban-plugin"))
}

pub fn heading(text: &str) -> Option<&str> {
    let first = text[markdown::front_matter(text)..].lines().find(|l| !l.trim().is_empty())?;
    Some(first.strip_prefix("# ")?.trim()).filter(|t| !t.is_empty())
}

pub fn tally(all: &[Column]) -> (usize, usize) {
    let done = all.iter().flat_map(|c| &c.cards).filter(|k| k.done).count();
    (all.iter().map(|c| c.cards.len()).sum::<usize>() - done, done)
}

pub fn summary(open: usize, done: usize) -> String {
    let (o, d) = (if open < 2 { "ouverte" } else { "ouvertes" }, if done < 2 { "faite" } else { "faites" });
    format!("{} {} · {} {}", number(open), tr("open", o), number(done), tr("done", d))
}

pub fn columns(text: &str) -> Vec<Column<'_>> {
    let mut found: Vec<Column> = Vec::new();
    let mut at = markdown::front_matter(text);
    for line in text[at..].split_inclusive('\n') {
        let end = at + line.len();
        let bare = line.trim_end_matches(['\n', '\r']);
        match (markdown::classify(bare, false), found.last_mut()) {
            ((Kind::Heading(_), marker), _) if bare.starts_with("## ") => {
                found.push(Column { title: bare[marker..].trim(), line: at..end, end, cards: Vec::new() })
            }
            ((Kind::Task(done), marker), Some(column)) if bare.starts_with('-') => {
                column.cards.push(Card { text: bare[marker..].trim(), done, line: at..end });
                column.end = block_end(text, end);
            }
            _ => {}
        }
        at = end;
    }
    found
}

fn block_end(text: &str, end: usize) -> usize {
    let details = text[end..].split_inclusive('\n').take_while(|line| {
        let content = line.trim_end_matches(['\n', '\r']);
        content.starts_with(' ') || content.starts_with('\t')
    });
    end + details.map(str::len).sum::<usize>()
}

pub fn move_card(text: &str, from: (usize, usize), to: (usize, usize)) -> Option<String> {
    let all = columns(text);
    let card = all.get(from.0)?.cards.get(from.1)?;
    let column = all.get(to.0)?;
    let into = column.cards.get(to.1).map_or(column.end, |next| next.line.start);
    let block_end = block_end(text, card.line.end);
    if (card.line.start..=block_end).contains(&into) {
        return None;
    }
    let mut block = text[card.line.start..block_end].to_string();
    if !block.ends_with('\n') {
        block.push('\n');
    }
    let mut moved = String::with_capacity(text.len() + 1);
    let (first, second) = (card.line.start.min(into), card.line.start.max(into));
    moved.push_str(&text[..first]);
    if into < card.line.start {
        moved.push_str(&block);
        moved.push_str(&text[into..card.line.start]);
        moved.push_str(&text[block_end..]);
    } else {
        moved.push_str(&text[block_end..second]);
        if !moved.ends_with('\n') {
            moved.push('\n');
        }
        moved.push_str(&block);
        moved.push_str(&text[second..]);
    }
    Some(moved)
}

pub fn tick(text: &str, at: (usize, usize)) -> Option<String> {
    let all = columns(text);
    let card = all.get(at.0)?.cards.get(at.1)?;
    let open = card.line.start + text[card.line.clone()].find('[')?;
    let mark = if card.done { " " } else { "x" };
    Some(format!("{}{mark}{}", &text[..open + 1], &text[open + 2..]))
}

pub fn add_card(text: &str, column: usize, card: &str) -> Option<String> {
    let end = columns(text).get(column)?.end;
    let lead = if text[..end].ends_with('\n') { "" } else { "\n" };
    Some(format!("{}{lead}- [ ] {}\n{}", &text[..end], card.trim(), &text[end..]))
}

pub fn retitle(text: &str, at: (usize, usize), card: &str) -> Option<String> {
    let all = columns(text);
    let old = all.get(at.0)?.cards.get(at.1)?;
    if card.trim().is_empty() {
        return Some(format!("{}{}", &text[..old.line.start], &text[block_end(text, old.line.end)..]));
    }
    let start = old.text.as_ptr() as usize - text.as_ptr() as usize;
    Some(format!("{}{}{}", &text[..start], card.trim(), &text[start + old.text.len()..]))
}

pub fn rename_column(text: &str, column: usize, title: &str) -> Option<String> {
    let all = columns(text);
    let old = all.get(column)?;
    let start = old.title.as_ptr() as usize - text.as_ptr() as usize;
    (!title.trim().is_empty())
        .then(|| format!("{}{}{}", &text[..start], title.trim(), &text[start + old.title.len()..]))
}

fn columns_end(text: &str) -> usize {
    let last = columns(text).last().map_or(0, |column| column.line.end);
    let mut at = last;
    for line in text[last..].split_inclusive('\n') {
        if line.strip_prefix("%%").is_some_and(|said| said.trim_start().starts_with("kanban:settings")) {
            return at;
        }
        at += line.len();
    }
    text.len()
}

pub fn add_column(text: &str, title: &str) -> Option<String> {
    let (text, after) = text.split_at(columns_end(text));
    let gap = if after.is_empty() { "" } else { "\n" };
    let lead = if text.is_empty() || text.ends_with("\n\n") {
        ""
    } else if text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    (!title.trim().is_empty()).then(|| format!("{text}{lead}## {}\n{gap}{after}", title.trim()))
}

pub fn remove_column(text: &str, column: usize) -> Option<String> {
    let all = columns(text);
    let start = all.get(column)?.line.start;
    let end = all.get(column + 1).map_or_else(|| columns_end(text), |next| next.line.start);
    Some(format!("{}{}", &text[..start], &text[end..]))
}

pub fn walk(counts: &[usize], at: (usize, usize), by: (isize, isize)) -> (usize, usize) {
    let n = counts.len();
    let c = (at.0.min(n) as isize + by.0).clamp(0, n as isize) as usize;
    let last = counts.get(c).map_or(0, |k| k + 1);
    let r = (at.1.min(last) as isize + by.1).clamp(0, last as isize) as usize;
    (c, r)
}

pub fn carry(text: &str, at: (usize, usize), by: (isize, isize)) -> Option<(String, (usize, usize))> {
    let all = columns(text);
    let (c, r) = at;
    let len = all.get(c)?.cards.len();
    let i = r.checked_sub(1).filter(|&i| i < len)?;
    let (to, spot) = match by {
        (0, -1) => ((c, i.checked_sub(1)?), (c, r - 1)),
        (0, 1) if i + 1 < len => ((c, i + 2), (c, r + 1)),
        (dx, 0) if dx != 0 => {
            let next = c.checked_add_signed(dx)?;
            let k = i.min(all.get(next)?.cards.len());
            ((next, k), (next, k + 1))
        }
        _ => return None,
    };
    Some((move_card(text, (c, i), to)?, spot))
}

pub fn new_board() -> String {
    let columns = [tr("To do", "À faire"), tr("Doing", "En cours"), tr("Done", "Fait")]
        .map(|title| format!("## {title}\n\n"))
        .concat();
    format!(
        "---\nkanban: true\n---\n# {}\n\n{}",
        tr("Board", "Tableau"),
        columns.trim_end_matches('\n').to_string() + "\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOARD: &str = "---\nkanban: true\n---\n# Projet\n\n## À faire\n\n- [ ] Écrire\n    - [ ] un détail\n- [ ] Relire\n\n## En cours\n\n## Fait\n- [x] Planifier";

    #[test]
    fn reads_and_moves_cards() {
        assert!(is_board(BOARD) && is_board("---\nkanban-plugin: basic\n---\n") && !is_board("## À faire\n- [ ] x"));
        let all = columns(BOARD);
        let shape: Vec<(&str, Vec<(&str, bool)>)> =
            all.iter().map(|c| (c.title, c.cards.iter().map(|k| (k.text, k.done)).collect())).collect();
        assert_eq!(
            shape,
            [
                ("À faire", vec![("Écrire", false), ("Relire", false)]),
                ("En cours", vec![]),
                ("Fait", vec![("Planifier", true)])
            ]
        );
        let titles = |text: &str| {
            columns(text)
                .iter()
                .map(|c| c.cards.iter().map(|k| k.text.to_string()).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        };
        let moved = move_card(BOARD, (0, 0), (1, usize::MAX)).unwrap();
        assert_eq!(titles(&moved), [vec!["Relire"], vec!["Écrire"], vec!["Planifier"]]);
        assert!(
            moved.contains("## En cours\n- [ ] Écrire\n    - [ ] un détail\n\n## Fait")
                && !moved.contains("    - [ ] un détail\n- [ ] Relire")
        );
        let moved = move_card(&moved, (1, 0), (2, usize::MAX)).unwrap();
        assert!(moved.ends_with("- [x] Planifier\n- [ ] Écrire\n    - [ ] un détail\n"));
        assert_eq!(
            titles(&move_card(BOARD, (2, 0), (0, 1)).unwrap()),
            [vec!["Écrire", "Planifier", "Relire"], vec![], vec![]]
        );
        assert_eq!(titles(&move_card(BOARD, (0, 0), (0, 2)).unwrap())[0], ["Relire", "Écrire"]);
        assert_eq!(
            (move_card(BOARD, (0, 1), (0, 1)), move_card(BOARD, (0, 1), (0, 2)), move_card(BOARD, (5, 0), (0, 0))),
            (None, None, None)
        );
        assert!(
            tick(BOARD, (0, 1)).unwrap().contains("- [x] Relire")
                && tick(BOARD, (2, 0)).unwrap().ends_with("- [ ] Planifier")
        );
        assert!(add_card(BOARD, 1, " Coder ").unwrap().contains("## En cours\n- [ ] Coder\n\n## Fait"));
        assert!(add_card(BOARD, 2, "Fêter").unwrap().ends_with("- [x] Planifier\n- [ ] Fêter\n"));
        assert!(retitle(BOARD, (0, 1), "Relire deux fois").unwrap().contains("- [ ] Relire deux fois\n\n## En cours"));
        assert!(retitle(BOARD, (2, 0), "Prévoir").unwrap().ends_with("- [x] Prévoir"));
        assert_eq!(titles(&retitle(BOARD, (0, 0), " ").unwrap())[0], ["Relire"]);
        assert!(
            rename_column(BOARD, 1, "En route").unwrap().contains("\n## En route\n\n## Fait")
                && rename_column(BOARD, 1, "").is_none()
        );
        assert!(
            add_column(BOARD, "Plus tard").unwrap().ends_with("- [x] Planifier\n\n## Plus tard\n")
                && add_column(BOARD, " ").is_none()
        );
        assert_eq!(titles(&remove_column(BOARD, 0).unwrap()), [vec![], vec!["Planifier"]]);
        assert!(remove_column(BOARD, 0).unwrap().starts_with("---\nkanban: true\n---\n# Projet\n\n## En cours"));
        assert!(remove_column(BOARD, 2).unwrap().ends_with("## En cours\n\n") && remove_column(BOARD, 3).is_none());
        let fresh = new_board();
        assert!(
            is_board(&fresh)
                && columns(&fresh).iter().map(|c| c.title).collect::<Vec<_>>() == ["À faire", "En cours", "Fait"]
                && fresh.ends_with("## Fait\n")
        );
    }

    #[test]
    fn the_settings_of_the_plugin_stay_at_the_bottom() {
        let settings = "%% kanban:settings\n```\n{\"kanban-plugin\":\"basic\"}\n```\n%%";
        let text =
            format!("---\nkanban-plugin: basic\n---\n\n## A\n\n- [ ] un\n\n\n## B\n\n- [ ] deux\n\n\n\n{settings}");
        let removed = remove_column(&text, 1).unwrap();
        assert_eq!(removed, format!("---\nkanban-plugin: basic\n---\n\n## A\n\n- [ ] un\n\n\n{settings}"));
        let added = add_column(&text, "C").unwrap();
        assert!(added.ends_with(&format!("- [ ] deux\n\n\n\n## C\n\n{settings}")), "{added}");
        let none = remove_column(&removed, 0).unwrap();
        assert_eq!(none, format!("---\nkanban-plugin: basic\n---\n\n{settings}"));
        let again = add_column(&none, "D").unwrap();
        assert_eq!(again, format!("---\nkanban-plugin: basic\n---\n\n## D\n\n{settings}"));
    }

    #[test]
    fn the_header_counts_the_cards() {
        assert_eq!(tally(&columns(BOARD)), (2, 1));
        assert_eq!(tally(&columns("---\nkanban: true\n---\n")), (0, 0));
        assert_eq!(
            (summary(0, 0), summary(1, 1), summary(2, 2)),
            ("0 ouverte · 0 faite".into(), "1 ouverte · 1 faite".into(), "2 ouvertes · 2 faites".into())
        );
        assert_eq!(summary(1000, 100_000), "1\u{202f}000 ouvertes · 100\u{202f}000 faites");
        assert_eq!(
            (number(0), number(999), number(1_234_567)),
            ("0".into(), "999".into(), "1\u{202f}234\u{202f}567".into())
        );
        assert_eq!(
            (
                heading(BOARD),
                heading("# Un `titre`  \n"),
                heading("## Non"),
                heading("---\nkanban: true\n---\n\n#  \n")
            ),
            (Some("Projet"), Some("Un `titre`"), None, None)
        );
    }

    #[test]
    fn walks_the_board() {
        let counts = [2, 0, 1];
        let go = |at, by| walk(&counts, at, by);
        assert_eq!((go((0, 0), (0, 1)), go((0, 3), (0, 1)), go((0, 0), (0, -1))), ((0, 1), (0, 3), (0, 0)));
        assert_eq!((go((0, 2), (1, 0)), go((0, 3), (1, 0)), go((1, 1), (1, 0))), ((1, 1), (1, 1), (2, 1)));
        assert_eq!(
            (go((2, 2), (1, 0)), go((3, 0), (1, 0)), go((3, 0), (0, 1)), go((3, 0), (-1, 0))),
            ((3, 0), (3, 0), (3, 0), (2, 0))
        );
        assert_eq!(go((0, 1), (-1, 0)), (0, 1));
        assert_eq!((walk(&[], (0, 0), (1, 0)), walk(&[], (2, 5), (0, 1))), ((0, 0), (0, 0)));
        assert_eq!(walk(&counts, (1, 7), (0, 0)), (1, 1));
    }

    #[test]
    fn carries_cards() {
        let titles = |text: &str| {
            columns(text)
                .iter()
                .map(|c| c.cards.iter().map(|k| k.text.to_string()).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        };
        let (text, at) = carry(BOARD, (0, 1), (0, 1)).unwrap();
        assert_eq!((titles(&text)[0].clone(), at), (vec!["Relire".to_string(), "Écrire".to_string()], (0, 2)));
        let (text, at) = carry(&text, (0, 2), (1, 0)).unwrap();
        assert_eq!(
            (titles(&text), at),
            (vec![vec!["Relire".to_string()], vec!["Écrire".to_string()], vec!["Planifier".to_string()]], (1, 1))
        );
        let (text, at) = carry(&text, (1, 1), (1, 0)).unwrap();
        assert_eq!((titles(&text)[2].clone(), at), (vec!["Écrire".to_string(), "Planifier".to_string()], (2, 1)));
        assert!(
            carry(BOARD, (0, 1), (0, -1)).is_none()
                && carry(BOARD, (0, 2), (0, 1)).is_none()
                && carry(BOARD, (2, 1), (1, 0)).is_none()
        );
        assert!(
            carry(BOARD, (0, 1), (-1, 0)).is_none()
                && carry(BOARD, (0, 0), (0, 1)).is_none()
                && carry(BOARD, (0, 3), (1, 0)).is_none()
        );
    }

    const DETAILED: &str = "## A\n- [ ] One\n    of One\n- [ ] Two\n    of Two\n\n## B\n- [ ] Three\n    of Three\n";

    #[test]
    fn a_card_put_last_leaves_the_details_of_the_one_above() {
        let added = add_card(DETAILED, 0, "New").unwrap();
        assert!(added.contains("- [ ] Two\n    of Two\n- [ ] New\n"), "added:\n{added}");
        let moved = move_card(DETAILED, (0, 0), (1, usize::MAX)).unwrap();
        assert!(moved.ends_with("- [ ] Three\n    of Three\n- [ ] One\n    of One\n"), "moved:\n{moved}");
        let carried = carry(DETAILED, (0, 1), (0, 1)).unwrap().0;
        assert!(carried.contains("- [ ] Two\n    of Two\n- [ ] One\n    of One\n"), "carried:\n{carried}");
        let added = add_card(DETAILED.trim_end(), 1, "New").unwrap();
        assert!(added.ends_with("    of Three\n- [ ] New\n"), "added:\n{added}");
    }

    #[test]
    fn a_card_removed_takes_its_details_along() {
        let left = retitle(DETAILED, (0, 1), "").unwrap();
        assert_eq!(left, "## A\n- [ ] One\n    of One\n\n## B\n- [ ] Three\n    of Three\n");
    }
}
