//! Directory metadata is read only when a package tab is first opened.
use super::{Picker, SearchChoice, SearchTab, layout, row_display};
use crate::plugins::viewer::ui::tools::ACCENT;
use bevy::prelude::*;
use bevy::{
    feathers::{constants::fonts, display::label},
    picking::Pickable,
    text::{FontSourceTemplate, LineBreak},
};
use bevy_fluent_typed::Localized;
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

#[derive(Clone, Copy)]
enum Origin {
    Game,
    Workshop,
    Custom,
}

impl Origin {
    fn index_name(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Workshop => "workshop",
            Self::Custom => "custom",
        }
    }
}

#[derive(Clone)]
struct Entry {
    key: PackageKey,
    title: String,
    origin: Origin,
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
                PackageOrigin::Game => Origin::Game,
                PackageOrigin::Workshop { .. } => Origin::Workshop,
                PackageOrigin::Named { .. } => Origin::Custom,
            };
            let name = package
                .display_name()
                .unwrap_or_else(|| package.key.name().into());
            entries.push(Entry {
                key: package.key.clone(),
                title: name,
                origin,
                models: package.directory.has_models,
                local,
            });
        }
        Self(entries)
    }

    pub fn rows(
        &self,
        tab: SearchTab,
        pairs: &Pairings,
        pending: Option<&PackageKey>,
    ) -> Vec<(String, PackageLabel, SearchChoice)> {
        let previous = pending.and_then(|key| pairs.history.get(key));
        self.0
            .iter()
            .filter_map(|entry| {
                let key = &entry.key;
                let active = pairs.active.as_ref();
                let (choice, selected) = match tab {
                    SearchTab::Packages if entry.models => (
                        SearchChoice::Package(key.clone(), entry.local),
                        active.is_some_and(|p| p.package == *key),
                    ),
                    SearchTab::Libraries if entry.local => (
                        SearchChoice::Library(key.clone()),
                        active.is_some_and(|p| p.library == *key),
                    ),
                    _ => return None,
                };
                let index =
                    format!("{} {} {key}", entry.title, entry.origin.index_name()).to_lowercase();
                let label = PackageLabel {
                    entry: entry.clone(),
                    selected,
                    previous: tab == SearchTab::Libraries && previous == Some(key),
                };
                Some((index, label, choice))
            })
            .collect()
    }
}

pub(super) struct PackageLabel {
    entry: Entry,
    selected: bool,
    previous: bool,
}

#[derive(Component, Clone, Default)]
pub(super) struct Header;

// Keep the heading and every row on the same tracks inside the scrollbar gutter.
fn columns() -> impl Scene {
    let tracks: Vec<RepeatedGridTrack> = vec![
        GridTrack::flex(50.),
        GridTrack::flex(16.),
        GridTrack::flex(34.),
    ];
    bsn! {
        Node { display:Display::Grid, width:percent(100), grid_template_columns:tracks,
            align_items:AlignItems::Center }
        Pickable::IGNORE
    }
}

fn divided_cell() -> impl Scene {
    bsn! {
        Node { border:UiRect::left(px(1)),padding:UiRect::left(px(10)),min_width:px(0),
            column_gap:px(6),row_gap:px(3),flex_wrap:FlexWrap::Wrap,align_items:AlignItems::Center }
        BorderColor::all(Color::srgba(0.6,0.7,0.8,0.3))
        Pickable::IGNORE
    }
}

fn translated(message: fn(&Picker) -> String) -> impl Scene {
    bsn! {
        @label("")
        Localized::<Text,Picker>::new(message)
        TextFont {font_size:FontSize::Px(14.)}
        TextLayout::linebreak(LineBreak::WordOrCharacter)
        Pickable::IGNORE
    }
}

fn heading(message: fn(&Picker) -> String) -> impl Scene {
    bsn! {
        @translated(message)
        TextColor(ACCENT)
        TextFont {font_size:FontSize::Px(13.)}
    }
}

pub(super) fn header() -> impl Scene {
    bsn! {
        Header
        Node {display:Display::None,flex_shrink:0.,padding:UiRect::axes(px(12),px(4))}
        Pickable::IGNORE
        Children [
            @columns()
            Children [
                @heading(|p| p.msg_package_column_heading())
                --
                @divided_cell()
                Children [ @heading(|p| p.msg_origin_column_heading()) ]
                --
                @divided_cell()
                Children [ @heading(|p| p.msg_library_column_heading()) ]
            ]
        ]
    }
}

fn badge(visible: bool, message: fn(&Picker) -> String) -> impl Scene {
    let display = row_display(visible);
    bsn! {
        Node {display:display,padding:UiRect::axes(px(6),px(2)),border_radius:BorderRadius::all(px(4))}
        BackgroundColor(Color::srgb_u8(13, 32, 40))
        Pickable::IGNORE
        Children [
            @heading(message)
            TextFont {font_size:FontSize::Px(12.)}
        ]
    }
}

pub(super) fn row(data: PackageLabel, display: Display) -> impl Scene {
    let entry = data.entry;
    let origin: fn(&Picker) -> String = match entry.origin {
        Origin::Game => |p| p.msg_origin_game(),
        Origin::Workshop => |p| p.msg_origin_workshop(),
        Origin::Custom => |p| p.msg_origin_custom(),
    };
    let status: fn(&Picker) -> String = if !entry.local {
        |p| p.msg_library_required()
    } else if entry.models {
        |p| p.msg_library_local_animations()
    } else {
        |p| p.msg_library_animations_only()
    };
    let key = format!(" ({})", entry.key);
    let title = entry.title;
    let selected = data.selected;
    let previous = data.previous;
    bsn! {
        @layout::row_base(display, 36.)
        Children [
            @columns()
            Children [
                Node {padding:UiRect::right(px(10))}
                Pickable::IGNORE
                Children [
                    @label(title)
                    TextFont {font_size:FontSize::Px(14.)}
                    TextLayout::linebreak(LineBreak::WordOrCharacter)
                    Node {width:percent(100)}
                    Pickable::IGNORE
                    Children [
                        TextSpan(key)
                        TextFont {font:FontSourceTemplate::Handle(fonts::REGULAR),font_size:FontSize::Px(13.)}
                        TextColor(Color::srgb_u8(175,192,209))
                        Pickable::IGNORE
                    ]
                ]
                --
                @divided_cell()
                Children [ @translated(origin) ]
                --
                @divided_cell()
                Children [
                    @translated(status)
                    --
                    @badge(selected, |p| p.msg_selection_active_badge())
                    --
                    @badge(previous, |p| p.msg_library_previous_choice_badge())
                ]
            ]
        ]
    }
}
