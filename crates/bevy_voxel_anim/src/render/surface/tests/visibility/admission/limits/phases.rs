//! CPU estimates for the serial vanilla harness, in bytes. The shared
//! account covers camera, output, staging, tables, bins, atlas and winners.
//! Keep remaps, miscellaneous slack and supervisor headroom separate.
use super::*;

const MIB: u64 = 1024 * 1024;
const DRAWS: u64 = 266;
const EXTERNAL: u64 = DRAWS * 562_442 * 4 + 16 * MIB;

struct Phases {
    timing: u64,
    screenshot: u64,
    parity: u64,
    fixed_capture: u64,
}

fn estimate(size: UVec2, retained: u64, dense: u64) -> Phases {
    let pixels = u64::from(size.element_product());
    let camera = pixels * 88;
    let packed = pixels * 32;
    let atlas_and_tables = pixels * 32 + DRAWS * 96;
    let tiles = u64::from(size.x.div_ceil(16)) * u64::from(size.y.div_ceil(16));
    let bins = 4 * (1 + tiles * (DRAWS + 2));
    let base = camera + atlas_and_tables + 4; // demand counter
    // Retained includes the directory. A replacement can overlap the old
    // allocation at admission. A rejected gather is released before retry.
    let replacement = 2 * retained;
    let retry = dense.max(retained);
    let timing = base + packed + replacement.max(retry);
    let screenshot = base + packed + bins + replacement.max(retry);
    // A successful candidate keeps its pool through the independent full
    // scan. The reference has no candidate bins and needs no owner clone.
    let comparison = retained + dense;
    let parity =
        base + packed + readback::LIMIT + (replacement + bins).max(retry + bins).max(comparison);
    // Separate frozen control only. One output, a poison upload before
    // submission OR a serial map afterwards, and the pre-sort owner copy.
    let fixed_capture = base + packed + bins + 2 * cases::FIXED_LIMIT + packed.max(readback::LIMIT);
    Phases {
        timing,
        screenshot,
        parity,
        fixed_capture,
    }
}

#[test]
fn guarded_phase_peaks_for_one_view_and_resize() {
    let policy = BudgetPolicy::ResolutionAware;
    for size in [
        UVec2::new(513, 387),
        UVec2::new(1920, 1080),
        UVec2::new(2560, 1440),
        cases::SIZE_4K,
    ] {
        let p = estimate(size, policy.pool_bytes(size), policy.recovery_bytes(size));
        let mib = |bytes: u64| (bytes + EXTERNAL).div_ceil(MIB);
        eprintln!(
            "phases,{size:?},timing={},screenshot={},parity={},fixed={}",
            mib(p.timing),
            mib(p.screenshot),
            mib(p.parity),
            mib(p.fixed_capture)
        );
        assert!(p.parity > p.screenshot && p.parity > p.timing);
        // This is the requested upper bound. The live account can still
        // refuse it. Allow an entire old view for delayed driver retirement.
        let peak = mib(p.parity);
        assert!(peak <= 5376);
        assert!(peak + 768 <= 6144);
        assert!(mib(p.fixed_capture) <= 4096);
    }
}

#[test]
fn compare_equal_coverage_at_both_strides_and_check_concurrent_views() {
    let size = cases::SIZE_4K;
    let pixels = u64::from(size.element_product());
    for format in [WinnerFormat::Shaded, WinnerFormat::DepthOwner] {
        let layer = pixels * 4 * format.stride();
        let p = estimate(size, 2 * layer, 4 * layer);
        let mib = (p.parity + EXTERNAL).div_ceil(MIB);
        eprintln!("six_layer_bound,stride={},parity={mib}", format.stride());
        let account = SharedBudget::default();
        let _camera = account.camera(size).unwrap();
        let _output = account.packed_output(size, &large_device()).unwrap();
        let _reader = account.auxiliary(readback::LIMIT).unwrap();
        let rect = URect::from_corners(UVec2::ZERO, size);
        let make =
            |count| pack_for(std::iter::repeat_n(rect, count), size, u64::MAX, format).unwrap();
        let _kept = account
            .admit(&make(2), &Storage::Dense, Work::Timing, None)
            .unwrap()
            .winner;
        // A second camera must not borrow the first camera's allocation.
        let other = account.camera(size).unwrap();
        let check = || account.admit(&make(4), &Storage::Dense, Work::Readback(Scan::Full), None);
        assert_eq!(check().is_some(), format == WinnerFormat::DepthOwner);
        drop(other);
        assert!(check().is_some());
    }
}
