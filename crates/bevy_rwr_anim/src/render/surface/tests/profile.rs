//! Local names and aggregation for surface passes and paged gathers.
use super::cost::summary;
use bevy::diagnostic::{DiagnosticPath, DiagnosticsStore};
pub(super) use gpu_benchmark::timestamps::DRAIN;
use gpu_benchmark::timestamps::Samples;
use std::collections::BTreeMap;

pub(super) fn report(kind: &str, label: &str, values: &mut [f64]) {
    let (median, p95) = summary(values);
    eprintln!("sample,{label},{kind},{median:.6},{p95:.6}");
}

pub(super) struct Batch {
    samples: Samples,
    gpu_names: Vec<String>,
    values: BTreeMap<String, Vec<f64>>,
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
            samples: Samples::new(first, u32::try_from(count).unwrap(), paths),
            gpu_names,
            values: BTreeMap::new(),
        }
    }

    pub(super) fn observe(&mut self, store: &DiagnosticsStore, completed: u32) {
        let Some(row) = self.samples.observe(store, completed) else {
            return;
        };
        let (gpu, gathers) = row.split_at(self.gpu_names.len());
        let mut push =
            |name: &str, value| self.values.entry(name.to_owned()).or_default().push(value);
        for (name, value) in self.gpu_names.iter().zip(gpu) {
            push(name, *value);
        }
        push("sum", gpu.iter().sum());
        // Sum each frame before computing percentiles across frames.
        for suffix in ["_compact", "_clear", "_raster"] {
            let mut pages = self
                .gpu_names
                .iter()
                .zip(gpu)
                .filter(|(name, _)| name.starts_with("page") && name.ends_with(suffix))
                .map(|(_, &ms)| ms);
            if let Some(first) = pages.next() {
                push(&format!("pages{suffix}"), first + pages.sum::<f64>());
            }
        }
        if !gathers.is_empty() {
            push("gather_cpu", gathers.iter().step_by(2).sum());
            push("gather_gpu", gathers.iter().skip(1).step_by(2).sum());
        }
    }

    pub(super) fn complete(&self) -> bool {
        self.samples.complete()
    }

    pub(super) fn report(self, label: &str) {
        self.samples.verify(label);
        for (name, mut values) in self.values {
            report(&name, label, &mut values);
        }
    }
}

#[test]
fn surface_spans_exclude_gathers_and_count_each_source_frame_once() {
    use bevy::diagnostic::{Diagnostic, DiagnosticMeasurement};
    use std::time::Instant;
    let mut batch = Batch::new(
        61,
        1,
        &["scene".into(), "page0_clear".into(), "page1_clear".into()],
        2,
    );
    let time = Instant::now();
    let mut store = DiagnosticsStore::default();
    for (name, value) in [
        (gpu_benchmark::TAG, 61.),
        ("render/scene/elapsed_gpu", 2.),
        ("render/page0_clear/elapsed_gpu", 7.),
        ("render/page1_clear/elapsed_gpu", 8.),
        ("render/page0_gather/elapsed_cpu", 1.),
        ("render/page0_gather/elapsed_gpu", 3.),
        ("render/page1_gather/elapsed_cpu", 4.),
        ("render/page1_gather/elapsed_gpu", 6.),
    ] {
        let mut diagnostic = Diagnostic::new(DiagnosticPath::const_new(name));
        diagnostic.add_measurement(DiagnosticMeasurement { time, value });
        store.add(diagnostic);
    }
    batch.observe(&store, 63);
    batch.observe(&store, 64);
    assert!(batch.complete());
    assert_eq!(batch.values["sum"], [17.]);
    assert_eq!(batch.values["pages_clear"], [15.]);
    assert_eq!(batch.values["gather_cpu"], [5.]);
    assert_eq!(batch.values["gather_gpu"], [9.]);
}
