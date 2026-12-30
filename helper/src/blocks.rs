//! Block elements are drawn as rectangles: fonts rarely make them fill a cell exactly.

/// Parts of a cell covered by the character, as [left, top, width, height] from 0 to 1.
pub fn shapes(c: char) -> Option<Vec<[f32; 4]>> {
    const UL: [f32; 4] = [0.0, 0.0, 0.5, 0.5];
    const UR: [f32; 4] = [0.5, 0.0, 0.5, 0.5];
    const LL: [f32; 4] = [0.0, 0.5, 0.5, 0.5];
    const LR: [f32; 4] = [0.5, 0.5, 0.5, 0.5];
    let code = c as u32;
    Some(match code {
        0x2580 => vec![[0.0, 0.0, 1.0, 0.5]],
        0x2581..=0x2588 => {
            let h = (code - 0x2580) as f32 / 8.0;
            vec![[0.0, 1.0 - h, 1.0, h]]
        }
        0x2589..=0x258f => vec![[0.0, 0.0, (0x2590 - code) as f32 / 8.0, 1.0]],
        0x2590 => vec![[0.5, 0.0, 0.5, 1.0]],
        0x2594 => vec![[0.0, 0.0, 1.0, 0.125]],
        0x2595 => vec![[0.875, 0.0, 0.125, 1.0]],
        0x2596 => vec![LL],
        // Legacy Computing blocks: cava uses these for its other orientations, and few fonts have them
        0x1fb82..=0x1fb86 => vec![[0.0, 0.0, 1.0, [2.0, 3.0, 5.0, 6.0, 7.0][(code - 0x1fb82) as usize] / 8.0]],
        0x1fb87..=0x1fb8b => {
            let w = [2.0, 3.0, 5.0, 6.0, 7.0][(code - 0x1fb87) as usize] / 8.0;
            vec![[1.0 - w, 0.0, w, 1.0]]
        }
        0x2597 => vec![LR],
        0x2598 => vec![UL],
        0x2599 => vec![UL, LL, LR],
        0x259a => vec![UL, LR],
        0x259b => vec![UL, UR, LL],
        0x259c => vec![UL, UR, LR],
        0x259d => vec![UR],
        0x259e => vec![UR, LL],
        0x259f => vec![UR, LL, LR],
        _ => return None,
    })
}
