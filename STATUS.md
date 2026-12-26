# Recovery status

Updated 2026-12-27. The canonical flat working project is **[game/](game/README.md)** (`game/CMakeLists.txt`, `game/manifest.json`, `game/dinput.def`, `game/src/`, `game/proofs/`), built incrementally in `local/builds/v2/game`; no new per-run/consolidation CMake chains are created. Its current shared build measures **105 unresolved names / 120 references**, 0 compile errors, 0 LNK4006 / 0 LNK2005, no executable yet. Runs2228-2231 are integrated (`0041a510`/`00430ed0` with duplicate `sink_`/`callee_` aliases, `0047a8c0`, `00487e80`) with supporting cells (`vtable_005b28bc`, `vtable_005b3184`, `map_object_0060cb68`, `map_generation_0060cb6c`, `map_source_text_0065b310`): 6 closed, 7 exposed (`0040efa0`, `0041ae20`, `00485100`, `004e19c0`, `0050df80`, `005367d0`, `0059da80`). Runs2240-2247 are integrated (`0043c6d0`, `005ac409`, `005ac154`, `0043c720`, `0045a910`, `00483320`, `00466220`, `0047ed90`) with data cell `time_init_guard_006aff90`: 8 closed, 2 exposed (`005ac182`, `005ac42a`). Run2248 is integrated (`00443730`): 1 closed, 0 exposed. Run2249 is integrated (`004275a0`) with data cell `data_0060ca3c`: 1 closed, 0 exposed. Runs2250-2251 proof workers remain pending; background subagents are blocked by the provider usage limit.

## Original binary analysis

- **Corpus, 25 modules.** The automatic export produced pseudo-C for 36,583 of 36,587 indexed functions. Four exports failed. The listing leaves 3,199,385 executable-section bytes unclassified; those ranges can contain code, data or padding. [Corpus](research/v2/README.md)
- **Porsche.exe.** All 5,772 indexed functions have a pseudo-C export. There are 139,408 unclassified executable-section bytes. The registry and per-run proofs track recovered source ownership; the active [iteration plan](iterations/v2/001-original-recovery/PLAN.md) records the current frontier, proof receipts, ABI alignments and next steps.

## Recovered game

Run2036 -> Run2022 progression reduced the measured linker frontier from 304 to 168 names (Run2022 added 89 same-VA `/alternatename` directives and data/descriptor definitions; Run2035b consolidated 48 body packets; Run2036 closed 40 more names). Linker-visible duplicate owners remain 0/0; five source-level storage-split clusters remain documented. Platform replacements (D3D8 -> DXVK/d8vk, audio -> OpenAL/FAudio, input -> SDL, Bink -> FFmpeg) are approved for reached open platform subsystems instead of manual recompilation. Host-ineligible bodies: 3DNow! `0059cd70`/`0059d040` deferred, mid-function labels `005a107d`/`005a2a2d`.

The [active plan](iterations/v2/001-original-recovery/PLAN.md) owns the next tasks and command history. No executable, startup, renderer or gameplay acceptance is claimed yet.
