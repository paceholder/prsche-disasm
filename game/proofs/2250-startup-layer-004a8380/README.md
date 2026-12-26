# Run2250: startup layer 004a8380

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 92-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 002: **PASS**, 13/13 material mutations detected.

One 92-byte body at `004a8380..004a83db` (automatic-index `body_bytes=92`, checked against the SHA-checked file-backed PE bytes; body hash `9cd2ff25ae4b0f016ce8f5358a0191e80b242d21125b9d81b7f7444c455099d3`, 29 instructions, two plain `ret` exits at `004a83a4`/`004a83db`), the build-2249 unresolved target `?callee_004a8380@porsche@@YAXXZ` (`void __cdecl porsche::callee_004a8380(void)`), exposed by Run2235 (`004a8120`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and the callee/data relocations. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 29 instructions, the body hash, all nine relocations (data `+0x01`/`+0x0c`/`+0x18`/`+0x26`/`+0x31`/`+0x37`/`+0x53`; calls at opcode `+0x1c` to `004a8570` and `+0x49` to `004a98e0`) and both exits.

## Recovered behavior

`void __cdecl callee_004a8380(void)`: no stack arguments, plain `ret`, no return value, no x87. The body is a two-branch signed-state dispatcher:

- Branch 1: load EAX = `sim_audio_word_00656494`; if signed EAX > 0, copy ECX = EAX, load EAX = `sim_audio_word_00656834`, push `(0, EAX, 0)`, decrement ECX, store `sim_audio_word_00656494 = ECX`, call `application_sim_boundary_004a8570(0, cell34, 0)`, clean `0x0c` bytes and return.
- Branch 2: signed `sim_audio_word_00656494 <= 0`: load EAX = `sim_audio_word_00656834`; if signed EAX <= -1, return immediately. Otherwise (signed EAX > -1) load ECX = `sim_audio_word_00656498`, EDX = `application_audio_records_006564a0[5].raw_00` (`006564f0`), push `(0x7f, 0x10000, 0x40, 0x7f, ECX, EAX, EDX)`, call `sink_004a98e0(edx, eax, ecx, 0x7f, 0x40, 0x10000, 0x7f)` (first argument pushed last), clean `0x1c` bytes, store `sim_audio_word_00656834 = -1`, and return.

## State ownership

Owner declarations are in [startup_layer_004a8380_2250_owner.hpp](startup_layer_004a8380_2250_owner.hpp).

Reused canonical declarations/providers:
- `004a8570 application_sim_boundary_004a8570` (Run691/Run790, `std::int32_t __cdecl(std::int32_t, std::int32_t, std::int32_t)`): 239-byte provider admitted in `iterations/v2/001-original-recovery/runs/790-sim-audio-queue-and-record-evict`.
- `00656494 sim_audio_word_00656494` (`std::uint32_t`) and `00656498 sim_audio_word_00656498` (`std::uint32_t`) and `00656834 sim_audio_word_00656834` (`std::int32_t`): canonical Run981 sim boundary state in `iterations/v2/001-original-recovery/runs/981-sim-boundaries-frontier/sim_boundaries_frontier_981.cpp`.
- `006564f0` = `application_audio_records_006564a0[5].raw_00` (`std::uint32_t`): canonical record array in `iterations/v2/001-original-recovery/source/include/porsche/application_services.hpp` and its provider. No separate storage created.

Already-exposed unowned direct callee (no new name):
- `004a98e0 sink_004a98e0`: seven-dword cdecl `unsigned int __cdecl(unsigned int x7)`, 808-byte indexed body `004a98e0..004a9c07`; already declared with the same seven-argument ABI in Run1940 `startup_layer_004aae50_1940_owner.hpp` and already unresolved in `build-game-2249.log`. Its reference count increases by one on admission; the name itself remains in the frontier.

New data owners: **none**. Target owner conflicts: `004a8380` is indexed in `functions.jsonl` but absent from `source/recovered/functions.json` and non-probe `source/runs` definitions; exposed by Run2235 and unresolved in `build-game-2249.log`. No ABI correction.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 002 receipt](../../../local/experiments/v2-layer-004a8380-2250/002/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 13/13 mutations detected** (`count-load-cell`, `count-branch`, `dec-to-inc`, `count-store`, `first-push-zero`, `call8570-skip`, `mode-cmp`, `mode-branch-flip`, `cell98-load`, `record-offset`, `push-volume`, `call98e0-skip`, `reset-store`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios covering positive/zero/negative/overflowing `00656494` counts, modes below/at/above `-1` including `0x7fffffff` and `-2147483648`, distinct `00656498` and record[5] patterns, and varied entry ECX/EDX/EAX scratch and stub return values. The fixture initializes the canonical runtime cells/record array, stubs both callees with ordered argument/state logs, asserts all seven raw absolute operands and both raw call identities before patching, and resets state between original and C++ invocations. Each case compares all three cells, the whole eight-record array, stub counters, ordered log with arguments, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 (failed compile, preserved):** fixture line declared `ApplicationAudioRecord006564a0` without the `porsche::` qualification; dependency probe failed `C2065`/`C2146`. Fixed by qualifying the type; no source, config or control change.
- **Attempt 002 passed** with 13/13 clean material mutations; no controls were dropped.

## Admission

Provides `?callee_004a8380@porsche@@YAXXZ`, reuses owned Run981 cells, the canonical application audio record array and the Run790 `004a8570` provider, and adds no data owner. Exposes no new unowned callee (`004a98e0` was already frontier-listed and merely gains a reference). No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
