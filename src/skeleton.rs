//! Shared rest-pose and animated frames. A stick fixes the primary direction
//! but leaves roll undetermined. The same reference stick supplies the second
//! axis at load time and when a pose is evaluated.
use bevy::prelude::*;

fn shares_particle(first: (usize, usize), second: (usize, usize)) -> bool {
    first.0 == second.0 || first.0 == second.1 || first.1 == second.0 || first.1 == second.1
}


/// Pick the strongest projection among adjacent sticks and their neighbors.
/// A second-ring stick is useful when a limb is straight in the rest pose.
pub(crate) fn rest_frame(bone: usize, stick_particle_indices: &[(usize,usize)],
    particle_positions: &[Vec3], rest_dir: Vec3) -> (Option<usize>, Vec3) {
        let (a, b) = stick_particle_indices[bone];
        let mut best: Option<(usize, f32, Vec3)> = None;
        for (other, &(other_a, other_b)) in stick_particle_indices.iter().enumerate() {
            if bone == other {
                continue;
            }
            let directly_connected = shares_particle((a, b), (other_a, other_b));
            let distance = if directly_connected {
                1.0
            } else if stick_particle_indices.iter().enumerate().any(
                |(middle, &(middle_a, middle_b))| {
                    middle != bone
                        && middle != other
                        && shares_particle((a, b), (middle_a, middle_b))
                        && shares_particle((middle_a, middle_b), (other_a, other_b))
                },
            ) {
                2.0
            } else {
                continue;
            };
            let other_dir = (particle_positions[other_b] - particle_positions[other_a])
                .try_normalize()
                .unwrap_or(Vec3::ZERO);
            let projected = other_dir - rest_dir * other_dir.dot(rest_dir);
            // Divide by graph distance so a similarly useful direct neighbor wins.
            let strength = projected.length_squared() / distance;
            if strength > best.map_or(0.0, |(_, score, _)| score) {
                best = Some((other, strength, projected));
            }
        }

    if let Some((reference, _, axis)) = best.filter(|(_, score, _)| *score > 1e-6) {
        (Some(reference), axis.normalize())
    } else {
        (None, stable_perpendicular(rest_dir))
    }
}

fn project_axis(axis: Vec3, direction: Vec3) -> Vec3 {
    (axis - direction * axis.dot(direction))
        .try_normalize()
        .unwrap_or(Vec3::ZERO)
}

fn stable_perpendicular(direction: Vec3) -> Vec3 {
    let reference =
        if direction.x.abs() <= direction.y.abs() && direction.x.abs() <= direction.z.abs() {
            Vec3::X
        } else if direction.y.abs() <= direction.z.abs() {
            Vec3::Y
        } else {
            Vec3::Z
        };
    project_axis(reference, direction)
}


/// Resolve roll using the projected reference or transport the rest axis for
/// degenerate sticks. At 180 degrees the rest axis gives a deterministic turn.
pub(crate) fn bone_rotation(rest: Vec3, rest_axis: Vec3, direction: Vec3, animated_reference: Option<Vec3>) -> Quat {
        let animated_axis = animated_reference
            .map(|axis| project_axis(axis, direction))
            .filter(|axis| axis.length_squared() > 1e-6)
            .unwrap_or_else(|| {
                // Isolated/degenerate sticks keep a deterministic frame, including
                // when the animated direction is exactly opposite the rest axis.
                let fallback = if rest.dot(direction) < -0.9999 {
                    rest_axis
                } else {
                    Quat::from_rotation_arc(rest, direction) * rest_axis
                };
                let projected = project_axis(fallback, direction);
                if projected.length_squared() > 1e-6 {
                    projected
                } else {
                    stable_perpendicular(direction)
                }
            });
        rotation_between_frames(rest, rest_axis, direction, animated_axis)

}

/// Map one orthonormal frame onto the other using the transpose as the inverse.
fn rotation_between_frames(
    rest_direction: Vec3,
    rest_axis: Vec3,
    animated_direction: Vec3,
    animated_axis: Vec3,
) -> Quat {
    let rest_y = project_axis(rest_axis, rest_direction);
    let rest_z = rest_direction.cross(rest_y).normalize();
    let animated_y = project_axis(animated_axis, animated_direction);
    let animated_z = animated_direction.cross(animated_y).normalize();
    let rest_frame = Mat3::from_cols(rest_direction, rest_y, rest_z);
    let animated_frame = Mat3::from_cols(animated_direction, animated_y, animated_z);
    Quat::from_mat3(&(animated_frame * rest_frame.transpose()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_secondary_axis_beyond_a_collinear_neighbor() {
        let positions = [Vec3::ZERO, Vec3::X, Vec3::X*2., Vec3::X*2. + Vec3::Y];
        let (neighbor, axis) = rest_frame(0, &[(0,1),(1,2),(2,3)], &positions, Vec3::X);
        assert_eq!(neighbor, Some(2));
        assert_eq!(axis, Vec3::Y);
        let q = bone_rotation(Vec3::X, axis, Vec3::X, Some(Vec3::Z));
        assert!((q * axis).abs_diff_eq(Vec3::Z, 1e-5));
    }

    #[test]
    fn isolated_stick_preserves_roll_on_reversal() {
        let (neighbor, axis) = rest_frame(0, &[(0,1)], &[Vec3::ZERO,Vec3::X], Vec3::X);
        assert_eq!(neighbor, None);
        let rotation = bone_rotation(Vec3::X, axis, Vec3::NEG_X, None);
        assert!((rotation * Vec3::X).abs_diff_eq(Vec3::NEG_X, 1e-5));
        assert!((rotation * axis).abs_diff_eq(axis, 1e-5));
    }
}
