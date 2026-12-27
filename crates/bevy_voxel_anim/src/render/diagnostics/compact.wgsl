// After both project.wgsl passes, one workgroup owns one character's
// remap range and command. Merge the two layers before scanning so the
// hardware can reuse one list for both instances.
override LAYERS: u32 = 2u;
struct Command {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

@group(0) @binding(0) var<storage, read> jobs: array<Job>;
@group(0) @binding(1) var<storage, read> masks: array<u32>;
@group(0) @binding(2) var<storage, read_write> remap: array<u32>;
@group(0) @binding(3) var<storage, read_write> commands: array<Command>;

var<workgroup> sums: array<u32, 128>;

// Inclusive scan of word populations. Each step reads the preceding
// snapshot before any lane writes. Even padding lanes join every barrier.
fn scan(lane: u32, population: u32) -> u32 {
    sums[lane] = population;
    workgroupBarrier();
    for (var step = 1u; step < 128u; step *= 2u) {
        var add = 0u;
        if lane >= step {
            add = sums[lane - step];
        }
        workgroupBarrier();
        sums[lane] += add;
        workgroupBarrier();
    }
    // Exclude the current word to get its first destination.
    return sums[lane] - population;
}

@compute @workgroup_size(128)
fn compact(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let job = jobs[group.x];
    var written = 0u;
    // Each lane handles one 32-point word, 4,096 points per batch.
    for (var base = 0u; base < job.count; base += 4096u) {
        let first = base + lane * 32u;
        var bits = 0u;
        if first < job.count {
            bits = masks[job.mask_start + first / 32u];
            bits &= 0xffffffffu >> (32u - min(32u, job.count - first));
        }
        let prefix = scan(lane, countOneBits(bits));
        var dst = job.centre_start + written + prefix;
        // Visit set bits in ascending order, preserving ties across words.
        while bits != 0u {
            remap[dst] = first + countTrailingZeros(bits);
            bits &= bits - 1u;
            dst++;
        }
        written += sums[127];
        // No lane may reuse sums until all have read this batch's total.
        workgroupBarrier();
    }
    if lane == 0u {
        // Match voxel_commands.wesl. A fixed slot preserves submission order
        // and overwrites a previously non-empty draw even when written is zero.
        commands[group.x] = Command(written * 6u, LAYERS, 0u, 0, job.slot * 2u);
    }
}
