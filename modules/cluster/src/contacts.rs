//! The file that says where the nodes are, and with which key to speak to them. `bulkhead shell` uses the same one.

use std::collections::BTreeSet;
use std::env;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use bulkhead_admin_client::PublicKey;
use cluster_data::MAX_NODES;
use serde::Deserialize;

/// The largest file that is read, in bytes.
const MAX_FILE: u64 = 1024 * 1024;

/// What the file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Contacts {
    /// Path of the operator's private key.
    pub(crate) key: PathBuf,
    /// At least one, each with another name.
    pub(crate) nodes: Vec<Contact>,
}

/// How to reach a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Contact {
    pub(crate) name: String,
    /// Its number in the cluster, if the file has it.
    pub(crate) id: Option<u32>,
    /// A computer and a port.
    pub(crate) address: String,
    /// The key that the node has to have.
    pub(crate) key: PublicKey,
}

/// The file as it is written. Unknown fields are ignored, since a later version of bulkhead may have more.
#[derive(Deserialize)]
struct Raw {
    key: Option<PathBuf>,
    #[serde(default, rename = "node")]
    nodes: Vec<RawNode>,
}

#[derive(Deserialize)]
struct RawNode {
    name: String,
    id: Option<u32>,
    address: String,
    node_key: String,
}

/// Where the file is if the user names none.
pub(crate) fn default_path() -> Option<PathBuf> {
    let config = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let config = config.filter(|path| path.is_absolute());
    let config = config.or_else(|| Some(env::home_dir()?.join(".config")))?;
    Some(config.join("bulkhead").join("contacts.toml"))
}

/// Reads the file at this path, or the usual one if it is empty. The error is for the user.
pub(crate) fn read(path: &str) -> Result<Contacts, String> {
    let path = resolve(path.trim()).ok_or("there is no home directory to look for contacts in")?;
    let name = path.display();
    let mut text = String::new();
    let file = File::open(&path).and_then(|file| file.take(MAX_FILE).read_to_string(&mut text));
    file.map_err(|error| format!("{name} can't be read: {error}"))?;
    let dir = path.parent().unwrap_or(Path::new(""));
    parse(&text, dir).map_err(|error| format!("{name} can't be used: {error}"))
}

fn resolve(path: &str) -> Option<PathBuf> {
    if path.is_empty() {
        return default_path();
    }
    match path.strip_prefix("~/") {
        Some(rest) => Some(env::home_dir()?.join(rest)),
        None => Some(PathBuf::from(path)),
    }
}

/// The path of the key counts from `dir`.
fn parse(text: &str, dir: &Path) -> Result<Contacts, String> {
    let raw: Raw = toml::from_str(text).map_err(|error| error.message().to_owned())?;
    let key = raw
        .key
        .ok_or("it names no file with the key of an operator")?;
    if raw.nodes.is_empty() {
        return Err("it names no nodes".to_owned());
    }
    if raw.nodes.len() > MAX_NODES {
        return Err(format!("it names more than {MAX_NODES} nodes"));
    }
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let nodes = raw.nodes.into_iter().map(|node| {
        let name = node.name;
        if name.trim().is_empty() {
            return Err("a node has no name".to_owned());
        }
        if !names.insert(name.clone()) {
            return Err(format!("it names {name} twice"));
        }
        if let Some(id) = node.id
            && !ids.insert(id)
        {
            return Err(format!("two nodes have the number {id}"));
        }
        let key = node.node_key.parse();
        let key = key.map_err(|error| format!("the public key of {name} is not one: {error}"))?;
        Ok(Contact {
            name,
            id: node.id,
            address: node.address,
            key,
        })
    });
    Ok(Contacts {
        key: dir.join(key),
        nodes: nodes.collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
#[path = "contacts_tests.rs"]
mod contacts_tests;
