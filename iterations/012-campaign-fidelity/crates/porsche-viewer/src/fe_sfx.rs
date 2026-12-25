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

#[cfg(test)]
mod tests {
    use super::*;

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
