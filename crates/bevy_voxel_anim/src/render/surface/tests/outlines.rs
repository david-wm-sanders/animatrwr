//! CPU references for depth discontinuities and camera-relative contours.
//! Compare masks independently of shader compilation or GPU availability.
pub mod jumps;
pub mod reuse;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Settings {
    pub size: [u32; 2],
    pub near: f32,
    pub focal: f32,
    pub gap: f32,
    pub slope: f32,
    pub adaptive: u32,
    pub exterior: u32,
}

pub fn eligible(rule: Settings, back: f32, front: f32, d2: u32) -> bool {
    if front <= back {
        return false;
    }
    let distance = f32::from(u16::try_from(d2).unwrap()).sqrt();
    let z = rule.near / front;
    let spacing = rule.focal / z;
    let rise = (distance / spacing - 1.).max(0.) * rule.slope;
    rule.near / back.max(1e-30) - z >= rule.gap + rise
        && (rule.adaptive == 0 || distance <= (0.2 * spacing).clamp(1., 5.))
}

pub fn distance(a: u32, b: u32, width: u32, square: bool) -> (u32, u32) {
    let x = (a % width).abs_diff(b % width);
    let y = (a / width).abs_diff(b / width);
    let d2 = x * x + y * y;
    (if square { x.max(y).pow(2) } else { d2 }, d2)
}

pub fn distance2(a: u32, b: u32, width: u32) -> u32 {
    distance(a, b, width, false).1
}

#[derive(Clone, Copy)]
pub struct Projection {
    pub height: f32,
    pub point: f32,
    pub depth: f32,
}

#[derive(Clone, Copy)]
pub enum Rule {
    Height,
    Point,
}

impl Rule {
    pub fn widths(self, p: Projection) -> [f32; 2] {
        let outer = match self {
            Self::Height => (0.006 * p.height).clamp(1., 4.),
            Self::Point => crate::render::standard::outline_width(p.point),
        };
        [outer * 0.5, outer]
    }
}

// Interpolate the two complete masks bracketing the requested radius.
// The first shell of the interior is a 3x3 square (including diagonals).
pub fn shell(inside: bool, d2: u32) -> Option<u32> {
    match (inside, d2) {
        (true, 1..=2) | (false, 1) => Some(1),
        (true, 3..=8) | (false, 2..=4) => Some(2),
        (false, 5..=9) => Some(3),
        (false, 10..=16) => Some(4),
        _ => None,
    }
}

pub fn coverage(width: f32, radius: u32) -> f32 {
    (width + 1. - f32::from(u8::try_from(radius).unwrap())).clamp(0., 1.)
}

#[test]
fn slope_and_spacing_preserve_the_front_surface() {
    let fixed = Settings {
        size: [20, 20],
        near: 1.,
        focal: 10.,
        gap: 2.5,
        slope: 0.,
        adaptive: 0,
        exterior: 0,
    };
    let slope = Settings { slope: 1., ..fixed };
    let adaptive = Settings {
        adaptive: 1,
        ..fixed
    };
    let (front, back) = (1. / 10., 1. / 14.);
    assert!(!eligible(fixed, front, back, 1));
    assert!(!eligible(fixed, front, front, 1));
    assert!(eligible(fixed, back, front, 16));
    assert!(!eligible(slope, back, front, 16));
    assert!(eligible(slope, 1. / 20., front, 16));
    assert!(eligible(adaptive, back, front, 1));
    assert!(!eligible(adaptive, back, front, 4));
}

#[test]
fn one_row_winner_can_hide_a_valid_disk_edge() {
    // At radius two, the closest-in-depth seed (2,1) hides (1,1)
    // in the same horizontal row. Only the latter lies in the disk.
    let seeds = [(1, 3), (2, 4)];
    let d2 = |x: u32| distance2(0, 10 + x, 10);
    let (winner, _) = seeds.into_iter().max_by_key(|s| s.1).unwrap();
    assert!(d2(winner) > 4);
    assert!(seeds.into_iter().any(|(x, _)| d2(x) <= 4));
}

#[test]
fn square_distance_prefers_the_closest_face_over_a_corner() {
    assert_eq!(distance(0, 22, 10, true), (4, 8));
    assert_eq!(distance(0, 22, 10, false), (8, 8));
    assert!(distance(0, 20, 10, true) < distance(0, 22, 10, true));
}

#[test]
fn fractional_lines_preserve_integer_masks_and_the_far_floor() {
    assert_eq!(shell(true, 2), Some(1));
    assert_eq!(shell(false, 2), Some(2));
    assert_eq!(shell(false, 16), Some(4));
    assert_eq!(shell(false, 17), None);
    assert_eq!(coverage(1., 2), 0.);
    assert_eq!(coverage(2., 2), 1.);
    let mut pose = Projection {
        height: 10.,
        point: 0.3,
        depth: 1000.,
    };
    for rule in [Rule::Height, Rule::Point] {
        let [inner, outer] = rule.widths(pose);
        assert_eq!([inner, outer], [0.5, 1.]);
        assert_eq!(coverage(inner, 1), 0.5);
        assert_eq!(coverage(outer, 1), 1.);
        assert_eq!(coverage(outer, 2), 0.);
    }
    pose.point = 5.;
    assert_eq!(coverage(Rule::Point.widths(pose)[1], 2), 0.25);
    pose.height = 750.;
    pose.point = 12.;
    assert_eq!(Rule::Height.widths(pose), [2., 4.]);
    assert_eq!(Rule::Point.widths(pose), [1.5, 3.]);
}
