# Run2249: startup layer 004275a0

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 34-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 9/9 material mutations detected.

One 34-byte body at `004275a0..004275c1` (automatic-index `body_bytes=34`, checked against the SHA-checked file-backed PE bytes; body hash `9212bec7fa269c3c28368f6d836aea2212e7e899354f5cfc4f73af0d81bd60bb`, 12 instructions, two plain `ret` exits at `004275be`/`004275c1`), the build-2248 unresolved target `?callee_004275a0@porsche@@YAEXZ` (`unsigned char __cdecl porsche::callee_004275a0(void)`), exposed by Run2233 (`00468ca0`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on final-attempt `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition and the callee/data relocations. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement. [Scope evidence](scope-evidence.json) pins all 12 instructions, the body hash, both relocations (`+0x001` call to `0041e840`, `+0x00b` absolute data operand `0060ca3c`) and both exits.

## Recovered behavior

`unsigned char __cdecl callee_004275a0(void)`: no stack arguments, plain `ret`, result in AL (both paths write full EAX), no x87. The body calls `0041e840` (`sink_0041e840`, which returns a byte in AL) and tests AL. If zero it returns EAX=0. If nonzero it loads ECX from the global pointer cell `0060ca3c`, loads EAX from `[ECX]` (the object's vtable pointer), calls the virtual method at `[EAX+0x18]` with ECX as receiver, compares its EAX result with `3`, and returns EAX=1 when equal or EAX=0 otherwise. Entry ECX/EDX are not read by the body before the calls (the direct callee and virtual callee are caller-saved ABI boundaries).

## State ownership

Owner declarations are in [startup_layer_004275a0_2249_owner.hpp](startup_layer_004275a0_2249_owner.hpp).

Reused canonical declarations/providers:
- `0041e840 sink_0041e840` (Run1795, `unsigned int __cdecl(void)`): 6-byte body writing AL from zero-filled BSS byte `data_0060c970`; canonical provider `iterations/v2/001-original-recovery/runs/1795-startup-layer-0041e840/startup_layer_0041e840_1795.cpp`.

New data cell:
- `0060ca3c data_0060ca3c` (`void*`): zero-filled `.data` virtual-tail pointer cell (not file-backed; `pe_at` rejects it, like `006aff90`/`0060c970`). References in the index: WRITE `004249f9` in `00424460`; READ/WRITE `00425439`/`00425455` in `00425330`; READ `00427455`/`004274f4` in `004273b0`, `00427573`/`0042758f` in `00427550`, and `004275a9` in this body. Ghidra `DAT_0060ca3c`; no prior definition/canonical header/source spelling. Added to canonical `game/src/startup_data_owners_2195.cpp` as `void* data_0060ca3c = nullptr;`.

Target owner conflicts: `004275a0` is indexed in `functions.jsonl` but absent from `source/recovered/functions.json` and non-probe `source/runs` definitions; exposed by Run2233 and unresolved in `build-game-2248.log`. No competing symbol spelling or ABI correction.

Exposed unowned direct callees on admission: **none** (`0041e840` is owned). The indirect call `[eax+0x18]` is a caller-supplied object/vtable boundary and creates no symbol dependency.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-004275a0-2249/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 9/9 mutations detected** (`call-skip`, `test-mask`, `early-branch-flip`, `object-load-offset`, `slot-offset`, `cmp-immediate`, `cmp-branch-flip`, `result-one`, `result-zero`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios with non-periodic arena fills; both `0041e840` byte outcomes; valid fake object, primary/alternate vtable slots and two logging stubs; primary results hitting 3 and non-3 values (including `-1` and `0x80000003`); varied entry ECX/EDX/EAX scratch. The fixture asserts the raw absolute operand is `0060ca3c` at `+0x00b`, patches it to the fixture cell, asserts the direct call at offset 0 targets `0041e840` and redirects it to the fixture stub, and resets arena, cell, stub counters and log per invocation. Each case compares the whole arena, cell, counters, ordered log with stub arguments, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 9/9 clean material mutations; no failed attempts and no controls were dropped.

## Admission

Provides `?callee_004275a0@porsche@@YAEXZ`, reuses the owned `0041e840` provider, and adds the zero-initialized `0060ca3c` pointer cell to `game/src/startup_data_owners_2195.cpp`. Exposes no unowned callees or other data cells. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
