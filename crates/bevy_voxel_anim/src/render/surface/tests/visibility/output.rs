//! Storage contracts shared by the dense and compact visibility checks.
use bevy::{prelude::*, render::render_resource::WgpuLimits};
use half::f16;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Lane {
    pub owners: [u32; 2],
    pub depths: [f32; 2],
    pub overlay: [f32; 4],
}

// The full-precision layouts end with a vec4 of premultiplied linear colour.
// Packed uses separate shader entry points with a single pair of u32s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutputLayout {
    Audit,
    Padded,
    Compact,
    Packed,
}

impl OutputLayout {
    pub fn full_precision_vectors(self) -> u32 {
        match self {
            Self::Audit | Self::Padded => 2,
            Self::Compact | Self::Packed => 1,
        }
    }

    pub fn bytes(self, size: UVec2, limits: &WgpuLimits) -> Option<u64> {
        let stride = if self == Self::Packed {
            size_of::<[u32; 2]>() as u64
        } else {
            u64::from(self.full_precision_vectors()) * size_of::<[f32; 4]>() as u64
        };
        // The shader indexes vectors with u32 even on devices with larger buffers.
        let samples = size.x.checked_mul(size.y)?.checked_mul(4)?;
        samples.checked_mul(self.full_precision_vectors())?;
        let bytes = u64::from(samples) * stride;
        (bytes > 0
            && bytes
                <= limits
                    .max_buffer_size
                    .min(limits.max_storage_buffer_binding_size))
        .then_some(bytes)
    }
}

#[test]
fn output_layout_checks_four_samples_and_device_limits() {
    let view = UVec2::splat(512);
    let mut limits = WgpuLimits::default();
    let compact = 16 * 1024 * 1024;
    assert_eq!(size_of::<Lane>(), 32);
    for layout in [OutputLayout::Audit, OutputLayout::Padded] {
        assert_eq!(layout.bytes(view, &limits), Some(2 * compact));
    }
    limits.max_storage_buffer_binding_size = compact;
    assert_eq!(OutputLayout::Compact.bytes(view, &limits), Some(compact));
    assert_eq!(OutputLayout::Packed.bytes(view, &limits), Some(compact / 2));
    assert_eq!(OutputLayout::Padded.bytes(view, &limits), None);
    limits.max_buffer_size = compact - 1;
    assert_eq!(OutputLayout::Compact.bytes(view, &limits), None);
    assert_eq!(
        OutputLayout::Compact.bytes(UVec2::splat(u32::MAX), &limits),
        None
    );
    assert_eq!(OutputLayout::Compact.bytes(UVec2::ZERO, &limits), None);

    // The byte budget can fit while a pair of vectors per sample overflows u32.
    limits.max_storage_buffer_binding_size = u64::MAX;
    limits.max_buffer_size = u64::MAX;
    let view = UVec2::new(32768, 16384);
    assert_eq!(OutputLayout::Compact.bytes(view, &limits), Some(1 << 35));
    assert_eq!(OutputLayout::Audit.bytes(view, &limits), None);
}

// Measure the deliberate rounding independently of the strict audit above.
// Half conversion on the GPU may choose the other adjacent representable
// value. Require a bracketing half, and exact zeroes and ones.
#[expect(
    clippy::float_cmp,
    reason = "Check exact representability and rounding to binary16 neighbours"
)]
fn bracketing_half(value: f32, stored: f32) -> bool {
    if !value.is_finite() || value < 0. || !stored.is_finite() {
        return false;
    }
    let half = f16::from_f32(value);
    let nearest = half.to_f32();
    if nearest == stored {
        return true;
    }
    if nearest == value {
        return false;
    }
    half.to_bits()
        .checked_add_signed(if value > nearest { 1 } else { -1 })
        .is_some_and(|bits| f16::from_bits(bits).to_f32() == stored)
}

#[test]
fn packed_channels_allow_only_bracketing_halves() {
    let lower = f16::from_f32(0.5).to_bits();
    let upper = f16::from_bits(lower + 1).to_f32();
    for value in [0.5_f32.next_up(), upper.next_down()] {
        assert!(bracketing_half(value, 0.5));
        assert!(bracketing_half(value, upper));
        assert!(!bracketing_half(value, value));
        assert!(!bracketing_half(value, f16::from_bits(lower + 2).to_f32()));
    }
    for value in [0.0_f32, 0.5, 1.] {
        assert!(bracketing_half(value, value));
        let next = f16::from_bits(f16::from_f32(value).to_bits() + 1);
        assert!(!bracketing_half(value, next.to_f32()));
    }
}

#[expect(clippy::float_cmp, reason = "Count exact changes and alpha endpoints")]
pub fn inspect_packing(reference: &[[u32; 4]], packed: &[[u32; 4]]) {
    assert_eq!(reference.len(), packed.len());
    let mut peak = [0.0_f32; 4];
    let mut endpoints = [0_usize; 2];
    let mut rounded = 0;
    for (full, stored) in reference.iter().zip(packed) {
        for i in 0..4 {
            let x = f32::from_bits(full[i]);
            let y = f32::from_bits(stored[i]);
            assert!(bracketing_half(x, y), "channel {i}: {x} became {y}");
            if x == y {
                continue;
            }
            rounded += 1;
            peak[i] = peak[i].max((x - y).abs());
            if i == 3 {
                endpoints[0] += usize::from(y == 0.);
                endpoints[1] += usize::from(y == 1.);
            }
        }
    }
    eprintln!(
        "rounded components {rounded}, max linear delta {peak:?}, alpha rounded to zero/one {endpoints:?}"
    );
}
