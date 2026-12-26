# Run2257: startup layer 0059f440

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 127-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 39/39 material mutations detected.

One 127-byte body at `0059f440..0059f4be` (automatic index `body_bytes=127`, checked against the SHA-checked file-backed PE bytes; body hash `4649b832342ff7709875cb34b9ab5f0e94596d1831e49bbf81875770952b4f26`, 47 instructions, one `ret 0xc` exit at `0059f4be`), the unresolved target `?sink_0059f440@porsche@@YIIPAX0III@Z` (`std::uint32_t __fastcall porsche::sink_0059f440(void*, void*, std::uint32_t, std::uint32_t, std::uint32_t)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and its canonical callees `?context_table_release_0059ecd0@porsche@@YAXPAX@Z`, `?application_context_member_block_0059ecb0@porsche@@YAPAXIII@Z` and `?heap_copy_dispatch_005323e0@porsche@@YAXPAXPBXI@Z`, plus canonical data cells `?data_006afbe0@porsche@@3IA` and `?data_005e50a4@porsche@@3QBDB`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry. [Scope evidence](scope-evidence.json) pins all 47 instructions, the body hash, and the raw relocations (call opcode offsets `0x2a` to `0059ecd0`, `0x46` to `0059ecb0`, `0x5b` to `005323e0`; data offsets `0x36` to `005e50a4`, `0x40` to `006afbe0`).

## Recovered behavior

`std::uint32_t __fastcall sink_0059f440(void* self, void* unused_edx, std::uint32_t a1, std::uint32_t a2, std::uint32_t a3)`: ECX=self, EDX ignored, three stack dwords consumed by `RET 0xc`, EAX returns the final stored flags.

1. `old = [self+4]`; `old_size = old >> 8`.
2. If `old_size < a2` OR `old_size - a2 > 0x100`, reallocate:
   - if old low byte bit2 is set (`old & 4`) and `[self+0xc] != 0`, call canonical `context_table_release_0059ecd0(old pointer)`;
   - set low byte bit2 of `[self+4]` with `or al,4`;
   - call canonical `application_context_member_block_0059ecb0(bytes=a2, heap=[data_006afbe0], source_va=0x005e50a4 data_005e50a4)`;
   - store the result at `[self+0xc]`.
3. Otherwise keep `[self+0xc]`.
4. Every path calls canonical `heap_copy_dispatch_005323e0(dst=[self+0xc], src=a1, n=a2)`.
5. Final flags = `(a2 << 8) | (low8([self+4]))`; store `a3` at `[self+8]`, final flags at `[self+4]`, and return final flags in EAX.

## State ownership

Owner declarations are in [startup_layer_0059f440_2257_owner.hpp](startup_layer_0059f440_2257_owner.hpp).

Reused canonical declarations/providers:
- `0059ecd0 context_table_release_0059ecd0`: `void __cdecl(void*)`, `porsche/context_effects.hpp`, canonical context-table release provider (symbol `?context_table_release_0059ecd0@porsche@@YAXPAX@Z`).
- `0059ecb0 application_context_member_block_0059ecb0`: `void* __cdecl(std::uint32_t, std::uint32_t, std::uint32_t)`, `porsche/application_context_base.hpp`, canonical context provider (symbol `?application_context_member_block_0059ecb0@porsche@@YAPAXIII@Z`).
- `005323e0 heap_copy_dispatch_005323e0`: `void __cdecl(void*, const void*, std::uint32_t)`, `porsche/heap.hpp`, canonical heap-copy provider (symbol `?heap_copy_dispatch_005323e0@porsche@@YAXPAXPBXI@Z`).

New data owners:
- `006afbe0 data_006afbe0`: zero-initialized `.data` virtual-tail heap selector, `std::uint32_t`, defined in `game/src/startup_data_owners_2195.cpp`.
- `005e50a4 data_005e50a4`: file-backed `.data` `const char[8]` `"UData\0\0\0"`, defined in `game/src/startup_data_owners_2195.cpp`.

Exposed unowned direct callees: **none**. Target owner conflicts: none. No ABI correction.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-0059f440-2257/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 39/39 mutations detected** (`a2-load-offset`, `old-flags-load-offset`, `old-size-shift`, `size-cmp-flip`, `size-jb-flip`, `size-sub-to-add`, `size-threshold`, `keep-jbe-flip`, `release-test-bit`, `release-test-clear`, `release-ptr-load-offset`, `release-ptr-test-flip`, `release-call-skip`, `release-arg-wrong`, `realloc-flags-load-offset`, `realloc-or-bit3`, `realloc-and-clear-bit2`, `realloc-flags-store-offset`, `heap-cell-zero`, `source-tag-cell`, `alloc-bytes-push-zero`, `alloc-heap-push-self`, `alloc-call-skip`, `alloc-store-offset`, `copy-src-load-offset`, `copy-dst-load-offset`, `copy-src-push-zero`, `copy-dst-push-zero`, `copy-length-push-zero`, `copy-call-skip`, `final-flags-load-offset`, `final-flags-mask-zero`, `final-a3-load-offset`, `final-a3-store-offset`, `final-size-shift`, `final-or-overwrite`, `final-store-offset`, `return-zero`, `ret8`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios covering keep boundaries (`old_size - a2 == 0` and `== 0x100`), reallocation boundaries (`old_size - a2 == 0x101`), `old_size < a2`, release permutations (bit2 set/clear with null and nonnull pointers), alloc/copy paths, heap selector values, EDX/EAX scratch and arena contents. The fixture defines both canonical data cells and logging stubs for all three callees, fills a deterministic non-periodic arena, resets it and the ordered stub log between original and C++ invocations, patches raw data operands and call sites by identity, and compares the whole arena, heap selector cell, stub counters, ordered log, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- Attempt 001 passed with 39/39 clean material mutations; no failed attempts.
- No controls dropped.

## Admission

Provides `?sink_0059f440@porsche@@YIIPAX0III@Z`, reuses canonical `context_table_release_0059ecd0`, `application_context_member_block_0059ecb0` and `heap_copy_dispatch_005323e0`, and defines data cells `data_005e50a4` and `data_006afbe0` in `game/src/startup_data_owners_2195.cpp`. Exposes no new unowned names. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
