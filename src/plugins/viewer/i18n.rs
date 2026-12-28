//! Viewer translations are embedded so portable builds need no asset directory.
use bevy::prelude::*;
use bevy_fluent_typed::{Localization, LocalizationPlugin};
use unic_langid::LanguageIdentifier;

bevy_fluent_typed::translations! {
    #[allow(
        clippy::doc_markdown,
        clippy::expect_used,
        clippy::explicit_deref_methods,
        clippy::nonminimal_bool,
        clippy::too_many_lines,
        clippy::uninlined_format_args,
        clippy::unwrap_used,
        clippy::used_underscore_binding,
        reason = "Fluent generates this module, including assertions on the build-validated catalogue"
    )]
    mod texts
}

pub(super) use texts::Locale;
pub(super) type Languages = Localization<texts::Translations>;
pub(super) use texts::{Controls, Hud, Picker};
#[cfg(test)]
pub(super) fn request_expanded_text(world: &mut World) {
    world
        .resource_mut::<Localization<texts::Translations>>()
        .set_locale(Locale::EnXa);
}

/// Optional startup language override. Insert before adding the viewer plugin.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewerLanguage(Locale);

impl ViewerLanguage {
    pub(super) fn from_locale(locale: Locale) -> Self {
        Self(locale)
    }

    pub(super) fn locale(self) -> Locale {
        self.0
    }

    pub(super) fn tag(self) -> String {
        self.0.to_string()
    }
}

#[cfg(test)]
pub(super) fn show_expanded_text(app: &mut App) {
    request_expanded_text(app.world_mut());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.world().resource::<Languages>().locale() != Locale::EnXa {
        app.update();
        assert!(std::time::Instant::now() < deadline);
    }
    app.update();
}

fn available(include_test: bool) -> impl Iterator<Item = Locale> {
    Locale::iter()
        .copied()
        .filter(move |&locale| include_test || locale != Locale::EnXa)
}

pub(super) fn choices() -> impl Iterator<Item = Locale> {
    available(cfg!(any(debug_assertions, test)))
}

// The picker displays every language in its own language before its
// translations are loaded. The contract test checks the matching badge.
pub(super) fn native_name(locale: Locale) -> &'static str {
    match locale {
        Locale::EnGb => "English (UK)",
        Locale::EnXa => "Ëñğļïšĥ XA",
    }
}

fn match_tag(tag: &str, include_test: bool) -> Option<Locale> {
    let id = tag.replace('_', "-").parse::<LanguageIdentifier>().ok()?;
    // A disabled test locale must never resolve as a regional English alias.
    if let Ok(exact) = id.to_string().parse::<Locale>() {
        return available(include_test).find(|&locale| locale == exact);
    }
    let mut matches = available(false)
        .filter(|locale| locale.as_ref().split('-').next() == Some(id.language.as_str()));
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

pub(super) fn system_language(preferences: impl IntoIterator<Item = impl AsRef<str>>) -> Locale {
    preferences
        .into_iter()
        .find_map(|tag| match_tag(tag.as_ref(), false))
        .unwrap_or(Locale::EnGb)
}

impl std::str::FromStr for ViewerLanguage {
    type Err = String;

    fn from_str(tag: &str) -> Result<Self, Self::Err> {
        let include_test = cfg!(any(debug_assertions, test));
        match_tag(tag, include_test).map(Self).ok_or_else(|| {
            let tags = available(include_test)
                .map(|locale| locale.to_string())
                .collect::<Vec<_>>();
            format!(
                "unsupported language '{tag}', available languages are {}",
                tags.join(", ")
            )
        })
    }
}

#[derive(Resource, Default)]
pub(super) struct LanguageSwitch {
    pending: Option<(Locale, Option<ViewerLanguage>)>,
    pub failed: bool,
}

impl LanguageSwitch {
    pub fn request(&mut self, choice: Option<Locale>, languages: &mut Languages) {
        let locale = choice.unwrap_or_else(|| system_language(sys_locale::get_locales()));
        if self.pending.is_some() || !choices().any(|v| v == locale) {
            return;
        }
        self.failed = false;
        // Fluent publishes all desired scopes together and retains the previous
        // locale if preparation fails.
        languages.set_locale(locale);
        self.pending = Some((locale, choice.map(ViewerLanguage::from_locale)));
    }
}

pub(super) fn publish_language(
    mut change: ResMut<LanguageSwitch>,
    mut languages: ResMut<Languages>,
    mut dialog: ResMut<super::input::Dialog>,
    mut remember: MessageWriter<super::settings::autosave::Remember>,
) {
    use super::input::Dialog;
    let Some((locale, choice)) = change.pending else {
        return;
    };
    if *dialog != Dialog::Languages {
        let current = languages.locale();
        languages.set_locale(current);
    } else if languages.locale() == locale {
        remember.write(super::settings::autosave::Remember::Language(choice));
        *dialog = Dialog::Closed;
    } else if let bevy_fluent_typed::PreparationStatus::Failed(error) =
        languages.preparation_status()
    {
        warn!("Could not load {locale}: {error:?}");
        change.failed = true;
    } else {
        return;
    }
    change.pending = None;
}

pub(super) fn register(app: &mut App) {
    app.init_resource::<LanguageSwitch>().add_systems(
        Update,
        publish_language
            .after(super::ViewerSet::Shortcuts)
            .before(bevy_voxel_anim::VoxelAnimSet::Animate),
    );
    let locale = app.world().get_resource::<ViewerLanguage>().map_or_else(
        || system_language(sys_locale::get_locales()),
        |language| language.0,
    );
    app.insert_resource(Localization::<texts::Translations>::new(locale));
    app.add_plugins(LocalizationPlugin::<texts::Translations>::new(
        texts::embed_manifest!(),
    ));
}

#[cfg(test)]
mod contracts;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::viewer::{DemoCharacter, tests::embedded_viewer};

    #[test]
    fn locale_matching_and_public_language_list_exclude_the_layout_fixture() {
        for tag in ["en", "EN_gb", "en-AU", "en-US"] {
            assert_eq!(match_tag(tag, true), Some(Locale::EnGb));
        }
        for tag in ["", "en--", "fr", "x", "en-XA", "EN_xa"] {
            assert_eq!(match_tag(tag, false), None);
        }
        assert_eq!(available(false).collect::<Vec<_>>(), [Locale::EnGb]);
        assert_eq!(system_language(["en-XA", "fr", "en_US"]), Locale::EnGb);
        assert_eq!(system_language(["fr"]), Locale::EnGb);
        assert_eq!("EN_xa".parse::<ViewerLanguage>().unwrap().0, Locale::EnXa);
    }

    #[test]
    fn missing_translation_keeps_the_previous_hud_and_active_dialog() {
        use super::super::input::Dialog;
        let dialog = Dialog::Languages;
        let mut app = App::new();
        let english = include_bytes!("../../../assets/localizations/translations/en-GB/hud.ftl");
        // Omit en-XA from this provider to exercise an actual failed load.
        let plugin = LocalizationPlugin::<texts::Translations>::from_bytes([(
            Locale::EnGb,
            Hud::PATH,
            english.as_slice(),
        )])
        .unwrap();
        app.add_plugins((MinimalPlugins, plugin))
            .init_resource::<LanguageSwitch>()
            .add_message::<super::super::settings::autosave::Remember>()
            .insert_resource(dialog)
            .add_systems(Update, publish_language);
        app.world_mut().resource_mut::<Languages>().load::<Hud>();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !app.world().contains_resource::<Hud>() {
            app.update();
            assert!(std::time::Instant::now() < deadline);
        }
        app.world_mut()
            .resource_scope(|world, mut change: Mut<LanguageSwitch>| {
                change.request(Some(Locale::EnXa), &mut world.resource_mut::<Languages>());
            });
        while !app.world().resource::<LanguageSwitch>().failed {
            app.update();
            assert_eq!(
                app.world().resource::<Hud>().msg_photo_saved(),
                "Screenshot saved"
            );
            assert!(std::time::Instant::now() < deadline);
        }
        assert_eq!(app.world().resource::<Languages>().locale(), Locale::EnGb);
        assert!(*app.world().resource::<super::super::input::Dialog>() == dialog);
        assert!(app.world().resource::<LanguageSwitch>().pending.is_none());
        assert!(
            app.world()
                .resource::<Messages<super::super::settings::autosave::Remember>>()
                .is_empty()
        );
    }

    #[test]
    fn model_count_uses_numeric_plural_rules() {
        let app = embedded_viewer(App::new());
        let hud = app.world().resource::<Hud>();
        for (count, expected) in [(0, "0 models"), (1, "1 model"), (12, "12 models")] {
            assert_eq!(
                hud.msg_grid_model_count(count)
                    .replace(['\u{2068}', '\u{2069}'], ""),
                format!("LAB BENCH ({expected})")
            );
        }
    }

    #[test]
    fn embedded_english_catalogue_supplies_the_loading_label() {
        let mut app = embedded_viewer(App::new());
        let world = app.world_mut();
        let demo = world
            .query_filtered::<Entity, With<DemoCharacter>>()
            .single(world)
            .unwrap();
        world.despawn(demo);
        app.update();

        let world = app.world_mut();
        let message = world.resource::<Hud>().msg_character_loading();
        assert_eq!(message, "Loading character…");
        assert!(
            world
                .query::<&Text>()
                .iter(world)
                .any(|text| text.contains(&message))
        );
    }
}
