use super::*;

#[derive(PartialEq, Debug)]
pub enum Enter {
    Insert(String),
    Clear,
}

pub fn on_enter(line: &str, col: usize, in_code: bool) -> Enter {
    if let Some(bare) = line.strip_suffix('\r').filter(|bare| col <= bare.len()) {
        return match on_enter(bare, col, in_code) {
            Enter::Insert(text) => Enter::Insert(text.replacen('\n', "\r\n", 1)),
            clear => clear,
        };
    }
    let (kind, marker) = classify(line, in_code);
    let indent = &line[..indent_len(line)];
    let list = matches!(kind, Kind::Bullet | Kind::Ordered | Kind::Task(_) | Kind::Quote);
    if !list || col < marker {
        let keep = if col >= indent.len() { indent } else { "" };
        return Enter::Insert(format!("\n{keep}"));
    }
    if line[marker..].trim().is_empty() {
        return Enter::Clear;
    }
    let m = &line[indent.len()..marker];
    let next = match kind {
        Kind::Task(_) => format!("{}[ ] ", &m[..2]),
        Kind::Ordered => {
            let digits = m.len() - 2;
            let n: u64 = m[..digits].parse().unwrap_or(0);
            format!("{}{}", n + 1, &m[digits..])
        }
        _ => m.to_string(),
    };
    Enter::Insert(format!("\n{indent}{next}"))
}

pub fn fill(template: &str, title: &str, date: &str, time: &str) -> (String, usize) {
    let (mut out, mut cursor, mut rest) = (String::with_capacity(template.len()), None, template);
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            rest = &rest[open..];
            break;
        };
        match after[..close].trim().to_lowercase().as_str() {
            "title" => out.push_str(title),
            "date" => out.push_str(date),
            "time" => out.push_str(time),
            "cursor" => {
                cursor.get_or_insert(out.len());
            }
            _ => out.push_str(&rest[open..open + 2 + close + 2]),
        }
        rest = &after[close + 2..];
    }
    out.push_str(rest);
    let at = cursor.unwrap_or(out.len());
    (out, at)
}

pub fn templatize(text: &str) -> String {
    let start = front_matter(text);
    for line in walk(&text[start..]).filter(Line::outside) {
        if classify(line.text, false).0 == Kind::Heading(1) && line.text.trim_start().starts_with("# ") {
            let (at, end) = (start + line.at, start + line.at + line.text.len());
            return format!("{}# {{{{title}}}}{}", &text[..at], &text[end..]);
        }
    }
    format!("{}# {{{{title}}}}\n\n{}", &text[..start], &text[start..])
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListStyle {
    Text,
    Bullet,
    Ordered,
    Task,
}

pub fn restyle(block: &str, to: ListStyle) -> (String, Vec<(usize, usize)>) {
    let mut walked = walk(block);
    let lines: Vec<(&str, Option<Kind>)> = block
        .split('\n')
        .map(|line| {
            if !walked.next().is_none_or(|l| l.outside()) || line.trim().is_empty() {
                return (line, None);
            }
            let kind = classify(line, false).0;
            (line, matches!(kind, Kind::Para | Kind::Bullet | Kind::Ordered | Kind::Task(_)).then_some(kind))
        })
        .collect();
    let same = |kind: Kind| match to {
        ListStyle::Text => kind == Kind::Para,
        ListStyle::Bullet => kind == Kind::Bullet,
        ListStyle::Ordered => kind == Kind::Ordered,
        ListStyle::Task => matches!(kind, Kind::Task(_)),
    };
    let touched = lines.iter().filter_map(|(_, kind)| *kind);
    let target = if touched.clone().next().is_some() && touched.clone().all(same) { ListStyle::Text } else { to };
    let (mut out, mut spans) = (Vec::with_capacity(lines.len()), Vec::with_capacity(lines.len()));
    let mut counts: Vec<(usize, usize)> = Vec::new();
    for (line, kind) in lines {
        let Some(kind) = kind else {
            if !line.trim().is_empty() {
                counts.clear();
            }
            out.push(line.to_string());
            spans.push((0, 0));
            continue;
        };
        let indent = indent_len(line);
        let start = if kind == Kind::Para { indent } else { classify(line, false).1 };
        let pad = if target == ListStyle::Text { "" } else { &line[..indent] };
        let marker = match target {
            ListStyle::Text => String::new(),
            ListStyle::Bullet => "- ".to_string(),
            ListStyle::Task => format!("- [{}] ", if kind == Kind::Task(true) { 'x' } else { ' ' }),
            ListStyle::Ordered => {
                while counts.last().is_some_and(|&(level, _)| level > indent) {
                    counts.pop();
                }
                match counts.last_mut() {
                    Some((level, n)) if *level == indent => *n += 1,
                    _ => counts.push((indent, 1)),
                }
                format!("{}. ", counts.last().map_or(1, |c| c.1))
            }
        };
        spans.push((start, pad.len() + marker.len()));
        out.push(format!("{pad}{marker}{}", &line[start..]));
    }
    (out.join("\n"), spans)
}

pub fn renumber(text: &str, cursor: usize) -> Option<(String, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut starts = Vec::with_capacity(lines.len());
    let mut off = 0;
    for l in &lines {
        starts.push(off);
        off += l.len() + 1;
    }
    let cur = starts.partition_point(|&s| s <= cursor).saturating_sub(1);
    let ordered = |i: usize| classify(lines[i], false).0 == Kind::Ordered;
    let anchor = [cur, cur + 1].into_iter().find(|&i| i < lines.len() && ordered(i))?;
    let level = indent_len(lines[anchor]);
    let member = |i: usize| {
        let l = lines[i];
        (ordered(i) && indent_len(l) == level) || (!l.trim().is_empty() && indent_len(l) > level)
    };
    let mut first = anchor;
    while first > 0 && member(first - 1) {
        first -= 1;
    }
    let mut last = anchor;
    while last + 1 < lines.len() && member(last + 1) {
        last += 1;
    }

    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    let mut new_cursor = cursor as isize;
    let mut number = None;
    let mut changed = false;
    for i in first..=last {
        let l = lines[i];
        if !(ordered(i) && indent_len(l) == level) {
            continue;
        }
        let digits = l[level..].bytes().take_while(u8::is_ascii_digit).count();
        let n = match number {
            None => l[level..level + digits].parse::<u64>().unwrap_or(1),
            Some(prev) => prev + 1,
        };
        number = Some(n);
        let fixed = format!("{}{}{}", &l[..level], n, &l[level + digits..]);
        if fixed != l {
            if cursor > starts[i] + level {
                new_cursor += fixed.len() as isize - l.len() as isize;
            }
            out[i] = fixed;
            changed = true;
        }
    }
    changed.then(|| (out.join("\n"), new_cursor.max(0) as usize))
}
