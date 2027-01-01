use std::sync::OnceLock;

static FRENCH: OnceLock<bool> = OnceLock::new();

pub fn tr(en: &'static str, fr: &'static str) -> &'static str {
    #[cfg(any(test, feature = "testing"))]
    if ENGLISH.get() {
        return en;
    }
    if *FRENCH.get_or_init(|| cfg!(any(test, feature = "testing"))) { fr } else { en }
}

pub fn speak_english() -> bool {
    speak(false)
}

pub fn speak(french: bool) -> bool {
    choose(&FRENCH, french)
}

fn choose(cell: &OnceLock<bool>, french: bool) -> bool {
    let _ = cell.set(french);
    cell.get() == Some(&french)
}

#[cfg(any(test, feature = "testing"))]
thread_local! {
    static ENGLISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(any(test, feature = "testing"))]
pub fn in_english<T>(f: impl FnOnce() -> T) -> T {
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            ENGLISH.set(false);
        }
    }
    ENGLISH.set(true);
    let _back = Back;
    f()
}

pub fn io_reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    if e.get_ref().is_some() {
        return e.to_string();
    }
    match e.kind() {
        PermissionDenied => tr("permission denied", "permission refusée"),
        NotFound => tr("not found", "introuvable"),
        AlreadyExists => tr("this name is already taken", "ce nom est déjà pris"),
        ReadOnlyFilesystem => tr("the disk is read-only", "le disque est en lecture seule"),
        StorageFull => tr("the disk is full", "le disque est plein"),
        InvalidData => tr("not text (UTF-8)", "pas du texte (UTF-8)"),
        InvalidFilename => tr("invalid name", "nom invalide"),
        NotADirectory => tr("not a folder", "ce n'est pas un dossier"),
        IsADirectory => tr("this is a folder", "c'est un dossier"),
        DirectoryNotEmpty => tr("the folder is not empty", "le dossier n'est pas vide"),
        _ => return e.to_string(),
    }
    .to_string()
}

pub fn colon(name: impl std::fmt::Display, what: impl std::fmt::Display) -> String {
    format!("{name}{}{what}", tr(": ", " : "))
}

pub fn quoted(name: impl std::fmt::Display) -> String {
    let (open, close) = (tr("\"", "« "), tr("\"", " »"));
    format!("{open}{name}{close}")
}

pub fn number(n: usize) -> String {
    let digits = n.to_string();
    let sep = tr(",", "\u{202f}");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

pub fn plural(n: usize, one: (&'static str, &'static str), many: (&'static str, &'static str)) -> &'static str {
    if n < 2 && tr("en", "fr") == "fr" || n == 1 { tr(one.0, one.1) } else { tr(many.0, many.1) }
}

pub fn age(days: u64) -> String {
    let (n, en, fr) = match days {
        0 => return tr("today", "aujourd'hui").to_string(),
        1..=6 => (days, "d", "j"),
        7..=29 => (days / 7, "wk", "sem."),
        30..=364 => (days / 30, "mo", "mois"),
        _ => (days / 365, "y", if days < 730 { "an" } else { "ans" }),
    };
    format!("{n} {}", tr(en, fr))
}

pub fn time_name((hour, minute): (u32, u32)) -> String {
    format!("{hour:02}:{minute:02}")
}

pub fn date_name((year, month, day): (i32, u32, u32)) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'â' | 'ä' => out.push('a'),
            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
            'î' | 'ï' => out.push('i'),
            'ô' | 'ö' => out.push('o'),
            'ù' | 'û' | 'ü' => out.push('u'),
            'ç' => out.push('c'),
            'œ' => out.push_str("oe"),
            '’' => out.push('\''),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_language_is_chosen_once() {
        let cell = std::sync::OnceLock::new();
        assert!(super::choose(&cell, false));
        assert!(super::choose(&cell, false));
        assert!(!super::choose(&cell, true), "a language fixed earlier is not replaced");
        let early = std::sync::OnceLock::new();
        early.get_or_init(|| true);
        assert!(!super::choose(&early, false));
    }

    use super::*;

    #[test]
    fn nouns_agree_with_their_count() {
        let word = |n| plural(n, ("word", "mot"), ("words", "mots"));
        assert_eq!([0, 1, 2, 1000].map(word), ["mot", "mot", "mots", "mots"]);
        in_english(|| assert_eq!([0, 1, 2, 1000].map(word), ["words", "word", "words", "words"]));
    }

    #[test]
    fn a_message_has_the_marks_of_its_language() {
        let said = || colon(quoted("Plan"), "introuvable");
        assert_eq!((said(), in_english(said)), ("« Plan » : introuvable".into(), "\"Plan\": introuvable".into()));
    }

    #[test]
    fn tells_how_long_ago() {
        let said: Vec<String> = [0, 1, 6, 7, 29, 30, 364, 365, 729, 730, 100_000].map(age).into();
        assert_eq!(
            said,
            ["aujourd'hui", "1 j", "6 j", "1 sem.", "4 sem.", "1 mois", "12 mois", "1 an", "1 an", "2 ans", "273 ans"]
        );
    }

    #[test]
    fn tells_why_a_disk_operation_failed() {
        use std::io::{Error, ErrorKind};
        let os = std::fs::read(std::env::temp_dir().join("stacks-absent-ici/rien")).unwrap_err();
        assert_eq!(io_reason(&os), "introuvable");
        assert!(!io_reason(&os).contains("os error"));
        for (kind, said) in [
            (ErrorKind::PermissionDenied, "permission refusée"),
            (ErrorKind::NotFound, "introuvable"),
            (ErrorKind::StorageFull, "le disque est plein"),
            (ErrorKind::ReadOnlyFilesystem, "le disque est en lecture seule"),
        ] {
            assert_eq!(io_reason(&Error::from(kind)), said);
        }
        assert_eq!(io_reason(&Error::new(ErrorKind::AlreadyExists, "déjà pris")), "déjà pris");
        assert_eq!(io_reason(&Error::other("")), "");
        assert!(!io_reason(&Error::from(ErrorKind::TimedOut)).is_empty());
    }
}
