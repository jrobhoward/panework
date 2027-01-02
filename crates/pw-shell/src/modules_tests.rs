#![allow(non_snake_case)]

use proptest::prelude::*;

use super::*;

#[test]
fn for_host____some_turned_off____has_only_those() {
    let mut choices = ModuleChoices::default().without("a");
    choices.on.insert("b".to_owned(), true);
    choices.files.insert("c".to_owned(), "c-2.rbp".to_owned());
    choices
        .shortcuts
        .insert("F5".to_owned(), "c.run".to_owned());

    let decoded = ModuleChoices::decode(&choices.encode().unwrap()).unwrap();

    assert_eq!(decoded, choices);
    let for_host = decoded.for_host(&BTreeSet::new());
    assert_eq!(for_host.off.into_iter().collect::<Vec<_>>(), ["a"]);
    assert_eq!(for_host.files["c"], "c-2.rbp");
}

#[test]
fn for_host____off_at_first____is_off_until_the_user_wants_it() {
    let off_at_first = ["a", "b"].map(str::to_owned).into();
    let mut choices = ModuleChoices::default().without("c");
    let off = |choices: &ModuleChoices| {
        let off = choices.for_host(&off_at_first).off.into_iter();
        off.collect::<Vec<_>>()
    };
    assert_eq!(off(&choices), ["a", "b", "c"]);

    choices.on.insert("a".to_owned(), true);

    assert_eq!(off(&choices), ["b", "c"]);
}

#[test]
fn decode____unusable____is_an_error() {
    let later = r#"{ "version": 2, "on": {}, "files": {}, "shortcuts": {} }"#;
    for json in ["", "junk", "{}", later] {
        assert!(ModuleChoices::decode(json.as_bytes()).is_err(), "{json}");
    }
}

proptest! {
    #[test]
    fn decode____arbitrary_bytes____does_not_panic(bytes: Vec<u8>) {
        let _ = ModuleChoices::decode(&bytes);
    }
}
