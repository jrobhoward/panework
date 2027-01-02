//! A planned switchover, from the question to the new primary.

use cluster_data::{Cluster, Role};
use panework::RequestId;

/// How far it is.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) enum Handover {
    /// There is none.
    #[default]
    None,
    /// The user has not answered yet.
    Asking {
        id: RequestId<Option<usize>>,
        plan: Plan,
    },
    /// The node has not answered yet.
    Sent { id: RequestId<String>, plan: Plan },
    /// The node has agreed, but no node says that it is the new primary.
    UnderWay(Plan),
    /// It did not work, or nobody knows. The reason is for the user.
    Failed {
        reason: String,
        /// `None` if there was nobody to hand over.
        plan: Option<Plan>,
    },
}

/// Who hands over to whom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) from: String,
    /// The name of the partner, or its number if the user has not listed it.
    pub(crate) to: String,
    /// The epoch of the primary. The next one has a higher one.
    epoch: u64,
    /// Entries that the standby does not have yet.
    behind: Option<u64>,
}

impl Plan {
    /// Fails with a reason for the user if it is not clear who should hand over.
    pub(crate) fn new(cluster: &Cluster) -> Result<Self, String> {
        let primaries = cluster.primaries();
        let [primary] = primaries[..] else {
            let reason = match primaries.len() {
                0 => "No node says that it is the primary.",
                _ => "More than one node says that it is the primary.",
            };
            return Err(reason.to_owned());
        };
        let standing = primary.standing.as_ref();
        let standing = standing.ok_or("The primary has no partner.")?;
        let to = cluster.node_with_id(standing.partner);
        let to = to.map(|node| node.name.clone());
        Ok(Self {
            from: primary.name.clone(),
            to: to.unwrap_or_else(|| format!("node {}", standing.partner)),
            epoch: standing.epoch,
            behind: standing.behind,
        })
    }

    pub(crate) fn question(&self) -> String {
        let Self { from, to, .. } = self;
        let data = match self.behind {
            None => String::new(),
            Some(0) => format!(" {to} has all replicated data."),
            Some(1) => format!(" {to} still lacks 1 entry of the replicated data."),
            Some(count) => format!(" {to} still lacks {count} entries of the replicated data."),
        };
        format!(
            "{from} stops the apps that run only on the primary, and {to} starts them. They are away until then.{data}"
        )
    }

    fn is_done(&self, cluster: &Cluster) -> bool {
        let primaries = cluster.primaries();
        let mut standings = primaries.iter().filter_map(|node| node.standing.as_ref());
        standings.any(|standing| standing.role == Role::Primary && standing.epoch > self.epoch)
    }
}

impl Handover {
    pub(crate) fn failed(reason: String, plan: Option<Plan>) -> Self {
        Self::Failed { reason, plan }
    }

    /// Looks whether there is a new primary now. That also ends one that seemed to have failed.
    pub(crate) fn follow(&mut self, cluster: &Cluster) {
        let is_over = match self {
            Self::UnderWay(plan) => plan.is_done(cluster),
            // Without an answer, it can have worked all the same.
            Self::Failed { plan, .. } => match plan {
                Some(plan) => plan.is_done(cluster),
                None => Plan::new(cluster).is_ok(),
            },
            Self::None | Self::Asking { .. } | Self::Sent { .. } => false,
        };
        if is_over {
            *self = Self::None;
        }
    }

    /// Whether another one can't begin.
    pub(crate) fn is_busy(&self) -> bool {
        matches!(self, Self::Asking { .. } | Self::Sent { .. })
    }

    /// What the panel says about it.
    pub(crate) fn text(&self) -> Option<String> {
        Some(match self {
            Self::None | Self::Asking { .. } => return None,
            Self::Sent { plan, .. } => {
                format!("Telling {} to hand over to {}…", plan.from, plan.to)
            }
            Self::UnderWay(plan) => {
                format!(
                    "{} hands over. {} is not the primary yet.",
                    plan.from, plan.to
                )
            }
            Self::Failed { reason, .. } => reason.clone(),
        })
    }
}

#[cfg(test)]
#[path = "handover_tests.rs"]
mod handover_tests;
