//! 8D.3.5B. Partition skinning only. Projection and the oracle still
//! address the original actors, including their page-local centre offsets.

type Row = [u32; 4];

pub(in crate::render) fn groups(rows: &[Row], limit: u32) -> u32 {
    rows.iter().map(|row| row[2].div_ceil(limit)).sum()
}

pub(in crate::render) fn buffer_bytes(groups: u32, limits: &wgpu::Limits) -> u64 {
    assert!(groups > 0 && groups <= limits.max_compute_workgroups_per_dimension);
    let bytes = u64::from(groups) * size_of::<Row>() as u64;
    assert!(
        bytes
            <= limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
    );
    bytes
}

// Each page has one persistent upload buffer. Build from this frame's
// remapped slots so rotating the pose table cannot leave stale indices.
pub(in crate::render) struct Jobs {
    limit: u32,
    scratch: Vec<Row>,
}

impl Jobs {
    pub fn new(capacity: u32) -> Self {
        Self {
            limit: u32::MAX,
            scratch: Vec::with_capacity(capacity as usize),
        }
    }

    // The fixture keeps point counts fixed across a trial. Check once per
    // page so small actors use the same upload slice as the unsplit control.
    pub fn select(&mut self, actors: &[Row], limit: u32) {
        assert_ne!(limit, 0);
        self.limit = if actors.iter().all(|row| row[2] <= limit) {
            u32::MAX
        } else {
            limit
        };
    }

    pub fn prepare<'a>(&'a mut self, actors: &'a [Row]) -> &'a [Row] {
        if self.limit == u32::MAX {
            return actors;
        }
        self.scratch.clear();
        for &[source, centre, len, pose] in actors {
            let mut offset = 0;
            while offset < len {
                let n = self.limit.min(len - offset);
                self.scratch
                    .push([source + offset, centre + offset, n, pose]);
                offset += n;
            }
        }
        &self.scratch
    }
}

#[test]
fn chunks_cover_each_destination_once() {
    // Two actors share source points. The second has a remapped pose.
    let mut jobs = Jobs::new(8);
    for limit in [128, 512, 1024, 2048, 4096] {
        jobs.limit = limit;
        for n in [
            0,
            1,
            127,
            128,
            129,
            limit - 1,
            limit,
            limit + 1,
            2 * limit,
            2 * limit + 1,
        ] {
            let actors = [[99, 7, n, 4], [99, 7 + n, n, 1]];
            let rows = jobs.prepare(&actors);
            assert_eq!(u32::try_from(rows.len()).unwrap(), groups(&actors, limit));
            let mut written = 0;
            for &[source, centre, len, pose] in rows {
                assert_eq!(centre, 7 + written);
                assert_eq!(source, 99 + written % n);
                assert_eq!(pose, if written < n { 4 } else { 1 });
                assert_eq!(len, limit.min(n - written % n));
                written += len;
            }
            assert_eq!(written, 2 * n);
        }
    }
}

#[test]
fn only_pages_with_large_actors_need_scratch() {
    let mut jobs = Jobs::new(3);
    let mixed = [[10, 0, 2049, 0], [10, 2049, 100, 1]];
    jobs.select(&mixed, 2048);
    assert_eq!(
        jobs.prepare(&mixed),
        &[[10, 0, 2048, 0], [2058, 2048, 1, 0], [10, 2049, 100, 1]]
    );
    let small = [[10, 0, 2048, 0], [10, 2048, 100, 1]];
    jobs.select(&small, 2048);
    let remapped = [[10, 0, 2048, 1], [10, 2048, 100, 0]];
    assert!(std::ptr::eq(jobs.prepare(&remapped), remapped.as_slice()));
    jobs.select(&mixed, u32::MAX);
    assert!(std::ptr::eq(jobs.prepare(&mixed), mixed.as_slice()));
}

#[test]
fn chunk_counts_fit_one_page() {
    let limits = wgpu::Limits::default();
    for (actors, points, expected) in [(5, 200_000, 490), (500, 2_000, 500)] {
        let rows = vec![[0, 0, points, 0]; actors];
        assert_eq!(groups(&rows, 2048), expected);
        assert!(buffer_bytes(groups(&rows, 128), &limits) <= 128_000);
    }
}
