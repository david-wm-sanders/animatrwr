//! Directory metadata is read only when a package tab is first opened.
use super::{SearchChoice, SearchTab};
use bevy::prelude::*;
use rwr_catalog::{
    PackageIndex, PackageKey,
    discovery::PackageOrigin,
    integration::{ActivePackage, LoadedCatalog, RegisteredRoots},
};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Pair {
    pub package: PackageKey,
    pub library: PackageKey,
}

#[derive(Resource, Default)]
pub(super) struct Pairings {
    pub active: Option<Pair>,
    pub history: HashMap<PackageKey, PackageKey>,
}

// Only a published catalogue counts as a successful choice. A pending request
// (including one that fails and leaves the demo visible) never updates history.
pub(super) fn track_catalog(
    catalog: Res<LoadedCatalog>,
    active: Option<Res<ActivePackage>>,
    mut pairs: ResMut<Pairings>,
) {
    if !catalog.is_changed() {
        return;
    }
    let published = active.filter(|_| !catalog.models.is_empty()).map(|a| Pair {
        package: a.package.clone(),
        library: a.library.clone(),
    });
    pairs.publish(published);
}

impl Pairings {
    fn publish(&mut self, published: Option<Pair>) {
        if let Some(pair) = &published {
            self.history
                .insert(pair.package.clone(), pair.library.clone());
        }
        self.active = published;
    }
}

struct Entry {
    key: PackageKey,
    title: String,
    models: bool,
    local: bool,
}

#[derive(Default)]
pub(super) struct Inventory(Vec<Entry>);

impl Inventory {
    pub fn read(roots: Option<&RegisteredRoots>) -> Self {
        let Some(roots) = roots else {
            return Self::default();
        };
        let index = match PackageIndex::new(&roots.roots) {
            Ok(index) => index,
            Err(error) => {
                warn!("Cannot list packages: {error}");
                return Self::default();
            }
        };
        let mut entries = Vec::new();
        for package in index.packages() {
            let local = match package.local_animations() {
                Ok(file) => file.is_some(),
                Err(error) => {
                    warn!("{error}");
                    false
                }
            };
            let origin = match &package.directory.origin {
                PackageOrigin::Game => "Game",
                PackageOrigin::Workshop { .. } => "Workshop",
                PackageOrigin::Named { .. } => "Custom",
            };
            let name = package
                .display_name()
                .unwrap_or_else(|| package.key.name().into());
            entries.push(Entry {
                key: package.key.clone(),
                title: format!("{name}   |   {origin}"),
                models: package.directory.has_models,
                local,
            });
        }
        Self(entries)
    }

    pub fn rows(
        &self,
        tab: SearchTab,
        active: Option<&Pair>,
    ) -> Vec<(String, String, SearchChoice)> {
        self.0
            .iter()
            .filter_map(|entry| {
                let key = &entry.key;
                let (choice, status, selected) = match tab {
                    SearchTab::Packages if entry.models => (
                        SearchChoice::Package(key.clone(), entry.local),
                        if entry.local {
                            "Local animations"
                        } else {
                            "Animation library required"
                        },
                        active.is_some_and(|p| p.package == *key),
                    ),
                    SearchTab::Libraries if entry.local => (
                        SearchChoice::Library(key.clone()),
                        if entry.models {
                            "Local animations"
                        } else {
                            "Animations only"
                        },
                        active.is_some_and(|p| p.library == *key),
                    ),
                    _ => return None,
                };
                let marker = if selected { "   |   Active" } else { "" };
                let label = format!("{}   |   {status}{marker}\n{key}", entry.title);
                Some((
                    format!("{} {key}", entry.title).to_lowercase(),
                    label,
                    choice,
                ))
            })
            .collect()
    }
}
