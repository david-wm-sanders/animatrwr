//! The active Controls resource always describes the published language.
use bevy::prelude::*;
use bevy_fluent_typed::{Localization, LocalizationPlugin, PreparationStatus};

bevy_fluent_typed::translations! { mod texts }

pub(super) use texts::{Controls, Locale};
pub(super) type Languages = Localization<texts::Translations>;

pub(super) fn choices() -> impl Iterator<Item = Locale> {
    available(cfg!(any(debug_assertions, test)))
}

fn available(development: bool) -> impl Iterator<Item = Locale> {
    Locale::iter()
        .copied()
        .filter(move |&l| development || l != Locale::EnXa)
}

fn system(tags: impl IntoIterator<Item = impl AsRef<str>>) -> Locale {
    tags.into_iter()
        .find_map(|tag| {
            let tag = tag.as_ref().replace('_', "-");
            available(false).find(|l| l.as_ref().eq_ignore_ascii_case(&tag))
        })
        .unwrap_or(Locale::EnGb)
}

pub(super) fn install(app: &mut App) {
    let mut languages = Languages::new(system(sys_locale::get_locales()));
    languages.load::<Controls>();
    app.insert_resource(languages)
        .add_plugins(LocalizationPlugin::<texts::Translations>::new(
            texts::embed_manifest!(),
        ))
        .init_resource::<Switch>()
        .add_systems(Update, publish);
}

#[derive(Resource, Default)]
pub(super) struct Switch {
    pending: Option<Locale>,
    pub failed: bool,
}

impl Switch {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn request(&mut self, target: Locale, languages: &mut Languages) {
        if !self.busy() && choices().any(|l| l == target) {
            self.failed = false;
            self.pending = Some(target);
            languages.set_locale(target);
        }
    }
}

fn publish(mut change: ResMut<Switch>, languages: Res<Languages>) {
    let Some(target) = change.pending else { return };
    if languages.locale() == target {
        change.pending = None;
    } else if let PreparationStatus::Failed(error) = languages.preparation_status() {
        warn!("Could not load {target}: {error:?}");
        change.failed = true;
        change.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_never_selects_the_development_fixture() {
        assert_eq!(system(["en-XA", "fr", "EN_gb"]), Locale::EnGb);
        assert_eq!(system(["fr"]), Locale::EnGb);
        assert_eq!(available(false).collect::<Vec<_>>(), [Locale::EnGb]);
    }

    #[test]
    fn missing_catalogue_keeps_english_and_allows_recovery() {
        let english = include_bytes!("../assets/localizations/translations/en-GB/controls.ftl");
        let plugin = LocalizationPlugin::<texts::Translations>::from_bytes([(
            Locale::EnGb,
            Controls::PATH,
            english.as_slice(),
        )])
        .unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, plugin))
            .init_resource::<Switch>()
            .add_systems(Update, publish);
        app.world_mut()
            .resource_mut::<Languages>()
            .load::<Controls>();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !app.world().contains_resource::<Controls>() {
            app.update();
            assert!(std::time::Instant::now() < deadline);
        }
        for target in [Locale::EnXa, Locale::EnGb] {
            app.world_mut()
                .resource_scope(|world, mut change: Mut<Switch>| {
                    change.request(target, &mut world.resource_mut::<Languages>());
                });
            while app.world().resource::<Switch>().busy() {
                app.update();
                assert_eq!(
                    app.world().resource::<Controls>().msg_playback_pause(),
                    "Pause"
                );
                assert!(std::time::Instant::now() < deadline);
            }
            assert_eq!(
                app.world().resource::<Switch>().failed,
                target == Locale::EnXa
            );
        }
    }
}
