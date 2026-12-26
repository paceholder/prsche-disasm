# Run2248: startup layer 00443730

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 43-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 11/11 material mutations detected.

One 43-byte body at `00443730..0044375a` (automatic-index `body_bytes=43`, checked against the SHA-checked file-backed PE bytes; body hash `ac311b1d0a69e20aadd47de27b491fc348f55af0f9aa742d95c3c0f5007fa152`, 15 instructions, two `ret 4` exits at `00443746`/`00443758`), the build-2247 unresolved target `?callee_00443730@porsche@@YIPAXPAX00@Z` (`void * __fastcall porsche::callee_00443730(void *, void *, void *)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and no undefined callees or data. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 15 instructions, the body hash, no relocations and both exits.

## Recovered behavior

`void* __fastcall callee_00443730(void* self, void* unused_edx, void* out)`: ECX is a nullable receiver `self`, EDX is ignored and cleared to zero, one stack pointer `out` at `[esp+4]` is consumed by `ret 4`, and the result is `out` in EAX. The body compares `self` with zero. When `self` is non-null it stores `self + 0xc` into `[out]`; when null it stores zero into `[out]`. Both paths clear the byte at `out+4` and the word at `out+6` with the zeroed EDX (`dl`/`dx`), leave `out+5` and all other bytes unchanged, and return EAX=`out`. It has no callees, absolute data operands or x87. The sole indexed caller `004430a0` (Run2232) pushes an out pointer, sets ECX to its receiver and uses EAX on return.

## State ownership

Owner declarations are in [startup_layer_00443730_2248_owner.hpp](startup_layer_00443730_2248_owner.hpp). No non-probe canonical `porsche/` definition exists for `00443730`; the exact build symbol (`void*` fastcall with one stack pointer) matches Run2232's owner header/fixture stub and the frontier reference. Exposed unowned direct callees: **none**. Exposed unowned data cells: **none**. No owner conflicts; `self` and `out` are caller-owned arena transport.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-00443730-2248/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 11/11 mutations detected** (`null-cmp`, `null-branch-flip`, `edx-nonzero`, `self-offset`, `nonnull-ptr-store`, `nonnull-byte-store`, `nonnull-word-store`, `null-ecx-load`, `null-byte-store`, `null-word-store`, `ret-cleanup`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic arena fills, null and non-null receiver cases, varied out pointers and pre-existing surrounding bytes (including the untouched `out+5` gap), and distinct EDX/EAX scratch values. Each case resets the arena and compares the whole arena, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers; there are no callees or data operands to patch.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 11/11 clean material mutations; no controls were dropped.

## Admission

This packet provides `?callee_00443730@porsche@@YIPAXPAX00@Z` and exposes no unowned callees or data cells. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
