//! What the user should hear of, wherever they look.

use std::collections::BTreeSet;

use cluster_data::{Cluster, Link, Presence};
use modshell_sdk::status_line::NoticeLevel;

/// Compares what is known now with what was known before. Several nodes tell of the same failure, but the user hears of
/// it once.
#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// The nodes that are gone.
    gone: BTreeSet<String>,
    /// Whether there is no connection to any node.
    is_cut_off: bool,
    /// The name of the last node that was the only primary.
    primary: Option<String>,
    has_two_primaries: bool,
}

impl Changes {
    /// What to say now.
    pub(crate) fn of(&mut self, cluster: &Cluster) -> Vec<(NoticeLevel, String)> {
        let mut news = Vec::new();
        let is_lost = |link: &Link| matches!(link, Link::Lost { .. });
        let is_cut_off =
            !cluster.nodes.is_empty() && cluster.nodes.iter().all(|node| is_lost(&node.link));
        if is_cut_off != self.is_cut_off {
            // While it is still being tried, nobody knows.
            let is_back = cluster.nodes.iter().any(|node| node.is_connected());
            if is_cut_off {
                let text = "There is no connection to any node of the cluster.";
                news.push((NoticeLevel::Warning, text.to_owned()));
                self.is_cut_off = true;
            } else if is_back {
                let text = "There is a connection to the cluster again.";
                news.push((NoticeLevel::Info, text.to_owned()));
                self.is_cut_off = false;
            }
        }
        for node in &cluster.nodes {
            let name = &node.name;
            match cluster.presence(node) {
                Presence::Gone if self.gone.insert(name.clone()) => {
                    news.push((NoticeLevel::Warning, format!("The node {name} is gone.")));
                }
                Presence::Here | Presence::OnlyHeard if self.gone.remove(name) => {
                    news.push((NoticeLevel::Info, format!("The node {name} is back.")));
                }
                _ => {}
            }
        }
        let primaries = cluster.primaries();
        if let [first, second, ..] = primaries[..] {
            if !self.has_two_primaries {
                let names = format!("{} and {}", first.name, second.name);
                let text = format!("{names} both say that they are the primary.");
                news.push((NoticeLevel::Warning, text));
            }
        } else if let [primary] = primaries[..] {
            let before = self.primary.replace(primary.name.clone());
            if before.is_some_and(|before| before != primary.name) {
                let text = format!("{} is the primary now.", primary.name);
                news.push((NoticeLevel::Info, text));
            }
        }
        self.has_two_primaries = primaries.len() > 1;
        news
    }
}

/// What the status line says as long as something is wrong. Empty if nothing is.
pub(crate) fn status(cluster: &Cluster) -> String {
    if let Some(problem) = &cluster.problem {
        return format!("Cluster: {problem}");
    }
    let lost = cluster.nodes.iter();
    let lost = lost.filter(|node| matches!(node.link, Link::Lost { .. }));
    let lost: Vec<&str> = lost.map(|node| node.name.as_str()).collect();
    if lost.is_empty() {
        return String::new();
    }
    format!("Cluster: no connection to {}", lost.join(", "))
}

#[cfg(test)]
#[path = "changes_tests.rs"]
mod changes_tests;
