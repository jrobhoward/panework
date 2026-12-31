//! What a node says, made into the types that other modules get. Everything is shortened to what a user can read, since
//! a node could send anything.

use bulkhead_admin_client::{AppSummary, FailoverInfo, MemberInfo};
use cluster_data::{App, Member, Role, Standing};

/// The longest text of a node that is kept, in letters.
const MAX_TEXT: usize = 300;
/// The longest name or version.
const MAX_NAME: usize = 100;
/// Apps of one node, at most.
const MAX_APPS: usize = 500;
/// Members that one node knows, at most.
const MAX_MEMBERS: usize = 100;

/// One line without anything that can't be shown.
pub(crate) fn text(text: &str) -> String {
    shorten(text, MAX_TEXT)
}

pub(crate) fn name(name: &str) -> String {
    shorten(name, MAX_NAME)
}

fn shorten(text: &str, max: usize) -> String {
    let visible = |letter: char| if letter.is_control() { ' ' } else { letter };
    let mut letters = text.trim().chars().map(visible);
    let mut short: String = letters.by_ref().take(max).collect();
    if letters.next().is_some() {
        short.push('…');
    }
    short
}

pub(crate) fn members(members: Vec<MemberInfo>) -> Vec<Member> {
    let members = members.into_iter().take(MAX_MEMBERS);
    let mut members: Vec<Member> = members
        .map(|member| Member {
            id: member.node,
            is_witness: member.role == "witness",
            is_heard: member.reachable,
        })
        .collect();
    members.sort_by_key(|member| member.id);
    members
}

/// Fails if the node is something that this module does not know.
pub(crate) fn standing(info: &FailoverInfo) -> Result<Standing, String> {
    let role = match info.role.as_str() {
        "primary" => Role::Primary,
        "standby" => Role::Standby,
        "down" => Role::Down,
        other => return Err(format!("it has the unknown role {:?}", name(other))),
    };
    let replication = info.replication.as_ref();
    let replication = replication.filter(|_| role == Role::Primary);
    let behind = replication.and_then(|log| Some(log.last.saturating_sub(log.partner_matched?)));
    Ok(Standing {
        role,
        epoch: info.epoch,
        partner: info.partner,
        awaits_confirmation: info.awaiting_confirmation,
        behind,
        is_alone: replication.is_some_and(|log| log.alone),
    })
}

pub(crate) fn apps(apps: Vec<AppSummary>) -> Vec<App> {
    let mut apps: Vec<App> = apps
        .into_iter()
        .take(MAX_APPS)
        .map(|app| App {
            name: name(&app.name),
            version: name(&app.version),
            status: name(&app.status),
            instances: u32::try_from(app.instances).unwrap_or(u32::MAX),
        })
        .collect();
    apps.sort_by(|a, b| a.name.cmp(&b.name));
    // Long names could be the same now.
    apps.dedup_by(|a, b| a.name == b.name);
    apps
}

/// The number of the node that says this, if it follows from the rest. A node does not say it itself.
pub(crate) fn own_id(members: &[Member], standing: Option<&Standing>) -> Option<u32> {
    let could_be = |member: &&Member| match standing {
        Some(standing) => !member.is_witness && member.id != standing.partner,
        None => member.is_witness,
    };
    let mut possible = members.iter().filter(could_be);
    let id = possible.next()?.id;
    possible.next().is_none().then_some(id)
}

#[cfg(test)]
#[path = "facts_tests.rs"]
mod facts_tests;
