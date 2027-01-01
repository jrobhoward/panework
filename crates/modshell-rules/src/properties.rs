use modshell_manifest::{ModuleManifest, PropertiesPage};

use crate::selected::Selected;

/// The pages with properties of what is selected. Those of the module that it is selected in come first.
pub fn properties_pages<'a>(
    selected: &Selected,
    manifests: impl Iterator<Item = &'a ModuleManifest>,
) -> Vec<&'a PropertiesPage> {
    let pages = manifests.enumerate().flat_map(|(module, manifest)| {
        let pages = manifest.contributes.properties.iter();
        pages.map(move |page| (module, page))
    });
    let mut pages: Vec<_> = pages.filter(|(_, page)| selected.has(&page.kind)).collect();
    pages.sort_by_key(|(module, _)| !selected.is_from(*module));
    pages.into_iter().map(|(_, page)| page).collect()
}

#[cfg(test)]
#[path = "properties_tests.rs"]
mod properties_tests;
