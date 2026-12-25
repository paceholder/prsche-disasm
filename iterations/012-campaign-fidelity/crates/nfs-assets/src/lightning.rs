//! Lightning colour map `ltmp` (0x45cb80, `docs/re/weather.md` §5): the strike object
//! `[0x627e38]` reads a 7×7 ARGB image named `ltmp` from the sky's textures and keeps it as
//! 49 × 4 dwords (A, R, G, B); without it every dword is 0xff.
//!
//! Ported from the decompile and upstream run 913 (`scene_route_sky_aux_ctor_0045cb80`), not
//! recorded: behind `experimental-original-port`. Data only: strikes are not drawn (A283).

/// Entries of the map (7 × 7).
pub const LTMP_ENTRIES: usize = 49;

/// `0x45cb80`: the `ltmp` entry of a sky FSH (`SHPI`; 0x460b50 matches the name exactly) as
/// `[A, R, G, B]` per texel in file order, or all 0xff when there is none.
pub fn lightning_map(fsh: &[u8]) -> [[u32; 4]; LTMP_ENTRIES] {
    let mut out = [[0xff; 4]; LTMP_ENTRIES];
    let u32_at = |o: usize| fsh.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if fsh.get(0..4) != Some(b"SHPI") {
        return out;
    }
    let Some(count) = u32_at(8) else { return out };
    for i in 0..count as usize {
        let e = 16 + 8 * i;
        if fsh.get(e..e + 4) != Some(b"ltmp") {
            continue;
        }
        let Some(off) = u32_at(e + 4) else { return out };
        // 0x460c70 → the texel data after the 16-byte entry header.
        for (k, texel) in out.iter_mut().enumerate() {
            let Some(c) = u32_at(off as usize + 16 + 4 * k) else { return [[0xff; 4]; LTMP_ENTRIES] };
            *texel = [c >> 24, (c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff];
        }
        return out;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_map_is_all_ff_and_texels_split_argb() {
        assert_eq!(lightning_map(b"SHPI\0\0\0\0\0\0\0\0GIMX"), [[0xff; 4]; LTMP_ENTRIES]);
        let mut d = b"SHPI".to_vec();
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(b"GIMX");
        d.extend_from_slice(b"ltmp");
        d.extend_from_slice(&24u32.to_le_bytes());
        d.extend_from_slice(&[0x7d, 0, 0, 0, 7, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        for k in 0..49u32 {
            d.extend_from_slice(&(0x8040_2010u32 + k).to_le_bytes());
        }
        let m = lightning_map(&d);
        assert_eq!(m[0], [0x80, 0x40, 0x20, 0x10]);
        assert_eq!(m[48], [0x80, 0x40, 0x20, 0x10 + 48]);
    }
}
