use std::cell::RefCell;

thread_local! {
    /// What the panel that is drawn now takes.
    static TAKEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Adds keys for the frame that is drawn now. egui can draw it twice.
pub(crate) fn add(keys: &[&str]) {
    TAKEN.with_borrow_mut(|taken| {
        for key in keys {
            if !taken.iter().any(|one| one == key) {
                taken.push((*key).to_owned());
            }
        }
    });
}

/// Returns what was added since the last call.
pub(crate) fn take() -> Vec<String> {
    TAKEN.take()
}
