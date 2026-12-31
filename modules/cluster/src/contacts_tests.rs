#![allow(non_snake_case)]

use bulkhead_keys::generate_key;
use rstest::rstest;

use super::*;

fn file(nodes: &str) -> String {
    let key = generate_key().unwrap().1;
    let nodes = nodes.replace("KEY", &key.to_string());
    format!("key = \"keys/operator.key\"\nfuture = true\n{nodes}")
}

const ALPHA: &str =
    "[[node]]\nname = \"alpha\"\nid = 1\naddress = \"10.0.0.1:7443\"\nnode_key = \"KEY\"\n";
const BETA: &str = "[[node]]\nname = \"beta\"\naddress = \"10.0.0.2:7443\"\nnode_key = \"KEY\"\n";

#[test]
fn parse____two_nodes____keeps_their_order_and_finds_the_key_beside_the_file() {
    let contacts = parse(&file(&format!("{BETA}{ALPHA}")), Path::new("/etc/x")).unwrap();

    assert_eq!(contacts.key, Path::new("/etc/x/keys/operator.key"));
    let nodes = contacts.nodes.iter();
    let nodes: Vec<_> = nodes
        .map(|node| (node.name.as_str(), node.id, node.address.as_str()))
        .collect();
    let expected = [
        ("beta", None, "10.0.0.2:7443"),
        ("alpha", Some(1), "10.0.0.1:7443"),
    ];
    assert_eq!(nodes, expected);
}

#[rstest]
#[case::nothing(file(""), "it names no nodes")]
#[case::no_key(ALPHA.to_owned(), "it names no file with the key of an operator")]
#[case::twice(file(&format!("{ALPHA}{ALPHA}")), "it names alpha twice")]
#[case::same_id(
    file(&format!("{ALPHA}{}", BETA.replace("address", "id = 1\naddress"))),
    "two nodes have the number 1"
)]
#[case::no_name(file(&ALPHA.replace("alpha", " ")), "a node has no name")]
#[case::bad_key(
    file(&ALPHA.replace("KEY", "ed25519:x")),
    "the public key of alpha is not one: "
)]
#[case::no_address(file(&ALPHA.replace("address", "adress")), "missing field `address`")]
#[case::not_toml("{}".to_owned(), "")]
#[case::many(file(&(0..33).map(|i| BETA.replace("beta", &format!("n{i}"))).collect::<String>()), "it names more than 32 nodes")]
fn parse____file_with_a_mistake____says_which(#[case] text: String, #[case] expected: &str) {
    let error = parse(&text, Path::new("")).unwrap_err();

    assert!(error.starts_with(expected), "{error}");
}

#[test]
fn read____no_such_file____names_it() {
    let error = read("/no/such/contacts.toml").unwrap_err();

    assert!(
        error.starts_with("/no/such/contacts.toml can't be read: "),
        "{error}"
    );
}

#[test]
fn resolve____path_in_the_home_directory____is_found_there() {
    let home = env::home_dir().unwrap();

    assert_eq!(resolve("~/a/b"), Some(home.join("a/b")));
    assert_eq!(resolve("/a"), Some(PathBuf::from("/a")));
    assert_eq!(resolve(""), default_path());
    assert!(default_path().unwrap().ends_with("bulkhead/contacts.toml"));
}
