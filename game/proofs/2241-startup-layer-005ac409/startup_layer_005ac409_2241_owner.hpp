// Owner declarations for Run2241 (body of 005ac409).
//
// Original body 005ac409..005ac429 (33 bytes, pinned in scope-evidence.json):
//   cdecl unsigned int callee_005ac409(void* out): one stack arg at [esp+4],
//   caller cleans (plain RET).
//   push esi; push 0xb; call 005a4ba4; push [esp+0xc] (= out); call 005ac42a;
//   push 0xb; mov esi, eax; call 005a4c05; add esp, 0xc; mov eax, esi;
//   pop esi; ret. Returns EAX from 005ac42a while preserving it across the
//   unlock call. No absolute data operands; no x87.
// Exact symbol: ?callee_005ac409@porsche@@YAIPAX@Z
//   (unsigned int __cdecl(void*)), matching Run2226 owner-header declaration
//   and Run2226 time_value_005a5563 call site/fixture stub.
// Reused canonical declarations (porsche/exit_registry.hpp; definitions in
// source/recovered/Porsche.exe/formatter_crt_runtime.cpp, integrated build):
//   005a4ba4 exit_registry_lock_api_005a4ba4 (void __cdecl(std::uint32_t))
//   005a4c05 exit_registry_unlock_api_005a4c05 (void __cdecl(std::uint32_t))
// New unowned direct callee exposed on admission (no prior canonical owner):
//   005ac42a callee_005ac42a (unsigned int __cdecl(void* out)): 428-byte body
//   005ac42a..005ac5d5, plain RET, one stack arg; reads out struct fields and
//   returns 0/1; indexed caller is only 005ac409. No registry entry.
// Target owner conflicts: 005ac409 absent from functions.json and non-probe
//   source/runs; declared by Run2226 and unresolved in build-game-974.log.
//   No ABI correction.
#pragma once
#include <cstdint>
#include "porsche/exit_registry.hpp"
namespace porsche {
unsigned int __cdecl callee_005ac42a(void* out);
}
