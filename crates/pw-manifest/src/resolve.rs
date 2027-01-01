use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use crate::{ModuleManifest, Provided, Rejection, Requirement};

/// Which modules can be used. `T` is whatever the caller wants to keep with each manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Resolution<T> {
    /// The usable modules. Each comes after the ones whose services it needs; apart from that, the
    /// order is the one they were given in.
    pub accepted: Vec<(ModuleManifest, T)>,
    /// The others.
    pub rejected: Vec<Rejected<T>>,
}

/// A module that can't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rejected<T> {
    /// Its manifest.
    pub manifest: ModuleManifest,
    /// What the caller gave with it.
    pub tag: T,
    /// Why it can't be used.
    pub reason: Rejection,
}

/// Decides which modules can be used together. When two want the same ID, the first one gets it.
///
/// Rejecting one module can leave others without a service, which are then rejected too. `shell` are the
/// services that the shell provides itself.
#[must_use]
pub fn resolve<T>(modules: Vec<(ModuleManifest, T)>, shell: &[Provided]) -> Resolution<T> {
    let mut rejected = Vec::new();
    let mut remaining = reject_duplicates(modules, &mut rejected);
    loop {
        let reasons = problems(&remaining, shell);
        if reasons.iter().all(Option::is_none) {
            break;
        }
        let mut kept = Vec::new();
        for ((manifest, tag), reason) in remaining.into_iter().zip(reasons) {
            match reason {
                None => kept.push((manifest, tag)),
                Some(reason) => rejected.push(Rejected {
                    manifest,
                    tag,
                    reason,
                }),
            }
        }
        remaining = kept;
    }
    Resolution {
        accepted: providers_first(remaining),
        rejected,
    }
}

fn reject_duplicates<T>(
    modules: Vec<(ModuleManifest, T)>,
    rejected: &mut Vec<Rejected<T>>,
) -> Vec<(ModuleManifest, T)> {
    let mut owners: HashMap<(&'static str, String), String> = HashMap::new();
    let mut unique = Vec::new();
    for (manifest, tag) in modules {
        let ids = ids(&manifest);
        // IDs that differ only in case would share a state file on macOS and Windows.
        let key = |(kind, id): &(&'static str, String)| (*kind, id.to_ascii_lowercase());
        let duplicate = ids.iter().find_map(|named| {
            let (kind, id) = named;
            owners.get(&key(named)).map(|owner| Rejection::Duplicate {
                kind,
                id: id.clone(),
                owner: owner.clone(),
            })
        });
        if let Some(reason) = duplicate {
            rejected.push(Rejected {
                manifest,
                tag,
                reason,
            });
        } else {
            owners.extend(ids.iter().map(|named| (key(named), manifest.id.clone())));
            unique.push((manifest, tag));
        }
    }
    unique
}

/// Everything about a module that no other one may have too.
fn ids(manifest: &ModuleManifest) -> Vec<(&'static str, String)> {
    let contributes = &manifest.contributes;
    let commands = contributes.commands.iter().map(|c| ("command", &c.id));
    let panels = contributes.panels.iter().map(|p| ("panel", &p.id));
    // The shell takes them for panels in most cases.
    let pages = contributes.settings.iter().map(|p| ("panel", &p.id));
    let properties = contributes.properties.iter().map(|p| ("panel", &p.id));
    let services = manifest.provides.iter().map(|p| ("service", &p.service));
    [("module ID", &manifest.id)]
        .into_iter()
        .chain(commands)
        .chain(panels)
        .chain(pages)
        .chain(properties)
        .chain(services)
        .map(|(kind, id)| (kind, id.clone()))
        .collect()
}

/// The module that provides each service, by index.
fn providers<T>(modules: &[(ModuleManifest, T)]) -> HashMap<&str, usize> {
    let services = modules.iter().enumerate().flat_map(|(index, (module, _))| {
        let provides = module.provides.iter();
        provides.map(move |provided| (provided.service.as_str(), index))
    });
    services.collect()
}

/// For each module, why it can't be used with the others, if there is a reason.
fn problems<T>(modules: &[(ModuleManifest, T)], shell: &[Provided]) -> Vec<Option<Rejection>> {
    let providers = providers(modules);
    let unmet = modules.iter().map(|(module, _)| {
        let mut requires = module.requires.iter();
        requires.find_map(|required| unmet(required, modules, &providers, shell))
    });
    let unmet: Vec<Option<Rejection>> = unmet.collect();
    if unmet.iter().any(Option::is_some) {
        return unmet;
    }
    // Every service is there now, so a cycle is all that can be wrong.
    (0..modules.len())
        .map(|index| cycle(index, modules, &providers))
        .collect()
}

fn unmet<T>(
    required: &Requirement,
    modules: &[(ModuleManifest, T)],
    providers: &HashMap<&str, usize>,
    shell: &[Provided],
) -> Option<Rejection> {
    let service = &required.service;
    let find = |provides: &[Provided]| {
        let mut provides = provides.iter();
        provides.find(|p| p.service == *service).cloned()
    };
    let module = providers
        .get(service.as_str())
        .map(|&index| &modules[index].0);
    let module = module.and_then(|module| Some((module.id.as_str(), find(&module.provides)?)));
    let provided = module.or_else(|| Some(("the shell", find(shell)?)));
    let Some((provider, provided)) = provided else {
        return Some(Rejection::MissingService {
            service: service.clone(),
        });
    };
    if required.version.matches(&provided.version) {
        return None;
    }
    Some(Rejection::WrongServiceVersion {
        service: service.clone(),
        required: required.version.clone(),
        found: provided.version,
        provider: provider.to_owned(),
    })
}

/// The modules that a module needs directly, by index.
fn needs<T>(
    index: usize,
    modules: &[(ModuleManifest, T)],
    providers: &HashMap<&str, usize>,
) -> Vec<usize> {
    let requires = modules[index].0.requires.iter();
    requires
        .filter_map(|required| providers.get(required.service.as_str()).copied())
        .collect()
}

/// The shortest way from a module back to itself. Without recursion, since a chain can be long.
fn cycle<T>(
    start: usize,
    modules: &[(ModuleManifest, T)],
    providers: &HashMap<&str, usize>,
) -> Option<Rejection> {
    // Each module that was reached, and from where.
    let mut from: HashMap<usize, usize> = HashMap::new();
    let mut queue = vec![start];
    let mut next = 0;
    while let Some(&index) = queue.get(next) {
        next += 1;
        for needed in needs(index, modules, providers) {
            if needed == start {
                // Backwards from the end to the start.
                let mut path = vec![start];
                let mut current = index;
                while current != start {
                    path.push(current);
                    current = from[&current];
                }
                path.push(start);
                path.reverse();
                let ids = path.iter().map(|&index| modules[index].0.id.clone());
                return Some(Rejection::Cycle {
                    path: ids.collect(),
                });
            }
            if let Entry::Vacant(entry) = from.entry(needed) {
                entry.insert(index);
                queue.push(needed);
            }
        }
    }
    None
}

/// Sorts modules without cycles so that each comes after the ones it needs.
fn providers_first<T>(modules: Vec<(ModuleManifest, T)>) -> Vec<(ModuleManifest, T)> {
    let providers = providers(&modules);
    let needs: Vec<Vec<usize>> = (0..modules.len())
        .map(|index| needs(index, &modules, &providers))
        .collect();
    let mut order = Vec::new();
    let mut done = HashSet::new();
    for start in 0..modules.len() {
        let mut stack = vec![start];
        while let Some(&index) = stack.last() {
            let missing = needs[index].iter().find(|needed| !done.contains(*needed));
            if let Some(&needed) = missing {
                stack.push(needed);
            } else {
                stack.pop();
                if done.insert(index) {
                    order.push(index);
                }
            }
        }
    }
    let mut modules: Vec<Option<_>> = modules.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|index| modules[index].take())
        .collect()
}

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod resolve_tests;
