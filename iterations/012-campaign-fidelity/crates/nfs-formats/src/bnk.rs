//! EA sound bank (`.bnk`, magic `BNKl`) and its sample codecs.
//!
//! Format notes and evidence: `docs/formats/bnk.md` in the research workspace.
//! Tag reader: original `0x599760` (iterator) and `0x59bd90` (signed big-endian value).
//! Sample header defaults (22050 Hz, mono, codec 10): original `0x590f70`.
//! Patch defaults (root note 60): original `0x599100`; pitch: `0x590420`.
use crate::{bytes, u16le, u32le, Result};
use std::collections::BTreeMap;

pub const BNK_MAGIC: &[u8; 4] = b"BNKl";
/// Note the engine plays every patch at (`0x561960` default params).
pub const DEFAULT_NOTE: i32 = 60;

/// Codec id from tag `0xA0` (default 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BnkCodec {
    /// 8: signed 16-bit little-endian PCM (2 bytes per sample per channel).
    PcmS16,
    /// 9: signed 8-bit PCM (used by the low-detail `*16.viv` banks).
    PcmS8,
    /// 10: EA-XA 4-bit ADPCM, 15-byte frames of 28 samples per channel.
    EaXa,
    Other(i32),
}

impl BnkCodec {
    fn from_id(id: i32) -> Self {
        match id {
            8 => Self::PcmS16,
            9 => Self::PcmS8,
            10 => Self::EaXa,
            other => Self::Other(other),
        }
    }
}

/// One `PT` header: patch attributes (tags < 0x80) and the sample description.
#[derive(Debug, Clone, PartialEq)]
pub struct BnkPatch {
    /// Every tag with a value of 4 bytes or fewer; later duplicates overwrite earlier ones.
    pub tags: BTreeMap<u8, i32>,
    pub codec: BnkCodec,
    pub channels: u8,
    pub sample_rate: u32,
    pub num_samples: u32,
    /// Tag `0x86`, in samples.
    pub loop_start: Option<u32>,
    /// Tag `0x87`, in samples (observed values are 1..4 below `num_samples`).
    pub loop_end: Option<u32>,
    /// Tag `0x88`: absolute offset of the sample data in the bank file.
    pub data_offset: usize,
}

impl BnkPatch {
    fn tag(&self, t: u8) -> Option<i32> {
        self.tags.get(&t).copied()
    }
    /// Tag `0x07`, default 60.
    pub fn root_note(&self) -> i32 {
        self.tag(0x07).unwrap_or(60)
    }
    /// Tag `0x10`, signed cents, default 0.
    pub fn fine_tune_cents(&self) -> i32 {
        self.tag(0x10).unwrap_or(0)
    }
    /// Tag `0x0E`, default 127: the patch level (record +0x14, `0x590420`). The voice level
    /// is `level × velocity / 127` (voice +0x3c) and feeds the gain law of `0x589df0`.
    pub fn level(&self) -> i32 {
        self.tag(0x0e).unwrap_or(127)
    }
    /// Tag `0x0C`, default 0x40: the pan offset (record +0x11, `0x590420`).
    pub fn pan_offset(&self) -> i32 {
        self.tag(0x0c).unwrap_or(0x40)
    }
    /// Tag `0x13`: the send level (record +0x16 → voice +0x44); `None` when absent.
    pub fn send_level(&self) -> Option<i32> {
        self.tag(0x13)
    }
    /// Base detune when played at `DEFAULT_NOTE`: `(note - root) * 100 + fine` (`0x590420`).
    pub fn detune_cents(&self) -> i32 {
        (DEFAULT_NOTE - self.root_note()) * 100 + self.fine_tune_cents()
    }
    /// Playback rate at pitch multiplier 1.0 (0x1000 in the original): the sample rate times
    /// the voice output rate of `0x589f40` ([`voice_rate`]) / 4096.
    pub fn base_rate_hz(&self) -> f64 {
        self.sample_rate as f64 * voice_rate(0x1000, self.detune_cents() as i16 as i32) as f64 / 4096.0
    }
    pub fn is_looped(&self) -> bool {
        self.loop_end.is_some()
    }
    /// Encoded byte length of the sample data.
    pub fn data_len(&self) -> Option<usize> {
        let n = self.num_samples as usize;
        let ch = self.channels as usize;
        match self.codec {
            BnkCodec::PcmS16 => Some(n * ch * 2),
            BnkCodec::PcmS8 => Some(n * ch),
            BnkCodec::EaXa => Some(n.div_ceil(28) * 15 * ch),
            BnkCodec::Other(_) => None,
        }
    }
}

/// Table `0x5e1d3c` of `Audio_CentsToRate` 0x589e80: fraction of an octave in 1/256 steps
/// (index = cents · 13981 >> 16, about 4.69 cents per step; negative indices read `256 + idx`).
pub const PITCH_SCALE_TABLE: [u8; 256] = [
    0x00, 0x01, 0x02, 0x02, 0x03, 0x04, 0x04, 0x05, 0x06, 0x07, 0x07, 0x08, 0x09, 0x09, 0x0a, 0x0b,
    0x0c, 0x0c, 0x0d, 0x0e, 0x0e, 0x0f, 0x10, 0x11, 0x11, 0x12, 0x13, 0x14, 0x14, 0x15, 0x16, 0x17,
    0x17, 0x18, 0x19, 0x1a, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1e, 0x1f, 0x20, 0x21, 0x21, 0x22, 0x23,
    0x24, 0x25, 0x25, 0x26, 0x27, 0x28, 0x29, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2d, 0x2e, 0x2f, 0x30,
    0x31, 0x32, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3d,
    0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x4b, 0x4b,
    0x4c, 0x4d, 0x4e, 0x4f, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x56, 0x57, 0x58, 0x59, 0x5a,
    0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a,
    0x6b, 0x6c, 0x6c, 0x6d, 0x6e, 0x6f, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x77, 0x78, 0x79, 0x7a,
    0x7b, 0x7c, 0x7d, 0x7e, 0x7f, 0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a,
    0x8b, 0x8c, 0x8e, 0x8f, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x9a, 0x9b, 0x9c,
    0x9d, 0x9e, 0x9f, 0xa0, 0xa1, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xab, 0xac, 0xad, 0xae,
    0xaf, 0xb0, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb9, 0xba, 0xbb, 0xbc, 0xbd, 0xbf, 0xc0, 0xc1,
    0xc2, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xca, 0xcb, 0xcc, 0xcd, 0xcf, 0xd0, 0xd1, 0xd2, 0xd4, 0xd5,
    0xd6, 0xd8, 0xd9, 0xda, 0xdb, 0xdd, 0xde, 0xdf, 0xe1, 0xe2, 0xe3, 0xe5, 0xe6, 0xe7, 0xe8, 0xea,
    0xeb, 0xec, 0xee, 0xef, 0xf0, 0xf2, 0xf3, 0xf5, 0xf6, 0xf7, 0xf9, 0xfa, 0xfb, 0xfd, 0xfe, 0xff,
];

/// `Audio_CentsToRate` 0x589e80: cents → 4.12 rate (0x1000 = ×1). Whole octaves shift the
/// base 0x1000 (a loop of single shifts, so 32 or more octaves give 0), the rest indexes
/// [`PITCH_SCALE_TABLE`] (floored, ≈4.7-cent steps). Recorded bit-exact
/// (`scripts/research/replay-voice-pitch.py`).
pub fn cents_to_rate(cents: i32) -> i32 {
    let mut cents = cents;
    let mut scale: i32 = 0x1000;
    if cents >= 0x4b0 {
        let q = ((0x1b4e_81b5u64 * cents as u32 as u64) >> 39) as u32;
        cents = (cents as u32).wrapping_sub(q.wrapping_mul(1200)) as i32;
        scale = if q >= 32 {
            0
        } else {
            ((scale as u32) << q) as i32
        };
    }
    if cents <= -0x4b0 {
        let q = ((0x1b4e_81b5u64 * (cents as u32).wrapping_neg() as u64) >> 39) as u32;
        cents = (cents as u32).wrapping_add(q.wrapping_mul(1200)) as i32;
        scale = if q >= 32 { 0 } else { scale >> q };
    }
    let idx = (cents.wrapping_mul(13981) >> 16).max(-255);
    if idx < 0 {
        let entry = PITCH_SCALE_TABLE[(256 + idx) as usize] as i32 + 0x100;
        entry.wrapping_mul(scale) >> 9
    } else {
        let entry = PITCH_SCALE_TABLE[idx as usize] as i32 + 0x100;
        entry.wrapping_mul(scale) >> 8
    }
}

/// Pitch cents of a voice in `Voice_UpdatePitch` 0x589f40: the base `+0x68` (patch detune
/// `(note − root)·100 + fine`, `0x590420`) plus `(sample − 0x40)·scale >> 6` for each
/// modulator. `control` is the controller byte `+0x3f` (used directly when the patch has no
/// table at `+0x58`), `range` is `+0x66 = 100 ·` patch tag 0x0a; the second modulator
/// (`+0x60` table, tags 0x17 / 0x20) is in no shipped bank and is left out.
pub fn voice_pitch_cents(base: i16, control: i8, range: i16) -> i32 {
    let mut cents = base as i32;
    if range != 0 {
        cents += (control as i32 - 0x40) * range as i32 >> 6;
    }
    cents
}

/// Output rate `+0x6e` of `Voice_UpdatePitch` 0x589f40: `(u16)(pitch · cents_to_rate(cents) >> 12)`,
/// 4.12 relative to the sample rate. `pitch` is the play / `Audio_SetPitch` 0x565f80 value
/// (`+0x6c`); the multiplier `+0x6a` is kept as u16. Recorded bit-exact.
pub fn voice_rate(pitch: u16, cents: i32) -> u16 {
    voice_rate_mul(pitch, cents_to_rate(cents) as u16)
}

/// The output step of `0x589f40` with a given (cached) multiplier `+0x6a`.
pub fn voice_rate_mul(pitch: u16, mul: u16) -> u16 {
    ((pitch as u32 * mul as u32) as i32 >> 12) as u16
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bnk {
    pub version: u16,
    pub header_size: u32,
    pub data_size: u32,
    /// Slot index = patch id used by the game (`0x565e70` second argument).
    pub slots: Vec<Option<BnkPatch>>,
}

impl Bnk {
    pub fn patch(&self, slot: usize) -> Option<&BnkPatch> {
        self.slots.get(slot).and_then(Option::as_ref)
    }
}

/// Reads tag/value pairs the way `0x599760` does. Returns `None` at the `0xFF` terminator.
pub(crate) fn next_tag(d: &[u8], p: &mut usize) -> Result<Option<(u8, Option<i32>)>> {
    loop {
        let t = bytes(d, *p, 1)?[0];
        match t {
            0xfc => *p += 1,
            0xff => return Ok(None),
            0xfd | 0xfe => {
                *p += 1;
                return Ok(Some((t, None)));
            }
            _ => {
                let mut len = bytes(d, *p + 1, 1)?[0] as usize;
                *p += 2;
                if len == 0xff {
                    len = u32::from_be_bytes(bytes(d, *p, 4)?.try_into().unwrap()) as usize;
                    *p += 4;
                }
                let raw = bytes(d, *p, len)?;
                *p += len;
                let value = (len <= 4).then(|| {
                    let v = raw.iter().fold(0u32, |a, &b| (a << 8) | b as u32);
                    match len {
                        1..=3 => {
                            let s = 32 - 8 * len as u32;
                            ((v << s) as i32) >> s
                        }
                        _ => v as i32,
                    }
                });
                return Ok(Some((t, value)));
            }
        }
    }
}

fn parse_patch(d: &[u8], at: usize) -> Result<BnkPatch> {
    if bytes(d, at, 2)? != b"PT" {
        return Err(format!("offset 0x{at:x}: missing PT header"));
    }
    let mut p = at
        + if bytes(d, at + 3, 1)?[0] & 2 != 0 {
            8
        } else {
            4
        };
    let mut tags = BTreeMap::new();
    while let Some((t, v)) = next_tag(d, &mut p)? {
        if let Some(v) = v {
            tags.insert(t, v);
        }
    }
    let get = |t: u8| tags.get(&t).copied();
    let nonneg = |t: u8| -> Result<Option<u32>> {
        get(t)
            .map(|v| u32::try_from(v).map_err(|_| format!("offset 0x{at:x}: tag 0x{t:x} < 0")))
            .transpose()
    };
    let patch = BnkPatch {
        codec: BnkCodec::from_id(get(0xa0).unwrap_or(10)),
        channels: match get(0x82).unwrap_or(1) {
            c @ 1..=2 => c as u8,
            c => return Err(format!("offset 0x{at:x}: {c} channels")),
        },
        sample_rate: nonneg(0x84)?.unwrap_or(22050),
        num_samples: nonneg(0x85)?.ok_or_else(|| format!("offset 0x{at:x}: no sample count"))?,
        loop_start: nonneg(0x86)?,
        loop_end: nonneg(0x87)?,
        data_offset: nonneg(0x88)?.ok_or_else(|| format!("offset 0x{at:x}: no data offset"))?
            as usize,
        tags,
    };
    if let Some(len) = patch.data_len() {
        bytes(d, patch.data_offset, len)?;
    }
    Ok(patch)
}

/// One layer record of a patch as `Audio_DecodePatchRecord` 0x599100 builds it from the tag
/// stream (tags 0x00..0x25; the fields `Audio_StartLayerVoice` 0x590420 reads). A patch holds
/// several records separated by token 0xFE. Pointer tags (0x12, 0x17, 0x19, 0x1D, 0x20) are
/// self-relative: payload position + value, kept here as offsets in the bank bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PatchRecord {
    /// Record +0x00, tag 0x24: group detune jitter range (0x5907b0, first record only).
    pub group_jitter: i16,
    /// +0x04 tag 0x10 fine tune (cents); +0x06 tag 0x11 detune jitter range.
    pub fine: i16,
    pub detune_jitter: i16,
    /// +0x08..+0x0b tags 1..4: velocity range (tags 1, 2) and note range (tags 3, 4).
    pub velocity_lo: i8,
    pub velocity_hi: i8,
    pub note_lo: i8,
    pub note_hi: i8,
    /// +0x0d tag 7 root note; +0x0e tag 8 (→ voice +0x42); +0x0f tag 9 (→ voice +0x40).
    pub root: i8,
    pub tag8: u8,
    pub tag9: u8,
    /// +0x10 tag 0x0a pitch controller range (semitones).
    pub bend: i8,
    /// +0x11 / +0x12 tags 0x0c / 0x0d: pan offset and pan jitter.
    pub pan: i8,
    pub pan_jitter: i8,
    /// +0x14 / +0x15 tags 0x0e / 0x0f: level and level jitter.
    pub level: i8,
    pub level_jitter: i8,
    /// +0x16 tag 0x13 send.
    pub send: i8,
    /// +0x19 tag 0x1c envelope start level (default 127).
    pub env_start: i8,
    /// +0x1a tag 0x1e (→ voice +0x48), +0x1b tag 0x1f random index modulus (→ +0x4a),
    /// +0x1c tag 0x21 (→ +0x49 and modulus of +0x4b), +0x1d tag 0x23 (+0x4b gate).
    pub tag1e: u8,
    pub rand_mod: i8,
    pub tag21: u8,
    pub tag23: u8,
    /// +0x1e tag 0x25 pan spread (default 1).
    pub spread: i8,
    /// +0x54 tag 0x22 (→ voice +0x64).
    pub tag22: i16,
    /// +0x20 tag 0x12 gain lookup (→ voice +0x54), +0x24 tag 0x17 controller table (+0x58),
    /// +0x2c tag 0x1d envelope gain table (+0x5c), +0x30 tag 0x20 second modulator (+0x60).
    pub lookup_at: Option<usize>,
    pub control_table_at: Option<usize>,
    pub env_table_at: Option<usize>,
    pub mod_table_at: Option<usize>,
    /// +0x28 tag 0x19 envelope `[ticks, target, ...]` (i32 LE); `None` = the default
    /// `{0x7fffffff, 127}` at 0x5e3498.
    pub envelope_at: Option<usize>,
}

/// The records of the patch whose `PT` header is at `at`, in stream order (`0x599100` called
/// until it returns 0, as `0x5907b0` does). Recorded with `0x5907b0`
/// (`scripts/research/replay-voice-setup.py`).
pub fn patch_records(d: &[u8], at: usize) -> Result<Vec<PatchRecord>> {
    if bytes(d, at, 2)? != b"PT" {
        return Err(format!("offset 0x{at:x}: missing PT header"));
    }
    let mut p = at + if bytes(d, at + 3, 1)?[0] & 2 != 0 { 8 } else { 4 };
    let mut out = Vec::new();
    loop {
        // Defaults of 0x599100.
        let mut v = [0i32; 0x26];
        let mut payload = [None::<usize>; 0x26];
        for (t, x) in [(2, 0x7f), (4, 0x7f), (7, 0x3c), (8, -1), (9, 1), (0x0c, 0x40), (0x0e, 0x7f), (0x1c, 0x7f), (0x25, 1)] {
            v[t] = x;
        }
        let more = loop {
            let tag_at = p;
            match next_tag(d, &mut p)? {
                None => break false,
                Some((0xfe, _)) => break true,
                Some((t, value)) if (t as usize) < 0x26 => {
                    // Value as 0x599760 reads it; a payload over 4 bytes keeps the previous
                    // value (not in any shipped bank: rejected).
                    let value = value.ok_or_else(|| format!("offset 0x{tag_at:x}: tag 0x{t:x} payload over 4 bytes"))?;
                    let len = d[tag_at + 1] as usize;
                    let start = if len == 0xff { tag_at + 6 } else { tag_at + 2 };
                    v[t as usize] = value;
                    payload[t as usize] = Some(start);
                }
                Some(_) => {}
            }
        };
        let ptr = |t: usize| payload[t].map(|s| (s as i64 + v[t] as i64) as usize);
        out.push(PatchRecord {
            group_jitter: v[0x24] as i16,
            fine: v[0x10] as i16,
            detune_jitter: v[0x11] as i16,
            velocity_lo: v[1] as i8,
            velocity_hi: v[2] as i8,
            note_lo: v[3] as i8,
            note_hi: v[4] as i8,
            root: v[7] as i8,
            tag8: v[8] as u8,
            tag9: v[9] as u8,
            bend: v[0x0a] as i8,
            pan: v[0x0c] as i8,
            pan_jitter: v[0x0d] as i8,
            level: v[0x0e] as i8,
            level_jitter: v[0x0f] as i8,
            send: v[0x13] as i8,
            env_start: v[0x1c] as i8,
            tag1e: v[0x1e] as u8,
            rand_mod: v[0x1f] as i8,
            tag21: v[0x21] as u8,
            tag23: v[0x23] as u8,
            spread: v[0x25] as i8,
            tag22: v[0x22] as i16,
            lookup_at: ptr(0x12),
            control_table_at: ptr(0x17),
            env_table_at: ptr(0x1d),
            mod_table_at: ptr(0x20),
            envelope_at: ptr(0x19),
        });
        if !more {
            return Ok(out);
        }
    }
}

/// `PT` header offset of `slot` in a `BNKl` bank (`None` for an empty slot).
pub fn patch_header_offset(d: &[u8], slot: usize) -> Result<Option<usize>> {
    let at = 0x14 + 4 * slot;
    Ok(match u32le(d, at)? as usize {
        0 => None,
        rel => Some(at + rel),
    })
}

/// Parses a `BNKl` bank: 0x14-byte header, then one u32 per slot holding the offset of
/// its `PT` header relative to the slot's own position (0 = empty slot).
pub fn parse_bnk(d: &[u8]) -> Result<Bnk> {
    if bytes(d, 0, 4)? != BNK_MAGIC {
        return Err("not a BNKl sound bank".into());
    }
    let version = u16le(d, 4)?;
    let count = u16le(d, 6)? as usize;
    let header_size = u32le(d, 8)?;
    let data_size = u32le(d, 12)?;
    let slots = (0..count)
        .map(|i| {
            let at = 0x14 + 4 * i;
            match u32le(d, at)? as usize {
                0 => Ok(None),
                rel => parse_patch(d, at + rel)
                    .map(Some)
                    .map_err(|e| format!("slot {i}: {e}")),
            }
        })
        .collect::<Result<_>>()?;
    Ok(Bnk {
        version,
        header_size,
        data_size,
        slots,
    })
}

/// EA-XA predictor pairs (x/256), selected by the high nibble of each frame byte.
const EA_XA_COEFS: [(i32, i32); 4] = [(0, 0), (240, 0), (460, -208), (392, -220)];

/// Decodes one EA-XA channel: frames of 1 header byte (predictor << 4 | shift - 8)
/// plus 14 bytes of nibbles, high nibble first. `stride` is the distance between frames.
fn decode_ea_xa_channel(
    d: &[u8],
    start: usize,
    stride: usize,
    n: usize,
    out: &mut Vec<i16>,
) -> Result<()> {
    let (mut h1, mut h2) = (0i32, 0i32);
    let mut produced = 0;
    let mut p = start;
    while produced < n {
        let f = bytes(d, p, 15)?;
        let pred = (f[0] >> 4) as usize;
        let &(c1, c2) = EA_XA_COEFS
            .get(pred)
            .ok_or_else(|| format!("offset 0x{p:x}: EA-XA predictor {pred}"))?;
        let shift = (f[0] & 0x0f) as u32 + 8;
        for i in 0..28 {
            if produced == n {
                break;
            }
            let b = f[1 + i / 2];
            let nib = if i % 2 == 0 { b >> 4 } else { b & 0x0f };
            let s = ((((nib as i32) << 28) >> shift) + c1 * h1 + c2 * h2 + 128) >> 8;
            let s = s.clamp(-32768, 32767);
            h2 = h1;
            h1 = s;
            out.push(s as i16);
            produced += 1;
        }
        p += stride;
    }
    Ok(())
}

/// Decodes a patch's sample to interleaved signed 16-bit PCM.
pub fn decode_patch(bank: &[u8], patch: &BnkPatch) -> Result<Vec<i16>> {
    let n = patch.num_samples as usize;
    let ch = patch.channels as usize;
    let len = patch
        .data_len()
        .ok_or_else(|| format!("unsupported codec {:?}", patch.codec))?;
    let data = bytes(bank, patch.data_offset, len)?;
    Ok(match patch.codec {
        BnkCodec::PcmS16 => data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect(),
        BnkCodec::PcmS8 => data.iter().map(|&b| ((b as i8) as i16) << 8).collect(),
        BnkCodec::EaXa => {
            // Stereo: per 28-sample block, one 15-byte frame for each channel in turn.
            let mut planes = Vec::with_capacity(ch);
            for c in 0..ch {
                let mut plane = Vec::with_capacity(n);
                decode_ea_xa_channel(bank, patch.data_offset + 15 * c, 15 * ch, n, &mut plane)?;
                planes.push(plane);
            }
            (0..n * ch).map(|i| planes[i % ch][i / ch]).collect()
        }
        BnkCodec::Other(_) => unreachable!(),
    })
}

/// Minimal RIFF/WAVE writer for 16-bit PCM.
pub fn wav_bytes(samples: &[i16], channels: u16, rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&channels.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    w.extend_from_slice(&(channels * 2).to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        w.extend_from_slice(&s.to_le_bytes());
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One-slot bank whose patch carries `tags` followed by `data`.
    fn bank(tags: &[(u8, &[u8])], data: &[u8]) -> Vec<u8> {
        let mut pt = b"PT\0\0".to_vec();
        pt.extend_from_slice(&[0x07, 1, 29, 0x10, 1, 0xc4, 0xfd]);
        for (t, v) in tags {
            pt.push(*t);
            pt.push(v.len() as u8);
            pt.extend_from_slice(v);
        }
        let header = 0x18 + pt.len() + 6 + 1;
        pt.extend_from_slice(&[0x88, 4]);
        pt.extend_from_slice(&(header as u32).to_be_bytes());
        pt.push(0xff);
        let mut d = b"BNKl".to_vec();
        d.extend_from_slice(&4u16.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&(header as u32).to_le_bytes());
        d.extend_from_slice(&(data.len() as u32).to_le_bytes());
        d.extend_from_slice(&u32::MAX.to_le_bytes());
        d.extend_from_slice(&4u32.to_le_bytes());
        d.extend_from_slice(&pt);
        assert_eq!(d.len(), header);
        d.extend_from_slice(data);
        d
    }

    #[test]
    fn parses_defaults_and_signed_patch_tags() {
        let d = bank(&[(0x85, &[0, 28])], &[0u8; 15]);
        let b = parse_bnk(&d).unwrap();
        let p = b.patch(0).unwrap();
        assert_eq!(
            (p.sample_rate, p.channels, p.codec),
            (22050, 1, BnkCodec::EaXa)
        );
        assert_eq!((p.root_note(), p.fine_tune_cents()), (29, -60));
        assert_eq!(p.detune_cents(), 3040);
        assert_eq!(p.num_samples, 28);
        assert!(!p.is_looped());
    }

    #[test]
    fn level_pan_offset_and_send_tags() {
        let d = bank(&[(0x85, &[0, 28])], &[0u8; 15]);
        let b = parse_bnk(&d).unwrap();
        let p = b.patch(0).unwrap();
        assert_eq!(
            (p.level(), p.pan_offset(), p.send_level()),
            (127, 0x40, None)
        );
        let d = bank(
            &[
                (0x85, &[0, 28]),
                (0x0e, &[40]),
                (0x0c, &[0x30]),
                (0x13, &[100]),
            ],
            &[0u8; 15],
        );
        let b = parse_bnk(&d).unwrap();
        let p = b.patch(0).unwrap();
        assert_eq!(
            (p.level(), p.pan_offset(), p.send_level()),
            (40, 0x30, Some(100))
        );
    }

    #[test]
    fn decodes_pcm8_and_pcm16() {
        let d = bank(&[(0x85, &[3]), (0xa0, &[9])], &[0x80, 0x00, 0x7f]);
        let b = parse_bnk(&d).unwrap();
        let s = decode_patch(&d, b.patch(0).unwrap()).unwrap();
        assert_eq!(s, vec![-32768, 0, 0x7f00]);
        let d = bank(&[(0x85, &[2]), (0xa0, &[8])], &[0x34, 0x12, 0xff, 0xff]);
        let b = parse_bnk(&d).unwrap();
        assert_eq!(
            decode_patch(&d, b.patch(0).unwrap()).unwrap(),
            vec![0x1234, -1]
        );
    }

    #[test]
    fn decodes_ea_xa_frame() {
        // Predictor 0, shift 8+8=16: nibble n -> ((n << 28 >> 16) + 128) >> 8 = n * 16.
        let mut frame = vec![0x08];
        frame.extend_from_slice(&[0x17; 14]); // nibbles 1, 7
        let d = bank(&[(0x85, &[0, 4])], &frame);
        let s = decode_patch(&d, parse_bnk(&d).unwrap().patch(0).unwrap()).unwrap();
        assert_eq!(s, vec![16, 112, 16, 112]);
        // Predictor 1 (240/256) integrates the previous output.
        let mut frame = vec![0x18, 0x10];
        frame.extend_from_slice(&[0; 13]);
        let d = bank(&[(0x85, &[0, 3])], &frame);
        let s = decode_patch(&d, parse_bnk(&d).unwrap().patch(0).unwrap()).unwrap();
        assert_eq!(s, vec![16, 15, 14]);
    }

    #[test]
    fn rejects_bad_predictor_and_truncation() {
        let mut frame = vec![0xe0];
        frame.extend_from_slice(&[0; 14]);
        let d = bank(&[(0x85, &[28])], &frame);
        let b = parse_bnk(&d).unwrap();
        assert!(decode_patch(&d, b.patch(0).unwrap()).is_err());
        let d = bank(&[(0x85, &[29])], &frame);
        assert!(parse_bnk(&d).is_err());
        assert!(parse_bnk(b"BNKx").is_err());
    }

    /// Every patch of every engine bank (`GameData/Sounds/sd*.viv`) parses and decodes.
    #[test]
    fn local_engine_banks_decode() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../..")
            .join("local/game/GameData/Sounds");
        let Ok(read) = std::fs::read_dir(&dir) else {
            return;
        };
        let (mut banks, mut patches) = (0, 0);
        for entry in read {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
            if !(name.starts_with("sd") && name.ends_with(".viv")) {
                continue;
            }
            let viv = std::fs::read(&path).unwrap();
            let files = crate::parse_viv(&viv).unwrap();
            let stem = name.trim_end_matches(".viv");
            let d = crate::viv_file(&viv, &files, &format!("{stem}.bnk")).unwrap();
            let b = parse_bnk(d).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(b.version, 4);
            assert_eq!((b.header_size + b.data_size) as usize, d.len(), "{name}");
            for (slot, p) in b.slots.iter().enumerate() {
                let Some(p) = p else { continue };
                let pcm = decode_patch(d, p).unwrap_or_else(|e| panic!("{name}:{slot}: {e}"));
                assert_eq!(pcm.len(), p.num_samples as usize * p.channels as usize);
                if let (Some(s), Some(e)) = (p.loop_start, p.loop_end) {
                    assert!(s <= e && e < p.num_samples, "{name}:{slot} loop");
                }
                patches += 1;
            }
            banks += 1;
        }
        assert_eq!(banks, 40);
        assert!(patches > 1000, "{patches}");
    }

    #[test]
    fn wav_header_is_44_bytes() {
        let w = wav_bytes(&[1, 2, 3], 1, 22050);
        assert_eq!(w.len(), 50);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(u32le(&w, 24).unwrap(), 22050);
    }
}
