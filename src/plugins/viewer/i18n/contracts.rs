//! Fluent takes types from the default locale. Exercise its generated
//! signatures against each complete translation, including numeric plurals.
use super::{Hud, Locale, native_name, texts::Translations};
use std::{collections::BTreeMap, fs, path::Path};

#[test]
fn every_locale_matches_the_generated_modules_and_source_types() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/localizations/translations");
    for locale in Locale::iter() {
        let dir = root.join(locale.as_ref());
        let mut modules = BTreeMap::new();
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "ftl") {
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                modules.insert(name, fs::read_to_string(path).unwrap());
            }
        }
        let sources = modules
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
            .collect::<Vec<_>>();
        let catalogue = Translations::from_modules(*locale, &sources)
            .unwrap_or_else(|err| panic!("{locale}: {err}"));
        let controls = catalogue.controls();
        assert_eq!(controls.msg_language_name(), native_name(*locale));
        assert!(controls.msg_settings_default("15–30").contains("15–30"));
        assert_ne!(
            controls.msg_settings_reset_camera(),
            controls.msg_settings_reset_range()
        );
        assert_ne!(
            controls.msg_settings_changed(),
            controls.msg_settings_write_failed()
        );
        assert!(controls.msg_shortcut_label("Test", "F12").contains("F12"));
        let rotation = controls
            .msg_rotation_local_transport("145", "171")
            .replace(['\u{2068}', '\u{2069}'], "");
        assert!(rotation.contains("145°–171°"), "{locale}: {rotation}");
        assert!(
            catalogue
                .picker()
                .msg_library_choose_for_package("game/vanilla")
                .contains("game/vanilla")
        );
        let hud = catalogue.hud();
        let progress = hud
            .msg_package_loading_progress("game/vanilla", 3, 17)
            .replace(['\u{2068}', '\u{2069}'], "");
        assert!(progress.contains("game/vanilla"), "{locale}: {progress}");
        assert!(progress.contains("3/17"), "{locale}: {progress}");
        assert!(hud.msg_voxel_count("562,442").contains("562,442"));
        let mismatch = hud
            .msg_package_particle_mismatch("Dog_1", 1, 15)
            .replace(['\u{2068}', '\u{2069}'], "");
        assert!(
            mismatch.contains("Dog_1") && mismatch.contains("15"),
            "{mismatch}"
        );
        if *locale == Locale::EnGb {
            assert!(mismatch.contains("1 particle."), "{mismatch}");
        }
        for n in [0, 1, 3] {
            assert!(hud.msg_grid_model_count(n).contains(&n.to_string()));
            assert!(
                hud.msg_package_skipped_models(n, "0", "0", "0")
                    .contains(&n.to_string())
            );
        }
    }
}

#[test]
fn incomplete_or_incompatible_translations_are_rejected() {
    let hud = include_str!("../../../../assets/localizations/translations/en-GB/hud.ftl");
    Hud::validate(hud.as_bytes()).unwrap();
    assert!(Translations::validate_modules(&[(Hud::PATH, hud)]).is_err());
    for bad in [
        hud.replacen("\nphoto-saved =", "\nunexpected-key =", 1),
        hud.replace("{ $shortcut }", "{ $unknown }"),
        format!("{hud}\nbroken = {{"),
    ] {
        assert_ne!(bad, hud, "the invalid fixture must change the source");
        assert!(Hud::validate(bad.as_bytes()).is_err());
    }
}
