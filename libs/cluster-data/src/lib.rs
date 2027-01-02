//! What the modules for a cluster of bulkhead say to each other.
//!
//! One module keeps a connection to each node, and provides the service [`SERVICE`]. The others ask it with
//! `Host::request_service`, and never have to know how a node is reached. The methods are [`STATE`] and [`SWITCHOVER`].
//!
//! An error is a reason for the user. The service reports that it has changed whenever the answer to [`STATE`] is another
//! one.
//!
//! Each node is described by what it says itself. While something fails, nodes can disagree, and that is what somebody
//! who looks at them wants to see. [`Cluster`] has functions that compare what they say.
//!
//! Everything is encoded with `postcard`, which does not describe itself. So a change of these types needs a new major
//! version of the service.
#![forbid(unsafe_code)]

mod compare;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use pw_service::Method;
pub use pw_service::{Message, MessageError};

pub use crate::compare::Presence;

/// Name of the service.
pub const SERVICE: &str = "bulkhead.cluster";
/// Method that returns all that is known.
pub const STATE: Method<(), Cluster> = Method::new(SERVICE, "state");
/// Method that has the primary hand over to its standby. The request is the name of the primary, and the answer what the
/// node says to that. It comes before the other node has taken over.
pub const SWITCHOVER: Method<String, String> = Method::new(SERVICE, "switchover");

/// Nodes in a cluster, at most.
pub const MAX_NODES: usize = 32;
/// Events in one answer, at most.
pub const MAX_EVENTS: usize = 200;

/// A time in milliseconds since the start of 1970 in UTC, as in bulkhead.
pub type Time = i64;

/// The answer to [`STATE`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cluster {
    /// Why there are no nodes, for the user. `None` if there are some.
    pub problem: Option<String>,
    /// The nodes, in the order in which the user has listed them. Their names are unique.
    pub nodes: Vec<Node>,
    /// What has happened since the module was started, the last at the end. At most [`MAX_EVENTS`].
    pub events: Vec<Event>,
}

/// One node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    /// What the user calls it.
    pub name: String,
    /// Its number in the cluster, once that is known.
    pub id: Option<u32>,
    /// Where it is reached, as a computer and a port.
    pub address: String,
    /// How the connection to it is. The rest is only from now if there is one.
    pub link: Link,
    /// Why some of the rest is missing or old although there is a connection, for the user.
    pub problem: Option<String>,
    /// The nodes that it knows, itself included.
    pub members: Vec<Member>,
    /// How it stands in the pair. `None` for a witness, and as long as it is not known.
    pub standing: Option<Standing>,
    /// Its apps, sorted by name.
    pub apps: Vec<App>,
}

/// The connection to a node.
#[allow(
    clippy::exhaustive_enums,
    reason = "a new one would be a new version of the service"
)]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Link {
    /// It is not known yet whether there is one.
    #[default]
    Connecting,
    /// The node tells what happens.
    Connected,
    /// There is none. The module goes on trying.
    Lost {
        /// Why, for the user.
        reason: String,
        /// Since when.
        since: Time,
    },
}

/// A node as another one, or itself, sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// Its number in the cluster.
    pub id: u32,
    /// Whether it only decides between the others, and runs no apps.
    pub is_witness: bool,
    /// Whether the node that says this hears it.
    pub is_heard: bool,
}

/// How a node stands in the pair of primary and standby.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    /// What it is.
    pub role: Role,
    /// Raised whenever a standby becomes the primary. If two nodes say that they are the primary, the one with the
    /// higher number is right.
    pub epoch: u64,
    /// The number of the other node of the pair.
    pub partner: u32,
    /// Whether it waits for somebody to confirm that its partner is gone, before it becomes the primary.
    pub awaits_confirmation: bool,
    /// Entries of the replicated data that the standby does not have yet. Only the primary knows this, and only if data
    /// is replicated.
    pub behind: Option<u64>,
    /// Whether the primary goes on without its standby, so that new data is only on one node.
    pub is_alone: bool,
}

/// What a node is in its pair.
#[allow(
    clippy::exhaustive_enums,
    reason = "a new one would be a new version of the service"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    /// It runs the apps of which there is only one.
    Primary,
    /// It takes over if the primary fails.
    Standby,
    /// Neither, for example while it starts or hands over.
    Down,
}

/// An app on a node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    /// Its unique name.
    pub name: String,
    /// The version that runs.
    pub version: String,
    /// How it is, in one word of the node, such as `running`.
    pub status: String,
    /// How many instances of it run.
    pub instances: u32,
}

/// Something that has happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// When, by the clock of the node.
    pub time: Time,
    /// The name of the node that says so.
    pub node: String,
    /// What, for the user.
    pub text: String,
}

impl Message for Cluster {
    fn check(&self) -> Result<(), MessageError> {
        if self.nodes.len() > MAX_NODES {
            return Err(MessageError::Invalid("there are too many nodes"));
        }
        let names: BTreeSet<&str> = self.nodes.iter().map(|node| node.name.as_str()).collect();
        if names.len() != self.nodes.len() {
            return Err(MessageError::Invalid("two nodes have the same name"));
        }
        if self.events.len() > MAX_EVENTS {
            return Err(MessageError::Invalid("there are too many events"));
        }
        let mut apps = self.nodes.iter().map(|node| &node.apps);
        if !apps.all(|apps| apps.is_sorted_by(|a, b| a.name < b.name)) {
            return Err(MessageError::Invalid("the apps are not sorted by name"));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod lib_tests;
