# Run2256: startup layer 0059f3a0

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 122-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 002: **PASS**, 33/33 material mutations detected. Attempt 001 failed because its fixture captured caller argument-stack words through the wrong addressing mode (`g_arg_esp + offset` instead of `[g_arg_esp] + offset`), making `spill-slot-offset` exit 0; that attempt directory is preserved as evidence.

One 122-byte body at `0059f3a0..0059f419` (automatic index `body_bytes=122`, checked against the SHA-checked file-backed PE bytes; body hash `d329a15375045e56c2a0fc82d9c1fb82ad2552f77cc6ff6808408baf18a1f225`, 41 instructions, one `ret 0x14` exit at `0059f419`), the unresolved target `?sink_0059f3a0@porsche@@YIPAXPAX0IIIII@Z` (`void* __fastcall porsche::sink_0059f3a0(void*, void*, std::uint32_t, std::uint32_t, std::uint32_t, std::uint32_t, std::uint32_t)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and its canonical callees `?application_context_member_block_0059ecb0@porsche@@YAPAXIII@Z` and `?heap_copy_dispatch_005323e0@porsche@@YAXPAXPBXI@Z`, plus canonical data cells `?data_006afbe0@porsche@@3IA` and `?data_005e50a4@porsche@@3QBDB`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry. [Scope evidence](scope-evidence.json) pins all 41 instructions, the body hash, and the raw relocations (data offsets `0x43` to `005e50a4`, `0x4e` to `006afbe0`; call opcode offsets `0x57` to `0059ecb0`, `0x6c` to `005323e0`).

## Recovered behavior

`void* __fastcall sink_0059f3a0(void* self, void* unused_edx, std::uint32_t a1, std::uint32_t a2, std::uint32_t a3, std::uint32_t a4, std::uint32_t a5)`: ECX=self, EDX ignored, five stack dwords consumed by `RET 0x14`, EAX returns `self`.

1. `eax = a4`; save ESI; `esi = self`; `ecx = a5`; if `a5 != 0xffffffff`, `[self] = (a4 & 0xffff0000) | a5`, otherwise `[self] = a4`.
2. Spill old `[self+4]` into the caller's `a4` stack slot, an observable original stack write.
3. `ecx = a2`; `edx = a3`; `[self+0xc] = 0`; flags = `(a2 << 8) | (a5 != 0xffffffff ? 1 : 0) | 4`; `[self+8] = a3`; `[self+4] = flags`.
4. Call canonical `application_context_member_block_0059ecb0(bytes=flags>>8 == a2, heap=[data_006afbe0], source_va=0x005e50a4 data_005e50a4)`; store result at `[self+0xc]`.
5. Call canonical `heap_copy_dispatch_005323e0(dst=result, src=a1, n=flags>>8 == a2)`; clean both three-dword cdecl argument lists with `add esp,0x18`.
6. Return `self`.

## State ownership

Owner declarations are in [startup_layer_0059f3a0_2256_owner.hpp](startup_layer_0059f3a0_2256_owner.hpp).

Reused canonical declarations/providers:
- `0059ecb0 application_context_member_block_0059ecb0`: `void* __cdecl(std::uint32_t, std::uint32_t, std::uint32_t)`, `porsche/application_context_base.hpp`, canonical context provider (symbol `?application_context_member_block_0059ecb0@porsche@@YAPAXIII@Z`).
- `005323e0 heap_copy_dispatch_005323e0`: `void __cdecl(void*, const void*, std::uint32_t)`, `porsche/heap.hpp`, canonical heap-copy provider (symbol `?heap_copy_dispatch_005323e0@porsche@@YAXPAXPBXI@Z`).

New data owners:
- `006afbe0 data_006afbe0`: zero-initialized `.data` virtual-tail heap selector, `std::uint32_t`, defined in `game/src/startup_data_owners_2195.cpp`.
- `005e50a4 data_005e50a4`: file-backed `.data` `const char[8]` `"UData\0\0\0"`, defined in `game/src/startup_data_owners_2195.cpp`.

Exposed unowned direct callees: **none**. Target owner conflicts: none. No ABI correction.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 002 receipt](../../../local/experiments/v2-layer-0059f3a0-2256/002/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 33/33 mutations detected** (`a4-load-offset`, `a5-load-offset`, `select-cmp-zero`, `select-branch-flip`, `select-mask-narrow`, `self0-store-offset`, `spill-slot-offset`, `spill-slot-a3`, `spill-value-self`, `flag-cmp-zero`, `flag-setne-invert`, `flag-and-mask-zero`, `a2-load-offset`, `a3-load-offset`, `self8-store-offset`, `flags-shift-nibble`, `flags-merge-overwrite`, `flags-or-bit3`, `zero-store-offset`, `heap-cell-zero`, `source-tag-cell`, `alloc-bytes-shift`, `alloc-call-skip`, `copy-flags-load-offset`, `copy-length-shift`, `copy-source-load-offset`, `copy-length-zero-push`, `copy-source-push-zero`, `copy-dst-push-source`, `selfc-store-offset`, `copy-call-skip`, `return-zero`, `ret14-to-ret10`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios varying `self`, `a1` source pointer, `a2` sizes, `a3`, `a4`, `a5` (including `-1` and nonzero selections), heap selector, EDX/EAX scratch and arena contents. The fixture captures the five caller argument-stack words after return to prove the `a4` spill, defines both canonical data cells and logging stubs, fills a deterministic non-periodic arena, resets it and the ordered stub log between original and C++ invocations, patches raw data operands and call sites by identity, and compares the whole arena, heap selector cell, stub counters, captured stack words, ordered log, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- Attempt 001 failed: `spill-slot-offset` exited 0 instead of detecting divergence because the fixture captured `g_arg_esp + offset` rather than `[g_arg_esp] + offset`. The capture was corrected to load through `g_arg_esp`, and attempt 002 passed with all 33 controls.
- `select-merge-xor` was dropped because its anchor occurs twice in the body; all other 33 controls were retained.

## Admission

Provides `?sink_0059f3a0@porsche@@YIPAXPAX0IIIII@Z`, reuses canonical `application_context_member_block_0059ecb0` and `heap_copy_dispatch_005323e0`, and defines data cells `data_005e50a4` and `data_006afbe0` in `game/src/startup_data_owners_2195.cpp`. Exposes no new unowned names. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
