//! Match delayed Bevy diagnostics by source frame, including every gather
//! span in the same batch. Never substitute a later frame for a lost result.
use super::*;

// The recorder retires a completed batch at the next render, then publishes
// it in PreUpdate. Allow bounded extra updates for that handoff.
pub(super) const DRAIN: usize = 8;

pub(super) struct Batch {
    frames: std::ops::Range<u32>,
    accepted: std::collections::BTreeSet<u32>,
    paths: Vec<DiagnosticPath>,
    gpu_names: Vec<String>,
    values: BTreeMap<String, Vec<f64>>,
    stale: usize,
    missing: usize,
}

impl Batch {
    pub(super) fn new(first: u32, count: usize, names: &[String], pages: usize) -> Self {
        let gpu_names = names.to_vec();
        let mut paths = names
            .iter()
            .map(|name| DiagnosticPath::new(format!("render/{name}/elapsed_gpu")))
            .collect::<Vec<_>>();
        for i in 0..pages {
            for kind in ["cpu", "gpu"] {
                paths.push(DiagnosticPath::new(format!(
                    "render/page{i}_gather/elapsed_{kind}"
                )));
            }
        }
        Self {
            frames: first..first.checked_add(u32::try_from(count).unwrap()).unwrap(),
            accepted: default(),
            paths,
            gpu_names,
            values: default(),
            stale: 0,
            missing: 0,
        }
    }

    pub(super) fn observe(&mut self, store: &DiagnosticsStore, completed: u32) {
        let measurement = |path: &DiagnosticPath| store.get(path).and_then(|d| d.measurement());
        let Some(tag) = measurement(&DiagnosticPath::const_new(driver::TAG)) else {
            self.missing += 1;
            return;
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
            return;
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
            return;
        };
        self.accepted.insert(id);
        let (gpu, gathers) = row.split_at(self.gpu_names.len());
        let mut push =
            |name: &str, value| self.values.entry(name.to_owned()).or_default().push(value);
        for (name, value) in self.gpu_names.iter().zip(gpu) {
            push(name, *value);
        }
        push("sum", gpu.iter().sum());
        if !gathers.is_empty() {
            push("gather_cpu", gathers.iter().step_by(2).sum());
            push("gather_gpu", gathers.iter().skip(1).step_by(2).sum());
        }
    }

    pub(super) fn complete(&self) -> bool {
        self.accepted.len() == self.frames.len()
    }

    pub(super) fn report(self, label: &str) {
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
            panic!("incomplete GPU samples for {label}, missing frames {lost:?}");
        }
        for (name, mut values) in self.values {
            super::report(&name, label, &mut values);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::diagnostic::{Diagnostic, DiagnosticMeasurement};

    fn diagnostics(id: u32, paths: &[DiagnosticPath]) -> DiagnosticsStore {
        let mut store = DiagnosticsStore::default();
        let time = Instant::now();
        let mut add = |path, value| {
            let mut diagnostic = Diagnostic::new(path);
            diagnostic.add_measurement(DiagnosticMeasurement { time, value });
            store.add(diagnostic);
        };
        add(DiagnosticPath::const_new(driver::TAG), f64::from(id));
        for path in paths {
            add(path.clone(), 2.);
        }
        store
    }

    #[test]
    fn delayed_batches_reject_warmup_duplicates_and_drain_frames() {
        let mut batch = Batch::new(61, 2, &["scene".into()], 1);
        for (id, completed) in [(60, 61), (61, 63), (61, 64), (63, 65), (62, 66)] {
            batch.observe(&diagnostics(id, &batch.paths), completed);
        }
        assert!(batch.complete());
        assert_eq!(
            (batch.accepted.len(), batch.stale, batch.missing),
            (2, 3, 0)
        );
        assert_eq!(batch.values["gather_cpu"], [2., 2.]);
        assert_eq!(batch.values["sum"], [2., 2.]);
    }

    #[test]
    fn missing_or_mixed_span_batches_never_record_partial_values() {
        let mut batch = Batch::new(1, 1, &["scene".into()], 1);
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
        assert!(batch.values.is_empty());
        assert!(!batch.complete());
    }

    #[test]
    #[should_panic(expected = "missing frames [2]")]
    fn missing_frame_fails_the_whole_case_after_bounded_drain() {
        let mut batch = Batch::new(1, 2, &["scene".into()], 0);
        for _ in 0..2 + DRAIN {
            batch.observe(&diagnostics(1, &batch.paths), 2);
        }
        batch.report("incomplete");
    }
}
