//! Accept only complete measurements tagged with a source frame in the
//! requested interval. A small bounded drain covers delayed diagnostics.
use bevy::diagnostic::{DiagnosticPath, DiagnosticsStore};
pub const DRAIN: usize = 8;

pub struct Samples {
    frames: std::ops::Range<u32>,
    accepted: std::collections::BTreeSet<u32>,
    paths: Vec<DiagnosticPath>,
    stale: usize,
    missing: usize,
}

impl Samples {
    pub fn next(app: &bevy::app::App, count: usize, paths: Vec<DiagnosticPath>) -> Self {
        let Ok(count) = u32::try_from(count) else {
            unreachable!("too many samples")
        };
        Self::new(crate::completed(app) + 1, count, paths)
    }

    pub fn read(&mut self, app: &bevy::app::App) -> Option<Vec<f64>> {
        self.observe(
            app.world().resource::<DiagnosticsStore>(),
            crate::completed(app),
        )
    }

    pub fn new(first: u32, count: u32, paths: Vec<DiagnosticPath>) -> Self {
        assert!(count > 0 && !paths.is_empty());
        Self {
            frames: first..first + count,
            accepted: std::collections::BTreeSet::new(),
            paths,
            stale: 0,
            missing: 0,
        }
    }

    pub fn observe(&mut self, store: &DiagnosticsStore, completed: u32) -> Option<Vec<f64>> {
        let measurement = |path: &DiagnosticPath| store.get(path).and_then(|d| d.measurement());
        let Some(tag) = measurement(&DiagnosticPath::const_new(crate::TAG)) else {
            self.missing += 1;
            return None;
        };
        // record_u32 is exposed through Bevy's f64 diagnostic value.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "Checked by exact round trip below"
        )]
        let id = tag.value as u32;
        assert_eq!(tag.value.to_bits(), f64::from(id).to_bits());
        assert!(id <= completed, "diagnostics ahead of the GPU");
        if !self.frames.contains(&id) || self.accepted.contains(&id) {
            self.stale += 1;
            return None;
        }
        let Some(row) = self
            .paths
            .iter()
            .map(|path| {
                measurement(path)
                    .filter(|m| m.time == tag.time && m.value.is_finite())
                    .map(|m| m.value)
            })
            .collect::<Option<Vec<_>>>()
        else {
            self.missing += 1;
            return None;
        };
        self.accepted.insert(id);
        Some(row)
    }

    pub fn complete(&self) -> bool {
        self.accepted.len() == self.frames.len()
    }

    pub fn verify(self, label: &str) {
        eprintln!(
            "timestamps,{label},frames={:?},fresh={},stale={},missing={}",
            self.frames,
            self.accepted.len(),
            self.stale,
            self.missing
        );
        if !self.complete() {
            let lost: Vec<_> = self
                .frames
                .filter(|id| !self.accepted.contains(id))
                .collect();
            assert!(
                lost.is_empty(),
                "incomplete GPU samples for {label}, missing frames {lost:?}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::diagnostic::{Diagnostic, DiagnosticMeasurement};
    use std::time::Instant;
    fn batch(first: u32, count: u32) -> Samples {
        Samples::new(
            first,
            count,
            vec![
                DiagnosticPath::const_new("scene"),
                DiagnosticPath::const_new("gather"),
                DiagnosticPath::const_new("other"),
            ],
        )
    }

    fn diagnostics(id: u32, paths: &[DiagnosticPath]) -> DiagnosticsStore {
        let mut store = DiagnosticsStore::default();
        let time = Instant::now();
        let mut add = |path, value| {
            let mut diagnostic = Diagnostic::new(path);
            diagnostic.add_measurement(DiagnosticMeasurement { time, value });
            store.add(diagnostic);
        };
        add(DiagnosticPath::const_new(crate::TAG), f64::from(id));
        for path in paths {
            add(path.clone(), 2.);
        }
        store
    }

    #[test]
    fn delayed_batches_reject_warmup_duplicates_and_drain_frames() {
        let mut batch = batch(61, 2);
        for (id, completed) in [(60, 61), (61, 63), (61, 64), (63, 65), (62, 66)] {
            batch.observe(&diagnostics(id, &batch.paths), completed);
        }
        assert!(batch.complete());
        assert_eq!(
            (batch.accepted.len(), batch.stale, batch.missing),
            (2, 3, 0)
        );
    }

    #[test]
    fn missing_or_mixed_span_batches_never_record_partial_values() {
        let mut batch = batch(1, 1);
        batch.observe(&DiagnosticsStore::default(), 1);
        batch.observe(&diagnostics(1, &batch.paths[..2]), 1);
        let mut mixed = diagnostics(1, &batch.paths);
        let gather = mixed.get_mut(&batch.paths[2]).unwrap();
        gather.add_measurement(DiagnosticMeasurement {
            time: gather.measurement().unwrap().time + std::time::Duration::from_millis(1),
            value: 3.,
        });
        batch.observe(&mixed, 1);
        assert_eq!(batch.missing, 3);
        assert!(batch.accepted.is_empty());
        assert!(!batch.complete());
    }

    #[test]
    #[should_panic(expected = "missing frames [2]")]
    fn missing_frame_fails_the_whole_case_after_bounded_drain() {
        let mut batch = batch(1, 2);
        for _ in 0..2 + DRAIN {
            batch.observe(&diagnostics(1, &batch.paths), 2);
        }
        batch.verify("incomplete");
    }
}
