#![allow(non_snake_case)]

use super::*;

#[test]
fn deserialize____fields_missing____are_the_usual_ones() {
    let settings: Settings = serde_json::from_str(r#"{ "origin": "postgres" }"#).unwrap();

    assert_eq!(settings.origin, Origin::Postgres);
    assert_eq!(settings.postgres, Postgres::default());
}

#[test]
fn serialize____settings____can_be_read_again() {
    let mut settings = Settings::default();
    settings.postgres.host = "db.example.com".to_owned();
    settings.postgres.port = 5433;

    let json = serde_json::to_string(&settings).unwrap();

    assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
}
