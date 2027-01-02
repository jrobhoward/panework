#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

fn series(times: &[Time], low: &[f64], high: &[f64]) -> Values {
    Values {
        series: vec![Some(Series {
            unit: "bar".to_owned(),
            is_reduced: true,
            times: times.to_vec(),
            low: low.to_vec(),
            high: high.to_vec(),
        })],
    }
}

fn request(tags: usize, from: Time, to: Time, points: u32) -> ValuesRequest {
    ValuesRequest {
        tags: vec!["a".to_owned(); tags],
        from,
        to,
        points,
    }
}

/// Modules are built at different times, so these bytes may only change with the version of the service.
#[test]
fn messages____encoded____have_pinned_bytes() {
    let tags = TagList {
        tags: vec![Tag {
            name: "A/b".to_owned(),
            unit: "m".to_owned(),
            description: String::new(),
        }],
    };
    let request = request(1, -1, 300, 7);
    let values = series(&[1, 2], &[0.5, f64::NAN], &[1.0, f64::NAN]);
    let view = View {
        title: "T".to_owned(),
        tags: vec!["A/b".to_owned()],
        from: 0,
        to: 1,
    };

    assert_eq!(tags.encode().unwrap(), [1, 3, b'A', b'/', b'b', 1, b'm', 0]);
    assert_eq!(request.encode().unwrap(), [1, 1, b'a', 1, 0xd8, 4, 7]);
    let mut expected = vec![1, 1, 3, b'b', b'a', b'r', 1, 2, 2, 4, 2];
    for value in [0.5, f64::NAN] {
        expected.extend(value.to_le_bytes());
    }
    expected.push(2);
    for value in [1.0, f64::NAN] {
        expected.extend(value.to_le_bytes());
    }
    assert_eq!(values.encode().unwrap(), expected);
    assert_eq!(
        view.encode().unwrap(),
        [1, b'T', 1, 3, b'A', b'/', b'b', 0, 2]
    );
}

#[test]
fn decode____what_encode_returned____is_the_same() {
    let values = series(&[-5, 0, 7], &[1.0, 2.0, 3.0], &[1.5, 2.0, 3.0]);
    let request = request(3, 10, 20, 1000);

    assert_eq!(Values::decode(&values.encode().unwrap()), Ok(values));
    assert_eq!(
        ValuesRequest::decode(&request.encode().unwrap()),
        Ok(request)
    );
}

#[test]
fn decode____more_bytes_than_needed____is_refused() {
    let mut bytes = request(1, 0, 1, 1).encode().unwrap();
    bytes.push(0);

    assert_eq!(ValuesRequest::decode(&bytes), Err(MessageError::Unreadable));
}

#[rstest]
#[case::usual(request(2, 0, 1, 1), true)]
#[case::nothing_wanted(request(0, 0, 1, 1), true)]
#[case::most(request(MAX_TAGS, 0, 1, MAX_POINTS), true)]
#[case::too_many_tags(request(MAX_TAGS + 1, 0, 1, 1), false)]
#[case::too_many_points(request(1, 0, 1, MAX_POINTS + 1), false)]
#[case::no_points(request(1, 0, 1, 0), false)]
#[case::empty_range(request(1, 5, 5, 1), false)]
#[case::reversed_range(request(1, 5, 4, 1), false)]
#[case::extreme_range(request(1, Time::MIN, Time::MAX, 1), false)]
fn decode____request____is_checked(#[case] request: ValuesRequest, #[case] is_valid: bool) {
    let decoded = ValuesRequest::decode(&request.encode().unwrap());

    assert_eq!(decoded.is_ok(), is_valid);
}

#[rstest]
#[case::usual(series(&[1, 2], &[1.0, 2.0], &[1.0, 3.0]), true)]
#[case::empty(series(&[], &[], &[]), true)]
#[case::gap(series(&[1], &[f64::NAN], &[f64::NAN]), true)]
#[case::half_a_gap(series(&[1], &[1.0], &[f64::NAN]), false)]
#[case::value_missing(series(&[1, 2], &[1.0, 2.0], &[1.0]), false)]
#[case::time_missing(series(&[1], &[1.0, 2.0], &[1.0, 2.0]), false)]
#[case::same_time_twice(series(&[1, 1], &[1.0, 2.0], &[1.0, 2.0]), false)]
#[case::back_in_time(series(&[2, 1], &[1.0, 2.0], &[1.0, 2.0]), false)]
#[case::low_above_high(series(&[1], &[2.0], &[1.0]), false)]
#[case::infinite(series(&[1], &[1.0], &[f64::INFINITY]), false)]
fn decode____values____are_checked(#[case] values: Values, #[case] is_valid: bool) {
    let decoded = Values::decode(&values.encode().unwrap());

    assert_eq!(decoded.is_ok(), is_valid);
}

#[test]
fn decode____tags_not_in_order____are_refused() {
    let tag = |name: &str| Tag {
        name: name.to_owned(),
        ..Tag::default()
    };
    let list = |names: [&str; 2]| TagList {
        tags: names.map(tag).to_vec(),
    };

    assert!(TagList::decode(&list(["a", "b"]).encode().unwrap()).is_ok());
    assert!(TagList::decode(&list(["b", "a"]).encode().unwrap()).is_err());
    assert!(TagList::decode(&list(["a", "a"]).encode().unwrap()).is_err());
}

proptest! {
    #[test]
    fn decode____arbitrary_bytes____never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let _ = TagList::decode(&bytes);
        let _ = ValuesRequest::decode(&bytes);
        let _ = Values::decode(&bytes);
        let _ = View::decode(&bytes);
    }
}
