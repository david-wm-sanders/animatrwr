//! Matched mesh layers for queued and on-demand deep stacks.
use super::*;

pub(super) const ALPHA: f32 = 1. / 16.;

pub(super) fn side() -> usize {
    let size = std::env::var("RWR_STACK_SIDE").map_or(32, |s| s.parse().unwrap());
    assert!(matches!(size, 8 | 32));
    size
}

// Distinct planes fixed to a central square, whichever way we look.
// Offset their depths from the integer arm positions. Keep the glass faint
// so dropping the far end of a long stack remains visible.
pub(super) fn glass(i: usize, layers: usize) -> (f32, Vec3) {
    let index = f32::from(u8::try_from(i).unwrap());
    // Fourteen panes sandwich the coincident arms at ranks 8 and 9
    // (one-based), splitting a depth tie across both replay widths.
    let z = if layers == 14 {
        if i < 7 {
            4. + index * 0.25
        } else {
            -4. - (index - 7.) * 0.25
        }
    } else {
        (index - 16.) * 0.25 + 0.125
    };
    (z, [Vec3::X, Vec3::Z, Vec3::ONE][i % 3])
}

pub(super) fn place(app: &mut App, cam: Entity, layers: usize, z: f32) -> Vec<Entity> {
    let clip = app.world().get::<BevyCamera>(cam).unwrap().clip_from_view();
    app.world_mut().entity_mut(cam).insert(eye(z));
    (0..layers)
        .map(|i| {
            let (plane, rgb) = glass(i, layers);
            let side = (z - plane).abs() / (4. * clip.y_axis.y)
                * f32::from(u16::try_from(side()).unwrap())
                / 32.;
            let at = Transform::from_xyz(0., 1., plane).with_scale(Vec3::splat(side / 100.));
            let id = pane(app, at, AlphaMode::Blend);
            let w = app.world_mut();
            let handle = w
                .get::<MeshMaterial3d<StandardMaterial>>(id)
                .unwrap()
                .0
                .clone();
            w.resource_mut::<Assets<StandardMaterial>>()
                .get_mut(&handle)
                .unwrap()
                .base_color = Color::linear_rgba(rgb.x, rgb.y, rgb.z, ALPHA);
            id
        })
        .collect()
}

fn compose(stack: &[(f32, Vec3, f32)]) -> Vec3 {
    stack.iter().fold(Vec3::Y, |back, &(_, colour, alpha)| {
        back.lerp(colour, alpha)
    })
}

// Read the compute surfaces outside timing. Independently insert the
// analytically projected panes, then blend the four linear samples per pixel.
pub(super) fn oracle(
    app: &App,
    cam: Entity,
    layers: usize,
    image: &[u8],
    states: &[State],
    positions: &[Vec3],
) {
    let gpu = &app
        .sub_app(RenderApp)
        .world()
        .resource::<Host>()
        .pipes
        .renderer
        .gpu;
    assert_eq!(states.len(), positions.len());
    let pages: Vec<_> = states
        .iter()
        .map(|s| words::<Pair>(gpu, &s.runner.stream.saved))
        .collect();
    let clip = app.world().get::<BevyCamera>(cam).unwrap().clip_from_view();
    let z = app.world().get::<Transform>(cam).unwrap().translation.z;
    let mut stack = Vec::with_capacity(layers + pages.len());
    let mut deep = 0;
    let mut max_error = 0;
    let mut truncated_error = 0.0_f32;
    let mut ties = 0;
    let span = side();
    let expected = span * span * 4;
    let centre = (128 - span / 2)..(128 + span / 2);
    for y in centre.clone() {
        for x in centre.clone() {
            let pixel = y * 256 + x;
            let mut sum = Vec3::ZERO;
            for lane in 0..4 {
                stack.clear();
                let idx = address(pixel, lane);
                for page in &pages {
                    let [depth, colour] = page[idx];
                    assert_ne!(colour, 0, "missing arm at {pixel} lane {lane}");
                    let rgb =
                        Vec4::from_array(colour.to_le_bytes().map(f32::from)).truncate() / 255.;
                    stack.push((f32::from_bits(depth), rgb, 0.5));
                }
                ties += usize::from(pages[0][idx][0] == pages[1][idx][0]);
                for i in 0..layers {
                    let (plane, rgb) = glass(i, layers);
                    let depth = clip.project_point3(Vec3::NEG_Z * (z - plane).abs()).z;
                    stack.push((depth, rgb, ALPHA));
                }
                // Stable sort keeps red before blue at equal depth.
                stack.sort_by(|a, b| a.0.total_cmp(&b.0));
                if layers == 14 && z < 0. {
                    assert_eq!(stack[7].0.to_bits(), stack[8].0.to_bits());
                }
                let correct = compose(&stack);
                let fixed = compose(&stack[stack.len().saturating_sub(8)..]);
                truncated_error = truncated_error.max((correct - fixed).abs().max_element());
                deep += usize::from(stack.len() > 8);
                sum += correct;
            }
            max_error = max_error.max(check_pixel(image, pixel, sum * 0.25));
        }
    }
    assert_eq!(
        deep,
        if layers + pages.len() > 8 {
            expected
        } else {
            0
        }
    );
    assert_eq!(
        ties,
        if positions[0] == positions[1] {
            expected
        } else {
            0
        }
    );
    if layers > 6 && pages.len() == 2 {
        assert!(truncated_error > 0.001);
    }
    eprintln!("oracle,{layers},{z},{deep},{ties},{max_error},{truncated_error:.6}");
}
