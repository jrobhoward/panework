//! The events of a node, as sentences.

use bulkhead_admin_client::Event;
use cluster_data::Cluster;
use serde_json::Value;

use crate::facts::text;

/// What has happened, for the user. The name of the node that says so stands before it.
pub(crate) fn describe(event: &Event, cluster: &Cluster) -> String {
    let field = |name: &str| field(event, name);
    let sentence = match (event.kind.as_str(), event.event.as_str()) {
        ("member", what) => member(what, &other(event, cluster), &field("path")),
        ("failover", "leadership") => Some(leadership(event)),
        ("instance", "exit") => Some(format!(
            "An instance of {} has ended: {}",
            field("app"),
            field("reason")
        )),
        ("instance", "restart") => {
            let previous = field("previous");
            Some(format!(
                "Instance {previous} was replaced by {}",
                field("pid")
            ))
        }
        ("node", "lagged") => Some(format!("{} events were missed", field("missed"))),
        ("audit", what) => audit(what, &field),
        _ => None,
    };
    text(&sentence.unwrap_or_else(|| plain(event)))
}

fn member(what: &str, node: &str, path: &str) -> Option<String> {
    Some(match what {
        "joined" => format!("{node} has joined"),
        "left" => format!("{node} has left"),
        "reachable" => format!("Hears {node} again"),
        "unreachable" => format!("Does not hear {node} any more"),
        "down" => format!("Counts {node} as down"),
        "path_silent" => format!("Hears nothing from {node} on the path {path}"),
        "path_heard" => format!("Hears {node} on the path {path}"),
        _ => return None,
    })
}

fn leadership(event: &Event) -> String {
    let is = |name: &str| event.fields.get(name) == Some(&Value::Bool(true));
    if is("awaiting_confirmation") {
        return "Waits for somebody to confirm that its partner is gone".to_owned();
    }
    let epoch = field(event, "epoch");
    match field(event, "role").as_str() {
        "primary" if is("may_run") => format!("Is the primary, in epoch {epoch}"),
        "primary" => format!("Is about to be the primary, in epoch {epoch}"),
        "standby" => format!("Is the standby, in epoch {epoch}"),
        "down" => "Is neither the primary nor the standby at the moment".to_owned(),
        other => format!("Is now {other}, in epoch {epoch}"),
    }
}

/// What somebody has done. All others are shown as they are.
fn audit(what: &str, field: &impl Fn(&str) -> String) -> Option<String> {
    let app = field("app");
    Some(match what {
        "stop" => format!("{app} was stopped"),
        "start" => format!("{app} was started"),
        "remove" => format!("{app} was removed"),
        "failover_switchover" => "Was told to hand over to its partner".to_owned(),
        _ => return None,
    })
}

/// The node that the event is about.
fn other(event: &Event, cluster: &Cluster) -> String {
    let id = event.fields.get("node").and_then(Value::as_u64);
    let id = id.and_then(|id| u32::try_from(id).ok());
    let Some(id) = id else {
        return "a node".to_owned();
    };
    let node = cluster.node_with_id(id);
    node.map_or_else(|| format!("node {id}"), |node| node.name.clone())
}

fn field(event: &Event, name: &str) -> String {
    match event.fields.get(name) {
        Some(Value::String(text)) => text.clone(),
        Some(value) => value.to_string(),
        None => "?".to_owned(),
    }
}

/// An event that this module does not know, with all it says.
fn plain(event: &Event) -> String {
    let fields = event.fields.keys();
    let fields = fields.map(|name| format!("{name}={}", field(event, name)));
    let words = [event.kind.clone(), event.event.clone()];
    words
        .into_iter()
        .chain(fields)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod events_tests;
