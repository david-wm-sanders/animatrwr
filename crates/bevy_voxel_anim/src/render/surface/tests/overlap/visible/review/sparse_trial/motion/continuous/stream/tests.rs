use super::*;

fn dense(layout: &Layout, data: &[Winner], pixels: usize) -> Samples {
    let mut result = Samples::default();
    let mut offset = 0;
    for chunk in data.chunks(pixels * 4) {
        let bytes = bytemuck::cast_slice(chunk);
        result.dense_chunk(layout, offset, bytes);
        offset += bytes.len() as u64;
    }
    assert_eq!(layout.bytes, offset);
    result.finish()
}

#[test]
fn split_before_and_after_a_lane_change_and_ignore_only_empty_payloads() {
    let rect = URect::new(1, 3, 8, 9);
    let layout = pack([rect; 2].into_iter(), rect.max, u64::MAX).unwrap();
    let mut data = vec![EMPTY; 2 * 7 * 6 * 4];
    data[27] = [0, 1, 0, 2];
    data[28] = [0, 2, 3, 4];
    let whole = dense(&layout, &data, data.len());
    let expected = whole.digest(&layout);
    assert!(whole.transparent);
    data[0][1] = 9;
    for pixels in [1, 7, 11, 43] {
        assert_eq!(expected, dense(&layout, &data, pixels).digest(&layout));
    }
    for i in [27, 28] {
        data[i][3] += 1;
        assert_ne!(expected, dense(&layout, &data, 7).digest(&layout));
        data[i][3] -= 1;
    }
}

#[test]
fn tiled_hash_matches_whole_buffer_with_reversed_slots_and_clipped_edges() {
    let rect = URect::new(1, 2, 11, 9);
    let mut layout = pack([rect; 2].into_iter(), rect.max, u64::MAX).unwrap();
    let mut data = vec![EMPTY; 2 * 10 * 7 * 4];
    for (i, sample) in data.iter_mut().enumerate().step_by(11) {
        *sample = [0, 1, 2, u32::try_from(i).unwrap()];
    }
    let expected = dense(&layout, &data, data.len());
    for side in [4, 8] {
        let count = sparse::directory(&mut layout, side, &WgpuLimits::default()).unwrap() - 1;
        let slots: Vec<_> = (0..=count).rev().collect();
        let mut result = Samples::default();
        for (draw, x, y) in locations(&layout, side, &slots) {
            let mut tile = vec![[42; 4]; (side * side * 4) as usize];
            for py in y..y + side {
                for px in x..x + side {
                    if (1..11).contains(&px) && (2..9).contains(&py) {
                        let src = 4 * (draw * 70 + (py - 2) * 10 + px - 1) as usize;
                        let dst = 4 * ((py - y) * side + px - x) as usize;
                        tile[dst..dst + 4].copy_from_slice(&data[src..src + 4]);
                    }
                }
            }
            result.tile(&layout, (draw, x, y), side, &tile);
        }
        let result = result.finish();
        assert_eq!(expected.digest(&layout), result.digest(&layout));
        assert_eq!(
            u64::from(result.occupied(side)),
            audit::tiles(&layout, &data, side).occupied
        );
    }
}

#[test]
fn empty_tiles_require_no_transfer_and_duplicate_slots_fail() {
    let mut layout = pack(
        [URect::new(0, 0, 8, 4)].into_iter(),
        UVec2::new(8, 4),
        u64::MAX,
    )
    .unwrap();
    sparse::directory(&mut layout, 4, &WgpuLimits::default()).unwrap();
    assert!(locations(&layout, 4, &[0, u32::MAX, u32::MAX]).is_empty());
    assert!(std::panic::catch_unwind(|| locations(&layout, 4, &[2, 0, 0])).is_err());
}
