# Run2252: startup layer 005367d0

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 105-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 22/22 material mutations detected.

One 105-byte body at `005367d0..00536838` (automatic-index `body_bytes=105`, checked against the SHA-checked file-backed PE bytes; body hash `02047906a68c97bcba2c6e0e7c639e5fd8d07ebf1dc6f52559e18ce4e5c8fc22`, 33 instructions, one `ret 0xc` exit at `00536836`), the build-2251 unresolved target `?sink_005367d0@porsche@@YIPAXPAX00II@Z` (`void* __fastcall porsche::sink_005367d0(void*, void*, void*, unsigned int, unsigned int)`), exposed by Run2229 (`00430ed0`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition, all four canonical callee symbols and all three canonical data symbols. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed one source-level correction (see below). [Scope evidence](scope-evidence.json) pins all 33 instructions, the body hash, all eight relocations (call displacements 7/32/41/76/92 = opcode `0x06`/`0x1f`/`0x28`/`0x4b`/`0x5b`; data immediates 21/27/58 = `0x15`/`0x1b`/`0x3a`) and the exit.

## Recovered behavior

`void* __fastcall sink_005367d0(void* self, void* unused_edx, void* arg1, std::uint32_t arg2, std::uint32_t arg3)`: ECX=self, EDX passed through unchanged to the first callee, three stack dwords consumed by `ret 0xc`, EAX returns `self`. No x87.

1. `005379d0(self + 8, EDX)` initializes the embedded node-state block (Run536 provider).
2. Load ECX = arg1, EAX = arg2.
3. Store the canonical vtable address `005bb708` at `[self]`, push arg1, store arg2 into canonical cookie cell `0069de48`.
4. `0053c6c0(arg1)` creates a font; store its EAX at `[self+4]`; `00571a10(font)` prepares it.
5. Clear EAX and, after cleaning the two pushes, store zero at `[self+0x24]` and `[self+0x28]`; compare canonical flag byte `0069de4c` with AL (0).
6. If the flag is nonzero, load font `[self+4]` and call `font_setstatef_0053e890(font, 0x14, -0.5f)` and `font_setstatef_0053e890(font, 0x15, -0.5f)` (float bits `0xbf000000`), then clean `0x18` stack bytes.
7. Return `self`. Stack `arg3` is never read.

## State ownership

Owner declarations are in [startup_layer_005367d0_2252_owner.hpp](startup_layer_005367d0_2252_owner.hpp).

Reused canonical declarations/providers:
- `005379d0 render_resource_node_state_ctor_005379d0`: Run536 (`render_resource_node_536.cpp`), `void* __fastcall(void*, void*)`, symbol `?render_resource_node_state_ctor_005379d0@porsche@@YIPAXPAX0@Z`.
- `0053c6c0 render_debug_font_create_0053c6c0`: Run793 (`render_debug_font_create_793.cpp`), `void* __cdecl(const void*)`, symbol `?render_debug_font_create_0053c6c0@porsche@@YAPAXPBX@Z`.
- `00571a10 render_font_prepare_00571a10`: Run787 (`render_font_destroy_787.cpp`), `void __cdecl(void*)`, symbol `?render_font_prepare_00571a10@porsche@@YAXPAX@Z`.
- `0053e890 font_setstatef_0053e890`: Run671 (`font_state_vec3_671.cpp`), `void __cdecl(void*, int, float)`, symbol `?font_setstatef_0053e890@porsche@@YAXPAXHM@Z`.
- `0069de48 render_calibration_cookie_0069de48` (`std::uint32_t`) and `0069de4c render_calibration_flag_0069de4c` (`std::uint8_t`): Run782 (`render_calibrate_service_782.cpp`).
- `005bb708 render_calibration_vtable_005bb708[1]`: Run787 (`render_font_destroy_787.cpp`), symbol `?render_calibration_vtable_005bb708@porsche@@3QBIB`.

New data owners: **none**. Exposed unowned direct callees: **none**. Target owner conflicts: none; Run2229 had already declared the exact ABI symbol transport-only and the target was unresolved in `build-game-2251.log`.

Source-level correction after `gen-body`: the relocated vtable store was emitted as `mov dword ptr [esi], render_calibration_vtable_005bb708` (memory contents) and corrected to `mov dword ptr [esi], offset render_calibration_vtable_005bb708` so the original vtable-address immediate is preserved; relocation offset `0x15` is unchanged.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-005367d0-2252/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 22/22 mutations detected** (`ctor-skip`, `ctor-target-offset`, `arg1-load-offset`, `arg2-load-offset`, `vtable-store`, `cookie-store-value`, `create-skip`, `font-store-offset`, `prepare-skip`, `zero-eax-one`, `field24-offset`, `field28-offset`, `flag-cmp-immediate`, `flag-branch-flip`, `first-font-load`, `first-float-bits`, `first-state`, `first-call-skip`, `second-font-load`, `second-state`, `second-call-skip`, `return-pointer`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios varying `self`, EDX pass-through, arg1 (arena pointers and zero), arg2 (including `0xffffffff`, `0x80000000`, `0x7fffffff`) and arg3 values, font result pointers, incoming EAX, and nonzero/zero `0069de4c` flags. The fixture fills a non-periodic arena, resets cookie/flag and logs between original and C++ invocations, asserts the three raw absolute operands (`005bb708`, `0069de48`, `0069de4c`) and all five raw call sites before redirecting them to logging stubs with canonical symbols/ABIs (the ctor stub also writes the observed original 7-dword state), and compares the whole arena, cookie/flag cells, stub counters, ordered log (including `-0.5f` bits `0xbf000000`), EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 22/22 clean material mutations; no failed attempts and no controls were dropped.

## Admission

Provides `?sink_005367d0@porsche@@YIPAXPAX00II@Z`, reuses the owned Run536/793/787/671 providers and Run782/Run787 cells, and adds no data owner. Exposes no new unowned names. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
