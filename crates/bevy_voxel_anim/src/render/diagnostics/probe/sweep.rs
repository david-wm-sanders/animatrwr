//! Optional counters and readback for the camera sweep only.
use super::visibility::VisibilitySweep;
use bevy::render::{
    diagnostic::{DiagnosticsRecorder, RecordDiagnostics},
    render_resource::{Buffer, CommandEncoder, WgpuLimits},
};

// Same order as the optional counter tail in visible.wgsl.
const COUNTERS: [&str; 12] = [
    "submitted",
    "retained",
    "skip_main",
    "skip_outline",
    "offscreen",
    "pixels_main",
    "pixels_outline",
    "depth_samples",
    "mask_samples",
    "early_main",
    "early_outline",
    "overflow",
];

impl VisibilitySweep {
    pub(in crate::render) fn scratch_words(self, words: u32, limits: &WgpuLimits) -> Option<u32> {
        if !self.count_work {
            return Some(words);
        }
        let n = words.checked_add(u32::try_from(COUNTERS.len()).ok()?)?;
        (u64::from(n) * 4
            <= limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size))
        .then_some(n)
    }

    pub(in crate::render) fn record_work(
        self,
        recorder: Option<&DiagnosticsRecorder>,
        enc: &mut CommandEncoder,
        scratch: &Buffer,
    ) {
        if self.count_work {
            for (i, name) in COUNTERS.iter().rev().enumerate() {
                let start = scratch.size() - (i as u64 + 1) * 4;
                recorder.record_u32(enc, &scratch.slice(start..start + 4), *name);
            }
        }
    }
}
