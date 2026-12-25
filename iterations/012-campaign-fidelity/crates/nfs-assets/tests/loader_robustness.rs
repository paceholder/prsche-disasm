//! A different game version's data must not abort the wasm module: truncated, garbled or missing
//! car and track files return `Err(String)` (shown in the status line) instead of panicking.
//! Pure error-path checks; no game behaviour. The game-data cases skip without `local/game`.
use nfs_assets::{load_car_style, track_loader, AssetFiles};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

fn game(sub: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../local/game/GameData").join(sub)
}

fn read_dir_files(dir: &PathBuf, keep: impl Fn(&str) -> bool) -> Option<AssetFiles> {
    let mut files = AssetFiles::new();
    for entry in std::fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        let name = path.file_name()?.to_string_lossy().to_string();
        if path.is_file() && keep(&name.to_lowercase()) {
            files.insert(name, std::fs::read(path).ok()?);
        }
    }
    Some(files)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Runs `run` on mutated copies of every file; returns the panic messages seen.
fn fuzz(files: &AssetFiles, rounds: usize, run: &dyn Fn(&AssetFiles) -> Result<(), String>) -> Vec<String> {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut panics = Vec::new();
    let names: Vec<String> = files.keys().cloned().collect();
    let only = std::env::var("FUZZ_ONLY").ok();
    for name in &names {
        if only.as_deref().is_some_and(|o| !name.to_lowercase().contains(o)) {
            continue;
        }
        let original = &files[name];
        for round in 0..rounds {
            let mut data = original.clone();
            match round % 4 {
                0 => data.truncate(rng.below(data.len() + 1)),
                1 => data.truncate(rng.below(256.min(data.len()) + 1)),
                _ => {
                    let flips = 1 + rng.below(8);
                    for _ in 0..flips {
                        if data.is_empty() {
                            break;
                        }
                        // Half of the flips go to the first 4 KiB, where tables and directories live.
                        let limit = if rng.below(2) == 0 { data.len().min(4096) } else { data.len() };
                        let at = rng.below(limit);
                        data[at] = rng.next() as u8;
                    }
                }
            }
            let mut mutated = files.clone();
            mutated.insert(name.clone(), data);
            if let Err(payload) = catch_unwind(AssertUnwindSafe(|| {
                let _ = run(&mutated);
            })) {
                let msg = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                panics.push(format!("{name} round {round}: {msg}"));
            }
        }
    }
    panics
}

/// Car and track under test; `FUZZ_CAR` / `FUZZ_TRACK` select others for a wider local run.
fn car() -> String {
    std::env::var("FUZZ_CAR").unwrap_or_else(|_| "356a".into())
}
fn track() -> String {
    std::env::var("FUZZ_TRACK").unwrap_or_else(|_| "skidpad".into())
}
fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn rounds() -> usize {
    std::env::var("FUZZ_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(12)
}

fn report(what: &str, panics: Vec<String>) {
    eprintln!("{what}: {} panics", panics.len());
    assert!(panics.is_empty(), "{what}: {} panics, e.g.\n{}", panics.len(), panics.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn empty_and_garbage_inputs_are_errors() {
    let mut files = AssetFiles::new();
    assert!(load_car_style(&files, "356a", 0).is_err());
    assert!(track_loader::load(&files, "alps").is_err());
    for garbage in [vec![], vec![0u8; 3], vec![0xff; 64], (0..=255u8).cycle().take(5000).collect()] {
        files.insert("356a.crp".into(), garbage.clone());
        files.insert("356a.tpg".into(), garbage.clone());
        files.insert("alps.crp".into(), garbage.clone());
        files.insert("alps.fsh".into(), garbage);
        assert!(catch_unwind(AssertUnwindSafe(|| load_car_style(&files, "356a", 0))).unwrap().is_err());
        assert!(catch_unwind(AssertUnwindSafe(|| track_loader::load(&files, "alps"))).unwrap().is_err());
    }
}

#[test]
fn local_car_files_truncated_or_garbled_never_panic() {
    let Some(files) = read_dir_files(&game("CarModel"), |n| {
        n.starts_with(&car().to_lowercase()) || n == "intglass.fsh" || n == "shadow.fsh" || n == "cabrio.fsh"
    }) else {
        return;
    };
    if files.is_empty() {
        return;
    }
    eprintln!("car files: {:?}", files.keys().collect::<Vec<_>>());
    report("car", fuzz(&files, rounds(), &|f| load_car_style(f, &car(), 0).map(|_| ())));
}

#[test]
fn local_track_files_truncated_or_garbled_never_panic() {
    let dir = game("Track");
    let Some(mut files) = read_dir_files(&dir, |n| n.starts_with(&track().to_lowercase()) || n == "animdefs.txt") else {
        return;
    };
    if files.is_empty() {
        return;
    }
    if let Ok(sky) = std::fs::read(dir.join(format!("Sky/{}.bin", capitalise(&track())))) {
        files.insert(format!("GameData/Track/Sky/{}.bin", capitalise(&track())), sky);
    }
    eprintln!("track files: {}", files.len());
    report("track", fuzz(&files, rounds(), &|f| track_loader::load(f, &track()).map(|_| ())));
}
