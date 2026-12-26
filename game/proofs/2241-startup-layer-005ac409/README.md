# Run2241: startup layer 005ac409

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 33-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 8/8 material mutations detected.

One 33-byte body at `005ac409..005ac429` (automatic-index `body_bytes=33`, checked against the SHA-checked file-backed PE bytes; body hash `6e075c82073b473207161ded9c01ac1efc502d76ce1a882e02ce1eba1953ac2c`, 12 instructions, one plain `ret` at `005ac429`), the build-2231 unresolved target `?callee_005ac409@porsche@@YAIPAX@Z` (`unsigned int __cdecl porsche::callee_005ac409(void *)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and UNDEF references to `?callee_005ac42a@porsche@@YAIPAX@Z`, `?exit_registry_lock_api_005a4ba4@porsche@@YAXI@Z` and `?exit_registry_unlock_api_005a4c05@porsche@@YAXI@Z`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 12 instructions, the body hash, 3 direct call relocations (`005a4ba4`, `005ac42a`, `005a4c05`) and the single exit.

## Recovered behavior

`unsigned int __cdecl callee_005ac409(void* out)`: one caller-cleaned stack argument `out`, plain RET, return value in EAX. It saves ESI, locks exit-registry id `0xb` through `exit_registry_lock_api_005a4ba4(0xb)`, calls `callee_005ac42a(out)` with the stack argument, saves that return value in ESI, unlocks id `0xb` through `exit_registry_unlock_api_005a4c05(0xb)`, cleans the three pushed argument dwords (`add esp, 0xc`), restores ESI and returns the saved EAX. It has no absolute data operands and no x87.

## State ownership

Owner declarations are in [startup_layer_005ac409_2241_owner.hpp](startup_layer_005ac409_2241_owner.hpp). No canonical `porsche/` declaration exists for `005ac409`; the exact build symbol (`unsigned int` cdecl) is used, matching Run2226's owner header and call site/fixture stub. Reused canonical providers: `exit_registry_lock_api_005a4ba4` and `exit_registry_unlock_api_005a4c05` from `porsche/exit_registry.hpp` (`formatter_crt_runtime.cpp`, already in the admitted build). Exposed unowned direct callee: **`callee_005ac42a`** (`unsigned int __cdecl(void* out)`, 428-byte body `005ac42a..005ac5d5`, plain RET, reads out fields and returns 0/1; only indexed caller is `005ac409`; no registry entry). No data cells are exposed and there is no known owner conflict.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-005ac409-2241/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 8/8 mutations detected** (`lock-id`, `out-arg-offset`, `result-register`, `unlock-id`, `return-register`, `ret-cleanup`, `lock-call-target`, `lookup-call-target`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic 0x4000-byte arena fills, varied `out` buffers, stub return values covering zero/full-range bit patterns, and distinct entry EDX/EAX scratch values. The fixture patches all three call displacements by raw identity and compares the whole arena, lock/unlock/lookup call counters and ordered log with arguments, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 8/8 clean material mutations; no controls were dropped.

## Admission

This packet provides `?callee_005ac409@porsche@@YAIPAX@Z`, reuses the admitted exit-registry lock/unlock providers, and exposes `callee_005ac42a` for a later frontier batch. No data cells or owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
