# Run2254: startup layer 0044bf40

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 47-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 002: **PASS**, 16/16 material mutations detected. Attempt 001 failed when a skipped call left `push edi` on the stack and faulted with exit 11 at `005ff3b0`; that attempt directory is preserved as evidence.

One 47-byte body at `0044bf40..0044bf6e` (automatic index `body_bytes=47`, checked against the SHA-checked file-backed PE bytes; body hash `4268d96695a9c19b6e8bb3f590f83906fee1ea33a65b3975d15bd98759774aec`, 19 instructions, one `ret 4` exit at `0044bf6e`), the unresolved target `?sink_0044bf40@porsche@@YIPAXPAX0PBX@Z` (`void* __fastcall porsche::sink_0044bf40(void*, void*, const void*)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and its canonical callee `?sink_0059f2f0@porsche@@YIPAXPAX0PBX@Z`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry. [Scope evidence](scope-evidence.json) pins all 19 instructions, the body hash, and the single raw call relocation (opcode offset `0x09` to `0059f2f0`).

## Recovered behavior

`void* __fastcall sink_0044bf40(void* self, void* unused_edx, const void* source)`: ECX=self, EDX ignored, one stack pointer consumed by `RET 4`, EAX returns `self`.

1. Save ESI/EDI; `esi = self`; `edi = source`; `push edi`; call `sink_0059f2f0(self, edx, source)`.
2. Copy `[source+0x10]` to `[self+0x10]`.
3. Zero `[self+0x14]`, `[self+0x1c]`, `[self+0x28]`, `[self+0x2c]`.
4. Copy `[source+0x20]` to `[self+0x20]`.
5. Return `self`.

## State ownership

Owner declarations are in [startup_layer_0044bf40_2254_owner.hpp](startup_layer_0044bf40_2254_owner.hpp).

Reused canonical declaration/provider:
- `0059f2f0 sink_0059f2f0`: `void* __fastcall(void*, void*, const void*)`, proved in Run2255 and consumed by this body.

New data owners: **none**. Exposed unowned direct callees: **none**. Target owner conflicts: none. No ABI correction.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 002 receipt](../../../local/experiments/v2-layer-0044bf40-2254/002/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 16/16 mutations detected** (`call-skip`, `call-arg-self`, `source-arg-self`, `copy10-load-offset`, `copy10-store-offset`, `zero14-skip`, `zero1c-skip`, `zero28-skip`, `zero2c-skip`, `zero-value-nonzero`, `copy20-load-offset`, `copy20-load-zero`, `copy20-store-offset`, `return-source`, `return-zero`, `ret4-to-ret0`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios varying `self`, `source` (including a source equal to `self+0x10`), EDX/EAX scratch, source fields and self fields. The fixture fills a deterministic non-periodic arena, resets it and the ordered stub log between original and C++ invocations, patches the raw call by identity, and compares the whole arena, ordered log, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- Attempt 001 failed: `call-skip` left `push edi` on the stack and faulted with exit 11 at `005ff3b0`. The mutation was changed to `push edi; add esp, 4` and attempt 002 passed with all 16 controls.
- No controls dropped.

## Admission

Provides `?sink_0044bf40@porsche@@YIPAXPAX0PBX@Z`, reuses the Run2255 `sink_0059f2f0` declaration, and adds no data owner. Exposes no new unowned names. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
