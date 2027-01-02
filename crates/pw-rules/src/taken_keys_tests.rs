#![allow(non_snake_case)]

use super::*;

fn taken(keys: &[&str]) -> Vec<String> {
    let keys: Vec<String> = keys.iter().map(|&one| one.to_owned()).collect();
    taken_keys(&keys).iter().map(Shortcut::to_string).collect()
}

#[test]
fn taken_keys____ways_out_of_a_panel____are_never_taken() {
    let ways = ["F6", "Shift+F6", "F10", "Shift+F10", "Mod+Shift+P"];

    assert!(taken(&ways).is_empty());

    let others = ["Mod+P", "Mod+F6", "Mod+F", "F3"];
    assert_eq!(taken(&others), others);
}

#[test]
fn taken_keys____no_shortcuts____are_left_out() {
    assert_eq!(taken(&["", "Ctrl+F", "Mod+é", "Mod+B"]), ["Mod+B"]);
}

#[test]
fn taken_keys____very_many____are_cut_off() {
    assert_eq!(taken(&["Mod+F"; 1000]).len(), MAX_KEYS);
}
