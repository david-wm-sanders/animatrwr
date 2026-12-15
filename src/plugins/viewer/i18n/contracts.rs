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
        assert!(controls.msg_shortcut("Test", "F12").contains("F12"));
        assert!(
            catalogue
                .picker()
                .msg_choose_library("game/vanilla")
                .contains("game/vanilla")
        );
        let hud = catalogue.hud();
        assert!(hud.msg_files("game/vanilla", 3, 17).contains("17"));
        assert!(
            hud.msg_filtered_count("10", "20", "50.00")
                .contains("50.00")
        );
        for n in [0, 1, 3] {
            assert!(hud.msg_grid_models(n).contains(&n.to_string()));
            assert!(hud.msg_skipped(n, "0", "0", "0").contains(&n.to_string()));
        }
    }
}

#[test]
fn incomplete_or_incompatible_translations_are_rejected() {
    let hud = include_str!("../../../../assets/localizations/translations/en-GB/hud.ftl");
    Hud::validate(hud.as_bytes()).unwrap();
    assert!(Translations::validate_modules(&[(Hud::PATH, hud)]).is_err());
    for bad in [
        hud.replacen("saved =", "unexpected-key =", 1),
        hud.replace("{ $shortcut }", "{ $unknown }"),
        format!("{hud}\nbroken = {{"),
    ] {
        assert!(Hud::validate(bad.as_bytes()).is_err());
    }
}
