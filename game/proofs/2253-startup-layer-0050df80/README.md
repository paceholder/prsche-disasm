# Run2253: startup layer 0050df80

Porsche.exe SHA-256 `ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39`. [Native config](native-config.json) pins the 117-byte body and its hash; [fixture](native-fixture.cpp.in) contains proof-only transport. Attempt 001: **PASS**, 27/27 material mutations detected.

One 117-byte body at `0050df80..0050dff4` (automatic-index `body_bytes=117`, checked against the SHA-checked file-backed PE bytes; body hash `8dd4c1a7d96dbe617229bb34ea09f9c79cabd3529c56c80c1c5cf265e5f4bb02`, 43 instructions, one plain `ret` exit at `0050dff4`), the build-2252 unresolved target `?sink_0050df80@porsche@@YIPAXPAX0@Z` (`void* __fastcall porsche::sink_0050df80(void*, void*)`), exposed by Run2229 (`00430ed0`, call at `00430f58`). [Symbol audit](symbol-audit.txt) (from `dumpbin /symbols` on `od-0.obj`, `o2-0.obj`, `fixture.obj`) confirms the exact target definition, all three canonical callee symbols and the canonical manager cell. No 3DNow!, no external handler jump, no mid-function entry, no overlapping/interior index entry; `gen-body` needed no supplement and no source correction. [Scope evidence](scope-evidence.json) pins all 43 instructions, the body hash, all four relocations (data immediate 13 = `0x0d` to `005e4fe8`; call displacements 25/44/64 = opcode offsets `0x18`/`0x2b`/`0x3f` to `005322b0`/`0059eeb0`/`005322c0`) and the exit.

## Recovered behavior

`void* __fastcall sink_0050df80(void* self, void* unused_edx)`: ECX=self, EDX ignored, plain `ret` (no stack arguments), EAX returns `self`. No x87.

1. Save ECX/EBP/ESI/EDI; `esi = self`; store `[self] = 0`.
2. Load manager `eax = [heap_manager_005e4fe8]`; read lock `ecx = [manager+0x28]`; `edi = manager+0x28`.
3. Call `heap_enter_005322b0(lock)` (cdecl; clean 4 bytes); load kind-3 free-list head `eax = [edi+0x18]` = `[manager+0x40]`.
4. If the head is zero, call `application_context_new_head_0059eeb0(3,0)` (pushes mode 0 then kind 3; clean 8 bytes).
5. Reload head `ebp = [edi+0x18]`; read next `edx = [block+4]`; pop it by storing `[edi+0x18] = edx`.
6. Reload lock `eax = [edi]` = `[manager+0x28]`; call `heap_leave_005322c0(lock)` (cdecl; its 4-byte argument is cleaned later at `add esp,4`).
7. Load `cl = byte ptr [esp+0x13]`. At this point ESP is the entry ESP minus 20 bytes (four saved registers, the local `push ecx` slot and the pending `heap_leave` argument), so `[esp+0x13]` is the top byte of the entry `push ecx` slot: bits 24..31 of the entry ECX (= `self`). The saved byte is deterministic and independent of the caller frame.
8. Store `[self] = block`, `[self+4] = 0`, `byte [self+8] = cl`; clear `byte [block] = 0`; read `edx = [self]` (= block); clean the `heap_leave` argument with `add esp,4`; store `[block+4] = 0`.
9. Reload `eax = [self]`; pop EDI; store `[block+8] = block`; reload `eax = [self]`; store `[block+0xc] = block`; return EAX = `self`; restore ESI/EBP/ECX and return.

The body therefore initializes `self` as a single-node self-linked list around a block popped from the manager's kind-3 free list (allocation path for a context range/node).

## State ownership

Owner declarations are in [startup_layer_0050df80_2253_owner.hpp](startup_layer_0050df80_2253_owner.hpp).

Reused canonical declarations/providers:
- `005322b0 heap_enter_005322b0` / `005322c0 heap_leave_005322c0`: `void __cdecl(void*)`, `porsche/heap.hpp`, canonical heap-lock provider (symbols `?heap_enter_005322b0@porsche@@YAXPAX@Z` / `?heap_leave_005322c0@porsche@@YAXPAX@Z`).
- `0059eeb0 application_context_new_head_0059eeb0`: `void __cdecl(std::uint32_t, std::uint32_t)`, `porsche/application_context_base.hpp`, canonical context_ranges provider (symbol `?application_context_new_head_0059eeb0@porsche@@YAXII@Z`).
- `005e4fe8 heap_manager_005e4fe8`: `void*`, exact symbol `?heap_manager_005e4fe8@porsche@@3PAXA`, canonical provider Run1068 `iterations/v2/001-original-recovery/runs/1068-closure-admission/closure_data_1068.cpp`; already reused by Runs2196/2229/2231.

New data owners: **none**. Exposed unowned direct callees: **none**. Target owner conflicts: none; Run2229 had already declared the target transport-only and the exact symbol was unresolved in `build-game-2252.log`. No ABI correction.

## Native proof

[Config](native-config.json), [fixture](native-fixture.cpp.in), authoritative [attempt 001 receipt](../../../local/experiments/v2-layer-0050df80-2253/001/receipt.json): **80 cases at `/Od` + 80 at `/O2` = 160 comparisons; 27/27 mutations detected** (`manager-load-to-self`, `enter-lock-offset`, `enter-lock-self`, `state-base-offset`, `enter-call-skip`, `head-test-mask`, `head-branch-skip`, `refill-kind`, `refill-mode`, `pop-source-offset`, `next-offset`, `head-store-offset`, `head-store-zero`, `leave-lock-offset`, `leave-lock-self`, `leave-call-skip`, `cl-read-lowbyte`, `cl-read-retbyte`, `cl-store-zero`, `self-head-store`, `self-flags-store`, `block-byte-store`, `block-next-value`, `block-next-target`, `block-back-offset`, `block-next-offset`, `return-pointer`).

Four x87 control words `{0x037f, 0x007f, 0x027f, 0x0b7f}` cross 20 scenarios varying `self` (arena pointers with varied low bytes plus a committed VirtualAlloc page across a 16 MiB boundary so the saved-ECX high byte is nonzero), manager/head/next/lock offsets, zero-head refill vs nonempty-head paths, head-next zero/nonzero and entry EAX/EDX scratch. The fixture fills a deterministic non-periodic arena, places valid arena pointers in adjacent probe cells so shifted-offset mutants remain readable and diverge on data, resets the global manager pointer, arena and ordered stub log between original and C++ invocations, asserts the raw absolute data operand (`005e4fe8`) and all three raw call sites (`005322b0`, `0059eeb0`, `005322c0`) before patching, and defines logging stubs with canonical symbols/ABIs (the refill stub writes a valid kind-3 head at manager+0x40). Each case compares the whole arena, the 0x50-byte self region, the global manager pointer, stub counters, the ordered log with arguments, EAX/ECX/EDX, x87 control/status/top, both live 80-bit registers, stack balance and nonvolatile registers.

## Failed attempts and dropped controls

- **Attempt 001 passed** with 27/27 clean material mutations; no failed attempts and no controls were dropped.

## Admission

Provides `?sink_0050df80@porsche@@YIPAXPAX0@Z`, reuses canonical `heap_enter`/`heap_leave`/`application_context_new_head` declarations and the Run1068 `heap_manager_005e4fe8` cell, and adds no data owner. Exposes no new unowned names. No owner conflicts. No CMake/manifest change, no commit or push; no startup or gameplay acceptance.
