#![allow(non_snake_case)]

use super::*;

#[test]
fn config____something_missing____says_what() {
    let mut settings = Settings::default();
    settings.host.clear();

    let error = settings.config(None).unwrap_err();

    assert_eq!(error.to_string(), "the name of the server is missing");
    assert!(!error.can_pass());
}

#[test]
fn config____no_user____is_the_one_of_the_computer() {
    let settings = Settings::default();

    let config = settings.config(Some("secret")).unwrap();

    assert_eq!(config.get_user(), None);
    assert_eq!(config.get_dbname(), Some("historian"));
    assert_eq!(config.get_password(), Some(&b"secret"[..]));
}

#[test]
fn is_local____several_hosts____are_told_apart() {
    let is_local = |host: &str| {
        let host = host.to_owned();
        Settings {
            host,
            ..Settings::default()
        }
        .is_local()
    };

    assert!(is_local("localhost") && is_local("127.0.0.1") && is_local("/var/run/postgresql"));
    assert!(!is_local("db.example.com") && !is_local("localhost.example.com"));
}
