//! Validate the feature gates and shader bindings for the wave shading controls.
use super::*;
use wgpu::Features;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Trial {
    Original,
    Near,
    Portable,
    Wave,
    Later,
    Vote,
    Lockstep,
    Combine,
}

impl Trial {
    pub(crate) const ALL: [Self; 8] = [
        Self::Original,
        Self::Near,
        Self::Portable,
        Self::Wave,
        Self::Later,
        Self::Vote,
        Self::Lockstep,
        Self::Combine,
    ];

    pub(in super::super::super) fn flags(self, base: &str) -> String {
        let extra = match self {
            Self::Original | Self::Near => "",
            Self::Portable => ",DEPTH_REJECT",
            Self::Wave => ",DEPTH_REJECT,WAVE_DEPTH",
            Self::Later => ",DEPTH_REJECT,WAVE_DEPTH,LATER",
            Self::Vote => ",DEPTH_REJECT,WAVE_DEPTH,VOTE_TAIL",
            Self::Lockstep => ",LOCKSTEP",
            Self::Combine => ",LOCKSTEP,COMBINE",
        };
        format!("{base}{extra}")
    }

    fn audit(self) -> Option<(&'static str, u64)> {
        match self {
            Self::Portable => Some(("AUDIT_REJECT", 16)),
            Self::Wave | Self::Later | Self::Vote => Some(("AUDIT_REJECT", 32)),
            Self::Combine => Some(("AUDIT_WRITES", 24)),
            _ => None,
        }
    }
}

pub(in super::super::super) fn supported(features: Features) -> bool {
    let packed = Features::SHADER_INT64 | Features::SHADER_INT64_ATOMIC_ALL_OPS;
    features.contains(Features::SUBGROUP) && features.contains(packed)
}

#[test]
fn wave_controls_require_both_capabilities() {
    let packed = Features::SHADER_INT64 | Features::SHADER_INT64_ATOMIC_ALL_OPS;
    assert!(!supported(packed));
    assert!(!supported(Features::SUBGROUP));
    assert!(supported(Features::SUBGROUP | packed));
    for trial in Trial::ALL {
        let flags = trial.flags("PACKED,LOCAL_OFFSETS");
        let mut expected = vec![0, 3, 5, 6, 8, 9, 11, 16, 17];
        let check = |options: &str| {
            let module = validate(DISTRIBUTE, Some(options)).unwrap();
            kernel_bindings(&module, "shade_candidates")
        };
        assert_eq!(check(&flags), expected);
        if let Some((audit, _)) = trial.audit() {
            expected.push(18);
            assert_eq!(check(&format!("{flags},{audit}")), expected);
        }
    }
}
