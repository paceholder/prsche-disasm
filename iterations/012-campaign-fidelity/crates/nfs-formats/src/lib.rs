//! Bounded, filesystem-free readers for Porsche Unleashed resources.
use std::collections::BTreeMap;

pub type Result<T> = std::result::Result<T, String>;
pub fn bytes(data: &[u8], offset: usize, length: usize) -> Result<&[u8]> {
    data.get(offset..offset.checked_add(length).ok_or("offset overflow")?)
        .ok_or_else(|| {
            format!(
                "offset 0x{offset:x}: need {length} bytes, file has {}",
                data.len()
            )
        })
}
pub fn u16le(d: &[u8], o: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(bytes(d, o, 2)?.try_into().unwrap()))
}
pub fn u32le(d: &[u8], o: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(bytes(d, o, 4)?.try_into().unwrap()))
}
pub fn f32le(d: &[u8], o: usize) -> Result<f32> {
    let f = f32::from_bits(u32le(d, o)?);
    if f.is_finite() {
        Ok(f)
    } else {
        Err(format!("offset 0x{o:x}: non-finite float"))
    }
}

/// EA RefPack, 24-bit length header used by the original car CRPs.
pub fn decompress(d: &[u8]) -> Result<Vec<u8>> {
    if !d.starts_with(&[0x10, 0xfb]) {
        return Ok(d.to_vec());
    }
    let h = bytes(d, 2, 3)?;
    let size = ((h[0] as usize) << 16) | ((h[1] as usize) << 8) | h[2] as usize;
    let mut out = Vec::with_capacity(size);
    let mut p = 5;
    loop {
        let c = bytes(d, p, 1)?[0] as usize;
        p += 1;
        let (literal, count, distance) = if c < 0x80 {
            let a = bytes(d, p, 1)?[0] as usize;
            p += 1;
            (c & 3, ((c >> 2) & 7) + 3, ((c >> 5) << 8) + a + 1)
        } else if c < 0xc0 {
            let ab = bytes(d, p, 2)?;
            p += 2;
            (
                (ab[0] >> 6) as usize,
                (c & 63) + 4,
                (((ab[0] & 63) as usize) << 8) + ab[1] as usize + 1,
            )
        } else if c < 0xe0 {
            let ab = bytes(d, p, 3)?;
            p += 3;
            (
                c & 3,
                ((c >> 2) & 3) * 256 + ab[2] as usize + 5,
                ((c & 16) << 12) + (ab[0] as usize) * 256 + ab[1] as usize + 1,
            )
        } else {
            (if c < 0xfc { (c & 31) * 4 + 4 } else { c & 3 }, 0, 0)
        };
        if out.len() + literal + count > size {
            return Err(format!("offset 0x{p:x}: decompressed size exceeded"));
        }
        out.extend_from_slice(bytes(d, p, literal)?);
        p += literal;
        if count > 0 {
            if distance > out.len() {
                return Err(format!(
                    "offset 0x{p:x}: invalid backward distance {distance}"
                ));
            }
            for _ in 0..count {
                let b = out[out.len() - distance];
                out.push(b);
            }
        }
        if c >= 0xfc {
            break;
        }
    }
    if out.len() != size {
        return Err(format!(
            "offset 0x{p:x}: expected {size} output bytes, got {}",
            out.len()
        ));
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub tag: String,
    pub index: u16,
    pub count: usize,
    pub offset: usize,
    pub data: Vec<u8>,
    pub children: Vec<Entry>,
}
impl Entry {
    pub fn find(&self, tag: &str, index: u16) -> Option<&Entry> {
        self.children
            .iter()
            .find(|e| e.tag == tag && e.index == index)
    }
}
pub(crate) fn entry(d: &[u8], o: usize, depth: usize) -> Result<Entry> {
    if depth > 1 {
        return Err(format!("offset 0x{o:x}: nested article depth exceeded"));
    }
    let id = u32le(d, o)?;
    let lf = u32le(d, o + 4)?;
    let len = (lf >> 8) as usize;
    let count = u32le(d, o + 8)? as usize;
    let rel = u32le(d, o + 12)? as usize;
    let indexed = lf & 1 != 0;
    let idbytes = if indexed {
        ((id >> 16) as u16).to_be_bytes().to_vec()
    } else {
        id.to_be_bytes().to_vec()
    };
    let tag = String::from_utf8_lossy(&idbytes).into_owned();
    let target = o
        .checked_add(if len == 0 {
            rel.checked_mul(16).ok_or("article offset overflow")?
        } else {
            rel
        })
        .ok_or("entry offset overflow")?;
    let mut e = Entry {
        tag,
        index: if indexed { id as u16 } else { 0 },
        count,
        offset: target,
        data: Vec::new(),
        children: Vec::new(),
    };
    if len == 0 {
        if e.tag != "Arti" {
            return Err(format!(
                "offset 0x{o:x}: unsupported zero-length entry {}",
                e.tag
            ));
        }
        bytes(
            d,
            target,
            count.checked_mul(16).ok_or("entry count overflow")?,
        )?;
        for i in 0..count {
            e.children.push(entry(d, target + i * 16, depth + 1)?);
        }
    } else {
        e.data = bytes(d, target, len)?.to_vec();
    }
    Ok(e)
}
#[derive(Debug)]
pub struct Crp {
    pub articles: Vec<Entry>,
    pub misc: Vec<Entry>,
    pub decoded_size: usize,
}
pub fn parse_crp(input: &[u8]) -> Result<Crp> {
    let d = decompress(input)?;
    if bytes(&d, 0, 4)? != b" raC" {
        return Err("offset 0x0: expected car CRP magic".into());
    }
    let ac = (u32le(&d, 4)? >> 5) as usize;
    let mc = u32le(&d, 8)? as usize;
    let start = (u32le(&d, 12)? as usize)
        .checked_mul(16)
        .ok_or("table offset overflow")?;
    let total = ac.checked_add(mc).ok_or("table count overflow")?;
    bytes(
        &d,
        start,
        total.checked_mul(16).ok_or("table size overflow")?,
    )?;
    let mut articles = Vec::new();
    let mut misc = Vec::new();
    for i in 0..total {
        let e = entry(&d, start + i * 16, 0)?;
        if i < ac {
            if e.tag != "Arti" {
                return Err("article table contains non-article".into());
            }
            articles.push(e);
        } else {
            misc.push(e);
        }
    }
    Ok(Crp {
        articles,
        misc,
        decoded_size: d.len(),
    })
}

pub mod track;
pub use track::{parse_track_crp, TrackCrp, TRACK_CRP_MAGIC};

pub mod animdefs;
pub mod scn;
pub use scn::{parse_scn, GeomElement, ScnFile};

pub mod topology;
pub use topology::{
    parse_edg, parse_jnc, parse_lsp, parse_map, EdgeSegment, JunctionRecord, Junctions,
    LineSplinePath, MapHeader, MapSection, RoadEdges, SplinePoint, TrackMap,
};

pub mod sim;
pub use sim::{parse_ais, parse_sim, AisCar, SimCar, AIS_FILE_SIZE, SIM_FILE_SIZE};

pub mod career;
pub use career::{
    event_infos_json, parse_car_catalog, parse_event_infos, parse_factory_missions, EventInfo, EventRace, parse_save, parse_track_catalog, track_catalog_json,
    CarCatalogEntry, TrackCatalogEntry,
    FactoryMissionTemplate, SaveFile, SaveSection, CAR_CATALOG_REC_SIZE, FACTORY_MISSION_COUNT,
    FACTORY_MISSION_REC_SIZE, TRACK_CATALOG_COUNT, TRACK_CATALOG_REC_SIZE,
};

pub mod bnk;
pub use bnk::{
    cents_to_rate, decode_patch, parse_bnk, patch_header_offset, patch_records, voice_pitch_cents, voice_rate, voice_rate_mul,
    wav_bytes, Bnk, BnkCodec, BnkPatch, PatchRecord, BNK_MAGIC, PITCH_SCALE_TABLE,
};

pub mod ea_stream;
pub use ea_stream::{parse_ea_stream, EaStream, SCHL_MAGIC};

pub mod oneshots;
pub use oneshots::{parse_oneshots, Phrase};

pub mod engine_sound;
pub use engine_sound::{parse_crd, parse_spl, CrdLayer, CrdTable, EngineSpl, ENGINE_TABLE_EXTS};

pub mod car_catalogue;
pub use car_catalogue::{
    all_cars, all_cars_json, car_list_sort, car_mapping, catalogue_json, find_car,
    parse_car_catalogue, playable, quick_race_cars, quick_race_json, CarEntry, CarMapping,
    CAR_RECORD_SIZE,
};

pub mod lay;
pub use lay::{layout_json, parse_lay, LaySection, Layout};

pub mod loc;
pub use loc::parse_loc;

pub mod ffn;
pub use ffn::{parse_ffn, Font, Glyph};

pub mod sky;
pub use sky::{parse_sky_dome, parse_sky_horizon, parse_sky_sun, parse_sky_txt, sky_blend, sky_drift_advance, sky_inv_scale, sky_layer_blends, sky_layer_uv, sky_map_mix, sky_map_opaque, sky_vertex_colour, sky_wind_step, sky_frame_ticks, sky_camera_vector, SkyGridAnim, SkyDome, SkyDomeHit, SkyMapBlock, SKY_DOME_CELLS, SKY_FAR, SKY_NEAR, sky_basic_cell_tested, sky_cell_tested, sky_cell_visible, sky_cull_planes, HorizonHit, SkyHorizon, SkySun, HORIZON_RADIUS, HORIZON_SEGMENTS};

pub mod weather;
pub use weather::{key_pair, parse_sky_weather, SkyClear, SkyWeather, Weather, WeatherKey};
pub mod flare;
pub use flare::{fsh_directory_names, parse_flare_dat, parse_flare_positions, FlareData, FlareRecord};

pub mod viv;
pub use viv::{parse_viv, viv_file, VivEntry, VIV_MAGIC};

pub mod replay;
pub use replay::{
    parse_replay, ReplayCar, ReplayFile, ReplayFrame, REPLAY_BUFFER_SIZE, REPLAY_CAR_STRIDE,
    REPLAY_FIRST_CAR_OFFSET, REPLAY_HEADER_SIZE, REPLAY_MAX_CARS, REPLAY_STREAM_OFFSET,
};

#[derive(Debug, Clone)]
pub struct Image {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
    pub rgba: Vec<u8>,
}
/// `kind`: 1 = DXT1, 3 = DXT3 (explicit alpha), 5 = DXT5 (interpolated alpha).
fn decode_dxt(kind: u8, width: usize, height: usize, data: &[u8]) -> Result<Vec<u8>> {
    let mut rgba = vec![0u8; width * height * 4];
    let blocks_x = width.div_ceil(4);
    let blocks_y = height.div_ceil(4);
    let bsize = if kind == 1 { 8 } else { 16 };
    let expected_len = blocks_x * blocks_y * bsize;
    if data.len() < expected_len {
        return Err("DXT data truncated".into());
    }
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let blk = (by * blocks_x + bx) * bsize;
            let alpha = &data[blk..blk + bsize - 8];
            let offset = blk + bsize - 8;
            let c0_raw = u16::from_le_bytes([data[offset], data[offset + 1]]);
            let c1_raw = u16::from_le_bytes([data[offset + 2], data[offset + 3]]);
            let bits = u32::from_le_bytes([
                data[offset + 4],
                data[offset + 5],
                data[offset + 6],
                data[offset + 7],
            ]);

            let unpack565 = |v: u16| -> [u8; 4] {
                let r = (((v >> 11) & 31) * 255 / 31) as u8;
                let g = (((v >> 5) & 63) * 255 / 63) as u8;
                let b = ((v & 31) * 255 / 31) as u8;
                [r, g, b, 255]
            };

            let col0 = unpack565(c0_raw);
            let col1 = unpack565(c1_raw);
            let (col2, col3) = if c0_raw > c1_raw || kind != 1 {
                (
                    [
                        ((2 * col0[0] as u16 + col1[0] as u16) / 3) as u8,
                        ((2 * col0[1] as u16 + col1[1] as u16) / 3) as u8,
                        ((2 * col0[2] as u16 + col1[2] as u16) / 3) as u8,
                        255,
                    ],
                    [
                        ((col0[0] as u16 + 2 * col1[0] as u16) / 3) as u8,
                        ((col0[1] as u16 + 2 * col1[1] as u16) / 3) as u8,
                        ((col0[2] as u16 + 2 * col1[2] as u16) / 3) as u8,
                        255,
                    ],
                )
            } else {
                (
                    [
                        ((col0[0] as u16 + col1[0] as u16) / 2) as u8,
                        ((col0[1] as u16 + col1[1] as u16) / 2) as u8,
                        ((col0[2] as u16 + col1[2] as u16) / 2) as u8,
                        255,
                    ],
                    [0, 0, 0, 0],
                )
            };
            let palette = [col0, col1, col2, col3];

            for py in 0..4 {
                let y = by * 4 + py;
                if y >= height {
                    continue;
                }
                for px in 0..4 {
                    let x = bx * 4 + px;
                    if x >= width {
                        continue;
                    }
                    let code_idx = (py * 4 + px) * 2;
                    let code = ((bits >> code_idx) & 3) as usize;
                    let mut p = palette[code];
                    let i = py * 4 + px;
                    match kind {
                        3 => p[3] = (alpha[i / 2] >> ((i & 1) * 4) & 15) * 17,
                        5 => {
                            let (a0, a1) = (alpha[0] as u16, alpha[1] as u16);
                            let bits = alpha[2..8]
                                .iter()
                                .enumerate()
                                .fold(0u64, |acc, (k, &b)| acc | (b as u64) << (8 * k));
                            let c = ((bits >> (3 * i)) & 7) as u16;
                            p[3] = match (c, a0 > a1) {
                                (0, _) => a0,
                                (1, _) => a1,
                                (6, false) => 0,
                                (7, false) => 255,
                                (c, true) => ((8 - c) * a0 + (c - 1) * a1) / 7,
                                (c, false) => ((6 - c) * a0 + (c - 1) * a1) / 5,
                            } as u8;
                        }
                        _ => {}
                    }
                    let dst = (y * width + x) * 4;
                    rgba[dst..dst + 4].copy_from_slice(&p);
                }
            }
        }
    }
    Ok(rgba)
}

/// Expand an n-bit channel value to 8 bits.
fn expand(v: u16, bits: u32) -> u8 {
    let max = (1u32 << bits) - 1;
    ((v as u32 & max) * 255 / max) as u8
}

/// Decode one little-endian 16-bit pixel: 0x78 = R5G6B5, 0x7e = A1R5G5B5, 0x6d = A4R4G4B4.
fn unpack16(fmt: u8, v: u16) -> [u8; 4] {
    match fmt {
        0x78 => [expand(v >> 11, 5), expand(v >> 5, 6), expand(v, 5), 255],
        0x7e => [
            expand(v >> 10, 5),
            expand(v >> 5, 5),
            expand(v, 5),
            if v & 0x8000 != 0 { 255 } else { 0 },
        ],
        _ => [
            expand(v >> 8, 4),
            expand(v >> 4, 4),
            expand(v, 4),
            expand(v >> 12, 4),
        ],
    }
}

/// One FSH directory entry; `image` is `Err` when this entry alone cannot be decoded.
pub struct FshEntry {
    pub index: usize,
    pub name: String,
    pub format: u32,
    pub width: u32,
    pub height: u32,
    /// Signed header fields +8/+10 (usually the shape centre). The front end places track
    /// pictures at their absolute values [VA 0x4a4a70].
    pub center: (i16, i16),
    pub image: Result<Image>,
}

fn fsh_directory(input: &[u8]) -> Result<(Vec<u8>, usize)> {
    let decoded = decompress(input)?;
    if bytes(&decoded, 0, 4)? != b"SHPI" {
        return Err("offset 0x0: expected SHPI FSH".into());
    }
    // The directory offsets are relative to the FSH, not to trailing data in a
    // surrounding container.  Restrict every read to the declared archive.
    let length = u32le(&decoded, 4)? as usize;
    let d = bytes(&decoded, 0, length)?.to_vec();
    let n = u32le(&d, 8)? as usize;
    bytes(&d, 16, n.checked_mul(8).ok_or("FSH count overflow")?)?;
    Ok((d, n))
}

fn fsh_entry(d: &[u8], i: usize) -> Result<Image> {
    let name = String::from_utf8_lossy(bytes(d, 16 + i * 8, 4)?)
        .trim()
        .to_ascii_lowercase();
    let o = u32le(d, 20 + i * 8)? as usize;
    let code = u32le(d, o)?;
    let width = u16le(d, o + 4)? as u32;
    let height = u16le(d, o + 6)? as u32;
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(format!("offset 0x{o:x}: invalid image dimensions"));
    }
    let x = u16le(d, o + 12)? as u32;
    let y = u16le(d, o + 14)? as u32;
    let count = width
        .checked_mul(height)
        .ok_or_else(|| format!("offset 0x{o:x}: image pixel count overflow"))?
        as usize;
    let rgba_len = count
        .checked_mul(4)
        .ok_or_else(|| format!("offset 0x{o:x}: image byte count overflow"))?;
    // Bit 0x80 marks RefPack-compressed pixel data; the base format is the low 7 bits.
    let fmt = (code & 0x7f) as u8;
    let packed;
    let raw: &[u8] = if code & 0x80 != 0 {
        packed = decompress(bytes(d, o + 16, d.len().saturating_sub(o + 16))?)
            .map_err(|e| format!("offset 0x{o:x}: {e}"))?;
        &packed
    } else {
        bytes(d, o + 16, d.len().saturating_sub(o + 16))?
    };
    let need = |n: usize| -> Result<&[u8]> {
        bytes(raw, 0, n).map_err(|_| format!("offset 0x{o:x}: FSH pixel data truncated"))
    };
    let mut rgba = Vec::with_capacity(rgba_len);
    match fmt {
        0x7d => {
            for p in need(rgba_len)?.as_chunks::<4>().0 {
                rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
        }
        0x7f => {
            for p in need(count.checked_mul(3).ok_or("FSH RGB byte count overflow")?)?
                .as_chunks::<3>()
                .0
            {
                rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        }
        0x7b => {
            let pixels = need(count)?;
            let pal = o
                .checked_add((code >> 8) as usize)
                .ok_or("FSH palette offset overflow")?;
            if pal == o {
                return Err(format!("offset 0x{o:x}: missing palette"));
            }
            let pc = u32le(d, pal)? & 255;
            let pn = u16le(d, pal + 4)? as usize;
            let stride = match pc {
                0x2a => 4,
                0x24 => 3,
                0x29 | 0x2d => 2,
                _ => return Err(format!("offset 0x{pal:x}: unsupported palette {pc:x}")),
            };
            let palette = bytes(
                d,
                pal + 16,
                pn.checked_mul(stride).ok_or("FSH palette size overflow")?,
            )?;
            for &idx in pixels {
                let p = bytes(palette, idx as usize * stride, stride)?;
                let pixel = match pc {
                    0x2a => [p[2], p[1], p[0], p[3]],
                    0x24 => [p[2], p[1], p[0], 255],
                    _ => {
                        let v = u16::from_le_bytes([p[0], p[1]]);
                        if pc == 0x29 {
                            [
                                (((v >> 11) & 31) * 255 / 31) as u8,
                                (((v >> 5) & 63) * 255 / 63) as u8,
                                ((v & 31) * 255 / 31) as u8,
                                255,
                            ]
                        } else {
                            [
                                (((v >> 10) & 31) * 255 / 31) as u8,
                                (((v >> 5) & 31) * 255 / 31) as u8,
                                ((v & 31) * 255 / 31) as u8,
                                if v & 0x8000 != 0 { 255 } else { 0 },
                            ]
                        }
                    }
                };
                rgba.extend_from_slice(&pixel);
            }
        }
        0x78 | 0x7e | 0x6d => {
            let px = need(
                count
                    .checked_mul(2)
                    .ok_or("FSH 16bpp byte count overflow")?,
            )?;
            for p in px.as_chunks::<2>().0 {
                let v = u16::from_le_bytes([p[0], p[1]]);
                rgba.extend_from_slice(&unpack16(fmt, v));
            }
        }
        0x60..=0x62 => {
            rgba = decode_dxt(
                [1, 3, 5][(fmt - 0x60) as usize],
                width as usize,
                height as usize,
                raw,
            )?;
        }
        _ => {
            return Err(format!(
                "offset 0x{o:x}: unsupported FSH pixel format 0x{:x}",
                code & 255
            ))
        }
    }
    Ok(Image {
        name,
        width,
        height,
        x,
        y,
        rgba,
    })
}

pub fn parse_fsh(input: &[u8]) -> Result<Vec<Image>> {
    let (d, n) = fsh_directory(input)?;
    (0..n).map(|i| fsh_entry(&d, i)).collect()
}

/// Like `parse_fsh`, but a bad or unsupported image does not fail the whole pack.
pub fn parse_fsh_entries(input: &[u8]) -> Result<Vec<FshEntry>> {
    let (d, n) = fsh_directory(input)?;
    Ok((0..n)
        .map(|i| {
            let name = String::from_utf8_lossy(&d[16 + i * 8..20 + i * 8])
                .trim()
                .to_ascii_lowercase();
            let o = u32le(&d, 20 + i * 8).unwrap_or(0) as usize;
            let format = u32le(&d, o).map_or(0, |c| c & 255);
            let width = u16le(&d, o + 4).unwrap_or(0) as u32;
            let height = u16le(&d, o + 6).unwrap_or(0) as u32;
            let center = (
                u16le(&d, o + 8).unwrap_or(0) as i16,
                u16le(&d, o + 10).unwrap_or(0) as i16,
            );
            FshEntry {
                index: i,
                name,
                format,
                width,
                height,
                center,
                image: fsh_entry(&d, i),
            }
        })
        .collect())
}

pub type Ini = BTreeMap<String, BTreeMap<String, String>>;
/// TPG repeats sections; later keys replace earlier keys while preserving others.
pub fn parse_ini(input: &[u8]) -> Result<Ini> {
    let text = std::str::from_utf8(input)
        .map_err(|e| format!("invalid INI text: {e}"))?
        .trim_start_matches('\u{feff}');
    let mut ini = Ini::new();
    let mut section = String::new();
    for (line_number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') {
                return Err(format!(
                    "INI line {}: unterminated section",
                    line_number + 1
                ));
            }
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            if section.is_empty() {
                return Err(format!("INI line {}: empty section", line_number + 1));
            }
        } else if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            if key.is_empty() {
                return Err(format!("INI line {}: empty key", line_number + 1));
            }
            ini.entry(section.clone())
                .or_default()
                .insert(key.to_ascii_lowercase(), v.trim().to_string());
        } else {
            return Err(format!(
                "INI line {}: expected section or key=value",
                line_number + 1
            ));
        }
    }
    Ok(ini)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_and_overlap() {
        assert_eq!(
            decompress(&[0x10, 0xfb, 0, 0, 8, 0xe0, b'a', b'b', b'c', b'd', 4, 0, 0xfc]).unwrap(),
            b"abcddddd"
        );
    }
    #[test]
    fn terminal_literal() {
        assert_eq!(
            decompress(&[0x10, 0xfb, 0, 0, 3, 0xff, 1, 2, 3]).unwrap(),
            [1, 2, 3]
        );
    }
    #[test]
    fn invalid_streams() {
        for d in [
            vec![0x10, 0xfb],
            vec![0x10, 0xfb, 0, 0, 3, 0, 0],
            vec![0x10, 0xfb, 0, 0, 1, 0xfc],
            vec![0x10, 0xfb, 0, 0, 1, 0xe0, 1, 2, 3, 4],
        ] {
            assert!(decompress(&d).is_err());
        }
    }
    #[test]
    fn bad_crp() {
        assert!(parse_crp(b"anything").is_err());
        let mut d = b" raC".to_vec();
        d.extend_from_slice(&32u32.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        assert!(parse_crp(&d).is_err());
    }
    #[test]
    fn repeated_ini() {
        let i = parse_ini(b"[x]\na=1\nb=2\n[x]\na=3\n").unwrap();
        assert_eq!(i["x"]["a"], "3");
        assert_eq!(i["x"]["b"], "2");
    }
    fn one_image_fsh(code: u32, w: u16, h: u16, pixels: &[u8]) -> Vec<u8> {
        let mut d = b"SHPI".to_vec();
        d.extend_from_slice(&[0; 4]);
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(b"GIMX");
        d.extend_from_slice(b"test");
        d.extend_from_slice(&24u32.to_le_bytes());
        d.extend_from_slice(&code.to_le_bytes());
        d.extend_from_slice(&w.to_le_bytes());
        d.extend_from_slice(&h.to_le_bytes());
        d.extend_from_slice(&[0; 8]);
        d.extend_from_slice(pixels);
        let n = d.len() as u32;
        d[4..8].copy_from_slice(&n.to_le_bytes());
        d
    }
    fn first_pixel(code: u32, pixels: &[u8]) -> Vec<u8> {
        let img = parse_fsh(&one_image_fsh(code, 1, 1, pixels)).unwrap();
        img[0].rgba.clone()
    }
    #[test]
    fn fsh_16bit_formats() {
        // R5G6B5: pure red, green, blue, white
        assert_eq!(
            first_pixel(0x78, &0xf800u16.to_le_bytes()),
            [255, 0, 0, 255]
        );
        assert_eq!(
            first_pixel(0x78, &0x07e0u16.to_le_bytes()),
            [0, 255, 0, 255]
        );
        assert_eq!(
            first_pixel(0x78, &0x001fu16.to_le_bytes()),
            [0, 0, 255, 255]
        );
        assert_eq!(first_pixel(0x78, &0xffffu16.to_le_bytes()), [255; 4]);
        // A1R5G5B5
        assert_eq!(
            first_pixel(0x7e, &0xfc00u16.to_le_bytes()),
            [255, 0, 0, 255]
        );
        assert_eq!(first_pixel(0x7e, &0x03e0u16.to_le_bytes()), [0, 255, 0, 0]);
        assert_eq!(
            first_pixel(0x7e, &0x801fu16.to_le_bytes()),
            [0, 0, 255, 255]
        );
        // A4R4G4B4
        assert_eq!(
            first_pixel(0x6d, &0xff00u16.to_le_bytes()),
            [255, 0, 0, 255]
        );
        assert_eq!(
            first_pixel(0x6d, &0x80f0u16.to_le_bytes()),
            [0, 255, 0, 136]
        );
        assert_eq!(first_pixel(0x6d, &0x000fu16.to_le_bytes()), [0, 0, 255, 0]);
    }
    #[test]
    fn fsh_32_and_24bit() {
        assert_eq!(first_pixel(0x7d, &[3, 2, 1, 4]), [1, 2, 3, 4]);
        assert_eq!(first_pixel(0x7f, &[3, 2, 1]), [1, 2, 3, 255]);
    }
    #[test]
    fn fsh_compressed_variant_matches_base() {
        // RefPack stream: 10 fb, size 2, one literal run of 2 bytes then stop code 0xfc.
        let packed = [0x10, 0xfb, 0, 0, 2, 0xfc | 2, 0x00, 0xf8];
        assert_eq!(first_pixel(0xf8, &packed), [255, 0, 0, 255]);
    }
    #[test]
    fn fsh_dxt_formats() {
        let color = [0x00, 0xf8, 0x00, 0xf8, 0, 0, 0, 0]; // all red
        assert_eq!(first_pixel(0x60, &color), [255, 0, 0, 255]);
        let mut dxt3 = vec![0xff; 8];
        dxt3.extend_from_slice(&color);
        assert_eq!(first_pixel(0x61, &dxt3), [255, 0, 0, 255]);
        let mut dxt5 = vec![0x80, 0x00, 0, 0, 0, 0, 0, 0];
        dxt5.extend_from_slice(&color);
        assert_eq!(first_pixel(0x62, &dxt5), [255, 0, 0, 128]);
    }
    #[test]
    fn fsh_truncated() {
        assert!(parse_fsh(b"SHPI").is_err());
    }
    #[test]
    fn fsh_rejects_directory_outside_declared_archive() {
        let mut d = b"SHPI".to_vec();
        d.extend_from_slice(&24u32.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(b"test");
        d.extend_from_slice(&24u32.to_le_bytes());
        d.extend_from_slice(&[
            0x7d, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255,
        ]);
        assert!(parse_fsh(&d).is_err());
    }
    #[test]
    fn malformed_ini_is_reported() {
        assert!(parse_ini(b"[broken\na=1\n").is_err());
        assert!(parse_ini(b"=x\n").is_err());
    }
    #[test]
    fn local_356_crps_have_known_shape() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../..")
            .join("local/game/GameData/CarModel");
        for (car, articles, misc, decoded) in
            [("356a", 181, 87, 3_764_224), ("356b", 152, 72, 3_346_432)]
        {
            let path = root.join(format!("{car}.crp"));
            if !path.exists() {
                return;
            }
            let crp = parse_crp(&std::fs::read(&path).unwrap())
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert_eq!(
                (crp.articles.len(), crp.misc.len(), crp.decoded_size),
                (articles, misc, decoded)
            );
            assert!(crp
                .misc
                .iter()
                .any(|entry| entry.tag == "sf" && entry.index == 0));
            assert!(crp.misc.iter().any(|entry| entry.tag == "mt"));
        }
    }
}
