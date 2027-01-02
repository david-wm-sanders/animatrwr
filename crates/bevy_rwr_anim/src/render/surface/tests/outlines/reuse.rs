//! Reuse is valid only while the inputs affecting seed eligibility and order agree.
const REACH: u32 = 16;

// These revisions are supplied by the fixture, not inferred by reading
// GPU data or from "paused". A live view must track each dependency or
// conservatively rebuild. A new view/size allocates its own replay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Revisions {
    pub pose: u32,
    pub projection: u32,
    pub viewport: u32,
    pub depth: u32,
    pub sample_layout: u32,
    pub coverage: u32,
    pub ownership: u32,
}

#[derive(Clone, Copy)]
pub struct Style {
    pub tint: [f32; 3],
    pub opacity: f32,
    pub intensity: f32,
    pub width: u32,
}

pub const BASE: Style = Style {
    tint: [1., 0.1, 0.1],
    opacity: 1.,
    intensity: 1.,
    width: 2,
};
pub const FLASH: Style = Style {
    tint: [0.2, 1., 0.3],
    opacity: 0.6,
    intensity: 0.75,
    width: 12,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub revisions: Revisions,
    eligible: bool,
    weight: Option<u32>,
}

impl Key {
    pub fn new(revisions: Revisions, style: Style, weighted: bool) -> Option<Self> {
        // Owner zero is the only changing row. The other owners and the
        // candidate budget stay fixed for the lifetime of this trial.
        (style.width <= REACH).then_some(Self {
            revisions,
            eligible: style.opacity > 0.,
            weight: weighted.then_some(style.width),
        })
    }
}

#[test]
fn field_key_separates_appearance_from_geometry() {
    let rev = Revisions::default();
    let base = Key::new(rev, BASE, false);
    let recoloured = Style {
        tint: FLASH.tint,
        intensity: FLASH.intensity,
        ..BASE
    };
    for weighted in [false, true] {
        assert_eq!(
            Key::new(rev, BASE, weighted),
            Key::new(rev, recoloured, weighted)
        );
    }
    assert_eq!(base, Key::new(rev, FLASH, false));
    assert_ne!(
        base,
        Key::new(
            rev,
            Style {
                opacity: 0.,
                ..BASE
            },
            false
        )
    );
    assert_ne!(base, Key::new(rev, BASE, true));
    assert_ne!(Key::new(rev, BASE, true), Key::new(rev, FLASH, true));
    assert!(
        Key::new(
            rev,
            Style {
                width: REACH + 1,
                ..BASE
            },
            false
        )
        .is_none()
    );
    for change in [
        Revisions { pose: 1, ..rev },
        Revisions {
            projection: 1,
            ..rev
        },
        Revisions { viewport: 1, ..rev },
        Revisions { depth: 1, ..rev },
        Revisions {
            sample_layout: 1,
            ..rev
        },
        Revisions { coverage: 1, ..rev },
        Revisions {
            ownership: 1,
            ..rev
        },
    ] {
        assert_ne!(base, Key::new(change, BASE, false));
    }
}
