#![allow(non_snake_case)]

use super::*;

#[test]
fn get____several_changes____is_the_last_one() {
    let (sender, changes) = mpsc::channel();
    let mut theme = SystemTheme::new(changes);
    assert_eq!(theme.get(), None);

    for change in [Some(Theme::Dark), Some(Theme::Light)] {
        sender.send(change).unwrap();
    }

    assert_eq!(theme.get(), Some(Theme::Light));
    assert_eq!(theme.get(), Some(Theme::Light));
    sender.send(None).unwrap();
    assert_eq!(theme.get(), None);
    // The thread has ended.
    drop(sender);
    assert_eq!(theme.get(), None);
}
