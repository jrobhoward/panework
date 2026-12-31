//! What the panel says in words.

use cluster_data::{Cluster, Link, Presence, Time};
use jiff::Timestamp;
use jiff::tz::TimeZone;

/// Which node is the primary.
pub(crate) fn summary(cluster: &Cluster) -> String {
    let primaries = cluster.primaries();
    match primaries[..] {
        [] => "No node says that it is the primary.".to_owned(),
        [primary] => format!("{} is the primary.", primary.name),
        [first, second, ..] => format!(
            "{} and {} both say that they are the primary. {} has the higher epoch.",
            first.name, second.name, first.name
        ),
    }
}

/// What is not as it should be, one line for each.
pub(crate) fn problems(cluster: &Cluster) -> Vec<String> {
    let mut problems = Vec::new();
    for node in &cluster.nodes {
        let name = &node.name;
        if let Link::Lost { reason, .. } = &node.link {
            let others = match cluster.presence(node) {
                Presence::OnlyHeard => " Other nodes still hear it.",
                Presence::Gone => " The other nodes do not hear it either.",
                Presence::Here | Presence::Unknown => "",
            };
            problems.push(format!("{name}: no connection, {reason}.{others}"));
        } else if let Some(problem) = &node.problem {
            problems.push(format!("{name}: {problem}."));
        }
        for other in &cluster.nodes {
            // If it is gone for all of them, one line says so.
            let is_gone = cluster.presence(other) == Presence::Gone;
            if other.name != *name && !is_gone && cluster.hears(node, other) == Some(false) {
                problems.push(format!("{name} does not hear {}.", other.name));
            }
        }
    }
    problems
}

/// In local time. Empty if it is too far away.
pub(crate) fn time_text(time: Time, zone: &TimeZone) -> String {
    let time = Timestamp::from_millisecond(time).ok();
    let time = time.map(|time| time.to_zoned_datetime(zone.clone()));
    let text = time.map(|time| time.strftime("%Y-%m-%d %H:%M:%S").to_string());
    text.unwrap_or_default()
}
