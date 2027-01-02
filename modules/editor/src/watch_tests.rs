#![allow(non_snake_case)]

use std::fs;
use std::sync::mpsc::Receiver;

use tempfile::TempDir;

use super::*;

const SHORT: Duration = Duration::from_millis(5);
/// Only slow computers need much of it.
const PATIENCE: Duration = Duration::from_secs(30);

fn watch() -> (Watch, Receiver<()>) {
    let (sender, woken) = mpsc::channel();
    let watch = Watch::with_period(SHORT, move || {
        let _ = sender.send(());
    });
    (watch, woken)
}

#[test]
fn watch____file_changes_and_goes____wakes_once_each_time() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("a");
    fs::write(&path, "a").unwrap();
    let (watch, woken) = watch();

    watch.set_files(vec![(path.clone(), Stamp::of(&path))]);
    assert!(woken.recv_timeout(SHORT * 20).is_err());
    // At once, unlike writing, which begins with an empty file.
    let other = dir.path().join("b");
    fs::write(&other, "ab").unwrap();
    fs::rename(&other, &path).unwrap();
    woken.recv_timeout(PATIENCE).unwrap();
    assert!(woken.recv_timeout(SHORT * 20).is_err());
    fs::remove_file(&path).unwrap();

    woken.recv_timeout(PATIENCE).unwrap();
}

#[test]
fn watch____dropped____thread_ends() {
    let (watch, woken) = watch();

    drop(watch);

    // The thread has dropped the other end.
    assert_eq!(
        woken.recv_timeout(PATIENCE),
        Err(RecvTimeoutError::Disconnected)
    );
}
