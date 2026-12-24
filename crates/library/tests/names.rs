//! People's names, ported from the plugin's `names.test.ts`.

use library::{
    citekey::family_from_full_name,
    names::{PersonName, display_name, name_from_value, name_value, names_from_property, parse_name, sort_form},
};
use logic::front::PropertyValue;

/// A name from its parts, empty ones left out: given, particle, family, suffix.
fn person(given: &str, particle: &str, family: &str, suffix: &str) -> PersonName {
    let part = |s: &str| (!s.is_empty()).then(|| s.to_string());
    PersonName {
        given: part(given),
        particle: part(particle),
        family: part(family),
        suffix: part(suffix),
        literal: None,
    }
}

#[test]
fn names_in_display_order_split_into_given_and_family() {
    assert_eq!(parse_name("Jane Doe"), person("Jane", "", "Doe", ""));
    assert_eq!(parse_name("Ludwig van Beethoven"), person("Ludwig", "van", "Beethoven", ""));
    assert_eq!(parse_name("Martin Luther King Jr."), person("Martin Luther", "", "King", "Jr."));
    assert_eq!(parse_name("Charles de la Fontaine"), person("Charles", "de la", "Fontaine", ""));
}

#[test]
fn sort_order_braces_and_organizations() {
    assert_eq!(parse_name("García Márquez, Gabriel"), person("Gabriel", "", "García Márquez", ""));
    assert_eq!(parse_name("King, Jr., Martin Luther"), person("Martin Luther", "", "King", "Jr."));
    assert_eq!(parse_name("van Gogh, Vincent"), person("Vincent", "van", "Gogh", ""));
    for (written, whole) in [
        ("{Mission Network News}", "Mission Network News"),
        ("World Health Organization", "World Health Organization"),
        ("unfoldingWord", "unfoldingWord"),
    ] {
        assert_eq!(parse_name(written), PersonName::literal(whole));
    }
}

#[test]
fn display_and_sort_forms() {
    let n = person("Gabriel", "", "García Márquez", "");
    assert_eq!(display_name(&n), "Gabriel García Márquez");
    assert_eq!(sort_form(&n), "García Márquez, Gabriel");
    assert_eq!(sort_form(&PersonName::literal("WHO")), "{WHO}");
    assert_eq!(sort_form(&person("Martin Luther", "", "King", "Jr.")), "King, Jr., Martin Luther");
}

#[test]
fn property_values_carry_the_sort_form_only_when_the_display_form_would_split_differently() {
    let jane = person("Jane", "", "Doe", "");
    let gabriel = person("Gabriel", "", "García Márquez", "");
    assert_eq!(name_value(&jane, true), "[[Jane Doe]]");
    assert_eq!(name_value(&jane, false), "Jane Doe");
    assert_eq!(name_value(&gabriel, true), "[[Gabriel García Márquez|García Márquez, Gabriel]]");
    assert_eq!(name_value(&gabriel, false), "García Márquez, Gabriel");
    assert_eq!(
        name_value(&PersonName::literal("Elevation Worship"), true),
        "[[Elevation Worship|{Elevation Worship}]]"
    );
    assert_eq!(name_value(&PersonName::literal("World Health Organization"), true), "[[World Health Organization]]");
    // Characters that would break the link are dropped.
    assert_eq!(name_value(&person("Ann/Marie", "", "Smith", ""), true), "[[Ann Marie Smith]]");
}

#[test]
fn names_read_back_from_property_values() {
    for n in [
        person("Jane", "", "Doe", ""),
        person("Gabriel", "", "García Márquez", ""),
        PersonName::literal("Elevation Worship"),
        person("Martin Luther", "", "King", "Jr."),
    ] {
        for as_link in [true, false] {
            let back = name_from_value(&name_value(&n, as_link));
            assert_eq!(display_name(&back), display_name(&n), "{n:?} {as_link}");
            assert_eq!(sort_form(&back), sort_form(&n));
        }
    }
    // An ordinary alias is display text.
    assert_eq!(name_from_value("[[Jane Doe|Janie]]").family.as_deref(), Some("Doe"));
    let shown = |v: PropertyValue| names_from_property(&v).iter().map(display_name).collect::<Vec<_>>();
    let list = ["[[Jane Doe]]", "", "Bo Chen"].map(String::from).to_vec();
    assert_eq!(shown(list.into()), ["Jane Doe", "Bo Chen"]);
    assert_eq!(shown("Jane Doe".into()), ["Jane Doe"]);
    assert!(shown(PropertyValue::Null).is_empty());
}

#[test]
fn citekey_family_names_follow_the_same_rules() {
    for (name, family) in [
        ("Andy Weir", "Weir"),
        ("Weir, Andy", "Weir"),
        ("Martin Luther King Jr.", "King"),
        ("{Barna Group}", "Barna Group"),
        ("Plato", "Plato"),
    ] {
        assert_eq!(family_from_full_name(name), family);
    }
}
