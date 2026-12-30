#![allow(non_snake_case)]

use super::*;

fn found(query: &str) -> Vec<u64> {
    let texts = ["Café list: Blå Dør, Kaffe & Co", "Dentist on Thursday", ""];
    let notes = (1..).zip(texts).map(|(id, text)| Note {
        id,
        title: String::new(),
        text: text.to_owned(),
    });
    let found = find(notes.collect(), query);
    found.iter().map(|note| note.id).collect()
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
