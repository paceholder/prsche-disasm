// Owner declarations for Run2243 (body of 0043c720).
//
// Original body 0043c720..0043c753 (52 bytes, pinned in scope-evidence.json):
//   fastcall void* callee_0043c720(void* ctx, void* unused_edx, void* a1,
//       std::uint32_t a2, int a3): ECX=ctx receiver, EDX ignored, three stack
//       dwords a1/a2/a3 consumed by RET 0xc; EAX result.
//   eax=a3; esi=a2; edi=ctx; if a3 != -1 esi=(a2&0xffff0000)|a3;
//   if ctx[4] != esi: ecx=a1; push esi; call 0059f7c0; ctx[0]=eax;
//   ctx[4]=esi; return ctx[0]. Reads/writes ctx[0]/ctx[4]; calls 0059f7c0
//   (canonical Run2085 provider). No absolute data operands; no x87.
// Exact symbol: ?callee_0043c720@porsche@@YIPAXPAX00IH@Z
//   (void* __fastcall(void*, void*, void*, std::uint32_t, int)), matching Run2225
//   owner header/fixture stub and unresolved frontier reference.
// Reused canonical declaration (Run2085 startup_layer_0059f7c0, integrated in
// game/CMakeLists.txt):
//   entry_lookup_0059f7c0 (int __fastcall(void*, void*, char const*),
//   ?entry_lookup_0059f7c0@porsche@@YIHPAX0PBD@Z); 174-byte body, RET 4,
//   reads context fields and scans entry array; returns pointer bits in EAX.
// Target owner conflicts: 0043c720 absent from functions.json and non-probe
//   source/runs; declared by Run2225 and unresolved in build-game-974.log.
//   No ABI correction.
#pragma once
#include <cstdint>
namespace porsche {
int __fastcall entry_lookup_0059f7c0(void* self, void* unused_edx,
    char const* key);
}
