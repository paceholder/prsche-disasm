// Owner declarations for Run2242 (body of 005ac154).
//
// Original body 005ac154..005ac181 (46 bytes, pinned in scope-evidence.json):
//   cdecl void callee_005ac154(void): no args, plain RET.
//   cmp [006aff90],0; jne ret; push 0xb; call 005a4ba4; cmp [006aff90],0;
//   pop ecx; jne unlock; call 005ac182; inc [006aff90]; push 0xb;
//   call 005a4c05; pop ecx; ret.
//   Lock-guarded initialize-once latch at 006aff90: early exit when nonzero;
//   rechecks under lock; calls 005ac182 and increments latch when still zero;
//   unlocks on the fall-through path; no stack args; no EAX contract; no x87.
// Exact symbol: ?callee_005ac154@porsche@@YAXXZ
//   (void __cdecl(void)), matching Run2226 owner-header declaration and calls
//   from 005a5563/005a8d49.
// Reused canonical declarations (porsche/exit_registry.hpp; definitions in
// source/recovered/Porsche.exe/formatter_crt_runtime.cpp, integrated build):
//   005a4ba4 exit_registry_lock_api_005a4ba4 (void __cdecl(std::uint32_t))
//   005a4c05 exit_registry_unlock_api_005a4c05 (void __cdecl(std::uint32_t))
// New data cell (no prior owner in functions.json, non-probe source/recovered,
// admitted headers, manifest sources or package proofs):
//   006aff90 time_init_guard_006aff90 (std::uint32_t): in .data virtual tail
//   beyond raw file-backed data (raw ends VA 005e7000; 006aff90 is zero-filled
//   by loader, not file-backed). Ghidra DAT_006aff90; only references are
//   three in this body (reads at 005ac154/005ac164, read-write at 005ac173).
// New unowned direct callee exposed on admission:
//   005ac182 callee_005ac182 (void __cdecl(void)): 647-byte body
//   005ac182..005ac408, plain RET, no stack args; time-zone init routine
//   (writes 005e6160/005e6164/005e6168 and other time cells); no registry entry.
// Target owner conflicts: 005ac154 absent from functions.json and non-probe
//   source/runs; declared by Run2226 and unresolved in build-game-974.log.
//   No ABI correction.
#pragma once
#include <cstdint>
#include "porsche/exit_registry.hpp"
namespace porsche {
extern std::uint32_t time_init_guard_006aff90;
void __cdecl callee_005ac182(void);
}
