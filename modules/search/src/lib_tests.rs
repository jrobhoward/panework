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
    let mut cache = Cache::new(notes());
    cache.search(query);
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
fn search____query_changes____finds_again() {
    let mut cache = Cache::new(notes());

    cache.search("dentist");
    assert_eq!(cache.found, [1]);
    cache.search("");

    assert_eq!(cache.found, [0, 1, 2]);
}
