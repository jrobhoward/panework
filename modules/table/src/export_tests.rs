#![allow(non_snake_case)]

use historian_data::{SECOND, Series};
use rstest::rstest;
use tempfile::TempDir;

use super::*;

#[rstest]
#[case("Pressure and 2 more", "Pressure and 2 more")]
#[case("in/out: 5", "in-out- 5")]
#[case(" .. ", "Values")]
fn file_name____title____is_possible_everywhere(#[case] title: &str, #[case] expected: &str) {
    assert_eq!(file_name(title), expected);
}

fn request() -> ValuesRequest {
    ValuesRequest {
        tags: vec!["a".to_owned()],
        from: 0,
        to: 10 * SECOND,
        points: 10,
    }
}

#[test]
fn write_file____values____replaces_the_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("values.csv");
    fs::write(
        &path,
        "much longer than what comes after it, and it must not stay at the end",
    )
    .unwrap();
    let series = Series {
        times: vec![SECOND],
        low: vec![2.5],
        high: vec![2.5],
        ..Series::default()
    };
    let values = Values {
        series: vec![Some(series)],
    };

    let result = write_file(&Encoded::new(&values).unwrap(), &request(), &path);

    assert_eq!(result, Ok((1, false)));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("time,UTC offset,a\r\n19"), "{text}");
    assert!(text.ends_with(",2.5\r\n"), "{text}");
}

#[test]
fn write_file____nonsense_or_no_place____fails_without_a_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("values.csv");
    let values = Encoded::new(&Values { series: vec![None] }).unwrap();
    let nonsense = Encoded::from_bytes(b"nonsense".to_vec());

    assert!(write_file(&nonsense, &request(), &path).is_err());
    assert!(write_file(&values, &request(), &dir.path().join("no/such/place")).is_err());

    assert!(!path.exists());
}
