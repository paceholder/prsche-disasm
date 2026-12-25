//! Front-end sound effects of `fesfx.bnk`: the bank slot is the sound id the front end passes to
//! `FE_PlaySound` (`0x4aadb0`, bank handle `DAT_00656510`, patch id = id). Used for the revving
//! engine sounds when RACE is clicked (`FE_LaunchRace` `0x4d5730`: id `0x14 + rand % 5`).
//! Read from the decompile and the bank, not recorded (`docs/re/frontend.md`).
use nfs_formats::parse_bnk;

use crate::engine_audio::{decode_slot, SlotPcm};

/// Sound ids `0x14..=0x18` played by `FE_LaunchRace` `[VA 0x4d5730]`.
pub const LAUNCH_SLOTS: [u8; 5] = [0x14, 0x15, 0x16, 0x17, 0x18];

/// Sound id for the random number `rand` of the launch sound `[VA 0x4d5730]`.
pub fn launch_slot(rand: u32) -> u8 {
    0x14 + (rand % 5) as u8
}

/// Decodes the launch slots of `fesfx.bnk`.
pub fn load_launch_slots(bank: &[u8]) -> Result<Vec<SlotPcm>, String> {
    let parsed = parse_bnk(bank).map_err(|e| format!("fesfx.bnk: {e}"))?;
    let mut slots = Vec::new();
    for id in LAUNCH_SLOTS {
        if let Some(slot) = decode_slot(bank, &parsed, id)? {
            slots.push(slot);
        }
    }
    Ok(slots)
}

/// Decodes every non-empty slot of `fesfx.bnk` (the career front end plays ids 0, 1, 4, 5, 10, 11 of
/// `docs/re/career-sounds.md`; the bank slot is the sound id). Read from the decompile, not recorded (A322).
pub fn load_all_slots(bank: &[u8]) -> Result<Vec<SlotPcm>, String> {
    let parsed = parse_bnk(bank).map_err(|e| format!("fesfx.bnk: {e}"))?;
    let mut slots = Vec::new();
    for id in 0..parsed.slots.len().min(256) {
        if let Some(slot) = decode_slot(bank, &parsed, id as u8)? {
            slots.push(slot);
        }
    }
    Ok(slots)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With `NFS_GAME_DIR` set, every non-empty slot decodes and the career ids are present.
    #[test]
    fn real_bank_decodes_all_slots() {
        let Ok(dir) = std::env::var("NFS_GAME_DIR") else { return };
        let bank = std::fs::read(format!("{dir}/GameData/Sounds/fesfx.bnk")).unwrap();
        let slots = load_all_slots(&bank).unwrap();
        for id in [0u8, 1, 4, 5, 10, 11] {
            assert!(slots.iter().any(|s| s.id == id && !s.channels[0].is_empty()), "slot {id}");
        }
    }

    #[test]
    fn all_slots_rejects_non_bank() {
        assert!(load_all_slots(b"not a bank").is_err());
    }

    #[test]
    fn launch_slot_covers_five_ids() {
        let ids: Vec<u8> = (0..5).map(launch_slot).collect();
        assert_eq!(ids, LAUNCH_SLOTS);
        assert_eq!(launch_slot(7), 0x16);
    }

    /// With `NFS_GAME_DIR` set, all five launch slots of the real bank decode to audible PCM.
    #[test]
    fn real_bank_decodes_launch_slots() {
        let Ok(dir) = std::env::var("NFS_GAME_DIR") else { return };
        let bank = std::fs::read(format!("{dir}/GameData/Sounds/fesfx.bnk")).unwrap();
        let slots = load_launch_slots(&bank).unwrap();
        assert_eq!(slots.len(), 5);
        for s in &slots {
            assert!(s.channels[0].len() > 1000, "slot {}", s.id);
        }
    }
}
