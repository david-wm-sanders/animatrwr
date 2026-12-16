use bevy::math::{IVec3, Vec3};
use std::fmt;

/// Integer centre of a voxel in model rest space. Each axis fits nine bits.
///
/// Animated positions and skeleton particles remain floating point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VoxelPosition(IVec3);

impl VoxelPosition {
    /// Smallest valid coordinate on each axis.
    pub const MIN: i32 = -256;
    /// Largest valid coordinate on each axis.
    pub const MAX: i32 = 255;

    /// Check each coordinate before constructing a rest position.
    ///
    /// ```
    /// use bevy_rwr_assets::VoxelPosition;
    /// let point = VoxelPosition::new(-256, 0, 255)?;
    /// assert_eq!(point.as_ivec3().x, -256);
    /// assert!(VoxelPosition::new(256, 0, 0).is_err());
    /// # Ok::<(), bevy_rwr_assets::VoxelPositionError>(())
    /// ```
    pub fn new(x: i32, y: i32, z: i32) -> Result<Self, VoxelPositionError> {
        for (axis, value) in [('x', x), ('y', y), ('z', z)] {
            if !(Self::MIN..=Self::MAX).contains(&value) {
                return Err(VoxelPositionError { axis, value });
            }
        }
        Ok(Self(IVec3::new(x, y, z)))
    }

    /// Grid coordinates for integer operations such as neighbour lookup.
    pub fn as_ivec3(self) -> IVec3 {
        self.0
    }

    /// Exact floating-point coordinates for bounds and transforms.
    pub fn as_vec3(self) -> Vec3 {
        self.0.as_vec3()
    }
}

impl TryFrom<IVec3> for VoxelPosition {
    type Error = VoxelPositionError;

    fn try_from(value: IVec3) -> Result<Self, Self::Error> {
        Self::new(value.x, value.y, value.z)
    }
}

/// The first coordinate outside the supported rest grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoxelPositionError {
    /// Offending axis in X, Y, Z order.
    pub axis: char,
    /// Original coordinate supplied by the caller.
    pub value: i32,
}

impl fmt::Display for VoxelPositionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}={} outside the allowed range {}..={}",
            self.axis,
            self.value,
            VoxelPosition::MIN,
            VoxelPosition::MAX
        )
    }
}

impl std::error::Error for VoxelPositionError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_each_invalid_axis_without_narrowing() {
        for value in [i32::MIN, -257, 256, i32::MAX] {
            for (axis, position) in [
                ('x', IVec3::new(value, 0, 0)),
                ('y', IVec3::new(0, value, 0)),
                ('z', IVec3::new(0, 0, value)),
            ] {
                assert_eq!(
                    VoxelPosition::try_from(position),
                    Err(VoxelPositionError { axis, value })
                );
            }
        }
    }
}
