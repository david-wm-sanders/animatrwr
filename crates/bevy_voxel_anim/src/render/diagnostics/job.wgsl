// Shared by project.wgsl and compact.wgsl. Replay uploads one Job per
// character in draw order. Its slot is independent of that order.
struct Job {
    slot: u32,
    count: u32,
    centre_start: u32,   // First posed point and first output index.
    coverage_start: u32, // First diagnostic tile word in the coverage ledger.
    mask_start: u32,     // First visibility word in this view's scratch buffer.
}
