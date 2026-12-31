#![allow(non_snake_case)]

use super::*;

#[test]
fn msrv____each_crate____is_a_version() {
    let root = root().unwrap();
    let mut all = modules(&root).unwrap();
    all.extend(crates_in(&root.join("libs")).unwrap());

    assert_eq!(msrv(&root).unwrap(), "1.95");
    assert_eq!(msrv(&root.join("modules/cluster")).unwrap(), "1.99");
    for dir in all {
        let version = msrv(&dir).unwrap();
        let mut parts = version.split('.').map(str::parse::<u32>);
        assert!(parts.all(|part| part.is_ok()), "{version}");
    }
}
