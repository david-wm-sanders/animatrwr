//! 9.7F. Compare the same adaptive capacity policy with fixed or feedback-driven bins.
use super::{
    Pipelines, REGION64, Slot, Views, activate, current, demand, profile, recovery, scene, update,
};
use bevy::{
    prelude::*,
    render::{RenderApp, render_resource::PipelineCache},
};
use gpu_benchmark::supervision;
use std::sync::atomic::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Flat,
    Regional,
    Auto,
}
use Mode::{Auto, Flat, Regional};

struct Routes {
    flat: Pipelines,
    regional: Pipelines,
    shared_scratch: bool,
}

impl Routes {
    fn new(app: &mut App, cam: Entity) -> Self {
        recovery::force(app, None);
        let w = app.sub_app(RenderApp).world();
        let cache = w.resource::<PipelineCache>();
        let assets = w.resource::<AssetServer>();
        let routes = Self {
            flat: Pipelines::queue_with(cache, assets, true, &[]),
            regional: Pipelines::queue_with(cache, assets, true, REGION64.flags),
            shared_scratch: std::env::var_os("RWR_SHARED_SCRATCH").is_some(),
        };
        // Both pipelines must be ready before the first live transition.
        for mode in [Flat, Regional] {
            routes.start(app, cam, mode);
        }
        routes
    }

    fn start(&self, app: &mut App, cam: Entity, mode: Mode) {
        {
            let world = app.sub_app_mut(RenderApp).world_mut();
            let id = world
                .resource::<crate::render::raster::Registry>()
                .get::<crate::render::raster::Vanilla>()
                .unwrap()
                .id();
            let mut views = world.resource_mut::<Views>();
            views.test_flat = (mode == Auto).then(|| self.flat.clone());
            // The native layout comparison can place Raw and Output in
            // different allocations. Pad only the directory to isolate
            // shader cost while holding all physical buffers constant.
            views.test_routing = Some(if mode == Flat && !self.shared_scratch {
                &[]
            } else {
                REGION64.flags
            });
            views.install_route(
                id,
                if mode == Flat {
                    self.flat.clone()
                } else {
                    self.regional.clone()
                },
            );
        }
        app.update();
        activate(app, cam);
    }
}

fn regional(app: &App, cam: Entity, mode: Mode) -> bool {
    let feedback = current(app, cam).feedback.as_ref().unwrap();
    assert_eq!(feedback.selector.is_some(), mode == Auto);
    feedback
        .selector
        .map_or(mode == Regional, |(s, _)| s.regional)
}

const N: usize = 48;
// Two runs through the scale range and two hard cuts. Keep the projected
// poses deterministic and the set of actors unchanged across the entire loop.
fn move_camera(app: &mut App, cam: Entity, frame: usize) {
    let distance = match frame {
        0..=15 => 320. * 0.05_f32.powf(f32::from(u16::try_from(frame).unwrap()) / 15.),
        16..=31 => 320. * 0.05_f32.powf(f32::from(u16::try_from(31 - frame).unwrap()) / 15.),
        32..=39 => 24.,
        _ => 320.,
    };
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation
        .z = distance;
}

fn check_motion(app: &mut App, cam: Entity, routes: &Routes) {
    let mut reference = [None; N];
    for mode in [Flat, Regional, Auto] {
        move_camera(app, cam, 0);
        routes.start(app, cam, mode);
        for _ in 0..4 {
            update(app, cam);
        }
        let start = current(app, cam);
        let buffers = [Slot::Headers, Slot::Output, Slot::Ids].map(|s| start.buffers[&s].id());
        let mut quiet = 0;
        let mut expected = false;
        for (i, expected_hash) in reference.iter_mut().enumerate() {
            move_camera(app, cam, i);
            let hash = if matches!(i,0|10|12|15|18|22|31..=33|40..=42) {
                let s = recovery::frame(app, cam, "trace").remove(0);
                assert_eq!(*expected_hash.get_or_insert(s.samples), s.samples);
                s.samples.to_hex().to_string()
            } else {
                update(app, cam);
                String::new()
            };
            let pass = current(app, cam);
            let f = pass.feedback.as_ref().unwrap();
            let total = f.completed().unwrap();
            let used = regional(app, cam, mode);
            let oversize = f.oversized.load(Ordering::Relaxed);
            if mode == Auto {
                assert_eq!(used, expected, "frame {i}");
                assert!(oversize <= total);
                if oversize > 0 {
                    expected = true;
                    quiet = 0;
                } else {
                    quiet += 1;
                    if quiet >= 2 {
                        expected = false;
                    }
                }
            }
            assert_eq!(
                buffers,
                [Slot::Headers, Slot::Output, Slot::Ids].map(|s| pass.buffers[&s].id())
            );
            eprintln!(
                "trace,{mode:?},{i},{used},{total},{},{oversize},{hash}",
                pass.reservation.layout.ids
            );
        }
        if mode == Auto {
            assert!(!regional(app, cam, mode));
        }
    }
}

fn verify(app: &mut App, cam: Entity, routes: &Routes, name: &str) {
    if name == "motion" {
        check_motion(app, cam, routes);
        return;
    }
    let mut reference = None;
    for mode in [Flat, Regional, Auto] {
        routes.start(app, cam, mode);
        for _ in 0..5 {
            update(app, cam);
        }
        let sample = recovery::frame(app, cam, "steady").remove(0);
        assert_eq!(*reference.get_or_insert(sample.samples), sample.samples);
        let pass = current(app, cam);
        assert_eq!(pass.feedback.as_ref().unwrap().fade, name == "fade");
        if mode == Auto {
            assert_eq!(
                regional(app, cam, mode),
                !matches!(name, "full" | "partial")
            );
        }
        eprintln!(
            "parity,{name},{mode:?},{},{},{}",
            sample.samples, sample.demand, pass.reservation.layout.ids
        );
    }
    if matches!(name, "zoom" | "fade" | "ties") {
        recovery::force(app, Some(1));
        for _ in 0..3 {
            let miss = recovery::frame(app, cam, "forced").remove(0);
            assert_eq!(Some(miss.samples), reference);
            assert!(regional(app, cam, Auto));
        }
        recovery::force(app, None);
    }
}

fn leg(app: &mut App, cam: Entity, routes: &Routes, name: &str, mode: Mode, round: usize) {
    let moving = name == "motion";
    routes.start(app, cam, mode);
    let mut ms = [0.; N];
    let mut on = 0;
    let mut misses = 0;
    let mut switches = 0;
    let mut switch_ms = 0.;
    let mut prior = regional(app, cam, mode);
    for warm in [true, false] {
        for (i, t) in ms.iter_mut().enumerate() {
            if moving {
                move_camera(app, cam, i);
            }
            let (elapsed, total) = update(app, cam);
            *t = elapsed;
            let used = regional(app, cam, mode);
            if !warm {
                on += usize::from(used);
                misses += usize::from(total > current(app, cam).reservation.layout.ids);
                if prior != used {
                    switches += 1;
                    switch_ms += elapsed;
                }
            }
            prior = used;
        }
    }
    if mode == Auto && moving {
        assert_eq!(switches, 4);
    }
    if moving {
        // Compare the same four transition frames on the fixed routes too.
        let events = if std::env::var("RWR_VIEW_WIDTH").unwrap() == "2560" {
            [10, 25, 33, 42]
        } else {
            [11, 24, 33, 42]
        };
        let sampled = events.map(|i| ms[i]);
        if mode == Auto {
            assert!((sampled.iter().sum::<f64>() - switch_ms).abs() < 1e-6);
        }
        eprintln!(
            "switches,{name},{round},{mode:?},{},{},{},{}",
            sampled[0], sampled[1], sampled[2], sampled[3]
        );
    }
    ms.sort_by(f64::total_cmp);
    eprintln!(
        "leg,{name},{round},{mode:?},{:.5},{:.5},{on},{misses},{switches},{switch_ms:.5}",
        ms[23].midpoint(ms[24]),
        ms[45]
    );
}

#[test]
#[ignore = "Supervised Ultra routing selection, warmed triples and moving recovery"]
fn compare() {
    let name = std::env::var("RWR_SCENE").unwrap();
    let (mut app, cam) = demand::host();
    supervision::admit(&mut app, "routes").unwrap();
    scene(&mut app, cam, if name == "motion" { "zoom" } else { &name });
    let routes = Routes::new(&mut app, cam);
    verify(&mut app, cam, &routes, &name);
    for _ in 0..8 {
        update(&mut app, cam);
    }
    let buffers = || {
        [
            Slot::Ids,
            Slot::Headers,
            Slot::Scene,
            Slot::Raw,
            Slot::Output,
        ]
    };
    let stable = buffers().map(|s| current(&app, cam).buffers[&s].id());
    supervision::admit_timing(&mut app, "selector").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    for round in 0..3 {
        for _ in 0..2 {
            leg(&mut app, cam, &routes, &name, Flat, round);
        }
    }
    for (round, triple) in [
        [Flat, Regional, Auto],
        [Regional, Auto, Flat],
        [Auto, Flat, Regional],
        [Auto, Regional, Flat],
        [Flat, Auto, Regional],
        [Regional, Flat, Auto],
    ]
    .into_iter()
    .enumerate()
    {
        for mode in triple {
            leg(&mut app, cam, &routes, &name, mode, round + 3);
            if routes.shared_scratch {
                assert_eq!(
                    stable,
                    buffers().map(|s| current(&app, cam).buffers[&s].id())
                );
            }
        }
    }
    if name != "motion" {
        for mode in [Flat, Regional, Auto, Auto, Regional, Flat] {
            routes.start(&mut app, cam, mode);
            let mut demand = 0;
            for _ in 0..16 {
                demand = update(&mut app, cam).1;
            }
            let [bins, shade, contour] = profile(&mut app, cam, demand);
            eprintln!("passes,{name},{mode:?},{bins:.5},{shade:.5},{contour:.5}");
        }
    }
    supervision::boundary(&mut app, "after").unwrap();
}
