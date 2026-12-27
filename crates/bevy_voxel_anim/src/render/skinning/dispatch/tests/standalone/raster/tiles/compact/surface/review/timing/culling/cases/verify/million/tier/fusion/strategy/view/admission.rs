//! Test-only admission for one Standard actor per camera. A view being
//! replaced stays charged until its successor has passed all checks.
use super::*;
use bevy::render::render_resource::BufferId;
use scale::atlas::live::stream::ViewBytes;
use std::collections::HashSet;

const MIB: u64 = 1 << 20;
const OVERFLOW: Route = Route::Billboards("view arithmetic overflow");
pub(super) const BUDGET: Route = Route::Billboards("combined view budget");

#[derive(Clone, Copy, Debug)]
pub(super) struct Reservation {
    pub(super) size: UVec2,
    pub(super) scratch: ViewBytes,
    pub(super) camera: u64,
    inputs: [(Option<BufferId>, u64); 2],
}

fn range_end(offset: u32, points: u32, bytes: u64) -> Result<(), Route> {
    let end = offset.checked_add(points).ok_or(OVERFLOW)?;
    if u64::from(end) * 8 > bytes {
        return Err(Route::Billboards("point range outside page"));
    }
    Ok(())
}

impl Reservation {
    pub(super) fn estimate(
        key: Key,
        target: UVec2,
        points: usize,
        source: Option<&Resident>,
        limits: &wgpu::Limits,
    ) -> Result<Self, Route> {
        let [x, y, w, h] = key.rect.to_array();
        let end = UVec2::new(
            x.checked_add(w).ok_or(OVERFLOW)?,
            y.checked_add(h).ok_or(OVERFLOW)?,
        );
        if w == 0
            || h == 0
            || end.cmpgt(target).any()
            || target.max_element() > limits.max_texture_dimension_2d
        {
            return Err(Route::Billboards("invalid target or viewport"));
        }
        if h > u32::from(u16::MAX) {
            return Err(Route::Billboards("projection height limit"));
        }
        let points = u32::try_from(points).map_err(|_| OVERFLOW)?;
        let scratch = Capacity::single_view(
            key.rect.zw(),
            points,
            Trial::parse('r').chunk,
            limits,
            CEILING,
        )
        .map_err(Route::Billboards)?;
        let inputs = if let Some(src) = source {
            range_end(src.row.point_offset, points, src.points.size())?;
            [&src.points, &src.poses].map(|b| (Some(b.id()), b.size()))
        } else {
            [
                (None, u64::from(points) * 8),
                (None, size_of::<crate::poses::Pose>() as u64),
            ]
        };
        if inputs.iter().any(|(_, bytes)| {
            *bytes
                > limits
                    .max_buffer_size
                    .min(limits.max_storage_buffer_binding_size)
        }) {
            return Err(Route::Billboards("input binding limit"));
        }
        // Two resolved Bevy colours, multisampled colour and depth, and
        // one SDR target. Count the backing texture even for a small rect.
        let colour = match key.format {
            wgpu::TextureFormat::Rgba16Float => 8,
            wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb => 4,
            _ => return Err(Route::Billboards("unsupported camera format")),
        };
        let samples = if key.single { 1 } else { 4 };
        let stride = (2 + samples) * colour + samples * 4 + 4;
        let camera = (u64::from(target.x) * u64::from(target.y))
            .checked_mul(stride)
            .ok_or(OVERFLOW)?
            .checked_add(if key.audit || key.live {
                scratch.plane
            } else {
                0
            })
            .ok_or(OVERFLOW)?;
        Ok(Self {
            size: target,
            scratch,
            camera,
            inputs,
        })
    }
}

// Bind the entire pooled buffer, even if this character occupies only a
// subrange. The same page may outlive a resize or serve another camera.
pub(super) fn charge(
    views: impl IntoIterator<Item = Reservation>,
    limit: u64,
) -> Result<u64, Route> {
    let mut seen = HashSet::new();
    let mut total = Capacity::SHARED_BYTES;
    for view in views {
        total = total
            .checked_add(view.camera)
            .and_then(|n| n.checked_add(view.scratch.private))
            .ok_or(OVERFLOW)?;
        for (id, bytes) in view.inputs {
            if id.is_none_or(|id| seen.insert(id)) {
                total = total.checked_add(bytes).ok_or(OVERFLOW)?;
            }
        }
    }
    if total > limit {
        Err(BUDGET)
    } else {
        Ok(total)
    }
}

impl Views {
    pub(super) fn admit(&self, id: Entity, next: Reservation, reuse: bool) -> Result<(), Route> {
        let held = self
            .states
            .iter()
            .filter(|(other, _)| !(reuse && **other == id))
            .filter_map(|(_, state)| state.reservation);
        let peak = charge(held.chain([next]), self.budget.unwrap_or(4096 * MIB))?;
        if !reuse {
            eprintln!("admit,{id:?},{next:?},peak={peak}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> wgpu::Limits {
        wgpu::Limits {
            max_storage_buffer_binding_size: CEILING,
            max_buffer_size: CEILING,
            ..default()
        }
    }

    fn key(size: UVec2) -> Key {
        Key {
            live: false,
            extent: size,
            audit: false,
            single: false,
            rect: UVec4::new(0, 0, size.x, size.y),
            format: wgpu::TextureFormat::Rgba16Float,
        }
    }

    #[test]
    fn limits_before_allocation() {
        let size = UVec2::new(640, 480);
        let mut hardware = limits();
        hardware.max_texture_dimension_2d = 640;
        hardware.max_compute_workgroups_per_dimension = 80;
        let winner = 640 * 480 * 32;
        hardware.max_storage_buffer_binding_size = winner;
        hardware.max_buffer_size = winner;
        let test = |hw: &wgpu::Limits| Reservation::estimate(key(size), size, 1923, None, hw);
        let exact = test(&hardware).unwrap();
        for smaller in [
            wgpu::Limits {
                max_texture_dimension_2d: 639,
                ..hardware.clone()
            },
            wgpu::Limits {
                max_buffer_size: winner - 1,
                ..hardware.clone()
            },
            wgpu::Limits {
                max_storage_buffer_binding_size: winner - 1,
                ..hardware.clone()
            },
            wgpu::Limits {
                max_compute_workgroups_per_dimension: 79,
                ..hardware
            },
        ] {
            assert!(test(&smaller).is_err());
        }
        assert!(Reservation::estimate(key(UVec2::ZERO), size, 1923, None, &hardware).is_err());
        let mut overflow = key(size);
        overflow.rect.x = u32::MAX;
        assert_eq!(
            Reservation::estimate(overflow, size, 1923, None, &hardware).unwrap_err(),
            OVERFLOW
        );
        assert_eq!(range_end(u32::MAX, 1, u64::MAX), Err(OVERFLOW));
        assert!(range_end(5, 2, 56).is_ok());
        assert!(range_end(5, 2, 55).is_err());
        let single = charge([exact], u64::MAX).unwrap();
        assert_eq!(charge([exact], single), Ok(single));
        assert_eq!(charge([exact], single - 1), Err(BUDGET));
        assert_eq!(charge([exact, exact], single), Err(BUDGET));
        let mut resized = test(&hardware).unwrap();
        resized.inputs = resized.inputs.map(|(_, n)| (Some(BufferId::new()), n));
        let shared = charge([resized, resized], u64::MAX).unwrap();
        assert_eq!(shared, single + exact.camera + exact.scratch.private);
        assert_eq!(charge([resized, resized], shared - 1), Err(BUDGET));
        assert_eq!(charge([resized, resized], shared), Ok(shared));
        resized.camera = u64::MAX;
        assert_eq!(charge([resized], u64::MAX), Err(OVERFLOW));
    }

    #[test]
    fn fixture_limits_are_separate_from_device_limits() {
        let size = UVec2::new(1920, 1080);
        let estimate = |ceiling| Capacity::single_view(size, 1923, 2048, &limits(), ceiling);
        let cost = estimate(CEILING).unwrap();
        let bytes = cost.private
            + Capacity::SHARED_BYTES
            + 1923 * 8
            + size_of::<crate::poses::Pose>() as u64;
        assert!(estimate(bytes).is_ok());
        assert_eq!(estimate(bytes - 1).unwrap_err(), "fixture memory budget");
        assert_eq!(
            Capacity::single_view(size, 1_000_001, 2048, &limits(), CEILING).unwrap_err(),
            "point page capacity"
        );
    }

    #[test]
    fn resolution_ladder() {
        for hdr in [false, true] {
            let mut old = None;
            for (x, y) in [(320, 180), (1920, 1080), (2560, 1440), (3840, 2160)] {
                let size = UVec2::new(x, y);
                let mut k = key(size);
                if !hdr {
                    k.format = wgpu::TextureFormat::Rgba8UnormSrgb;
                }
                let next = Reservation::estimate(k, size, 1923, None, &limits()).unwrap();
                let steady = charge([next], 4096 * MIB).unwrap();
                let mut offset = k;
                offset.rect.x = 16;
                offset.rect.y = 8;
                let padded =
                    Reservation::estimate(offset, size + UVec2::new(64, 16), 1923, None, &limits())
                        .unwrap();
                let overlap = charge([next, padded], 4096 * MIB).unwrap();
                eprintln!("overlap,{hdr},{x},{overlap}");
                let peak = charge(old.into_iter().chain([next]), 4096 * MIB).unwrap();
                let cost = next.scratch;
                eprintln!(
                    "estimate,{hdr},{x},{y},{},{},{},{},{},{},{steady},{peak}",
                    cost.winners, cost.bins, cost.plane, cost.contour, cost.private, next.camera
                );
                old = Some(next);
            }
        }
    }
}
