//! Stage 8. Replay frozen appearances through the same GPU reference as
//! Stage 7. A row belongs to a draw, never to a point or cached model.
use super::*;
use crate::{VoxelDraws, VoxelSnapshot};
use bevy::ecs::system::RunSystemOnce;
pub(in super::super::super) mod distance;
mod grid;
mod paint;
use paint::*;

fn snapshot(draws: VoxelDraws, roots: Query<&Children>) -> Vec<VoxelSnapshot> {
    roots
        .iter()
        .filter_map(|children| draws.snapshot(children).ok())
        .collect()
}

// Capture the chosen row by value at shutter time. Accessibility overrides
// belong to the view and require explicit inclusion in a photograph.
struct Photo {
    pose: VoxelSnapshot,
    appearance: Appearance,
}

fn captured(
    pose: VoxelSnapshot,
    base: Appearance,
    assist: Option<Appearance>,
    include: bool,
) -> Photo {
    Photo {
        pose,
        appearance: if include {
            assist.unwrap_or(base)
        } else {
            base
        },
    }
}

fn header(size: UVec2, count: usize, wall: &[u32]) -> Vec<Hit> {
    let mut output = Vec::with_capacity(1 + (count + 1) * wall.len());
    output.push([
        size.x,
        u32::try_from(count).unwrap(),
        u32::try_from(wall.len()).unwrap(),
        0,
    ]);
    output.extend(wall.iter().map(|&z| [z, 0, 0, 0]));
    output
}

struct Trial<'a> {
    world: &'a World,
    scene: &'a Scene,
    fields: Vec<Field<'a>>,
}

impl Trial<'_> {
    fn draw(&self, label: &str, table: &[Appearance], quadratic: bool) -> Vec<Hit> {
        assert_eq!(table.len(), self.fields.len());
        let mut rows = header(self.scene.size, table.len(), &self.scene.wall);
        for (field, style) in self.fields.iter().zip(table) {
            rows.extend(field.paint(*style, quadratic));
        }
        gpu::check(self.world, self.scene.size, label, &rows, None);
        rows
    }

    fn twins(&self, mut photos: Vec<VoxelSnapshot>, outer: u32) {
        assert_eq!(photos.len(), 2);
        // Match the extracted draw sequence even if query order changes.
        let route = self.world.resource::<Route>();
        photos.sort_by_key(|photo| {
            route
                .draws
                .iter()
                .position(|(entity, _)| {
                    self.world.get::<MainEntity>(*entity).unwrap().id() == photo.entity()
                })
                .unwrap()
        });
        assert_ne!(photos[0].entity(), photos[1].entity());
        let allocation = photos[0].allocation().point_offset();
        assert_eq!(allocation, photos[1].allocation().point_offset());
        eprintln!("shared,{allocation},{}", photos[0].point_count());
        let selected = Appearance {
            outer,
            outer_colour: CYAN,
            glow: 0.95,
            opacity: 0.72,
            ..PLAIN
        };
        let mut table = [
            selected,
            Appearance {
                outer,
                outer_colour: AMBER,
                glow: 0.95,
                opacity: 0.72,
                ..PLAIN
            },
        ];
        let accessibility = [
            Appearance {
                outer: 4,
                accent: Accent::Single,
                ..PLAIN
            },
            Appearance {
                outer: 7,
                accent: Accent::Double,
                ..PLAIN
            },
        ];
        let gaussian = self.draw("gauss", &table, false);
        let quadratic = self.draw("quad", &table, true);
        let contrast = self.draw("contrast", &accessibility, false);
        let n = self.scene.wall.len();
        let mut changed = 0;
        let mut overlaps = 0;
        for i in 1 + n..=n * 3 {
            if gaussian[i] != quadratic[i] {
                assert!(matches!(gaussian[i][3], 0 | HALO) && matches!(quadratic[i][3], 0 | HALO));
                changed += 1;
            }
            if i <= n * 2 && gaussian[i][3] == HALO && gaussian[i + n][3] == HALO {
                overlaps += 1;
            }
        }
        assert!(changed > 0 && overlaps > 0);
        eprintln!("profiles,{changed},{overlaps}");
        let mut poses = photos.into_iter();
        let shot = captured(
            poses.next().unwrap(),
            table[0],
            Some(accessibility[0]),
            false,
        );
        let assisted = captured(
            poses.next().unwrap(),
            table[1],
            Some(accessibility[1]),
            true,
        );
        table[0] = Appearance {
            outer: 4,
            outer_colour: RED,
            accent: Accent::Pulse(1.),
            ..PLAIN
        };
        assert_eq!(shot.pose.allocation().point_offset(), allocation);
        assert_eq!(
            self.fields[0].paint(shot.appearance, false),
            gaussian[1 + n..=2 * n]
        );
        assert_eq!(
            self.fields[1].paint(assisted.appearance, false),
            contrast[1 + 2 * n..]
        );
        let pulse = self.draw("one", &table, false);
        assert_ne!(pulse[1 + n..=2 * n], gaussian[1 + n..=2 * n]);
        assert_eq!(pulse[1 + 2 * n..], gaussian[1 + 2 * n..]);
    }

    fn wall(&self) {
        let style = Appearance {
            outer_colour: CYAN,
            glow: 1.,
            ..PLAIN
        };
        let rows = self.draw("wall", &[style; 2], false);
        let n = self.scene.wall.len();
        let mut blocked = 0;
        let mut visible = 0;
        for (i, hit) in rows[1 + n..].iter().enumerate() {
            if hit[3] == HALO {
                if self.scene.wall[i % n] > hit[0] {
                    blocked += 1;
                } else {
                    visible += 1;
                }
            }
        }
        assert!(blocked > 0 && visible > 0);
        eprintln!("leak,{blocked},{visible}");
    }

    fn single(&self) {
        let field = &self.fields[0];
        let base = self.draw("plain", &[PLAIN], false);
        let cyan = Appearance {
            outer_colour: CYAN,
            glow: 0.85,
            ..PLAIN
        };
        self.draw("select", &[cyan], false);
        self.draw(
            "static",
            &[Appearance {
                outer: 4,
                accent: Accent::Single,
                ..PLAIN
            }],
            false,
        );
        self.draw(
            "thick",
            &[Appearance {
                inner: 1,
                inner_colour: 0x3a_1106,
                outer: 4,
                ..PLAIN
            }],
            false,
        );
        let n = self.scene.wall.len();
        let centre = (0..n)
            .filter(|&i| base[i + n + 1][3] == BODY)
            .min_by_key(|&i| {
                let p = i / 4;
                let w = self.scene.size.x as usize;
                (p % w).abs_diff(w / 2).pow(2)
                    + (p / w).abs_diff(self.scene.size.y as usize * 2 / 5).pow(2)
            })
            .unwrap();
        let impact = field.position(centre);
        let mut prior = vec![0u32; n];
        for frame in 0..=12_u8 {
            let t = f32::from(frame) / 12.;
            let strength = 1. - (t * 2. - 1.).abs();
            let width = match frame {
                0..=1 | 11..=12 => 2,
                2..=3 | 9..=10 => 3,
                _ => 4,
            };
            let damage = Appearance {
                outer: width,
                outer_colour: tint(0, strength),
                accent: Accent::Pulse(strength),
                ..PLAIN
            };
            let hit = Appearance {
                accent: Accent::Impact {
                    centre: impact,
                    radius: 10.,
                    strength,
                },
                ..PLAIN
            };
            let ring = Appearance {
                accent: Accent::Ring(3. + 12. * t),
                ..cyan
            };
            let reveal = Appearance {
                accent: Accent::Reveal(t),
                ..PLAIN
            };
            for (label, style) in [
                ("pulse", damage),
                ("impact", hit),
                ("ring", ring),
                ("rise", reveal),
            ] {
                let rows = self.draw(&format!("{label}{frame:02}"), &[style], false);
                for (i, (current, plain)) in rows[1 + n..].iter().zip(&base[1 + n..]).enumerate() {
                    match label {
                        "pulse" if plain[3] == INNER => assert_eq!(current, plain),
                        "impact" if current != plain => {
                            assert_eq!(plain[3], BODY);
                            assert!(field.position(i).distance(impact) <= 10.);
                        }
                        "rise" => {
                            assert!(current[2] >= prior[i]);
                            prior[i] = current[2];
                            if frame == 0 {
                                assert_eq!(*current, [0; 4]);
                            }
                            if frame == 12 {
                                assert_eq!(current, plain);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

pub(in super::super) fn run(app: &mut App, surface: &Surface, reference: &Reference) {
    let name = std::env::var("RWR_OUTLINE_CASE").unwrap();
    if std::env::var("RWR_OUTLINE_PASS").as_deref() == Ok("distance") {
        distance::review(app, surface, reference);
        return;
    }
    let photos = if name.starts_with("twins-") {
        app.world_mut().run_system_once(snapshot).unwrap()
    } else {
        Vec::new()
    };
    let world = app.sub_app(RenderApp).world();
    let clip = world
        .get::<ExtractedView>(world.resource::<Route>().view)
        .unwrap()
        .clip_from_view;
    let near = clip.w_axis.z;
    if name == "full" {
        grid::review(world, surface, reference, near);
        return;
    }
    let scene = Scene::capture(world, surface, reference, true);
    let (origin, _, size) = Scene::window(surface);
    // Store the viewport-relative origin to avoid recentering the crop as limbs move.
    eprintln!(
        "effects,{},{},{},{},{}",
        size.x,
        size.y,
        scene.layers.len(),
        origin.x,
        origin.y
    );
    let focal = 0.5 * clip.y_axis.y * f32::from(u16::try_from(surface.layout.size.y).unwrap());
    let fields = scene
        .layers
        .iter()
        .enumerate()
        .map(|(i, layer)| {
            let quadratic = if name.starts_with("twins-") {
                contours::field::glow::halo(world, surface, i, origin, size, true)
            } else {
                Vec::new()
            };
            Field::new(layer, size, near, focal, quadratic)
        })
        .collect();
    let trial = Trial {
        world,
        scene: &scene,
        fields,
    };
    match name.as_str() {
        "near" => trial.single(),
        "wall" => trial.wall(),
        _ if name.starts_with("twins-") => trial.twins(photos, 3),
        _ => panic!("unsupported effects case"),
    }
}
