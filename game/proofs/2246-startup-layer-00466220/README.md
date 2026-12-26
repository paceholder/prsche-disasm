# Run2246: startup layer 00466220

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 84-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Final attempt 003: **PASS**, 24/24 material mutations detected.

One 84-byte body at `00466220..00466273` (automatic-index `body_bytes=84`, checked against the SHA-checked file-backed PE bytes; body hash `5ffc4bfc6da59e0ab9b2a84f6ef74f75818e2bc50a06ae267a4d852484efd2fa`, 33 instructions, one `ret 4` at `00466271`), the build-2231 unresolved target `?callee_00466220@porsche@@YIXPAX00@Z` (`void __fastcall porsche::callee_00466220(void *, void *, void *)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and UNDEF reference to `?transform_vectors_00532a40@porsche@@YAXHPBMPBXPAM@Z`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 33 instructions, the body hash, 1 direct call relocation (`00532a40`) and the single exit.

## Recovered behavior

`void __fastcall callee_00466220(void* self, void* unused_edx, void* arg)`: ECX is receiver `self`, EDX ignored, one caller-pushed pointer argument consumed by `ret 4`, no return value. It allocates 12 bytes of stack scratch and copies the 12 bytes at `arg` (`arg[0..2]`) into `self+0x54..0x60` (three floats/dwords). It then loads those three floats one by one, negates each with `fchs`, and stores them into three stack locals. It calls cdecl `transform_vectors_00532a40(1, &negated_vec, self, self+0x24)` (four stack args, caller cleans with `add esp, 0x10`) and returns after restoring ESI/EDI and scratch stack. It writes `self+0x54..0x60` and delegates the transformed destination at `self+0x24` to the admitted callee; no absolute data operands.

## State ownership

Owner declarations are in [startup_layer_00466220_2246_owner.hpp](startup_layer_00466220_2246_owner.hpp). No canonical `porsche/` declaration exists for `00466220`; the exact build symbol (`void` fastcall) is used, matching Run2225 caller `0045d1a0` (sets ECX=`objb`, pushes `&local_vec`, calls and relies on `ret 4`). Reused canonical provider: `transform_vectors_00532a40` (`void __cdecl(int count, const float* source, const void* matrix, float* destination)`, Run848 camera-transform proof, symbol `?transform_vectors_00532a40@porsche@@YAXHPBMPBXPAM@Z`). Exposed unowned direct callees: **none**. Exposed unowned data cells: **none**. No owner conflicts; `self`/`arg` are caller-owned arena transport.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 003 receipt](../../../local/experiments/v2-layer-00466220-2246/003/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 24/24 mutations detected** (`arg-pointer-self`, `copy-base-offset`, `copy-src0`, `copy-dst0`, `copy-src1`, `copy-dst1`, `copy-src2`, `copy-dst2`, `neg0-load`, `neg0-chs`, `neg1-load`, `neg1-chs`, `neg1-slot`, `neg2-load`, `neg2-chs`, `neg2-slot`, `dest-lea-offset`, `source-lea-offset`, `arg-dest-swap`, `arg-matrix-swap`, `arg-source-swap`, `count-two`, `nonvolatile-swap`, `ret-cleanup`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic arena fills, varied `self`/`arg` offsets, floating-point source triples including sign changes, and distinct EDX/EAX scratch values. The fixture patches the single call displacement by raw identity to a proof endpoint that logs `(count, source pointer, matrix pointer, destination pointer)` and copies deterministic transformed output into the destination; it compares the ordered endpoint log with arguments, whole arena, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 preserved as incomplete:** stopped after initial fixture/dependency compile before mutations (setup iteration; no receipt).
- **Attempt 002 preserved as incomplete:** stopped at mutation `neg0-slot`, which produced PASS (non-material) instead of a divergence. `neg0-slot` was dropped; attempt 002 has no receipt.
- **Attempt 003 passed** with the final 24 clean material mutations; `neg0-load`, `neg0-chs`, `neg1-*` and `neg2-*` remain and detect divergence.

## Admission

This packet provides `?callee_00466220@porsche@@YIXPAX00@Z` and reuses admitted Run848 `transform_vectors_00532a40`; no unowned callees or data cells are exposed. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
