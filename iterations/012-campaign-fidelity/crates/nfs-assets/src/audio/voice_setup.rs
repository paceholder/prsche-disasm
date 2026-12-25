//! Voice set-up of the EA audio library: what `Audio_PlayPatchLayers` 0x5907b0 and
//! `Audio_StartLayerVoice` 0x590420 write into a voice record (0x70 bytes at `[0x6b4a00]`) when a
//! patch starts, from the patch records of `0x599100` ([`nfs_formats::patch_records`]) and the
//! play params of `Audio_InitPlayParams` 0x561960.
//!
//! Recorded against the original x86 by `scripts/research/replay-voice-setup.py` (0x5907b0 with
//! 0x599100, 0x590420 and their leaves run unchanged; the backend allocator and hand-off are
//! stubbed): bit-exact on synthetic tag streams (`tests/fixtures/voice-setup-synth.tsv`) and on
//! the shipped banks (game-derived, `local/fixtures/voice-setup-banks.tsv`).
//!
//! The library PRNG ([`AudioPrng`], 0x598ff0) is never seeded: its state starts from the `.data`
//! words at 0x5e347c and advances once per jitter or random index of every voice started since
//! the program began (front-end sounds included), so the stream position a race sees in the
//! original is not reproduced here (approximation, see `docs/approximations.md` A109).
use nfs_formats::{voice_pitch_cents, voice_rate, PatchRecord};

use super::engine_mixer::{voice_gain_byte, GainTables, MASTER_VOLUME};

/// `audio_prng_next` 0x598ff0: six 32-bit words, each step adds every word into the one above it
/// with carry and increments the lowest; returns the new top word. The words are never written
/// anywhere else (no seed function).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioPrng {
    /// `.data` 0x5e347c..0x5e3493, top word first.
    pub s: [u32; 6],
}

/// Initial state at 0x5e347c (raw `.data`).
pub const AUDIO_PRNG_INIT: [u32; 6] = [
    0xf22d_0e56,
    0x8831_26e9,
    0xc624_dd2f,
    0x0702_c49c,
    0x9e35_3f7d,
    0x6fdf_3b64,
];

impl Default for AudioPrng {
    fn default() -> Self {
        Self { s: AUDIO_PRNG_INIT }
    }
}

impl AudioPrng {
    pub fn next(&mut self) -> u32 {
        let [s0, s1, s2, s3, s4, s5] = self.s;
        let a = s4.wrapping_add(s5);
        let c = (a < s5 || a < s4) as u32;
        let b = a.wrapping_add(c).wrapping_add(s3);
        let c = (b < s3) as u32;
        let d = b.wrapping_add(c).wrapping_add(s2);
        let c = (d < s2) as u32;
        let e = d.wrapping_add(c).wrapping_add(s1);
        let c = (e < s1) as u32;
        let mut top = s0.wrapping_add(e).wrapping_add(c);
        let mut n = [top, e, d, b, a, s5.wrapping_add(1)];
        // Carry of the increment into the words above, as far as they wrap to 0.
        if n[5] == 0 {
            n[4] = n[4].wrapping_add(1);
            if n[4] == 0 {
                n[3] = n[3].wrapping_add(1);
                if n[3] == 0 {
                    n[2] = n[2].wrapping_add(1);
                    if n[2] == 0 {
                        n[1] = n[1].wrapping_add(1);
                        if n[1] == 0 {
                            top = top.wrapping_add(1);
                            n[0] = top;
                        }
                    }
                }
            }
        }
        self.s = n;
        n[0]
    }

    /// `audio_group_jitter` 0x5990c0: `((prng & 0x7fff) − 0x4000) · range >> 14`, range clamped
    /// to 0..0x10000 (the PRNG advances even for range 0).
    pub fn jitter(&mut self, range: i32) -> i32 {
        let range = range.clamp(0, 0x10000);
        (((self.next() & 0x7fff) as i32 - 0x4000).wrapping_mul(range)) >> 14
    }
}

/// Play params (`Audio_InitPlayParams` 0x561960 layout, the fields the set-up reads).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayParams {
    /// +5 note (default 60), +6 velocity (127), +7 pan (0x40), +8 volume (127), +9 controller
    /// (0x40), +10 send (127), +0xb explicit pan flag (0).
    pub note: i8,
    pub velocity: i8,
    pub pan: i8,
    pub volume: i8,
    pub control: i8,
    pub send: i8,
    pub explicit_pan: bool,
    /// +0xc pitch (4.12), +0xe (→ voice +0x4c), +0x18 / +0x1a explicit pan words.
    pub pitch: u16,
    pub w0e: u16,
    pub pan18: i16,
    pub aux1a: i16,
}

impl Default for PlayParams {
    fn default() -> Self {
        Self {
            note: 60,
            velocity: 127,
            pan: 0x40,
            volume: 127,
            control: 0x40,
            send: 127,
            explicit_pan: false,
            pitch: 0x1000,
            w0e: 0x1000,
            pan18: 0,
            aux1a: 0,
        }
    }
}

/// The voice record fields `0x590420` sets (offsets in the 0x70-byte voice record).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VoiceSetup {
    /// +0x68 base cents: `(note − root)·100 + fine + group jitter + detune jitter` (i16).
    pub cents: i16,
    /// +0x66 controller range `bend·100`; +0x6a multiplier and +0x6e output rate (0x589f40).
    pub range: i16,
    pub mul: u16,
    pub rate: u16,
    /// +0x6c pitch.
    pub pitch: u16,
    /// +0x3c level `clamp(level + jitter)·velocity/127`, +0x3d gain byte (0x589df0).
    pub level: i8,
    pub gain: u8,
    /// +0x3e patch pan (offset + jitter, 0..127), +0x3f controller, +0x43 spread.
    pub pan: i8,
    pub control: i8,
    pub spread: i8,
    /// +0x2c volume << 16, +0x34 envelope level << 16, +0x38 ticks of the first segment
    /// (negative → 0x7fffffff), +0x30 step per tick `(target<<16 − start<<16) / ticks`.
    pub volume: i32,
    pub env: i32,
    pub env_ticks: i32,
    pub env_step: i32,
    /// +0x4a / +0x4b random table indices.
    pub idx4a: u8,
    pub idx4b: u8,
    /// +0x14 pan word `(pan − 0x40)·256` (or the explicit +0x18), +0x16 (or +0x1a).
    pub pan_word: i16,
    pub pan_aux: i16,
    /// +0x44 send (tag 0x13), +0x45 params send.
    pub send: i8,
    pub send2: i8,
    /// +0x40 tag 9, +0x42 tag 8, +0x48 tag 0x1e, +0x49 tag 0x21, +0x4c params +0xe, +0x64 tag 0x22,
    /// +0x1f params pan.
    pub b40: u8,
    pub b42: u8,
    pub b48: u8,
    pub b49: u8,
    pub w4c: u16,
    pub w64: i16,
    pub desc_pan: i8,
}

fn read_i32(d: &[u8], at: usize) -> i32 {
    d.get(at..at + 4)
        .map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap()))
}

/// `Audio_StartLayerVoice` 0x590420 for one record (one voice; the sample candidate loop and the
/// backend hand-off are not modelled). `group` is the group jitter of 0x5907b0, `d` the bank bytes
/// the record's pointers refer to.
pub fn start_layer_voice(
    d: &[u8],
    rec: &PatchRecord,
    params: &PlayParams,
    group: i32,
    prng: &mut AudioPrng,
) -> VoiceSetup {
    let mut patch_pan = rec.pan as i32;
    if rec.pan_jitter != 0 {
        patch_pan += prng.jitter(rec.pan_jitter as i32);
    }
    let patch_pan = patch_pan.clamp(0, 0x7f);

    let mut cents = ((params.note as i32 - rec.root as i32) * 100 + rec.fine as i32) as i16;
    if group != 0 {
        cents = cents.wrapping_add(group as i16);
    }
    if rec.detune_jitter != 0 {
        cents = cents.wrapping_add(prng.jitter(rec.detune_jitter as i32) as i16);
    }

    let spread = rec.spread;
    let mut desc = params.pan as i32;
    if spread != 1 {
        desc = (desc - 0x40) * spread as i32 + 0x40;
    }
    let desc = (desc - 0x40 + patch_pan).clamp(0, 0x7f);

    let mut level = rec.level as i32;
    if rec.level_jitter != 0 {
        level += prng.jitter(rec.level_jitter as i32);
    }
    let level = level.clamp(0, 0x7f);
    let voice_level = ((level * params.velocity as i32) / 0x7f) as i8;

    let range = (rec.bend as i32 * 100) as i16;
    let env_start = rec.env_start as i32;
    let (env_ticks, env_target) = match rec.envelope_at {
        Some(at) => (read_i32(d, at), read_i32(d, at + 4)),
        None => (0x7fff_ffff, 127),
    };
    let env_ticks = if env_ticks < 0 { 0x7fff_ffff } else { env_ticks };
    let env_step = env_target
        .wrapping_mul(0x10000)
        .wrapping_add(env_start.wrapping_mul(-0x10000))
        .checked_div(env_ticks)
        .unwrap_or(0);

    let idx4a = if rec.rand_mod != 0 {
        (prng.next() % (rec.rand_mod as i32 as u32)) as u8
    } else {
        0
    };
    let idx4b = if rec.tag23 != 0 && rec.tag21 != 0 {
        (prng.next() % rec.tag21 as u32) as u8
    } else {
        0
    };

    let total = voice_pitch_cents(cents, params.control, range);
    let mul = nfs_formats::cents_to_rate(total) as u16;
    let rate = voice_rate(params.pitch, total);

    let env = env_start << 16;
    let volume = (params.volume as i32) << 16;
    let lookup: Option<&[u8; 256]> = rec
        .lookup_at
        .and_then(|at| at.checked_sub(128))
        .and_then(|s| d.get(s..s + 256))
        .map(|b| b.try_into().unwrap());
    let envelope_table: Option<Vec<i8>> = rec
        .env_table_at
        .and_then(|at| d.get(at..at + 256).or_else(|| d.get(at..)))
        .map(|b| b.iter().map(|&x| x as i8).collect());
    let gain = voice_gain_byte(
        env >> 16,
        volume >> 16,
        voice_level,
        MASTER_VOLUME,
        GainTables {
            envelope: envelope_table.as_deref().map(|t| (t, idx4a)),
            lookup,
        },
    );

    let (pan_word, pan_aux) = if params.explicit_pan {
        (params.pan18, params.aux1a)
    } else {
        (((desc as i16) - 0x40).wrapping_mul(0x100), 0)
    };

    VoiceSetup {
        cents,
        range,
        mul,
        rate,
        pitch: params.pitch,
        level: voice_level,
        gain,
        pan: patch_pan as i8,
        control: params.control,
        spread,
        volume,
        env,
        env_ticks,
        env_step,
        idx4a,
        idx4b,
        pan_word,
        pan_aux,
        send: rec.send,
        send2: params.send,
        b40: rec.tag9,
        b42: rec.tag8,
        b48: rec.tag1e,
        b49: rec.tag21,
        w4c: params.w0e,
        w64: rec.tag22,
        desc_pan: params.pan,
    }
}

/// `Audio_PlayPatchLayers` 0x5907b0: the group jitter from the first record's tag 0x24 (drawn
/// once, before the selection), then one voice for every record whose velocity (tags 1, 2) and
/// note (tags 3, 4) ranges hold the params.
pub fn play_patch(
    d: &[u8],
    records: &[PatchRecord],
    params: &PlayParams,
    prng: &mut AudioPrng,
) -> Vec<VoiceSetup> {
    let mut group = 0;
    let mut out = Vec::new();
    for (i, rec) in records.iter().enumerate() {
        if i == 0 && rec.group_jitter != 0 {
            group = prng.jitter(rec.group_jitter as i32);
        }
        let (v, n) = (params.velocity, params.note);
        if rec.velocity_lo <= v && v <= rec.velocity_hi && rec.note_lo <= n && n <= rec.note_hi {
            out.push(start_layer_voice(d, rec, params, group, prng));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_stays_in_range() {
        let mut p = AudioPrng::default();
        for _ in 0..1000 {
            let j = p.jitter(250);
            assert!((-250..250).contains(&j), "{j}");
        }
        // Range 0 still advances the state.
        let before = p;
        assert_eq!(p.jitter(0), 0);
        assert_ne!(p, before);
    }
}

/// Copies what the records point to (envelope pair, gain tables, controller tables) out of the
/// bank into a small blob and rewrites the offsets, so a decoded slot can keep its records
/// without the whole bank. Same set-up results as on the bank bytes.
pub fn compact_records(d: &[u8], records: &[PatchRecord]) -> (Vec<u8>, Vec<PatchRecord>) {
    let mut blob = Vec::new();
    let mut copy = |at: Option<usize>, before: usize, after: usize| -> Option<usize> {
        let at = at?;
        let start = at.checked_sub(before)?;
        let bytes = d.get(start..(at + after).min(d.len()))?;
        let new = blob.len() + before;
        blob.extend_from_slice(bytes);
        Some(new)
    };
    let out = records
        .iter()
        .map(|r| PatchRecord {
            envelope_at: r.envelope_at.and_then(|a| copy(Some(a), 0, 8)),
            lookup_at: r.lookup_at.and_then(|a| copy(Some(a), 128, 128)),
            env_table_at: r.env_table_at.and_then(|a| copy(Some(a), 0, 256)),
            control_table_at: r.control_table_at.and_then(|a| copy(Some(a), 128, 128)),
            mod_table_at: r.mod_table_at.and_then(|a| copy(Some(a), 0, 256)),
            ..*r
        })
        .collect();
    (blob, out)
}
