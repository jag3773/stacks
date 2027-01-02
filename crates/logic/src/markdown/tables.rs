use super::*;

pub fn bars(line: &str) -> Vec<usize> {
    let b = line.as_bytes();
    let mut bars = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'[' if line[i..].starts_with("[[") => i += line[i..].find("]]").unwrap_or(0),
            b'|' => bars.push(i),
            _ => {}
        }
        i += 1;
    }
    bars
}

pub fn cells(line: &str) -> Vec<Range<usize>> {
    let mut bars = bars(line);
    if bars.last().is_some_and(|&last| !line[last + 1..].trim().is_empty()) {
        bars.push(line.len());
    }
    bars.windows(2)
        .map(|pair| {
            let cell = &line[pair[0] + 1..pair[1]];
            let lead = if cell.trim().is_empty() { cell.len().min(1) } else { indent_len(cell) };
            let start = pair[0] + 1 + lead;
            start..start + cell.trim().len()
        })
        .collect()
}

pub fn is_dashes(row: &[String]) -> bool {
    !row.is_empty() && row.iter().all(|c| c.contains('-') && c.chars().all(|x| matches!(x, '-' | ':')))
}

pub fn table(block: &str) -> (Vec<Vec<String>>, bool) {
    let mut rows: Vec<Vec<String>> =
        block.lines().map(|l| cells(l).into_iter().map(|r| l[r].to_string()).collect()).collect();
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let added = rows.len() < 2 || !is_dashes(&rows[1]);
    if added {
        rows.insert(rows.len().min(1), vec!["---".to_string(); cols]);
    }
    rows.iter_mut().for_each(|row| row.resize(cols, String::new()));
    rows[1].iter_mut().filter(|c| c.is_empty()).for_each(|c| *c = "---".to_string());
    (rows, added)
}

pub fn cell_text(text: &str) -> String {
    let text = text.trim_matches(['\n', '\r']);
    let joined = text.split(['\n', '\r']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    joined.replace('\t', " ").replace("\\|", "|").replace('|', "\\|")
}

pub fn paste_grid(text: &str) -> Option<Vec<Vec<String>>> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let markdown = !lines.is_empty() && lines.iter().all(|l| l.trim_start().starts_with('|') && bars(l).len() >= 2);
    let rows: Vec<Vec<String>> = if markdown {
        let mut rows: Vec<Vec<String>> =
            lines.iter().map(|l| cells(l).into_iter().map(|r| l[r].to_string()).collect()).collect();
        if rows.get(1).is_some_and(|row| is_dashes(row)) {
            rows.remove(1);
        }
        rows
    } else if lines.iter().any(|l| l.contains('\t')) {
        lines.iter().map(|l| l.split('\t').map(cell_text).collect()).collect()
    } else {
        return None;
    };
    (!rows.is_empty()).then_some(rows)
}

pub fn grid_markdown(cells: &[Vec<String>]) -> String {
    let block: Vec<String> = cells
        .iter()
        .map(|row| format!("| {} |", row.iter().map(|c| cell_text(c)).collect::<Vec<_>>().join(" | ")))
        .collect();
    if block.is_empty() {
        return String::new();
    }
    format_table(&table(&block.join("\n")).0, "")
}

pub fn paste_table(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 2 {
        return None;
    }
    let block = if lines.iter().all(|l| l.trim_start().starts_with('|')) {
        lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join("\n")
    } else {
        let grid = paste_grid(text)?;
        let cols = grid[0].len();
        if cols < 2 || grid.iter().any(|row| row.len() != cols) || lines.iter().all(|l| l.starts_with('\t')) {
            return None;
        }
        grid.iter().map(|row| format!("| {} |", row.join(" | "))).collect::<Vec<_>>().join("\n")
    };
    Some(format_table(&table(&block).0, ""))
}

pub fn new_table(cols: usize, rows: usize) -> Vec<Vec<String>> {
    table(&vec![format!("{}|", "| ".repeat(cols)); rows].join("\n")).0
}

pub(super) fn split_grid(rows: &[Vec<String>]) -> (Vec<Vec<String>>, Vec<String>) {
    let visible = rows.iter().enumerate().filter(|(i, _)| *i != 1).map(|(_, row)| row.clone()).collect();
    (visible, rows.get(1).cloned().unwrap_or_default())
}

pub(super) fn join_grid(mut visible: Vec<Vec<String>>, dashes: Vec<String>) -> Option<Vec<Vec<String>>> {
    if visible.is_empty() || dashes.is_empty() {
        return None;
    }
    visible.insert(1.min(visible.len()), dashes);
    Some(visible)
}

pub fn visible_rows(rows: &[Vec<String>]) -> usize {
    rows.len().saturating_sub(1)
}

pub type Scopes = (Vec<Scope>, Vec<Scope>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Label {
    Text(String, Option<usize>),
    Place(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Table,
    Row(Label),
    Column(Label),
    Header(usize),
    Cell(usize, usize),
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = |f: &mut std::fmt::Formatter<'_>, kind: &str, label: &Label| match label {
            Label::Text(text, None) => write!(f, "{kind} {text}"),
            Label::Text(text, Some(nth)) => write!(f, "{kind} {text} ({nth})"),
            Label::Place(n) => write!(f, "{kind} {n}"),
        };
        match self {
            Scope::Table => f.write_str("Table"),
            Scope::Row(l) => label(f, "Row", l),
            Scope::Column(l) => label(f, "Column", l),
            Scope::Header(c) => write!(f, "Header {}", column_letters(*c)),
            Scope::Cell(c, r) => write!(f, "Cell {}{r}", column_letters(*c)),
        }
    }
}

impl Scope {
    pub fn written(&self) -> String {
        let label = |kind: &str, label: &Label| match label {
            Label::Text(text, None) => format!("{kind} \"{text}\""),
            Label::Text(text, Some(nth)) => format!("{kind} \"{text}\" ({nth})"),
            Label::Place(n) => format!("{kind} {n}"),
        };
        match self {
            Scope::Row(l) => label("Row", l),
            Scope::Column(l) => label("Column", l),
            other => other.to_string(),
        }
    }

    pub fn opening(&self) -> String {
        format!("{{>>{}: ", self.written())
    }

    pub fn said<'a>(&self, body: &'a str) -> Option<&'a str> {
        body.strip_prefix(&format!("{}: ", self.written()))
    }

    pub fn parse(said: &str) -> Option<(Scope, &str)> {
        if let Some(rest) = said.strip_prefix("Table: ") {
            return Some((Scope::Table, rest));
        }
        let (make, tail): (fn(Label) -> Scope, &str) = match (said.strip_prefix("Row "), said.strip_prefix("Column ")) {
            (Some(t), _) => (Scope::Row, t),
            (_, Some(t)) => (Scope::Column, t),
            _ => return None,
        };
        let digits = |t: &str| t.bytes().take_while(u8::is_ascii_digit).count();
        let Some(quoted) = tail.strip_prefix('"') else {
            let n = digits(tail);
            let rest = tail[n..].strip_prefix(": ").filter(|_| n > 0)?;
            return Some((make(Label::Place(tail[..n].parse().ok()?)), rest));
        };
        let plain = quoted.find("\": ").map(|i| (i, i + 3, None));
        let numbered = quoted.match_indices("\" (").find_map(|(i, _)| {
            let after = i + 3 + digits(&quoted[i + 3..]);
            (after > i + 3 && quoted[after..].starts_with("): "))
                .then(|| (i, after + 3, quoted[i + 3..after].parse().ok()))
        });
        let (i, rest, nth) = [plain, numbered].into_iter().flatten().min_by_key(|(i, ..)| *i)?;
        Some((make(Label::Text(quoted[..i].to_string(), nth)), &quoted[rest..]))
    }
}

pub fn scopes(rows: &[Vec<String>]) -> Scopes {
    let first = |v: usize| rows[if v == 0 { 0 } else { v + 1 }].first().map_or("", |c| c.as_str());
    let named = |text: &str, place: usize, nth: Option<usize>| {
        if text.is_empty() { Label::Place(place) } else { Label::Text(text.to_string(), nth) }
    };
    let tall = if rows.len() > 1 { visible_rows(rows) } else { rows.len() };
    let mut total: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    (0..tall).for_each(|v| *total.entry(first(v)).or_default() += 1);
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let names = (0..tall)
        .map(|v| {
            let nth = seen.entry(first(v)).or_default();
            *nth += 1;
            Scope::Row(named(first(v), v + 1, (total[first(v)] > 1).then_some(*nth)))
        })
        .collect();
    let cols = rows.first().map_or(Vec::new(), |head| {
        head.iter().enumerate().map(|(c, text)| Scope::Column(named(text, c + 1, None))).collect()
    });
    (names, cols)
}

pub fn keys(rows: &[Vec<String>]) -> (Vec<String>, Vec<String>) {
    let shown = rows.iter().enumerate().filter(|(i, _)| *i != 1).map(|(_, r)| r);
    (shown.map(|r| r.first().cloned().unwrap_or_default()).collect(), rows.first().cloned().unwrap_or_default())
}

pub fn track(old: &[String], new: &[String]) -> Vec<Option<usize>> {
    let mut taken = vec![false; new.len()];
    old.iter()
        .map(|item| {
            let at = (0..new.len()).find(|&i| !taken[i] && new[i] == *item)?;
            taken[at] = true;
            Some(at)
        })
        .collect()
}

pub fn retarget(
    lines: &[&str],
    old: &Scopes,
    new: &Scopes,
    (rows, cols): (&[Option<usize>], &[Option<usize>]),
    table_gone: bool,
) -> Vec<Option<String>> {
    lines
        .iter()
        .map(|line| {
            let indent = &line[..line.len() - line.trim_start().len()];
            let Some(body) = line.trim().strip_prefix("{>>") else { return Some(line.to_string()) };
            if Scope::Table.said(body).is_some() {
                return (!table_gone).then(|| line.to_string());
            }
            let hit = [(&old.0, rows, &new.0), (&old.1, cols, &new.1)].into_iter().find_map(|(names, moved, fresh)| {
                names.iter().enumerate().find_map(|(i, name)| {
                    name.said(body).map(|rest| (moved.get(i).copied().flatten().and_then(|j| fresh.get(j)), rest))
                })
            });
            match hit {
                None => Some(line.to_string()),
                Some((Some(name), rest)) if !table_gone => Some(format!("{indent}{}{rest}", name.opening())),
                Some(_) => None,
            }
        })
        .collect()
}

pub fn insert_row(rows: &[Vec<String>], at: usize) -> Vec<Vec<String>> {
    let (mut visible, dashes) = split_grid(rows);
    visible.insert(at.clamp(1, visible.len()), vec![String::new(); dashes.len()]);
    join_grid(visible, dashes).unwrap_or_default()
}

pub fn insert_col(rows: &[Vec<String>], at: usize) -> Vec<Vec<String>> {
    let mut rows = rows.to_vec();
    for (i, row) in rows.iter_mut().enumerate() {
        row.insert(at.min(row.len()), if i == 1 { "---" } else { "" }.to_string());
    }
    rows
}

pub fn delete_rows(rows: &[Vec<String>], range: std::ops::Range<usize>) -> Option<Vec<Vec<String>>> {
    let (visible, dashes) = split_grid(rows);
    let kept = visible.into_iter().enumerate().filter(|(i, _)| !range.contains(i)).map(|(_, row)| row).collect();
    join_grid(kept, dashes)
}

pub fn delete_cols(rows: &[Vec<String>], range: std::ops::Range<usize>) -> Option<Vec<Vec<String>>> {
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.iter().enumerate().filter(|(c, _)| !range.contains(c)).map(|(_, cell)| cell.clone()).collect())
        .collect();
    rows.first().is_some_and(|row| !row.is_empty()).then_some(rows)
}

pub fn move_row(rows: &[Vec<String>], from: usize, to: usize) -> Vec<Vec<String>> {
    let (mut visible, dashes) = split_grid(rows);
    if from < visible.len() {
        let row = visible.remove(from);
        visible.insert(to.min(visible.len()), row);
    }
    join_grid(visible, dashes).unwrap_or_default()
}

pub fn move_col(rows: &[Vec<String>], from: usize, to: usize) -> Vec<Vec<String>> {
    let mut rows = rows.to_vec();
    for row in &mut rows {
        if from < row.len() {
            let cell = row.remove(from);
            row.insert(to.min(row.len()), cell);
        }
    }
    rows
}

pub fn duplicate_row(rows: &[Vec<String>], r: usize) -> Vec<Vec<String>> {
    let (mut visible, dashes) = split_grid(rows);
    if let Some(row) = visible.get(r).cloned() {
        visible.insert(r + 1, row);
    }
    join_grid(visible, dashes).unwrap_or_default()
}

pub fn duplicate_col(rows: &[Vec<String>], c: usize) -> Vec<Vec<String>> {
    let mut rows = rows.to_vec();
    for row in &mut rows {
        if let Some(cell) = row.get(c).cloned() {
            row.insert(c + 1, cell);
        }
    }
    rows
}

pub fn sort_rows(rows: &[Vec<String>], c: usize, ascending: bool) -> Vec<Vec<String>> {
    let (mut visible, dashes) = split_grid(rows);
    let blank = |row: &Vec<String>| row.get(c).is_none_or(|cell| cell.trim().is_empty());
    visible[1..].sort_by(|a, b| {
        let order = cell_order(a.get(c).map_or("", |s| s), b.get(c).map_or("", |s| s));
        match (blank(a), blank(b)) {
            (true, true) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            _ => {
                if ascending {
                    order
                } else {
                    order.reverse()
                }
            }
        }
    });
    join_grid(visible, dashes).unwrap_or_default()
}

pub fn transpose(rows: &[Vec<String>]) -> Vec<Vec<String>> {
    let (visible, dashes) = split_grid(rows);
    let flipped: Vec<Vec<String>> = (0..dashes.len())
        .map(|c| visible.iter().map(|row| row.get(c).cloned().unwrap_or_default()).collect())
        .collect();
    let cols = flipped.first().map_or(0, Vec::len);
    join_grid(flipped, vec!["---".to_string(); cols]).unwrap_or_default()
}

pub(super) fn columns(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

pub(super) const ALIGNED: usize = 100;

pub fn format_table(rows: &[Vec<String>], indent: &str) -> String {
    let shown: Vec<Vec<usize>> = rows.iter().map(|row| row.iter().map(|cell| columns(cell)).collect()).collect();
    let cols = rows.first().map_or(0, Vec::len);
    let mut widths: Vec<usize> = (0..cols)
        .map(|c| shown.iter().enumerate().filter(|(i, _)| *i != 1).map(|(_, row)| row[c]).max().unwrap_or(0).max(3))
        .collect();
    if widths.iter().map(|w| w + 3).sum::<usize>() + 1 > ALIGNED {
        widths.fill(0);
    }
    let mut text = String::with_capacity(rows.len() * (indent.len() + widths.iter().sum::<usize>() + 3 * cols + 2));
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(indent);
        text.push('|');
        for (c, cell) in row.iter().enumerate() {
            text.push(' ');
            if i == 1 {
                let (left, right) = (cell.starts_with(':'), cell.len() > 1 && cell.ends_with(':'));
                text.push_str(if left { ":" } else { "" });
                text.extend(std::iter::repeat_n('-', widths[c].max(3) - left as usize - right as usize));
                text.push_str(if right { ":" } else { "" });
            } else {
                text.push_str(cell);
                text.extend(std::iter::repeat_n(' ', widths[c].saturating_sub(shown[i][c])));
            }
            text.push_str(" |");
        }
    }
    text
}
