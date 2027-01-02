use std::collections::{BTreeMap, BTreeSet};

use pw_manifest::{ModuleManifest, Provided, Rejection, Resolution, resolve};

/// What the user wants of the modules that are there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// The IDs of modules that are not to be used.
    pub off: BTreeSet<String>,
    /// The name of the file to use, for modules that are in several. Otherwise, the one with the newest version is used.
    pub files: BTreeMap<String, String>,
}

/// A bundle in the directory with modules.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FoundModule {
    /// The name of the file.
    pub file: String,
    /// What the module says about itself, or why that can't be read.
    pub manifest: Result<ModuleManifest, String>,
}

/// What becomes of a module that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Usage {
    /// Its panels and commands are there. It is loaded when something of it is first used.
    Used,
    /// The user has turned it off.
    Off,
    /// It needs something from a module that is turned off, or from one that waits itself.
    Waits {
        /// The ID of the module that is turned off.
        module: String,
    },
    /// The same module is in another file, which the user has chosen or which has a newer version.
    OtherFile {
        /// The name of that file.
        file: String,
    },
    /// It can't be used together with the others.
    Rejected(Rejection),
    /// Its manifest can't be read.
    Unreadable,
}

/// Decides what becomes of each module. Also returns the indices of those that are used, each after the ones that it
/// needs. `shell` are the services of the shell.
pub(crate) fn arrange(
    found: &[FoundModule],
    choices: &Choices,
    shell: &[Provided],
) -> (Vec<Usage>, Vec<usize>) {
    let mut usages: Vec<Usage> = found
        .iter()
        .map(|module| match &module.manifest {
            Err(_) => Usage::Unreadable,
            Ok(manifest) if choices.off.contains(&manifest.id) => Usage::Off,
            Ok(manifest) => match chosen_file(found, choices, &manifest.id) {
                Some(file) if *file != module.file => Usage::OtherFile { file: file.clone() },
                Some(_) => Usage::Used,
                None => newer_file(found, manifest).map_or(Usage::Used, |file| {
                    let file = file.to_owned();
                    Usage::OtherFile { file }
                }),
            },
        })
        .collect();
    let wanted = found.iter().enumerate().filter_map(|(index, module)| {
        let manifest = module.manifest.as_ref().ok()?;
        (usages[index] == Usage::Used).then(|| (manifest.clone(), index))
    });
    let Resolution {
        accepted, rejected, ..
    } = resolve(wanted.collect(), shell);
    for module in rejected {
        usages[module.tag] = Usage::Rejected(module.reason);
    }
    explain_waiting(found, &mut usages);
    let order = accepted.into_iter().map(|(_, index)| index);
    (usages, order.collect())
}

/// The file that the user has chosen for a module, if it is there.
fn chosen_file<'a>(
    found: &[FoundModule],
    choices: &'a Choices,
    module_id: &str,
) -> Option<&'a String> {
    let file = choices.files.get(module_id)?;
    let mut found = found.iter();
    let is_there = found.any(|module| {
        let manifest = module.manifest.as_ref();
        module.file == *file && manifest.is_ok_and(|manifest| manifest.id == module_id)
    });
    is_there.then_some(file)
}

/// The file with the newest version of a module, if that is newer than this one. Files that can't be read don't count.
fn newer_file<'a>(found: &'a [FoundModule], than: &ModuleManifest) -> Option<&'a str> {
    let others = found.iter().filter_map(|module| {
        let manifest = module.manifest.as_ref().ok()?;
        let version = &manifest.version;
        let is_newer = version.cmp_precedence(&than.version).is_gt();
        (manifest.id == than.id && is_newer).then_some((version, module.file.as_str()))
    });
    // The first of several with the same version, which is the one that is used.
    let newest = others.reduce(|newest, other| {
        if other.0.cmp_precedence(newest.0).is_gt() {
            other
        } else {
            newest
        }
    });
    newest.map(|(_, file)| file)
}

/// Finds the modules that are rejected only because others are off. That is no mistake, but what the user wants.
fn explain_waiting(found: &[FoundModule], usages: &mut [Usage]) {
    // Each round finds those that need one of the round before.
    loop {
        let waiting = usages.iter().enumerate().find_map(|(index, usage)| {
            let Usage::Rejected(Rejection::MissingService { service }) = usage else {
                return None;
            };
            let mut others = found.iter().zip(&*usages);
            let module = others.find_map(|(other, usage)| {
                let manifest = other.manifest.as_ref().ok()?;
                let mut provides = manifest.provides.iter();
                provides.find(|provided| provided.service == *service)?;
                match usage {
                    Usage::Off => Some(manifest.id.clone()),
                    Usage::Waits { module } => Some(module.clone()),
                    _ => None,
                }
            });
            Some((index, module?))
        });
        let Some((index, module)) = waiting else {
            return;
        };
        usages[index] = Usage::Waits { module };
    }
}

#[cfg(test)]
#[path = "choices_tests.rs"]
mod choices_tests;
