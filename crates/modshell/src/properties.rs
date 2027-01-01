use egui::{CentralPanel, Ui};
use modshell_host::Catalogue;
use modshell_manifest::PropertiesPage;

/// The ID of the shell's own panel with properties. No module can have it, since a colon is not allowed in a manifest.
pub(crate) const PANEL: &str = "shell:properties";
/// The title of its tab, and its name in menus.
pub(crate) const TITLE: &str = "Properties";

/// Which page with properties is shown. The selection decides which ones there are, and the user chooses among those.
#[derive(Debug, Default)]
pub(crate) struct Properties {
    /// The IDs of the pages that the user has chosen, the last one first.
    chosen: Vec<String>,
}

/// The pages with properties of all modules, for anything that can be selected.
fn all_pages(catalogue: &Catalogue) -> impl Iterator<Item = &PropertiesPage> {
    let manifests = catalogue.manifests();
    manifests.flat_map(|manifest| &manifest.contributes.properties)
}

/// Whether there is such a panel. Without a page in any module, it would always be empty.
pub(crate) fn has_panel(catalogue: &Catalogue) -> bool {
    all_pages(catalogue).next().is_some()
}

pub(crate) fn is_page(catalogue: &Catalogue, id: &str) -> bool {
    all_pages(catalogue).any(|page| page.id == id)
}

impl Properties {
    /// The ID of the page to show now, if there is one for what is selected.
    pub(crate) fn page<'a>(&self, catalogue: &'a Catalogue) -> Option<&'a str> {
        let pages = catalogue.properties_pages();
        let mut chosen = self.chosen.iter();
        let chosen = chosen.find_map(|id| pages.iter().find(|page| page.id == *id));
        chosen.or(pages.first()).map(|page| page.id.as_str())
    }

    /// Shows this page from now on, whenever something is selected that it is for.
    pub(crate) fn choose(&mut self, page_id: &str) {
        self.chosen.retain(|id| id != page_id);
        self.chosen.insert(0, page_id.to_owned());
    }

    /// Shows the titles of the pages if there are several, or says why there is none. The page that
    /// [`Properties::page`] returns then belongs below.
    pub(crate) fn show_choice(&mut self, ui: &mut Ui, catalogue: &Catalogue) {
        let pages = catalogue.properties_pages();
        if pages.is_empty() {
            let text = if catalogue.has_selection() {
                "There are no properties for what is selected."
            } else {
                "Nothing is selected."
            };
            CentralPanel::default().show(ui, |ui| ui.weak(text));
            return;
        }
        if pages.len() == 1 {
            return;
        }
        let shown = self.page(catalogue);
        let mut chosen = None;
        egui::Panel::top("properties pages").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for page in pages {
                    let is_shown = shown == Some(&page.id);
                    let title =
                        ui.push_id(&page.id, |ui| ui.selectable_label(is_shown, &page.title));
                    if title.inner.clicked() {
                        chosen = Some(&page.id);
                    }
                }
            });
        });
        if let Some(page_id) = chosen {
            self.choose(page_id);
        }
    }
}
