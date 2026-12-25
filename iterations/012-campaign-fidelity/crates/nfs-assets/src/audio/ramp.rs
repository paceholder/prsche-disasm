//! Ramp law of the EA audio library: `Audio_FadeVoice` 0x565dd0 and `Audio_FadeStream`
//! 0x566ae0. Recorded bit-exact against the original x86 by `scripts/research/replay-voice-ramp.py`
//! (`tests/fixtures/voice-ramp.tsv`). The per-tick applier that moves a voice's volume +0x2c by
//! the step towards the target is **not** recovered; neither is its tick rate (A50, A110).

/// Target and per-tick step a ramp stores in a voice record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceRamp {
    /// Voice +0x28: `target << 16`.
    pub target: i32,
    /// Voice +0x24: `(target << 16 − volume) / max(ticks, 1)`, C division (truncating).
    pub step: i32,
}

/// `Audio_FadeVoice` 0x565dd0 for one voice of the handle's group: `volume` is the voice's
/// +0x2c (16.16), `ticks` the requested ticks (raised to 1), `target` 0..127 or −1 (stop).
pub fn voice_ramp(volume: i32, target: i32, ticks: i32) -> VoiceRamp {
    let ticks = ticks.max(1);
    let target = target.wrapping_mul(0x10000);
    VoiceRamp {
        target,
        step: target.wrapping_sub(volume) / ticks,
    }
}

/// Ticks of a stream fade (`Audio_FadeStream` 0x566ae0): `ms / 10` (truncating), before
/// 0x565dd0 raises it to at least 1. A 5 ms ramp is therefore a one-tick jump.
pub fn stream_ramp_ticks(ms: i32) -> i32 {
    ms / 10
}

/// Ticks a fade of `ms` really takes: `max(ms / 10, 1)`.
pub fn stream_ramp_effective_ticks(ms: i32) -> i32 {
    stream_ramp_ticks(ms).max(1)
}

/// Target of a stop (`0x565dd0(handle, ticks, −1)`): the volume goes below 0.
pub const STOP_TARGET: i32 = -1;
