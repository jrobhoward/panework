//! What follows from what several nodes say.

use crate::{Cluster, Link, Node, Role};

/// Whether a node is there, by all that is known.
#[allow(
    clippy::exhaustive_enums,
    reason = "a new one would be a new version of the service"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Presence {
    /// There is a connection to it.
    Here,
    /// There is no connection to it, but another node hears it. So only the way to it is broken.
    OnlyHeard,
    /// There is no connection to it, and no node hears it that could.
    Gone,
    /// It is not known yet, or there is no other node to ask.
    Unknown,
}

impl Node {
    /// Whether what is known of it is from now.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.link == Link::Connected
    }

    /// What it says to be in its pair. `None` if it is not in one, or if there is no connection to it.
    #[must_use]
    pub fn role(&self) -> Option<Role> {
        let standing = self.standing.as_ref().filter(|_| self.is_connected());
        standing.map(|standing| standing.role)
    }

    /// Whether it only decides between the others.
    #[must_use]
    pub fn is_witness(&self) -> bool {
        let mut members = self.members.iter();
        members.any(|member| Some(member.id) == self.id && member.is_witness)
    }
}

impl Cluster {
    /// The node with this name.
    #[must_use]
    pub fn node(&self, name: &str) -> Option<&Node> {
        self.nodes.iter().find(|node| node.name == name)
    }

    /// The node with this number.
    #[must_use]
    pub fn node_with_id(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == Some(id))
    }

    /// The nodes that say that they are the primary. There should be one. With two, the one with the higher epoch is
    /// right, and comes first.
    #[must_use]
    pub fn primaries(&self) -> Vec<&Node> {
        let nodes = self.nodes.iter();
        let mut primaries: Vec<&Node> = nodes
            .filter(|node| node.role() == Some(Role::Primary))
            .collect();
        let epoch = |node: &Node| node.standing.as_ref().map(|standing| standing.epoch);
        primaries.sort_by_key(|node| std::cmp::Reverse(epoch(node)));
        primaries
    }

    /// Whether one node hears another one. `None` if it does not say so now.
    #[must_use]
    pub fn hears(&self, listener: &Node, other: &Node) -> Option<bool> {
        let id = other.id.filter(|_| listener.is_connected())?;
        let mut members = listener.members.iter();
        let member = members.find(|member| member.id == id);
        // A node that has left is not in the list any more.
        Some(member.is_some_and(|member| member.is_heard))
    }

    /// Whether a node is there, by the connection to it and what the others say.
    #[must_use]
    pub fn presence(&self, node: &Node) -> Presence {
        match node.link {
            Link::Connected => return Presence::Here,
            Link::Connecting => return Presence::Unknown,
            Link::Lost { .. } => {}
        }
        let others = self.nodes.iter().filter(|other| other.name != node.name);
        let said: Vec<bool> = others.filter_map(|other| self.hears(other, node)).collect();
        if said.contains(&true) {
            Presence::OnlyHeard
        } else if said.is_empty() {
            Presence::Unknown
        } else {
            Presence::Gone
        }
    }
}

#[cfg(test)]
#[path = "compare_tests.rs"]
mod compare_tests;
