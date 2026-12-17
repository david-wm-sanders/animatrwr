//! One cancellable replacement. Only the current task can publish a catalogue.
use super::{
    camera,
    catalog::{DemoCharacter, ViewerSelection, preferred_clip, preferred_model},
    i18n::Hud,
    ui::SearchState,
};
use bevy::{
    prelude::*,
    tasks::{IoTaskPool, Task, block_on, poll_once},
};
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::{
    components::{AnimationPlayer, AnimationSet},
    spawn_voxel_character_with_playback,
};
use rwr_catalog::{
    PackageKey,
    integration::{
        ActivePackage, CatalogAssets, CatalogLoading, DiscoveredRwrFiles, LoadedCatalog,
        RegisteredRoots, Rejections,
    },
};

pub(super) struct Request {
    pub package: PackageKey,
    pub library: Option<PackageKey>,
}

type Resolved = (ActivePackage, DiscoveredRwrFiles);

pub(super) enum Work {
    Scan(Task<Result<Resolved, String>>),
    Load(Box<(Resolved, CatalogLoading)>),
}

#[derive(Component, Default, PartialEq, Eq)]
pub(super) enum Progress {
    #[default]
    Waiting,
    Scanning,
    Loading,
    Files(usize, usize),
}

#[derive(Debug)]
pub(super) enum SwitchFailure {
    Discovery(String),
    Loading(String),
    Rejected(Rejections),
}

pub(super) fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.spawn((
        Progress::Waiting,
        Text::default(),
        TextFont {
            font: bevy::text::FontSource::Handle(
                assets.load(bevy::feathers::constants::fonts::REGULAR),
            ),
            font_size: FontSize::Px(16.),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            bottom: px(20),
            left: percent(10),
            max_width: percent(80),
            padding: UiRect::all(px(10)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.055, 0.065, 0.085, 0.95)),
        GlobalZIndex(101),
        Visibility::Hidden,
    ));
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Scene<'w, 's> {
    roots: Option<Res<'w, RegisteredRoots>>,
    catalog: ResMut<'w, LoadedCatalog>,
    loading: ResMut<'w, CatalogLoading>,
    selection: ResMut<'w, ViewerSelection>,
    players: Query<'w, 's, (&'static AnimationPlayer, &'static AnimationSet)>,
    demo: Query<'w, 's, Entity, With<DemoCharacter>>,
}

pub(super) fn poll(
    mut commands: Commands,
    mut search: ResMut<SearchState>,
    mut work: Local<Option<Work>>,
    mut scene: Scene,
    mut assets: CatalogAssets,
    mut progress: Single<(&mut Text, &mut Visibility, &mut Progress)>,
    hud: Res<Hud>,
) {
    let (text, visibility, phase) = &mut *progress;
    let Some(request) = &search.request else {
        // Dropping a scan or its pending handles disconnects every completion
        // from the viewer, even if the asset server finishes a cancelled read.
        *work = None;
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let starting = work.is_none();
    let mut next = Progress::Waiting;
    match advance(&mut work, request, &scene, &mut assets, &mut next) {
        Ok(None) => {
            visibility.set_if_neq(Visibility::Visible);
            if phase.set_if_neq(next) || starting || hud.is_changed() {
                let key = request.package.as_str();
                let label = match **phase {
                    Progress::Waiting => hud.msg_package_waiting_for_catalogue(),
                    Progress::Scanning => hud.msg_package_scanning(key),
                    Progress::Loading => hud.msg_package_loading(key),
                    Progress::Files(ready, total) => {
                        hud.msg_package_loading_progress(key, ready, total)
                    }
                };
                text.0 = format!("{label}   |   {}", hud.msg_package_cancel_hint("Esc"));
            }
            return;
        }
        Err(error) => {
            warn!("Cannot switch to {}: {error}", request.package);
            search.error = Some(match work.as_mut() {
                Some(Work::Load(batch)) if batch.1.rejected.total() != 0 => {
                    warn!("{}", batch.1.rejected);
                    SwitchFailure::Rejected(std::mem::take(&mut batch.1.rejected))
                }
                Some(Work::Load(_)) => SwitchFailure::Loading(error),
                _ => SwitchFailure::Discovery(error),
            });
            search.request = None;
        }
        Ok(Some(next)) => {
            let Some(Work::Load(batch)) = work.take() else {
                unreachable!()
            };
            let ((package, files), loading) = *batch;
            scene.publish(&mut commands, &assets, next);
            *scene.loading = loading;
            commands.insert_resource(package);
            commands.insert_resource(files);
            *search = default();
        }
    }
    *work = None;
    **visibility = Visibility::Hidden;
}

fn advance(
    work: &mut Option<Work>,
    request: &Request,
    scene: &Scene,
    assets: &mut CatalogAssets,
    phase: &mut Progress,
) -> Result<Option<LoadedCatalog>, String> {
    let key = &request.package;
    if !scene.loading.finished {
        *phase = Progress::Waiting;
        return Ok(None);
    }
    match work {
        None => {
            let roots = scene
                .roots
                .as_deref()
                .ok_or("No registered package roots")?
                .clone();
            let package = key.clone();
            let library = request.library.clone();
            *work =
                Some(Work::Scan(IoTaskPool::get().spawn(async move {
                    roots.resolve(&package, library.as_ref())
                })));
            *phase = Progress::Scanning;
        }
        Some(Work::Scan(task)) => {
            *phase = Progress::Scanning;
            let Some(result) = block_on(poll_once(task)) else {
                return Ok(None);
            };
            let (package, files) = result?;
            let loading =
                scene
                    .loading
                    .replacement(&scene.catalog, &package, &files, &assets.server);
            *phase = Progress::Loading;
            *work = Some(Work::Load(Box::new(((package, files), loading))));
        }
        Some(Work::Load(batch)) => {
            let (_, loading) = batch.as_mut();
            let (ready, total) = loading.progress(assets);
            *phase = Progress::Files(ready, total);
            if ready == total {
                return loading.poll(assets);
            }
        }
    }
    Ok(None)
}

impl Scene<'_, '_> {
    #[expect(
        clippy::expect_used,
        reason = "The same system just validated the library and its handle in CatalogLoading::poll"
    )]
    fn publish(&mut self, commands: &mut Commands, assets: &CatalogAssets, next: LoadedCatalog) {
        let previous = self.selection.character.or_else(|| self.demo.single().ok());
        let name = self
            .catalog
            .models
            .get(self.selection.active)
            .map(|(name, _)| name.as_str());
        let index = name
            .filter(|name| unique_model(&self.catalog, name).is_some())
            .and_then(|name| unique_model(&next, name))
            .unwrap_or_else(|| preferred_model(&next.models));
        let animations = next.animations.as_ref().expect("validated library");
        let library = assets
            .animations
            .get(animations)
            .expect("validated animations");
        let old = previous.and_then(|id| self.players.get(id).ok());
        let playback = match old {
            Some((player, set)) if set.0 == *animations => player.clone(),
            Some((player, set)) => {
                let source = assets.animations.get(&set.0);
                AnimationPlayer {
                    clip_name: replacement_clip(source, &player.clip_name, library),
                    time: 0.,
                    playing: player.playing,
                    speed: player.speed,
                }
            }
            None => AnimationPlayer {
                clip_name: preferred_clip(library),
                playing: true,
                speed: 1.,
                time: 0.,
            },
        };
        if let Some(entity) = previous {
            commands.entity(entity).despawn();
        }
        self.selection.active = index;
        self.selection.character = Some(spawn_voxel_character_with_playback(
            commands,
            next.models[index].1.clone(),
            animations.clone(),
            Transform::IDENTITY,
            playback,
        ));
        *self.catalog = next;
        commands.run_system_cached(camera::reset_orbit);
    }
}

fn unique_model(catalog: &LoadedCatalog, name: &str) -> Option<usize> {
    let mut matches = catalog
        .models
        .iter()
        .enumerate()
        .filter(|(_, (candidate, _))| candidate.eq_ignore_ascii_case(name));
    let (index, _) = matches.next()?;
    matches.next().is_none().then_some(index)
}

fn replacement_clip(
    old: Option<&VoxelAnimationAsset>,
    clip: &str,
    next: &VoxelAnimationAsset,
) -> String {
    // Decimal aliases refer to file order in one library only.
    let name = old.and_then(|old| {
        let index = old.name_to_index.get(clip)?;
        old.name_to_index.iter().find_map(|(name, i)| {
            (i == index && !name.is_empty() && name.parse::<usize>().is_err()).then_some(name)
        })
    });
    name.filter(|name| next.name_to_index.contains_key(*name))
        .cloned()
        .unwrap_or_else(|| preferred_clip(next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_aliases_are_resolved_by_name_before_crossing_libraries() {
        let mut old =
            bevy_rwr_assets::parse_animation_asset(include_str!("../../assets/soldier.animations"))
                .unwrap();
        let mut next = old.clone();
        next.clips.push(next.clips[0].clone());
        next.name_to_index.insert("still".into(), 0);
        next.name_to_index.insert("dancing, flossing".into(), 1);
        next.name_to_index.insert("1".into(), 1);
        assert_eq!(
            replacement_clip(Some(&old), "0", &next),
            "dancing, flossing"
        );
        old.name_to_index.remove("dancing, flossing");
        assert_eq!(replacement_clip(Some(&old), "0", &next), "still");
        next.name_to_index.remove("still");
        assert_eq!(replacement_clip(Some(&old), "0", &next), "0");
    }

    #[test]
    fn preserve_only_unique_model_stems() {
        let catalog = LoadedCatalog {
            models: ["Dog", "agent", "dog"]
                .map(|name| (name.to_owned(), Handle::default()))
                .into(),
            ..default()
        };
        assert_eq!(unique_model(&catalog, "AGENT"), Some(1));
        assert_eq!(unique_model(&catalog, "Dog"), None);
        assert_eq!(unique_model(&catalog, "missing"), None);
    }
}
