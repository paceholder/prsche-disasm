# Run2245: startup layer 00483320

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 53-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 17/17 material mutations detected.

One 53-byte body at `00483320..00483354` (automatic-index `body_bytes=53`, checked against the SHA-checked file-backed PE bytes; body hash `6a1aad31e00f9619491f7c4d23a8c6b69239d0fff5e72b72166cdad5eee9d273`, 16 instructions, one plain `ret` at `00483354`), the build-2231 unresolved target `?callee_00483320@porsche@@YIPAXPAX0@Z` (`void * __fastcall porsche::callee_00483320(void *, void *)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and UNDEF reference to `?session_player_fallback_vector_005bb2b0@porsche@@3QBMB`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 16 instructions, the body hash, 3 data relocations (`005bb2b0`, `005bb2b4`, `005bb2b8`) and the single exit.

## Recovered behavior

`void* __fastcall callee_00483320(void* self, void* unused_edx)`: ECX is the receiver `self`, EDX ignored, no stack arguments, plain RET, returns EAX=`self`. It zeroes dwords at `self+0xc`, `self+0x10`, `self+0x14`, `self+0x20`, `self+0x24` and byte at `self+0x1c`, then copies the three dwords of the canonical fallback vector `session_player_fallback_vector_005bb2b0[0..2]` from `005bb2b0/4/8` into `self+0x58`, `self+0x5c`, `self+0x60`. It writes only those receiver fields, reads the canonical vector, and has no callees and no x87. The sole indexed caller `004772f0` allocates `0x70` bytes, sets ECX to the allocation and calls with no stack args.

## State ownership

Owner declarations are in [startup_layer_00483320_2245_owner.hpp](startup_layer_00483320_2245_owner.hpp). No canonical `porsche/` declaration exists for `00483320`; the exact build symbol (`void*` fastcall) is used, matching the frontier reference. Reused canonical data owner: `005bb2b0` `session_player_fallback_vector_005bb2b0` (`const float[3]`, zeros, Run1015 definition, symbol `?session_player_fallback_vector_005bb2b0@porsche@@3QBMB`). Exposed unowned direct callees: **none**. Exposed unowned data cells: **none**. No owner conflicts; `self` is caller-owned arena transport.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-00483320-2245/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 17/17 mutations detected** (`self-pointer-offset`, `clear-value-nonzero`, `clear-offset-0c`, `clear-offset-10`, `clear-offset-14`, `clear-offset-1c`, `clear-size-1c`, `clear-offset-20`, `clear-value-24`, `first-load-offset`, `first-store-offset`, `store-base-offset`, `second-load-offset`, `second-store-offset`, `third-load-offset`, `third-store-offset`, `ret-cleanup`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic 0x4000-byte arena fills, varied `self` offsets, and distinct proof-only values for the three canonical vector dwords. The fixture patches all three data sites by raw identity and compares the whole arena, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 17/17 clean material mutations; no controls were dropped.

## Admission

This packet provides `?callee_00483320@porsche@@YIPAXPAX0@Z` and reuses admitted data owner `session_player_fallback_vector_005bb2b0`; no unowned callees or data cells are exposed. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
