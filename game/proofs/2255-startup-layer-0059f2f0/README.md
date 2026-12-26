# Run2255: startup layer 0059f2f0

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 162-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 31/31 material mutations detected.

One 162-byte body at `0059f2f0..0059f391` (automatic index `body_bytes=162`, checked against the SHA-checked file-backed PE bytes; body hash `9ff36e4c354e4550ea8058589899d3a382f981f741233fa8db864a26ed5f2419`, 61 instructions, one `ret 4` exit at `0059f391`), the unresolved target `?sink_0059f2f0@porsche@@YIPAXPAX0PBX@Z` (`void* __fastcall porsche::sink_0059f2f0(void*, void*, const void*)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and its canonical callees `?application_context_member_block_0059ecb0@porsche@@YAPAXIII@Z` and `?heap_copy_dispatch_005323e0@porsche@@YAXPAXPBXI@Z`, plus canonical data cells `?data_006afbe0@porsche@@3IA` and `?data_005e50a4@porsche@@3QBDB`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry. [Scope evidence](scope-evidence.json) pins all 61 instructions, the body hash, and the raw relocations (data offsets `0x5c` to `006afbe0`, `0x61` to `005e50a4`; call opcode offsets `0x6a` to `0059ecb0`, `0x7e` to `005323e0`).

## Recovered behavior

`void* __fastcall sink_0059f2f0(void* self, void* unused_edx, const void* source)`: ECX=self, EDX ignored, one stack pointer consumed by `RET 4`, EAX returns `self`.

1. Copy `[source]` to `[self]`.
2. Compute final flags as `source flags & 0xfffffffd`: bit1 is cleared, all other bits come from source. The intermediate `and al,0xfd` is material when old bit1=1; the initial old-flag load/stages are superseded in the final result, so old flags have no effect on original output.
3. Copy `[source+8]` to `[self+8]`; clear `[self+0xc]=0`.
4. If final flags bit2 is set:
   - load heap selector `[data_006afbe0]`;
   - call `application_context_member_block_0059ecb0(bytes=flags>>8, heap=selector, source_va=0x005e50a4 data_005e50a4)`;
   - store the result at `[self+0xc]`;
   - call `heap_copy_dispatch_005323e0(dst=result, src=[source+0xc], n=flags>>8)`;
   - clean the six cdecl argument dwords with `add esp,0x18`.
5. Otherwise, if byte `[source+4]` bit1 is set, add `source` to `[source+0xc]`, then store the resulting dword at `[self+0xc]`.

## State ownership

Owner declarations are in [startup_layer_0059f2f0_2255_owner.hpp](startup_layer_0059f2f0_2255_owner.hpp).

Reused canonical declarations/providers:
- `0059ecb0 application_context_member_block_0059ecb0`: `void* __cdecl(std::uint32_t, std::uint32_t, std::uint32_t)`, `porsche/application_context_base.hpp`, canonical context provider (symbol `?application_context_member_block_0059ecb0@porsche@@YAPAXIII@Z`).
- `005323e0 heap_copy_dispatch_005323e0`: `void __cdecl(void*, const void*, std::uint32_t)`, `porsche/heap.hpp`, canonical heap-copy provider (symbol `?heap_copy_dispatch_005323e0@porsche@@YAXPAXPBXI@Z`).

New data owners:
- `006afbe0 data_006afbe0`: zero-initialized `.data` virtual-tail heap selector, `std::uint32_t`, defined in `game/src/startup_data_owners_2195.cpp`.
- `005e50a4 data_005e50a4`: file-backed `.data` `const char[8]` `"UData\0\0\0"`, defined in `game/src/startup_data_owners_2195.cpp`.

Exposed unowned direct callees: **none**. Target owner conflicts: none. No ABI correction.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-0059f2f0-2255/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 31/31 mutations detected** (`self0-load-offset`, `self0-store-offset`, `bit1-clear-off`, `bit2-merge-mask`, `bits37-merge-mask`, `final-mask-bit1`, `final-src-load-offset`, `self8-load-offset`, `self8-store-offset`, `alloc-test-bit`, `alloc-branch-flip`, `zero-store-offset`, `heap-cell-to-self`, `source-tag-cell`, `alloc-bytes-shift`, `alloc-heap-push`, `alloc-call-skip`, `copy-length-zero`, `alloc-store-offset`, `copy-src-offset`, `copy-length-shift`, `copy-length-zero-push`, `copy-src-push-dst`, `copy-call-skip`, `nonalloc-relative-test`, `nonalloc-ptr-offset`, `nonalloc-branch-flip`, `nonalloc-add-base`, `nonalloc-store-offset`, `alloc-return-source`, `nonalloc-return-source`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios varying `self`, `source` (including `source = self+8`), old flags, source flags, heap selector, EDX/EAX scratch and arena contents. The fixture defines both canonical data cells and logging stubs, fills a deterministic non-periodic arena, resets it and the ordered stub log between original and C++ invocations, patches raw data operands and call sites by identity, and compares the whole arena, data cells, ordered log, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- Attempt 001 passed with 31/31 clean material mutations; no failed attempts.
- No controls dropped.

## Admission

Provides `?sink_0059f2f0@porsche@@YIPAXPAX0PBX@Z`, reuses canonical `application_context_member_block_0059ecb0` and `heap_copy_dispatch_005323e0`, and defines data cells `data_005e50a4` and `data_006afbe0` in `game/src/startup_data_owners_2195.cpp`. Exposes no new unowned names. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
