//! Transport from the first reachable key. Reconstruct from time so seeking and
//! reversing never depend on a previous render or accumulate drift across loops.
use super::{PoseSampler, Sample, Stick, TransportRange, swing, twist};
use bevy::prelude::*;

#[cfg(test)]
pub(crate) mod shared;

const MAX_GUIDES: usize = 32;
const SUBDIVISIONS: usize = 256;

#[derive(Clone, Copy, PartialEq)]
struct Key {
    time: f32,
    start: Vec3,
    end: Vec3,
}

impl Key {
    fn lerp(self, other: Self, time: f32) -> Self {
        let f = ((time - self.time) / (other.time - self.time).max(1e-6)).clamp(0., 1.);
        Self {
            time,
            start: self.start.lerp(other.start, f),
            end: self.end.lerp(other.end, f),
        }
    }
    fn direction(self, rest: Vec3) -> Vec3 {
        (self.end - self.start).try_normalize().unwrap_or(rest)
    }
}

fn keys(sample: Sample<'_>, stick: Stick) -> impl Iterator<Item = Option<Key>> {
    sample.clip.keyframes.iter().map(move |frame| {
        Some(Key {
            time: frame.time,
            start: *frame.positions.get(stick.a)?,
            end: *frame.positions.get(stick.b)?,
        })
    })
}

pub(super) struct Guide {
    rest: Vec3,
    end: f32,
    looping: bool,
    source: Vec<Key>,
    path: Vec<Key>,
    rotations: Vec<Quat>,
    residual: f32,
    phases: Vec<(f32, f32)>,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Measure near reversal in f64 before rounding the bounded angle to the settings precision"
)]
fn angle(r: Vec3, d: Vec3) -> f32 {
    r.as_dvec3().angle_between(d.as_dvec3()).to_degrees() as f32
}

impl PoseSampler {
    pub(super) fn local(&mut self, stick: Stick, sample: Sample<'_>, d: Vec3) -> Quat {
        let base = Quat::from_rotation_arc(stick.rest, d);
        let range = self.settings.range;
        // Avoid an inverse cosine for sticks clearly outside the transition.
        if stick.rest.dot(d) > range.low.to_radians().cos() + 1e-6 {
            return base;
        }
        let weight = range.weight(angle(stick.rest, d));
        if weight == 0. || sample.clip.keyframes.len() < 2 || sample.clip.end_time <= 0. {
            return base;
        }
        #[cfg(test)]
        if self.pool.is_some() {
            return self
                .shared_rotation(stick, sample, d, base, weight)
                .unwrap_or(base);
        }
        // Compare actual key content, including the endpoints of a reloaded asset.
        // The same path can be reused by every model with this bind direction.
        if let Some(guide) = self.guides.iter().rev().find(|g| g.matches(sample, stick)) {
            return guide.at(sample.time, d, base, weight);
        }
        #[cfg(test)]
        {
            self.builds += 1;
        }
        let Some(guide) = Guide::build(sample, stick, range) else {
            return base;
        };
        let q = guide.at(sample.time, d, base, weight);
        if self.guides.len() == MAX_GUIDES {
            self.guides.pop_front();
        }
        self.guides.push_back(guide);
        q
    }
}

impl Guide {
    fn matches(&self, sample: Sample<'_>, stick: Stick) -> bool {
        self.rest == stick.rest
            && self.looping == sample.looping
            && self.end.to_bits() == sample.clip.end_time.to_bits()
            && self.source.len() == sample.clip.keyframes.len()
            && keys(sample, stick).eq(self.source.iter().copied().map(Some))
    }

    fn build(sample: Sample<'_>, stick: Stick, range: TransportRange) -> Option<Self> {
        let rest = stick.rest;
        let end = sample.clip.end_time;
        let source: Vec<_> = keys(sample, stick).collect::<Option<_>>()?;
        let mut path: Vec<_> = source
            .iter()
            .copied()
            .take_while(|p| p.time <= end)
            .collect();
        let first = *path.first()?;
        let last = *path.last()?;
        // Match particle sampling even when the first authored key starts after zero.
        // Transport the wrap segment as one interval from the last key to the next first.
        if sample.looping && path.len() == source.len() && last.time < end + first.time {
            path.push(Key {
                time: end + first.time,
                ..first
            });
        } else if last.time < end {
            path.push(
                source
                    .get(path.len())
                    .map_or(Key { time: end, ..last }, |&next| last.lerp(next, end)),
            );
        }
        let mut prev = first.direction(rest);
        let mut q = Quat::from_rotation_arc(rest, prev);
        let mut rotations = vec![q];
        for key in &path[1..] {
            let d = key.direction(rest);
            q = (swing(prev, d) * q).normalize();
            rotations.push(q);
            prev = d;
        }
        let residual = if sample.looping && prev.distance(first.direction(rest)) < 1e-5 {
            twist(rotations[0], q, prev)
        } else {
            0.
        };
        let mut guide = Self {
            rest,
            end,
            looping: sample.looping,
            source,
            path,
            rotations,
            residual,
            phases: Vec::new(),
        };
        guide.prepare_phases(range);
        Some(guide)
    }

    fn target(&self, k: usize, d: Vec3, t: f32) -> Quat {
        let q = (swing(self.path[k].direction(self.rest), d) * self.rotations[k]).normalize();
        (Quat::from_axis_angle(
            d,
            -self.residual.to_radians() * ((t - self.path[0].time) / self.end),
        ) * q)
            .normalize()
    }

    fn phase(&self, k: usize, key: Key, range: TransportRange) -> (f32, f32) {
        let d = key.direction(self.rest);
        let w = range.weight(angle(self.rest, d));
        if w <= 0. || w >= 1. {
            return (w, 0.);
        }
        let raw = twist(
            Quat::from_rotation_arc(self.rest, d),
            self.target(k, d, key.time),
            d,
        );
        (w, raw)
    }

    // The table selects only the whole-turn branch. Actual interpolation below
    // always uses the requested time and exact sampled particle direction.
    fn prepare_phases(&mut self, range: TransportRange) {
        let last = self.path.len() - 1;
        let mut grid = Vec::with_capacity(last * SUBDIVISIONS + 1);
        for (k, pair) in self.path.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            for j in 0..=u8::MAX {
                let time = a.time + (b.time - a.time) * (f32::from(j) / 256.);
                grid.push(self.phase(k, a.lerp(b, time), range));
            }
        }
        grid.push(self.phase(last, self.path[last], range));
        unwrap_phases(&mut grid);
        self.phases = grid;
    }

    fn at(&self, time: f32, d: Vec3, base: Quat, weight: f32) -> Quat {
        let first = self.path[0].time;
        let t = if self.looping && time < first {
            time + self.end
        } else {
            time.max(first)
        };
        let t = t.min(self.path[self.path.len() - 1].time);
        let k = self.path.partition_point(|p| p.time <= t).saturating_sub(1);
        let target = self.target(k, d, t);
        if weight >= 1. {
            return target;
        }
        let start = self.path[k].time;
        let f = self.path.get(k + 1).map_or(0., |b| {
            ((t - start) / (b.time - start).max(1e-6)).clamp(0., 1.)
        });
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "Clamped fraction selects grid indices 0 through 256"
        )]
        let index = k * SUBDIVISIONS + (f * 256.).round() as usize;
        let raw = twist(base, target, d);
        let phase = [index, index.saturating_sub(1), index + 1]
            .into_iter()
            .filter_map(|i| self.phases.get(i))
            .find(|&&(w, _)| w > 0. && w < 1.)
            .map_or(raw, |&(_, reference)| unwrap_near(raw, reference));
        (Quat::from_axis_angle(d, (phase * weight).to_radians()) * base).normalize()
    }
}

fn unwrap_near(raw: f32, reference: f32) -> f32 {
    raw + 360. * ((reference - raw) / 360.).round()
}

// Follow each partial transition from its zero-weight edge. At full weight
// adding or removing a whole turn no longer changes the orientation.
fn unwrap_phases(grid: &mut [(f32, f32)]) {
    let mut start = 0;
    while start < grid.len() {
        if grid[start].0 <= 0. || grid[start].0 >= 1. {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < grid.len() && grid[end].0 > 0. && grid[end].0 < 1. {
            end += 1;
        }
        let exiting = start > 0 && grid[start - 1].0 >= 1.;
        let mut last = grid[if exiting { end - 1 } else { start }].1;
        for offset in 0..end - start {
            let i = if exiting {
                end - 1 - offset
            } else {
                start + offset
            };
            last = unwrap_near(grid[i].1, last);
            grid[i].1 = last;
        }
        start = end;
    }
}

// Guide storage only. Excludes allocator overhead and thread-local bookkeeping.
#[cfg(test)]
impl PoseSampler {
    pub(crate) fn cache_stats(samplers: &[&Self]) -> (usize, usize) {
        let mut count = 0;
        let mut bytes = 0;
        for sampler in samplers {
            count += sampler.guides.len();
            bytes += sampler.guides.capacity() * size_of::<Guide>();
            for g in &sampler.guides {
                bytes += (g.source.capacity() + g.path.capacity()) * size_of::<Key>()
                    + g.rotations.capacity() * size_of::<Quat>()
                    + g.phases.capacity() * size_of::<(f32, f32)>();
            }
        }
        (count, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "The smoothstep endpoints and midpoint are exact"
    )]
    fn range_is_finite_ordered_and_smooth_at_its_limits() {
        for (low, high) in [
            (-1., 180.),
            (0., 181.),
            (1., 1.),
            (130., 100.),
            (f32::NAN, 160.),
            (120., f32::INFINITY),
        ] {
            let error = TransportRange::new(low, high).unwrap_err();
            assert_eq!(error.low.to_bits(), low.to_bits());
            assert_eq!(error.high.to_bits(), high.to_bits());
        }
        assert!(TransportRange::new(0., 180.).is_ok());
        let range = TransportRange::default();
        assert_eq!(
            [149., 150., 162.5, 175., 180.].map(|a| range.weight(a)),
            [0., 0., 0.5, 1., 1.]
        );
    }

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "Unwrapping adds exact integer multiples of 360 degrees"
    )]
    fn unwraps_across_both_sides_of_a_full_transition_and_resets() {
        let mut phases = [
            (0., 0.),
            (0.2, 179.),
            (0.8, -179.),
            (1., 0.),
            (0.8, 179.),
            (0.2, -179.),
            (0., 0.),
            (0.1, 42.),
        ];
        unwrap_phases(&mut phases);
        assert_eq!(
            phases.map(|p| p.1),
            [0., 179., 181., 0., -181., -179., 0., 42.]
        );
    }
}
