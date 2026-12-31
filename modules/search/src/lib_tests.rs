#![allow(non_snake_case)]

use super::*;

fn notes() -> Vec<Note> {
    let texts = ["Café list: Blå Dør, Kaffe & Co", "Dentist on Thursday", ""];
    let notes = (1..).zip(texts).map(|(id, text)| Note {
        id,
        title: String::new(),
        text: text.to_owned(),
    });
    notes.collect()
}

fn found(query: &str) -> Vec<u64> {
    found_with(query, Settings::default())
}

fn found_with(query: &str, settings: Settings) -> Vec<u64> {
    let mut cache = Cache::new(notes());
    cache.search(query, settings);
    cache.found.iter().map(|i| cache.notes[*i].id).collect()
}

#[test]
fn find____empty_query____gives_all_notes() {
    assert_eq!(found(" "), [1, 2, 3]);
}

#[test]
fn find____several_words____must_all_match_in_any_case() {
    assert_eq!(found("BLÅ café"), [1]);
    assert!(found("café dentist").is_empty());
}

#[test]
fn find____case_matters____needs_the_same_letters() {
    let settings = Settings { match_case: true };

    assert_eq!(found_with("Blå Café", settings), [1]);
    assert!(found_with("blå", settings).is_empty());
}

#[test]
fn restore_state____saved____has_the_same_settings() {
    let settings = Settings { match_case: true };
    let mut search = Search {
        settings,
        ..Search::default()
    };
    let saved = search.save_state();

    let mut restored = Search::default();
    restored.restore_state(&saved).unwrap();

    assert_eq!(restored.settings, settings);
}

#[test]
fn restore_state____not_usable____is_refused_and_changes_nothing() {
    let later = r#"{ "version": 2, "settings": { "match_case": true } }"#;
    for state in ["", "null", later] {
        let mut search = Search::default();

        assert!(search.restore_state(state.as_bytes()).is_err(), "{state}");
        assert_eq!(search.settings, Settings::default());
    }
}

#[test]
fn search____query_changes____finds_again() {
    let mut cache = Cache::new(notes());

    cache.search("dentist", Settings::default());
    assert_eq!(cache.found, [1]);
    cache.search("", Settings::default());

    assert_eq!(cache.found, [0, 1, 2]);
}
