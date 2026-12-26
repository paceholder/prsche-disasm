# Run2243: startup layer 0043c720

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 52-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 11/11 material mutations detected.

One 52-byte body at `0043c720..0043c753` (automatic-index `body_bytes=52`, checked against the SHA-checked file-backed PE bytes; body hash `c2240b9e11caa6a00d26c32198c307e5243fcff70cc276ac38dbe131eb2ab927`, 20 instructions, one `ret 0xc` at `0043c751`), the build-2231 unresolved target `?callee_0043c720@porsche@@YIPAXPAX00IH@Z` (`void * __fastcall porsche::callee_0043c720(void *, void *, void *, unsigned int, int)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and UNDEF reference to `?entry_lookup_0059f7c0@porsche@@YIHPAX0PBD@Z`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 20 instructions, the body hash, 1 direct call relocation (`0059f7c0`) and the single exit.

## Recovered behavior

`void* __fastcall callee_0043c720(void* ctx, void* unused_edx, void* a1, std::uint32_t a2, int a3)`: ECX is a context/cache receiver, EDX ignored, three stack dwords `a1`/`a2`/`a3` consumed by `ret 0xc`, result in EAX. It builds a cache key `esi`: starts from `a2`; when `a3 != -1`, replaces the low 16 bits with `a3` (`esi = (a2 & 0xffff0000) | a3`), otherwise keeps `a2`. If `ctx[4]` differs from `esi`, it calls `entry_lookup_0059f7c0(a1, esi)` and stores the returned pointer at `ctx[0]` and the key at `ctx[4]`. It returns `ctx[0]` whether or not the cached entry was refreshed. It writes only `ctx[0]`/`ctx[4]`, has no absolute data operands and no x87.

## State ownership

Owner declarations are in [startup_layer_0043c720_2243_owner.hpp](startup_layer_0043c720_2243_owner.hpp). No canonical `porsche/` declaration exists for `0043c720`; the exact build symbol (`void*` fastcall with three stack args) is used, matching Run2225's owner header/fixture stub and unresolved frontier reference. Reused canonical provider: `entry_lookup_0059f7c0` (`int __fastcall(void*, void*, char const*)`, Run2085 `startup_layer_0059f7c0`, already in `game/CMakeLists.txt`). Exposed unowned direct callees: **none**. Exposed unowned data cells: **none**. No owner conflicts; `ctx`/lookup inputs are caller-owned arena transport.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-0043c720-2243/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 11/11 mutations detected** (`a3-cmp`, `mask-lowbits`, `or-operand`, `cache-cmp`, `cache-branch-flip`, `lookup-self-arg`, `lookup-key-push`, `cache-result-store`, `cache-key-offset`, `return-load-offset`, `ret-cleanup`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic arena fills, `a2` high/low word combinations, `a3` values including `-1`, `0`, `0xffffffff`, `0x80000000` and low-16-bit values, cache hit/miss modes, and varied lookup returns. The fixture patches the single call displacement by raw identity and compares the whole arena, lookup call counters and logged `(a1, key)`, ordered log, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 11/11 clean material mutations; no controls were dropped.

## Admission

This packet provides `?callee_0043c720@porsche@@YIPAXPAX00IH@Z` and reuses admitted Run2085 `entry_lookup_0059f7c0`; no unowned callees or data cells are exposed. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
