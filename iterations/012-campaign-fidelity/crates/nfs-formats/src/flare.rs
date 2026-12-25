//! Screen-sprite effects of `GameData/Render/flare.dat` and the lens-flare layout
//! `flarepos.dat` (`docs/re/lighting.md`, "Sun and lens flare").
//!
//! `flare.dat` is a raw array of 0x8c-byte records, copied as-is by the loader
//! `FlareDb_Load` 0x4522b0 and looked up by tag (`FlareDb_Find` 0x452260); a record
//! is drawn by `Flare_DrawSprite` 0x451710. `flarepos.dat` holds 14 floats, the
//! position of each sun sprite on the line from the screen centre through the sun
//! (`SunFlare_Init` 0x460780 falls back to the same table built in when the file is
//! missing).

use crate::{f32le, u32le, Result};

/// Size of one `flare.dat` record.
pub const FLARE_RECORD_SIZE: usize = 0x8c;

/// Sun sprite positions of `SunFlare_Init` 0x460780 (and `flarepos.dat`):
/// sprite `i` sits at `centre + (sun − centre)·t[i]`.
pub const DEFAULT_FLARE_POSITIONS: [f32; 14] =
    [1.0, 0.75, -0.75, 0.5, -0.5, 0.25, -0.25, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0];

/// Record flag bit 2: the sprite turns by `(x + y)/1440` turns at screen point (x, y).
pub const FLARE_FLAG_ROTATE: u32 = 4;

/// One `flare.dat` record.
#[derive(Debug, Clone, PartialEq)]
pub struct FlareRecord {
    /// `+0x00` tag, read as text (`suna` is the sun, `sunb`..`sunn` the flare sprites).
    pub tag: String,
    /// `+0x04`, `+0x08` texture names, `None` for `null`. Resolved by
    /// `FlareDb_ResolveTextures` 0x452120 in the track's sky FSH first, then in the
    /// `common.fsh` registry (`FlareData::resolve_textures`).
    pub textures: [Option<String>; 2],
    /// The same two FourCCs as stored (little-endian u32), the input of 0x452120.
    pub texture_tags: [u32; 2],
    /// `+0x1c`, `+0x20` ARGB colour per texture pass.
    pub colors: [u32; 2],
    /// `+0x34`, `+0x38` sprite size per texture pass: half extent `size·0.1` pixels
    /// of a 640×480 screen.
    pub sizes: [f32; 2],
    /// `+0x4c` flags (bit 2: rotate with the screen position).
    pub flags: u32,
    /// `+0x50` blink phase, `+0x54` on time, `+0x58` off time (ticks); on = off = 0
    /// means always shown.
    pub blink: [u32; 3],
}

/// A FourCC stored little-endian, as text (`b"anus"` → `"suna"`).
fn fourcc(data: &[u8], offset: usize) -> Result<String> {
    let value = u32le(data, offset)?;
    Ok(value.to_be_bytes().iter().map(|&b| b as char).collect::<String>().trim_end().to_string())
}

/// Parse `flare.dat`.
pub fn parse_flare_dat(data: &[u8]) -> Result<Vec<FlareRecord>> {
    if data.len() % FLARE_RECORD_SIZE != 0 {
        return Err(format!("flare.dat: {} bytes is not a multiple of 0x8c", data.len()));
    }
    (0..data.len() / FLARE_RECORD_SIZE)
        .map(|i| {
            let r = &data[i * FLARE_RECORD_SIZE..(i + 1) * FLARE_RECORD_SIZE];
            let texture = |o| fourcc(r, o).map(|t| (t != "null").then_some(t));
            Ok(FlareRecord {
                tag: fourcc(r, 0)?,
                textures: [texture(4)?, texture(8)?],
                texture_tags: [u32le(r, 4)?, u32le(r, 8)?],
                colors: [u32le(r, 0x1c)?, u32le(r, 0x20)?],
                sizes: [f32le(r, 0x34)?, f32le(r, 0x38)?],
                flags: u32le(r, 0x4c)?,
                blink: [u32le(r, 0x50)?, u32le(r, 0x54)?, u32le(r, 0x58)?],
            })
        })
        .collect()
}

/// Parse `flarepos.dat`: 14 floats; a short file keeps the built-in table
/// for the rest (the original copies 0x38 bytes from the file).
pub fn parse_flare_positions(data: &[u8]) -> [f32; 14] {
    let mut out = DEFAULT_FLARE_POSITIONS;
    for (i, value) in out.iter_mut().enumerate() {
        if let Ok(v) = f32le(data, i * 4) {
            *value = v;
        }
    }
    out
}

/// Sun and lens-flare data of `GameData/Render`.
#[derive(Debug, Clone, PartialEq)]
pub struct FlareData {
    pub records: Vec<FlareRecord>,
    pub positions: [f32; 14],
}

impl FlareData {
    pub fn find(&self, tag: &str) -> Option<&FlareRecord> {
        self.records.iter().find(|r| r.tag == tag)
    }

    /// `FlareDb_ResolveTextures` 0x452120 on every record in order, on one sky cache: each
    /// texture name becomes the registry texture's FSH name, `"sky:" + name` for a texture of
    /// the track's sky FSH, or `None` when it is `null` or found nowhere (the original stores 0
    /// and the sprite pass draws nothing). Returns the resolved data and the sky FSH directory
    /// indices it uses. `sky`: the sky FSH directory (`fsh_directory_names`), absent without a
    /// sky pack; `registry`: the `common.fsh` directory.
    pub fn resolve_textures(&self, sky: Option<&[u32]>, registry: &[u32]) -> (FlareData, Vec<usize>) {
        let mut cache = SkyTextureCache::default();
        let mut used = Vec::new();
        let mut out = self.clone();
        for record in &mut out.records {
            for pass in 0..2 {
                let source = resolve_flare_texture(record.texture_tags[pass], sky.map(|d| (d, &mut cache)), registry);
                record.textures[pass] = match source {
                    None => None,
                    Some(FlareTextureSource::Registry(i)) => Some(fsh_name_text(registry[i])),
                    Some(FlareTextureSource::Sky(i)) => {
                        if !used.contains(&i) {
                            used.push(i);
                        }
                        Some(format!("sky:{}", fsh_name_text(sky.unwrap()[i])))
                    }
                };
            }
        }
        (out, used)
    }
}

/// An FSH directory name as text, as the texture loaders key it (raw bytes, trailing
/// spaces trimmed).
pub fn fsh_name_text(name: u32) -> String {
    String::from_utf8_lossy(&name.to_le_bytes()).trim_end().to_string()
}

/// The directory names of an FSH pack (`SHPI`, RefPack-compressed or not) in order, each read
/// as a little-endian u32 (what 0x537f60 and 0x53c680 compare).
pub fn fsh_directory_names(data: &[u8]) -> Result<Vec<u32>> {
    let raw;
    let data = if data.len() > 1 && data[1] == 0xfb {
        raw = crate::decompress(data)?;
        &raw[..]
    } else {
        data
    };
    let count = u32le(data, 8)? as usize;
    (0..count).map(|i| u32le(data, 16 + 8 * i)).collect()
}

/// Slots of the track sky texture cache (0x460b50).
pub const SKY_TEXTURE_SLOTS: usize = 40;
/// `null`: no texture (0x452120 stores 0 without a lookup).
pub const NULL_TEXTURE_TAG: u32 = 0x6e75_6c6c;

/// The texture cache of the track sky FSH (`0x460b50`, object `[0x627e4c]`): up to 40 slots,
/// each the C-string name it was asked for (`+0xa8`, 6 bytes) and the FSH entry (`+0x08`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SkyTextureCache {
    slots: Vec<(Vec<u8>, usize)>,
}

impl SkyTextureCache {
    /// A cache whose first `n` slots hold the sky FSH entries `0..n` under their own names.
    pub fn prefilled(sky: &[u32], n: usize) -> Self {
        let slots = sky[..n]
            .iter()
            .enumerate()
            .map(|(i, &name)| (c_string(name.to_le_bytes()), i))
            .collect();
        SkyTextureCache { slots }
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// FSH entry of a slot.
    pub fn entry(&self, slot: usize) -> usize {
        self.slots[slot].1
    }

    /// `0x460b10` -> `0x460b50`: the slot for `tag` (the FourCC as `flare.dat` stores it).
    /// The name is the tag's bytes high to low, up to the first NUL. A cached name (`strcmp`)
    /// gives its slot. Otherwise `0x53c680` finds the last directory entry whose four bytes
    /// equal the tag's (the scan runs from the end to entry 1 and falls through to entry 0);
    /// none: `None` (-1). A found entry takes the next free slot, or slot 0 when all 40 are used
    /// (that slot keeps its own texture).
    pub fn lookup(&mut self, tag: u32, sky: &[u32]) -> Option<usize> {
        let name = c_string(tag.to_be_bytes());
        if let Some(slot) = self.slots.iter().position(|(n, _)| *n == name) {
            return Some(slot);
        }
        let entry = sky.iter().rposition(|&n| n == tag.swap_bytes())?;
        if self.slots.len() >= SKY_TEXTURE_SLOTS {
            return Some(0);
        }
        self.slots.push((name, entry));
        Some(self.slots.len() - 1)
    }
}

fn c_string(bytes: [u8; 4]) -> Vec<u8> {
    bytes.iter().copied().take_while(|&b| b != 0).collect()
}

/// Where 0x452120 finds a flare texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlareTextureSource {
    /// Entry of the track sky FSH (loaded as type `SKY ` by 0x460c80).
    Sky(usize),
    /// Entry of the `common.fsh` registry `[0x613e04]` (0x448b10), found by
    /// `0x44d320(0, bswap(tag))`: key `(0, name)` as 0x44d270 registers it.
    Registry(usize),
}

/// `FlareDb_ResolveTextures` 0x452120 for one texture FourCC: `null` gives `None` without a
/// lookup; then the sky cache (`SkyTextureCache::lookup`, skipped when there is no sky pack);
/// then the registry by exact four bytes; `None` when missing (the original stores 0).
pub fn resolve_flare_texture(
    tag: u32,
    sky: Option<(&[u32], &mut SkyTextureCache)>,
    registry: &[u32],
) -> Option<FlareTextureSource> {
    if tag == NULL_TEXTURE_TAG {
        return None;
    }
    if let Some((dir, cache)) = sky {
        if let Some(slot) = cache.lookup(tag, dir) {
            return Some(FlareTextureSource::Sky(cache.entry(slot)));
        }
    }
    registry
        .iter()
        .position(|&n| n == tag.swap_bytes())
        .map(FlareTextureSource::Registry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(tag: &[u8; 4], textures: [&[u8; 4]; 2], colors: [u32; 2], sizes: [f32; 2]) -> Vec<u8> {
        let mut r = vec![0u8; FLARE_RECORD_SIZE];
        let mut put = |o: usize, b: &[u8]| r[o..o + b.len()].copy_from_slice(b);
        // Stored little-endian: the text reads backwards in the file.
        let rev = |t: &[u8; 4]| [t[3], t[2], t[1], t[0]];
        put(0, &rev(tag));
        put(4, &rev(textures[0]));
        put(8, &rev(textures[1]));
        put(0x1c, &colors[0].to_le_bytes());
        put(0x20, &colors[1].to_le_bytes());
        put(0x34, &sizes[0].to_le_bytes());
        put(0x38, &sizes[1].to_le_bytes());
        put(0x4c, &FLARE_FLAG_ROTATE.to_le_bytes());
        r
    }

    #[test]
    fn records_read_tags_textures_colours_and_sizes() {
        let mut data = record(b"suna", [b"SUNA", b"BLUR"], [0xffff_ffff, 0x33ff_3301], [205.0, 600.0]);
        data.extend(record(b"sunb", [b"lens", b"null"], [0x18ff_351e, 0xffff_ffff], [600.0, 100.0]));
        let flare = FlareData { records: parse_flare_dat(&data).unwrap(), positions: DEFAULT_FLARE_POSITIONS };
        let sun = flare.find("suna").unwrap();
        assert_eq!(sun.textures, [Some("SUNA".into()), Some("BLUR".into())]);
        assert_eq!(sun.colors, [0xffff_ffff, 0x33ff_3301]);
        assert_eq!(sun.sizes, [205.0, 600.0]);
        assert_eq!(sun.flags, FLARE_FLAG_ROTATE);
        assert_eq!(flare.find("sunb").unwrap().textures, [Some("lens".into()), None]);
        assert!(parse_flare_dat(&data[1..]).is_err());
    }

    #[test]
    fn textures_resolve_in_the_sky_pack_then_the_registry() {
        let mut data = record(b"suna", [b"SUNA", b"BLUR"], [0; 2], [1.0; 2]);
        data.extend(record(b"sunb", [b"lens", b"null"], [0; 2], [1.0; 2]));
        let flare = FlareData { records: parse_flare_dat(&data).unwrap(), positions: DEFAULT_FLARE_POSITIONS };
        let name = |s: &[u8; 4]| u32::from_le_bytes(*s);
        let registry = [name(b"FLR0"), name(b"SUNA"), name(b"BLUR")];
        let (common, used) = flare.resolve_textures(None, &registry);
        assert_eq!(common.records[0].textures, [Some("SUNA".into()), Some("BLUR".into())]);
        assert_eq!(common.records[1].textures, [None, None]);
        assert!(used.is_empty());
        // Case-sensitive: Farmland's `suna` is not `SUNA`; an exact name in the sky pack wins.
        let (_, used) = flare.resolve_textures(Some(&[name(b"st1a"), name(b"suna")]), &registry);
        assert!(used.is_empty());
        let (sky, used) = flare.resolve_textures(Some(&[name(b"st1a"), name(b"SUNA")]), &registry);
        assert_eq!(sky.records[0].textures, [Some("sky:SUNA".into()), Some("BLUR".into())]);
        assert_eq!(used, [1]);
    }

    #[test]
    fn positions_default_to_the_built_in_table() {
        assert_eq!(parse_flare_positions(&[]), DEFAULT_FLARE_POSITIONS);
        let mut data = vec![0u8; 8];
        data[4..8].copy_from_slice(&0.6f32.to_le_bytes());
        let p = parse_flare_positions(&data);
        assert_eq!(&p[..3], &[0.0, 0.6, -0.75]);
    }

    #[test]
    fn local_flare_dat_has_the_sun_and_its_flare() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../local/game/GameData/Render");
        let (Ok(data), Ok(pos)) = (std::fs::read(root.join("flare.dat")), std::fs::read(root.join("flarepos.dat")))
        else {
            return;
        };
        let flare = FlareData { records: parse_flare_dat(&data).unwrap(), positions: parse_flare_positions(&pos) };
        assert_eq!(flare.records.len(), 39);
        assert_eq!(flare.positions, DEFAULT_FLARE_POSITIONS);
        let sun = flare.find("suna").unwrap();
        assert_eq!(sun.textures, [Some("SUNA".into()), Some("BLUR".into())]);
        // Flare sprites sunb..suni; sunj..sunn are absent (skipped by the draw).
        assert!(flare.find("suni").is_some() && flare.find("sunj").is_none());
    }
}
