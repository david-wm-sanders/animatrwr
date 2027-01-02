//! Compare two publication policies. A completed guide is read-only in both.
//! The pool belongs to one animation system and lives across frames.
use super::*;
use crate::RotationSettings;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock},
};

// Only the live policy has this directory. Its keys exist for one frame.
// The lock covers registration only. Different keys can build concurrently.
type ResultCell = Arc<OnceLock<Option<Arc<Guide>>>>;

struct Request {
    rest: Vec3,
    end: f32,
    looping: bool,
    source: Vec<Key>,
    result: ResultCell,
}

#[derive(Default)]
pub(crate) struct Pool {
    settings: RotationSettings,
    ready: VecDeque<Arc<Guide>>,
    requests: Option<Mutex<VecDeque<Request>>>,
}

impl Pool {
    pub(crate) fn new(live: bool) -> Arc<Self> {
        Arc::new(Self {
            requests: live.then(Mutex::default),
            ..default()
        })
    }

    // Called with exclusive ownership before lending the frame to workers.
    pub(crate) fn configure(&mut self, settings: RotationSettings) {
        if self.settings != settings {
            self.ready.clear();
            self.settings = settings;
        }
    }

    pub(crate) fn publish(&mut self, sampler: &mut PoseSampler) {
        for g in sampler.pending.drain(..) {
            if self.ready.iter().any(|old| {
                Arc::ptr_eq(old, &g)
                    || (g.rest == old.rest
                        && g.end.to_bits() == old.end.to_bits()
                        && g.looping == old.looping
                        && g.source == old.source)
            }) {
                continue;
            }
            if self.ready.len() == MAX_GUIDES {
                self.ready.pop_front();
            }
            self.ready.push_back(g);
        }
    }

    pub(crate) fn finish(&mut self) {
        if let Some(requests) = &mut self.requests {
            requests.get_mut().unwrap().clear();
        }
    }

    pub(crate) fn stats(&self) -> (usize, usize) {
        let bytes = self.ready.iter().map(|g| g.payload_bytes()).sum::<usize>();
        (self.ready.len(), bytes)
    }
}

fn register(
    requests: &Mutex<VecDeque<Request>>,
    stick: Stick,
    sample: Sample<'_>,
) -> Option<ResultCell> {
    let mut requests = requests.lock().unwrap();
    if let Some(r) = requests.iter().find(|r| {
        r.rest == stick.rest
            && r.end.to_bits() == sample.clip.end_time.to_bits()
            && r.looping == sample.looping
            && r.source.len() == sample.clip.keyframes.len()
            && keys(sample, stick).eq(r.source.iter().copied().map(Some))
    }) {
        return Some(r.result.clone());
    }
    let source = keys(sample, stick).collect::<Option<_>>()?;
    let result = Arc::new(OnceLock::new());
    if requests.len() == MAX_GUIDES {
        requests.pop_front();
    }
    requests.push_back(Request {
        rest: stick.rest,
        end: sample.clip.end_time,
        looping: sample.looping,
        source,
        result: result.clone(),
    });
    Some(result)
}

impl PoseSampler {
    pub(crate) fn payload_stats(&self) -> (usize, usize) {
        (
            self.guides.len(),
            self.guides.iter().map(Guide::payload_bytes).sum(),
        )
    }

    pub(super) fn shared_rotation(
        &mut self,
        stick: Stick,
        sample: Sample<'_>,
        d: Vec3,
        base: Quat,
        weight: f32,
    ) -> Option<Quat> {
        let pool = self.pool.as_ref()?;
        let _guide = crate::animation::profile::GUIDES.detail();
        // Neither the frozen index nor a worker's own misses need a lock.
        if let Some(g) = pool
            .ready
            .iter()
            .rev()
            .chain(self.pending.iter().rev())
            .find(|g| g.matches(sample, stick))
        {
            return Some(g.at(sample.time, d, base, weight));
        }
        let mut build = || {
            self.builds += 1;
            crate::animation::profile::BUILDS.record();
            Guide::build(sample, stick, self.settings.range).map(Arc::new)
        };
        let guide = if let Some(requests) = &pool.requests {
            register(requests, stick, sample)?
                .get_or_init(build)
                .clone()?
        } else {
            build()?
        };
        let value = guide.at(sample.time, d, base, weight);
        if self.pending.len() == MAX_GUIDES {
            self.pending.pop_front();
        }
        self.pending.push_back(guide);
        Some(value)
    }
}

impl Guide {
    // Count the same owned data in the local and shared trials.
    pub(crate) fn payload_bytes(&self) -> usize {
        size_of::<Self>()
            + (self.source.capacity() + self.path.capacity()) * size_of::<Key>()
            + self.rotations.capacity() * size_of::<Quat>()
            + self.phases.capacity() * size_of::<(f32, f32)>()
    }
}

#[test]
fn lookup_checks_reloaded_keys_bind_loop_duration_and_settings() {
    use bevy_rwr_assets::{AnimationClip, Keyframe};
    let mut clip = AnimationClip {
        keyframes: vec![
            Keyframe {
                time: 0.,
                positions: vec![Vec3::ZERO, Vec3::X],
            },
            Keyframe {
                time: 1.,
                positions: vec![Vec3::ZERO, -Vec3::X],
            },
        ],
        looped: false,
        speed: 1.,
        end_time: 1.,
    };
    let mut pool = Pool::new(true);
    let mut worker = PoseSampler::default();
    for (i, (rest, looping)) in [
        (Vec3::X, false),
        (Vec3::X, false),
        (Vec3::X, true),
        (Vec3::Y, true),
        (Vec3::Y, true),
        (Vec3::Y, true),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 4 {
            clip.end_time = 1.5;
        }
        if i == 5 {
            clip.keyframes[0].positions[1] = Vec3::Z;
        }
        let sample = Sample {
            clip: &clip,
            time: 1.,
            looping,
            frames: (&clip.keyframes[0], &clip.keyframes[1], 1.),
        };
        let stick = Stick { rest, a: 0, b: 1 };
        worker.pool = Some(pool.clone());
        let actual = worker.local(stick, sample, -rest);
        assert_eq!(actual, PoseSampler::default().local(stick, sample, -rest));
        worker.pool = None;
        let p = Arc::get_mut(&mut pool).unwrap();
        p.publish(&mut worker);
        p.finish();
        assert_eq!(p.ready.len(), i.max(1));
    }
    let p = Arc::get_mut(&mut pool).unwrap();
    p.configure(RotationSettings {
        range: TransportRange::new(145., 170.).unwrap(),
        ..default()
    });
    assert!(p.ready.is_empty());
}
