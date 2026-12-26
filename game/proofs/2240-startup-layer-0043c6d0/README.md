# Run2240: startup layer 0043c6d0

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 12-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 7/7 material mutations detected.

One 12-byte body at `0043c6d0..0043c6db` (automatic-index `body_bytes=12`, checked against the SHA-checked file-backed PE bytes; body hash `7594422af09aa9c0793319aa7e20c78f018a976421cc8bbcb7e5ecc22d012bf4`, 5 instructions, one plain `ret` at `0043c6db`), the build-2231 unresolved target `?callee_0043c6d0@porsche@@YIPAXPAX0@Z` (`void * __fastcall porsche::callee_0043c6d0(void *, void *)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and no undefined callees or data. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 5 instructions, the body hash, no relocations and the single exit.

## Recovered behavior

`void* __fastcall callee_0043c6d0(void* self, void* unused_edx)`: ECX is a self/context receiver, EDX is ignored, no stack arguments, return value in EAX, plain RET. It tests bit 1 of the byte at `self+4` and loads the dword at `self+0xc`. When the bit is set it returns `self + [self+0xc]`; otherwise it returns `[self+0xc]` unchanged. The body writes no memory, reads only those two fields, and has no absolute data operands, callees or x87.

## State ownership

Owner declarations are in [startup_layer_0043c6d0_2240_owner.hpp](startup_layer_0043c6d0_2240_owner.hpp). No canonical `porsche/` declaration exists for `0043c6d0`; the exact build symbol (`void*` fastcall) is used, matching Run2225 callers (35 indexed callers including `0043c4be`, `0043c523`, `0043d897`, `0043e48b`, `0043e4cc`). No target owner conflict. No callees or data cells are exposed; the self fields are caller-owned arena transport. No unowned data cells or owner conflicts.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-0043c6d0-2240/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 7/7 mutations detected** (`mask-bit`, `test-offset`, `load-offset`, `branch-flip`, `add-operand`, `add-missing`, `ret-cleanup`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic 0x4000-byte arena fills, flag bytes covering bit-1 set/clear and all adjacent bits, and dword values including `0`, `1`, `0xffffffff`, `0x80000000`, `0x7fffffff` and mixed patterns. Each case resets the arena and compares the whole arena, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 7/7 clean material mutations; no controls were dropped.

## Admission

This packet provides `?callee_0043c6d0@porsche@@YIPAXPAX0@Z` and exposes no unowned callees or data cells. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
