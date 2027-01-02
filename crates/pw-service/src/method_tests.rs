#![allow(non_snake_case)]

use super::*;

/// Can neither be copied nor shown.
struct Opaque;

#[test]
fn method____copied____names_the_same() {
    const MEASURE: Method<Opaque, Opaque> = Method::new("weather.station", "measure");

    let copy = MEASURE;

    assert_eq!(
        (copy.service(), copy.name()),
        ("weather.station", "measure")
    );
    assert_eq!(format!("{MEASURE:?}"), "weather.station/measure");
}
