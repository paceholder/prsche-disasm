# Run2244: startup layer 0045a910

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 47-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 16/16 material mutations detected.

One 47-byte body at `0045a910..0045a93e` (automatic-index `body_bytes=47`, checked against the SHA-checked file-backed PE bytes; body hash `c9433d45240a73a668b71c47d5d3b7179d973bec531587a504ab02e29ae00b2e`, 14 instructions, one `ret 4` at `0045a93c`), the build-2231 unresolved target `?callee_0045a910@porsche@@YIMPAX0M@Z` (`float __fastcall porsche::callee_0045a910(void *, void *, float)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and UNDEF reference to `?_DAT_005b24a8@@3MA`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 14 instructions, the body hash, 1 absolute data relocation (`005b24a8`) and the single exit.

## Recovered behavior

`float __fastcall callee_0045a910(void* self, void* unused_edx, float t)`: ECX is the receiver, EDX ignored, one caller-pushed float argument consumed by `ret 4`, result returned in ST0. It reads record base pointer `[self]`, indices `i = [self+0xc]` and `j = [self+8]`, and the read-only float constant `_DAT_005b24a8` (`1.0f`). Each index scales as `index * 3 * 16` (stride 48 bytes) and selects the dword at record offset `0x1c`. It computes `(1.0f - t) * base[48*i+0x1c] + t * base[48*j+0x1c]` in x87 (loading `1.0f`, subtracting `t`, multiplying the first record value, loading `t` and multiplying the second, then `faddp`). It writes no memory, has no callees and no other data operands.

## State ownership

Owner declarations are in [startup_layer_0045a910_2244_owner.hpp](startup_layer_0045a910_2244_owner.hpp). No canonical `porsche/` declaration exists for `0045a910`; the exact build symbol (`float` fastcall) is used, matching Run2225's caller `0045d030` which pushes the float, sets `ECX=[self+0x48]`, calls and captures ST0 with `fstp`. Reused canonical data owner: `005b24a8` `_DAT_005b24a8` (`float`, symbol `?_DAT_005b24a8@@3MA`, Run221 original read-only `1.0f`, raw `0x3f800000`). Exposed unowned direct callees: **none**. Exposed unowned data cells: **none**. No owner conflicts; `self` fields and record arrays are caller-owned arena transport.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-0045a910-2244/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 16/16 mutations detected** (`data-constant-zero`, `first-index-swap`, `base-source-alt`, `second-index-swap`, `first-sub-to-add`, `first-stride-mul`, `first-stride-shift`, `first-record-field`, `first-mul-to-add`, `weight-load-one`, `second-stride-mul`, `second-stride-shift`, `second-record-field`, `second-mul-to-sub`, `faddp-to-fsubp`, `ret-cleanup`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic arena fills, distinct primary/alternate base pointers, index pairs, varied record floats and `t` bit patterns (zero, one, half, negatives, >1 values). The fixture patches the one absolute data operand by raw identity (replacing it with the proof `1.0f` constant) and compares the whole arena, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 16/16 clean material mutations; no controls were dropped.

## Admission

This packet provides `?callee_0045a910@porsche@@YIMPAX0M@Z` and reuses admitted data owner `_DAT_005b24a8`; no unowned callees or data cells are exposed. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
