# Run2247: startup layer 0047ed90

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 90-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 19/19 material mutations detected.

One 90-byte body at `0047ed90..0047ede9` (automatic-index `body_bytes=90`, checked against the SHA-checked file-backed PE bytes; body hash `7d2520e0c8e65145410a34b29309b81345c7545ce36a3031059a4619b9b7960f`, 48 instructions, three `ret 4` epilogues at `0047edd4`/`0047edde`/`0047ede7`), the build-2231 unresolved target `?callee_0047ed90@porsche@@YIPAXPAX0I@Z` (`void * __fastcall porsche::callee_0047ed90(void *, void *, unsigned int)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and no undefined callees or data. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 48 instructions, the body hash, no relocations and the exits.

## Recovered behavior

`void* __fastcall callee_0047ed90(void* self, void* unused_edx, unsigned int key)`: ECX is a container receiver `self`, EDX ignored, one stack dword `key` consumed by `ret 4`, result in EAX. It loads `p = [self]`; if `p == 0` or `key == 0` it returns `0`. Otherwise it treats `p` as a vector header `{begin = [p], end = [p+4]}` of 4-byte record pointers, computes `count = (end - begin) >> 2`, and if `count != 0` scans records from `begin`, comparing the record's first dword `[record]` with `key` using a prescaled pointer walk; on a match it returns that record pointer. If `count == 0` or no match is found, it returns the fallback first dword `[begin]` (the first record pointer, or the dword at `begin` when empty). It writes no memory, has no callees, no absolute data operands and no x87. Indexed callers `00476280`, `004750b0`, `004772f0` (plus call sites `004501aa`/`00482c36`) pass ECX=`[00628ba0]` and push one key.

## State ownership

Owner declarations are in [startup_layer_0047ed90_2247_owner.hpp](startup_layer_0047ed90_2247_owner.hpp). No canonical `porsche/` declaration exists for `0047ed90`; the exact build symbol (`void*` fastcall with one stack arg) is used, matching the frontier reference. Exposed unowned direct callees: **none**. Exposed unowned data cells: **none**. No owner conflicts; container, vector header and record tables are caller-owned arena transport.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-0047ed90-2247/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 19/19 mutations detected** (`container-pointer-alt`, `key-slot-retaddr`, `key-test-parity`, `key-branch-invert`, `end-load-begin`, `begin-load-end`, `loop-compare-zero`, `loop-match-branch`, `loop-index-inc`, `loop-pointer-step`, `loop-bound-swap`, `loop-count-recompute`, `loop-index-init`, `found-index-scale`, `fallback-begin-offset`, `fallback-deref-offset`, `early-null-eax`, `nonvolatile-swap`, `ret-cleanup`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic 0x10000-byte arena fills, valid pointer-table/record layouts, null container (`[self]==0`), key zero, counts from 0 to 6, matching at first/middle/last element, non-matching and empty-vector fallback paths, and distinct EDX/EAX scratch values. The fixture compares the whole arena, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers; there are no callees or data operands to patch.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 19/19 clean material mutations; no controls were dropped.

## Admission

This packet provides `?callee_0047ed90@porsche@@YIPAXPAX0I@Z` and exposes no unowned callees or data cells. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
