use super::*;

fn width(which: OutlineSlider, value: Edit<f32>) -> SettingsEdits {
    let mut edits = SettingsEdits::default();
    edits.widths[which as usize] = value;
    edits
}

#[test]
fn child_only_inherits_then_pins_and_resets_without_losing_notes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let original = "# ink\r\n[outlines.standard]\r\nminimum_width = 1.5 # far\nfuture = 3\r\n";
    fs::write(&path, original).unwrap();
    let mut settings = load(&path);
    assert_eq!(
        settings.saved.appearance,
        Appearance {
            minimum_width: 1.5,
            ..Appearance::default()
        }
    );
    assert_eq!(settings.pinned(), width(OutlineSlider::Minimum, Set(1.5)));
    let edits = SettingsEdits {
        ink: Set([32, 64, 128]),
        background: Set(Some([10, 12, 34])),
        ..width(OutlineSlider::Maximum, Set(3.))
    };
    assert!(settings.apply(edits).unwrap());
    assert_eq!(settings.saved.appearance.ink, [32, 64, 128]);
    assert!(
        settings
            .apply(width(OutlineSlider::Minimum, Reset))
            .unwrap()
    );
    let edited = fs::read_to_string(&path).unwrap();
    assert!(edited.contains("# far\nfuture = 3\r\n"));
    assert!(edited.contains("[outlines]\r\ncolour = \"#204080\""));
    assert!(edited.contains("maximum_width = 3"));
    let restarted = load(&path);
    assert_eq!(restarted.pinned(), edits);
    assert_eq!(
        restarted.saved.appearance.minimum_width.to_bits(),
        1f32.to_bits()
    );
    assert_eq!(restarted.saved.appearance.background, Some([10, 12, 34]));
}

#[test]
fn nested_dotted_and_inline_updates_keep_other_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    for (original, inline) in [
        ("outlines.standard.maximum_width = 4.0 # px\n", false),
        ("[outlines]\nstandard.maximum_width = 4.0 # px\n", false),
        (
            "outlines = { standard = { maximum_width = 4.0 }, other = 7 }\n",
            true,
        ),
        (
            "[outlines]\nstandard = { maximum_width = 4.0 } # px\n",
            true,
        ),
    ] {
        fs::write(&path, original).unwrap();
        let mut settings = load(&path);
        settings
            .apply(width(OutlineSlider::Maximum, Set(2.5)))
            .unwrap();
        let edited = original.replace("4.0", "2.5");
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
        let reset = width(OutlineSlider::Maximum, Reset);
        if inline {
            for edits in [reset, width(OutlineSlider::Minimum, Set(1.5))] {
                assert!(matches!(settings.apply(edits), Err(SaveError::Invalid(_))));
                assert_eq!(fs::read_to_string(&path).unwrap(), edited);
            }
        } else {
            assert!(settings.apply(reset).unwrap());
            assert!(fs::read_to_string(&path).unwrap().ends_with("# px\n"));
        }
    }
}

#[test]
fn glow_range_edits_preserve_the_other_endpoint_and_comments() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let original = "[outlines]\nglow_range = [1.00, # far\n  16] # close\n";
    fs::write(&path, original).unwrap();
    let mut settings = load(&path);
    assert_eq!(
        settings.saved.appearance.glow_range,
        GlowRange::new(1., 16.).unwrap()
    );
    let edits = SettingsEdits {
        glow_range: Set(GlowRange::new(1., 1.).unwrap()),
        ..Default::default()
    };
    assert!(settings.apply(edits).unwrap());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("16]", "1.0]")
    );
    assert_eq!(load(&path).pinned(), edits);
}

#[test]
fn invalid_appearance_is_blocked_even_when_inactive() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    for field in [
        "outlines.selection_glow = 'flashing'",
        "outlines.glow_range = [0, 12]",
        "outlines.glow_range = [5, 17]",
        "outlines.glow_range = [15, 5]",
        "outlines.glow_range = [nan, 15]",
        "outlines.glow_range = [5, inf]",
        "outlines.glow_range = [5]",
        "outlines.standard.maximum_width = 100",
        "outlines.standard.minimum_width = 3\noutlines.standard.maximum_width = 2",
        "outlines.standard.minimum_width = nan",
        "outlines.standard.maximum_width = inf",
        "outlines.thickness_percent = 0",
        "outlines.colour = '#ff0088ff'",
        "appearance.background_colour = '#zzzzzz'",
    ] {
        let original = format!("display.graphics = 'low'\noutlines.enabled = false\n{field}\n");
        fs::write(&path, &original).unwrap();
        let mut settings = load(&path);
        let SettingsSource::Blocked(error) = &settings.source else {
            panic!("{field}")
        };
        if field.ends_with("100") {
            let message = error.to_string();
            assert!(message.contains("settings.toml"));
            assert!(
                message.contains("outlines.standard.maximum_width = 100 must be between 2 and 4")
            );
        }
        assert_eq!(settings.saved, settings.defaults);
        assert!(matches!(
            settings.apply(unsynced()),
            Err(SaveError::Blocked)
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
    for (min, max, scale) in [(1., 4., 25.), (2., 2., 200.)] {
        fs::write(&path, format!("[outlines]\nthickness_percent = {scale}\n[outlines.standard]\nminimum_width = {min}\nmaximum_width = {max}\n")).unwrap();
        let mut settings = load(&path);
        assert!(matches!(settings.source, SettingsSource::File { .. }));
        let before = fs::read(&path).unwrap();
        for bad in [100., f32::NAN, f32::INFINITY] {
            assert!(matches!(
                settings.apply(width(OutlineSlider::Maximum, Set(bad))),
                Err(SaveError::Invalid(_))
            ));
            assert_eq!(fs::read(&path).unwrap(), before);
        }
    }
}
