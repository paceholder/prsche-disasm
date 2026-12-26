# Run2242: startup layer 005ac154

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 46-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Final attempt 003: **PASS**, 11/11 material mutations detected.

One 46-byte body at `005ac154..005ac181` (automatic-index `body_bytes=46`, checked against the SHA-checked file-backed PE bytes; body hash `fe7be40674f99332a976c20cfd3c9c515831f0b4a9cdf269774511816c335bb1`, 13 instructions, one plain `ret` at `005ac181`), the build-2231 unresolved target `?callee_005ac154@porsche@@YAXXZ` (`void __cdecl porsche::callee_005ac154(void)`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and UNDEF references to `?exit_registry_lock_api_005a4ba4@porsche@@YAXI@Z`, `?exit_registry_unlock_api_005a4c05@porsche@@YAXI@Z`, `?callee_005ac182@porsche@@YAXXZ` and data `?time_init_guard_006aff90@porsche@@3IA`. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 13 instructions, the body hash, 3 absolute data operand sites (`006aff90`), 3 direct call relocations (`005a4ba4`, `005ac182`, `005a4c05`) and the single exit.

## Recovered behavior

`void __cdecl callee_005ac154(void)`: no stack arguments, plain RET, no defined EAX contract. It implements a lock-guarded initialize-once latch at `time_init_guard_006aff90`: if the guard is nonzero it returns immediately; otherwise it locks exit-registry id `0xb`, rechecks the guard under the lock (releasing the stack argument with `pop ecx`), and if still zero calls `callee_005ac182()`, increments the guard, then unlocks id `0xb`. On the recheck race path where the guard became nonzero it still unlocks before returning. It reads/writes the guard absolute cell and calls the lock/unlock/init endpoints. No x87.

## State ownership

Owner declarations are in [startup_layer_005ac154_2242_owner.hpp](startup_layer_005ac154_2242_owner.hpp). No canonical `porsche/` declaration exists for `005ac154`; the exact build symbol (`void` cdecl) is used, matching Run2226's owner header and calls from `005a5563`/`005a8d49`. Reused canonical providers: `exit_registry_lock_api_005a4ba4`/`exit_registry_unlock_api_005a4c05` from `porsche/exit_registry.hpp`.

New canonical data cell: **`time_init_guard_006aff90`** (`std::uint32_t`, symbol `?time_init_guard_006aff90@porsche@@3IA`), in the `.data` virtual tail beyond raw file-backed data (raw ends at VA `005e7000`; zero-filled by loader, not file-backed). Its only references are the three sites in this body. Exposed unowned direct callee: **`callee_005ac182`** (`void __cdecl(void)`, 647-byte body `005ac182..005ac408`, plain RET, no stack args; time-zone init routine writing `005e6160/005e6164/005e6168` and other time cells; no registry entry). No owner conflicts.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 003 receipt](../../../local/experiments/v2-layer-005ac154-2242/003/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 11/11 mutations detected** (`initial-cmp`, `initial-branch-flip`, `second-cmp`, `second-branch-flip`, `lock-id`, `unlock-id`, `init-call-skip`, `inc-to-add2`, `inc-to-dec`, `unlock-call-target`, `ret-cleanup`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic arena fills, guard initial values (`0`, `1`, `2`, `0xffffffff`), lock-race hooks where the lock sets the guard to new values, and distinct EDX/EAX scratch values. The fixture patches all three guard absolute operands and all three call sites by raw identity, then compares the whole arena, guard global, lock/unlock/init counters and ordered log with arguments, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempts 001 and 002 preserved as incomplete:** both reached the 8th mutation control `pop-swap` (`pop ecx` -> `pop edx`), which produced PASS instead of a divergence because the fixture's compared state did not distinguish that scratch-register swap on the lock path. Dropped as non-material; attempts 001/002 have no receipt.
- **Attempt 003 passed** after removing `pop-swap`: 11/11 clean material mutations; the remaining controls include `unlock-call-target` and `ret-cleanup`.

## Admission

This packet provides `?callee_005ac154@porsche@@YAXXZ`, adds the new `time_init_guard_006aff90` data owner and reuses the admitted exit-registry lock/unlock providers, exposing `callee_005ac182` for a later frontier batch. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
