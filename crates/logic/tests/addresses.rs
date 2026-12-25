//! A web address written as it is, in the middle of a sentence.

use logic::markdown::{Link, links};

fn addresses(line: &str) -> Vec<String> {
    let url = |link| if let Link::Url(url) = link { Some(url) } else { None };
    links(line).into_iter().filter_map(|(_, link)| url(link)).collect()
}

#[test]
fn the_punctuation_of_the_sentence_is_not_in_the_address() {
    for (line, address) in [
        ("1998. https://doi.org/10.1093/analys/58.1.7.", "https://doi.org/10.1093/analys/58.1.7"),
        ("See https://x.org/a, then go", "https://x.org/a"),
        ("(see https://x.org/a).", "https://x.org/a"),
        ("Is it https://x.org/a?!", "https://x.org/a"),
        ("He said \"https://x.org/a\"", "https://x.org/a"),
        ("**https://x.org/a**", "https://x.org/a"),
        ("https://x.org/", "https://x.org/"),
        ("https://x.org/a?b=c.d&e=f:g more", "https://x.org/a?b=c.d&e=f:g"),
        ("https://x.org/é…", "https://x.org/é"),
    ] {
        assert_eq!(addresses(line), [address], "{line}");
    }
}
