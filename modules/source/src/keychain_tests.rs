#![allow(non_snake_case)]

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

/// A keychain in memory, for tests of everything else.
#[derive(Default)]
pub(crate) struct TestKeychain {
    pub(crate) passwords: Mutex<HashMap<String, String>>,
    /// How often it was asked for one.
    pub(crate) reads: AtomicU32,
    /// Whether it can't be used, as if the user had not unlocked it.
    pub(crate) is_locked: bool,
    /// Writing waits as long as somebody holds this, as if the user was asked to unlock it.
    pub(crate) question: Mutex<()>,
}

impl Keychain for TestKeychain {
    fn read(&self, settings: &Settings) -> Result<Option<String>, String> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        if self.is_locked {
            return Err("it is locked".to_owned());
        }
        let passwords = self.passwords.lock().unwrap();
        Ok(passwords.get(&account(settings)).cloned())
    }

    fn write(&self, settings: &Settings, password: &str) -> Result<(), String> {
        let _question = self.question.lock().unwrap();
        if self.is_locked {
            return Err("it is locked".to_owned());
        }
        let mut passwords = self.passwords.lock().unwrap();
        passwords.insert(account(settings), password.to_owned());
        Ok(())
    }
}

#[test]
fn account____other_server_or_user____is_another_one() {
    let settings = Settings::default();
    let mut other_server = settings.clone();
    other_server.host = "db.example.com".to_owned();
    let mut other_user = settings.clone();
    other_user.user = "reader".to_owned();

    assert_eq!(account(&settings), "@localhost:5432/historian");
    assert_eq!(account(&other_server), "@db.example.com:5432/historian");
    assert_eq!(account(&other_user), "reader@localhost:5432/historian");
}

/// Writes to the keychain of whoever runs it. `docs/POSTGRES.md` says how to give it one of its own.
#[test]
#[ignore = "changes the keychain, see docs/POSTGRES.md"]
fn write____system_keychain____can_be_read_again() {
    let mut settings = Settings::default();
    settings.database = "panework_test".to_owned();
    assert_eq!(SystemKeychain.read(&settings), Ok(None));

    SystemKeychain.write(&settings, "first").unwrap();
    SystemKeychain.write(&settings, "sécond").unwrap();
    let read = SystemKeychain.read(&settings);
    entry(&settings).unwrap().delete_credential().unwrap();

    assert_eq!(read, Ok(Some("sécond".to_owned())));
    assert_eq!(SystemKeychain.read(&settings), Ok(None));
}
