# Run2251: startup layer 0040efa0

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 127-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 18/18 material mutations detected.

One 127-byte body at `0040efa0..0040f01e` (automatic-index `body_bytes=127`, checked against the SHA-checked file-backed PE bytes; body hash `3ea593ce92dc31816f6e9c1d91d80f8a36eb8ac4f1ec26132d0ae661b1bc5b38`, 53 instructions, two `ret 4` exits at `0040eff2`/`0040f01c`), the build-2250 unresolved target `?sink_0040efa0@porsche@@YIPAXPAX0I@Z` (`void* __fastcall porsche::sink_0040efa0(void*, void*, unsigned int)`), exposed by Run2230 (`0047a8c0`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and the sole callee relocation. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 53 instructions, the body hash, all six call relocations (displacement offsets 44/52/70/90/99/113 = opcode offsets `0x2b`/`0x33`/`0x45`/`0x59`/`0x62`/`0x70`, all to `0059f050`), no data operands and both exits.

## Recovered behavior

`void* __fastcall sink_0040efa0(void* self, void* unused_edx, std::uint32_t flags)`: ECX=self, EDX ignored, one 4-byte stack event (flags; only low byte BL is tested), `ret 4` cleans it, EAX returns a pointer. No memory writes, no global data cells, no x87.

- If `(flags & 2)` nonzero: read signed count `[self-4]`; base `ebp = self-4`; compute element region base `self + count*20`. If signed `(count-1) < 0` skip the release loop; otherwise iterate exactly `count` records from high to low, each time calling `application_release_0059f050` on two dword fields (`[esi-0x10]` before the `-0x14` step and `[esi]` afterwards). Then if `(flags & 1)` release `ebp` (`self-4`). Return `ebp`.
- Otherwise (`(flags & 2) == 0`): release `[self+8]`, release `[self+4]`, then if `(flags & 1)` release `self`. Return `self`.

This is the destructive scalar/array release helper that Run2230 described from its caller; the fixture parses the exact pointer arguments and call order.

## State ownership

Owner declarations are in [startup_layer_0040efa0_2251_owner.hpp](startup_layer_0040efa0_2251_owner.hpp).

Reused canonical declaration/provider:
- `0059f050 application_release_0059f050` (`std::uint32_t __cdecl(void*)`, exact symbol `?application_release_0059f050@porsche@@YAIPAX@Z`): `porsche/application_alloc.hpp`, admitted in `iterations/v2/001-original-recovery/source/recovered/Porsche.exe/application_alloc.cpp`.

New data owners: **none**. Exposed unowned direct callees: **none** (`0059f050` is owned; all six calls target it). Target owner conflicts: `0040efa0` is indexed in `functions.jsonl` but absent from `source/recovered/functions.json` and non-probe `source/runs` definitions; Run2230's owner header already recorded the exact ABI and symbol; unresolved in `build-game-2250.log`. No ABI correction.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-0040efa0-2251/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 18/18 mutations detected** (`flags-test-mask`, `branch2-flip`, `count-dec-inc`, `base-pointer`, `stride-14`, `loop-arg1-offset`, `loop-release1-skip`, `loop-release2-skip`, `loop-bit0-flip`, `loop-final-skip`, `loop-return-pointer`, `no2-first-offset`, `no2-second-offset`, `no2-first-skip`, `no2-second-skip`, `no2-bit0-flip`, `no2-final-skip`, `no2-return-pointer`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios combining flags (bits 0/1 clear/set, high-bit patterns across all 256 low-byte classes of interest) with signed counts `0, 1..5, -1, -2`, varied `self` offsets, arena patterns, entry EAX/EDX and stub returns. The fixture fills a non-periodic arena, places `self-4` count and record field dwords inside the arena, asserts all six raw call opcodes/targets are `0059f050` before redirecting them to the fixture stub, logs every `(tag, pointer, return)` call word, and resets the arena/log/counters between original and C++ invocations. Each case compares the whole arena, stub counter, ordered log with pointer arguments, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 18/18 clean material mutations; no failed attempts and no controls were dropped.

## Admission

Provides `?sink_0040efa0@porsche@@YIPAXPAX0I@Z`, reuses the owned `0059f050` provider, and adds no data owner. Exposes no new unowned names. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
