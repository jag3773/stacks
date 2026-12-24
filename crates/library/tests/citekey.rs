//! Citekeys, ported from the plugin's `citekey.test.ts`.

use library::citekey::{
    CitekeyInput, disambiguate, family_from_full_name, generate_citekey, parse_pattern, title_words,
};

const BBT: &str = "auth.lower + shorttitle(3, 3) + year";

fn key(title: &str, authors: &[&str], year: Option<i32>, pattern: &str) -> String {
    let authors: Vec<String> = authors.iter().map(|a| a.to_string()).collect();
    generate_citekey(&CitekeyInput { title, authors: &authors, year }, pattern).unwrap()
}

/// The keys expected are what Better BibTeX gives.
macro_rules! citekeys {
    ($($name:ident: $title:expr, $authors:expr, $year:expr, $expected:expr;)*) => {$(
        #[test]
        fn $name() {
            assert_eq!(key($title, &$authors, $year, BBT), $expected);
        }
    )*};
}

citekeys! {
    citekey_parks2414testimony2019:
        "24:14 - A Testimony to All Peoples", ["Parks", "Coles"], Some(2019), "parks2414Testimony2019";
    citekey_allenmissionarymethodsst2011:
        "Missionary Methods: St. Paul's or Ours?", ["Allen"], Some(2011), "allenMissionaryMethodsSt2011";
    citekey_covey7habitshighly2004:
        "The 7 habits of highly effective people: restoring the character ethic", ["Covey"], Some(2004),
        "covey7HabitsHighly2004";
    citekey_bankspaulsideacommunity2020:
        "Paul's Idea of Community", ["Banks"], Some(2020), "banksPaulsIdeaCommunity2020";
    citekey_10clientsidestorage:
        "10 Client-side Storage Options and When to Use Them - SitePoint", [], None, "10ClientsideStorage";
    citekey_18956googlellc2021:
        "18-956 Google LLC v. Oracle America, Inc. (04/05/2021)", [], Some(2021), "18956GoogleLLC2021";
    citekey_abbott_smithmanualgreeklexicon2000:
        "A Manual Greek Lexicon of the New Testament", ["Abbott-Smith"], Some(2000),
        "abbott-smithManualGreekLexicon2000";
    citekey_migdaldontusecosine2025:
        "Don't use cosine similarity carelessly", ["Migdał"], Some(2025), "migdalDontUseCosine2025";
    citekey_alexanderharmonyseekingcomputationsscience2009:
        "Harmony-Seeking Computations: a Science of Non-Classical Dynamics", ["Alexander"], Some(2009),
        "alexanderHarmonySeekingComputationsScience2009";
}

#[test]
fn title_words_apostrophes_hyphens_and_periods_join_colons_split() {
    assert_eq!(title_words("Amazon.com: Paul's Client-side 24:14"), ["Amazoncom", "Pauls", "Clientside", "24", "14"]);
}

#[test]
fn other_patterns() {
    let of = |pattern| key("The Forgotten Ways", &["Hirsch", "Catchim"], Some(2006), pattern);
    assert_eq!(of("auth + year"), "Hirsch2006");
    assert_eq!(of("authors(2).lower + '_' + veryshorttitle"), "hirschcatchim_Forgotten");
    // Modifiers apply to their own term only, as in Better BibTeX.
    assert_eq!(of("auth.upper + title"), "HIRSCHForgottenWays");
}

#[test]
fn missing_author_and_year_drop_out() {
    assert_eq!(key("Announcing the Android Ready SE Alliance", &[], None, BBT), "AnnouncingAndroidReady");
    assert_eq!(key("", &[], None, BBT), "untitled");
}

#[test]
fn bad_pattern_throws() {
    for bad in ["auth + nonsense(2)", "auth.title", "'open", "auth )"] {
        assert!(parse_pattern(bad).is_err(), "{bad}");
    }
}

#[test]
fn disambiguate_like_better_bibtex() {
    let taken = ["key2020", "key2020a"];
    assert_eq!(disambiguate("key2020", |k| taken.contains(&k)).unwrap(), "key2020b");
    assert_eq!(disambiguate("free", |k| taken.contains(&k)).unwrap(), "free");
}

#[test]
fn suffixes_go_on_past_z_and_end() {
    // `k` and the 26 one-letter suffixes are taken.
    assert_eq!(disambiguate("k", |k| k.len() < 3).unwrap(), "kaa");
    assert!(disambiguate("k", |_| true).is_err());
}

#[test]
fn family_names() {
    assert_eq!(family_from_full_name("Stan Parks"), "Parks");
    assert_eq!(family_from_full_name("Parks, Stan"), "Parks");
}
