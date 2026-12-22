//! Only mesh-specific storage is extra. The shared account already charges
//! the camera, packed output, atlas, cloud tables, jobs and counter copy.
use super::*;

fn reserve(
    account: &SharedBudget,
    grid: Grid,
    format: WinnerFormat,
    capacity: usize,
    limits: &WgpuLimits,
) -> Option<motion::mixed::MixedView> {
    let binding = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    let heads = (1 + grid.samples as u64 + grid.count as u64) * 4;
    let nodes = u64::try_from(capacity)
        .ok()?
        .checked_mul(size_of::<Node>() as u64)?;
    if nodes == 0 || heads.max(nodes) > binding {
        return None;
    }
    // One region uniform and one pane per 32 pixels in the fragmented case.
    // The sort keeps its eight keys private. No global sort scratch.
    let upload = 32 + u64::from(grid.width / 32) * size_of::<Pane>() as u64;
    let mesh = heads.checked_add(nodes)?.checked_add(upload)?;
    account.mixed_view(UVec2::new(grid.width, grid.height), format, mesh, limits)
}

pub(super) fn budget(grid: Grid, capacity: usize, limits: &WgpuLimits) -> Option<u64> {
    let account = SharedBudget::mixed();
    let _view = reserve(&account, grid, WinnerFormat::DepthOwner, capacity, limits)?;
    Some(account.trial_peak().1)
}

pub(super) fn limits() -> WgpuLimits {
    WgpuLimits {
        max_buffer_size: 2048 * MIB,
        max_storage_buffer_binding_size: 2048 * MIB,
        ..default()
    }
}

const QHD: UVec2 = UVec2::new(2560, 1440);
const UHD: UVec2 = uhd::SIZE_4K;
const COMPACT: WinnerFormat = WinnerFormat::DepthOwner;
const SHADED: WinnerFormat = WinnerFormat::Shaded;

fn view(
    account: &SharedBudget,
    size: UVec2,
    format: WinnerFormat,
    divisor: usize,
) -> Option<motion::mixed::MixedView> {
    let grid = Grid::new(size.x, size.y);
    reserve(account, grid, format, grid.samples / divisor, &limits())
}

#[test]
fn matched_coverage() {
    for size in [HD, QHD, UHD] {
        for divisor in [4, 1] {
            let mut totals = [0; 2];
            for (index, format) in [COMPACT, SHADED].into_iter().enumerate() {
                // Count refused combinations on the CPU only. Never raise
                // the live trial limits to make a comparison fit.
                let estimate = SharedBudget::new(u64::MAX, u64::MAX);
                let _held = view(&estimate, size, format, divisor).unwrap();
                let (winners, total) = estimate.trial_peak();
                totals[index] = total;
                let accepted = view(&SharedBudget::mixed(), size, format, divisor).is_some();
                assert_eq!(accepted, !(size == UHD && format == SHADED && divisor == 1));
                eprintln!(
                    "mixed_capacity,{size},{format:?},1/{divisor},winners={winners},total={total},accepted={accepted}"
                );
            }
            assert_eq!(
                totals[1] - totals[0],
                u64::from(size.element_product()) * 4 * 2 * (SHADED.stride() - COMPACT.stride())
            );
        }
    }
}

#[test]
fn concurrent_views_and_resize() {
    let account = SharedBudget::mixed();
    let old = view(&account, HD, COMPACT, 1).unwrap();
    let other = view(&account, UHD, COMPACT, 4).unwrap();
    eprintln!("concurrent,hd+quarter-4k,{}", account.trial_peak().1);
    drop(other);
    // Full 4K cannot overlap an entire HD frame. The old targets alone
    // are still too large until the packed output is also retired.
    assert!(view(&account, UHD, COMPACT, 1).is_none());
    let targets = old.finish();
    assert!(view(&account, UHD, COMPACT, 1).is_none());
    drop(targets.output);
    let full = view(&account, UHD, COMPACT, 1).unwrap();
    eprintln!("resize,hd-camera+full-4k,{}", account.trial_peak().1);
    assert!(view(&account, HD, COMPACT, 4).is_none());
    drop(full);
    // No leaked frame charges after rejected attempts.
    let _next = view(&account, UHD, COMPACT, 1).unwrap();
}

#[test]
fn two_full_qhd_cameras_fit_together() {
    for format in [COMPACT, SHADED] {
        let account = SharedBudget::mixed();
        let _first = view(&account, QHD, format, 1).unwrap();
        let _second = view(&account, QHD, format, 1).unwrap();
        assert!(view(&account, QHD, format, 1).is_none());
    }
}

#[test]
fn simultaneous_views_respect_winner_limit() {
    // Isolate the shared winner ceiling from the tighter total limit.
    let account = SharedBudget::new(1536 * MIB, u64::MAX);
    let _first = view(&account, UHD, SHADED, 4).unwrap();
    assert!(view(&account, UHD, SHADED, 4).is_none());
    let _second = view(&account, UHD, COMPACT, 4).unwrap();
}
