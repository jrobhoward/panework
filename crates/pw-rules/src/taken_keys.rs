use pw_manifest::Shortcut;

/// Most keys that a panel can take.
const MAX_KEYS: usize = 100;

/// The shortcuts that a panel takes from the shell while it has the keyboard focus. Leaves out those with which the user
/// leaves a panel or finds a command, and texts that are no shortcuts.
#[must_use]
pub fn taken_keys(keys: &[String]) -> Vec<Shortcut> {
    let keys = keys.iter().take(MAX_KEYS);
    let keys = keys.filter_map(|text| Shortcut::try_from(text.clone()).ok());
    keys.filter(|keys| !is_way_out(keys)).collect()
}

/// Whether no panel can have these keys, so that the user can always get on without the mouse.
fn is_way_out(keys: &Shortcut) -> bool {
    match keys.key() {
        "F6" | "F10" => !keys.has_mod(),
        "P" => keys.has_mod() && keys.has_shift(),
        _ => false,
    }
}

#[cfg(test)]
#[path = "taken_keys_tests.rs"]
mod taken_keys_tests;
