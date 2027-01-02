#[derive(Default)]
pub struct Words(Vec<Word>);

enum Word {
    Bytes { lower: Box<[u8]>, fold: Box<[u8]>, rare: (usize, usize) },
    Pattern(regex::Regex),
}

impl Words {
    pub fn of(query: &str) -> Words {
        Words(query.split_whitespace().filter_map(|word| Word::of(&word.to_lowercase())).collect())
    }

    pub fn all_in(&self, text: &str) -> bool {
        self.0.iter().all(|word| word.find(text).is_some())
    }

    pub fn snippet(&self, body: &str) -> String {
        let Some(at) = self.0.first().and_then(|word| word.find(body)) else {
            return String::new();
        };
        let from = body[..at].rfind('\n').map_or(0, |i| i + 1);
        let line = body[from..].lines().next().unwrap_or_default();
        let col = body[from..at].chars().count();
        let chars: Vec<char> = line.chars().collect();
        let start = col.saturating_sub(24);
        let part: String = chars.iter().skip(start).take(80).collect();
        format!(
            "{}{}{}",
            if start > 0 { "…" } else { "" },
            part.trim(),
            if start + 80 < chars.len() { "…" } else { "" }
        )
    }
}

impl Word {
    fn of(word: &str) -> Option<Word> {
        let mut fold = Vec::with_capacity(word.len());
        for c in word.chars() {
            match c {
                'a'..='z' => fold.push(0x20),
                'à'..='þ' if c != '÷' => fold.extend([0, 0x20]),
                _ if c.to_uppercase().ne(std::iter::once(c)) => {
                    return regex::RegexBuilder::new(&regex::escape(word))
                        .case_insensitive(true)
                        .build()
                        .ok()
                        .map(Word::Pattern);
                }
                _ => fold.extend(std::iter::repeat_n(0, c.len_utf8())),
            }
        }
        let rarest = |but: Option<usize>| {
            word.bytes()
                .enumerate()
                .filter(|&(at, _)| Some(at) != but)
                .max_by_key(|&(_, byte)| rarity(byte))
                .map(|(at, _)| at)
        };
        let one = rarest(None)?;
        Some(Word::Bytes {
            lower: word.as_bytes().into(),
            fold: fold.into(),
            rare: (one, rarest(Some(one)).unwrap_or(one)),
        })
    }

    fn find(&self, text: &str) -> Option<usize> {
        match self {
            Word::Bytes { lower, fold, rare } => find_folded(text.as_bytes(), lower, fold, *rare),
            Word::Pattern(pattern) => pattern.find(text).map(|found| found.start()),
        }
    }
}

fn rarity(byte: u8) -> usize {
    const COMMON: &[u8] = b" \neasitnrulodcmp\xC3vqfbghjxyzwk";
    match byte {
        0x80.. => COMMON.iter().position(|&c| c == 0xC3).unwrap_or(0),
        _ => COMMON.iter().position(|&c| c == byte).unwrap_or(COMMON.len()),
    }
}

fn find_folded(text: &[u8], lower: &[u8], fold: &[u8], (one, two): (usize, usize)) -> Option<usize> {
    let places = (text.len() + 1).checked_sub(lower.len())?;
    let whole = |at: usize| {
        text[at..at + lower.len()].iter().zip(lower.iter().zip(fold)).all(|(&byte, (&low, &bit))| byte | bit == low)
    };
    let (ones, twos) = (&text[one..one + places], &text[two..two + places]);
    let (low_one, bit_one, low_two, bit_two) = (lower[one], fold[one], lower[two], fold[two]);
    let rare = |x: u8, y: u8| (x | bit_one == low_one) & (y | bit_two == low_two);
    const BLOCK: usize = 32;
    let ((blocks_one, rest_one), (blocks_two, rest_two)) = (ones.as_chunks::<BLOCK>(), twos.as_chunks::<BLOCK>());
    let mut at = 0;
    for (xs, ys) in blocks_one.iter().zip(blocks_two) {
        if xs.iter().zip(ys).fold(false, |any, (&x, &y)| any | rare(x, y))
            && let Some(found) = (0..BLOCK).find(|&i| rare(xs[i], ys[i]) && whole(at + i))
        {
            return Some(at + found);
        }
        at += BLOCK;
    }
    let (xs, ys) = (rest_one, rest_two);
    (0..xs.len()).find(|&i| rare(xs[i], ys[i]) && whole(at + i)).map(|found| at + found)
}

pub fn fuzzy(query: &str, name: &str) -> Option<i32> {
    if let Some(i) = name.find(query) {
        return Some(1000 - i as i32);
    }
    let mut chars = name.chars();
    for c in query.chars() {
        chars.find(|&x| x == c)?;
    }
    Some(-(name.len() as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_text_with_all_the_words() {
        let text = "# Groceries\n\n- Milk and PÂTÉ with Lemon\n";
        assert!(Words::of("pâté lemon").all_in(text));
        assert!(Words::of("Pâté LEMON").all_in(text));
        assert!(!Words::of("pâté butter").all_in(text));
        assert!(Words::of("c++ (a|b)").all_in("some C++ and (a|b)"));
        assert!(!Words::of("a|b").all_in("a or b"));
        assert!(!Words::of("a{b").all_in("A[B") && !Words::of("a@b").all_in("a`b") && !Words::of("÷").all_in("×"));
        assert!(Words::of("  ").all_in(text) && Words::of("  ").snippet(text).is_empty());
        assert!(!Words::of("lemonade").all_in("Lemon"));
        assert!(
            Words::of("lemon").all_in("LEMON") && Words::of("à").all_in("À") && Words::of("end").all_in("à THE END")
        );
    }

    #[test]
    fn finds_words_of_any_alphabet() {
        assert!(Words::of("日本").all_in("これは日本語です") && !Words::of("日本").all_in("これは本日です"));
        assert!(Words::of("ωμέγα").all_in("Το ΩΜΈΓΑ") && Words::of("привет").all_in("ПРИВЕТ, мир"));
        assert!(Words::of("œuvre").all_in("An ŒUVRE") && Words::of("straße").all_in("Die Straße"));
        assert_eq!(Words::of("мир").snippet("Раз\nПривет, МИР\n"), "Привет, МИР");
    }

    #[test]
    fn folded_search_matches_a_lowered_copy() {
        let letters: Vec<char> = "aAbBeEéÉàÀçÇzZ ÷×@`[{\n-7tTnN".chars().collect();
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        let (mut hits, mut misses) = (0, 0);
        for _ in 0..20_000 {
            let text: String = (0..next(40)).map(|_| letters[next(letters.len())]).collect();
            let word: String =
                (0..1 + next(4)).map(|_| letters[next(letters.len())]).filter(|c| !c.is_whitespace()).collect();
            if word.is_empty() {
                continue;
            }
            let found = Words::of(&word).0.first().and_then(|w| w.find(&text));
            assert_eq!(found, text.to_lowercase().find(&word.to_lowercase()), "{word:?} in {text:?}");
            *if found.is_some() { &mut hits } else { &mut misses } += 1;
        }
        assert!(hits > 2_000 && misses > 2_000, "{hits} found, {misses} not");
    }

    #[test]
    fn snippet_keeps_the_case_and_trims() {
        let body = "# Groceries\n\n- Milk and Pâté with Lemon\n";
        assert_eq!(Words::of("pâté").snippet(body), "- Milk and Pâté with Lemon");
        assert_eq!(Words::of("raw milk").snippet("Nothing\nThe RAW milk\nand some milk\n"), "The RAW milk");
        assert_eq!(Words::of("butter").snippet(body), "");
        let long = format!("{}Lemon{}", "a".repeat(100), "b".repeat(100));
        let cut = Words::of("lemon").snippet(&long);
        assert!(cut.starts_with('…') && cut.ends_with('…') && cut.contains("Lemon"));
    }

    #[test]
    fn ranks_matches() {
        assert!(fuzzy("cou", "courses") > fuzzy("cou", "the courses"));
        assert!(fuzzy("crs", "courses").is_some());
        assert!(fuzzy("crs", "courses") < fuzzy("ours", "courses"));
        assert_eq!(fuzzy("xyz", "courses"), None);
        assert!(fuzzy("", "courses").is_some());
    }
}
