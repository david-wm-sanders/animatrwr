// Capture and resolve specialise these offsets together. Use scalar words
// so the two half-colour words need no alignment padding after the link.
// RGBA8 always stores [depth, key, next, rgba] in four words.
// Interleaved RGBA16F stores [depth, key, next, rg, ba] in five words.
// Split RGBA16F puts all metadata first, then all colour pairs. Its colour
// base depends on the pool capacity, never the racing append count.
fn meta_start(i: u32) -> u32 {
    if INTERLEAVED_COLOUR { return 5u * i; }
    return i * select(4u, 3u, HALF_COLOUR);
}
fn colour_start(i: u32, capacity: u32) -> u32 {
    if INTERLEAVED_COLOUR { return 5u * i + 3u; }
    return select(i * 4u + 3u, 3u * capacity + 2u * i, HALF_COLOUR);
}
fn record_count(words: u32) -> u32 {
    return words / select(4u, 5u, HALF_COLOUR);
}
