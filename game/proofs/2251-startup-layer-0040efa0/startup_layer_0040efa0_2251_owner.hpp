// Owner declarations for Run2251 (body of 0040efa0).
//
// Original body 0040efa0..0040f01e (127 bytes, pinned in scope-evidence.json):
//   void* __fastcall sink_0040efa0(void* self, void* unused_edx,
//                                  std::uint32_t flags)
//   ECX=self, EDX ignored, one 4-byte stack argument (flags low byte BL),
//   RET 4 cleans the stack argument, result in EAX (void*).
//   Body: push ebx/esi; bl = low byte of flags; esi = self.
//   If (bl & 2): eax=[self-4] (count); ebp=self-4; ecx=self+count*20;
//     dec eax; if (signed (count-1) < 0) skip loop; else edi=count;
//     esi=self+count*20+4; loop count times: push [esi-0x10]; esi-=0x14;
//     call 0059f050; push [esi]; call 0059f050; add esp,8; dec edi; jne.
//     Then if (bl & 1) push ebp; call 0059f050; add esp,4.
//     Return EAX=ebp (self-4).
//   Else: push [self+8]; call 0059f050; push [self+4]; call 0059f050;
//     add esp,8; if (bl & 1) push esi; call 0059f050; add esp,4.
//     Return EAX=esi (self).
//   No absolute data operands, no memory writes, no x87. Every direct call
//   targets 0059f050 (six call sites at opcode offsets 0x2b, 0x33, 0x45,
//   0x59, 0x62, 0x70).
// Exact symbol: ?sink_0040efa0@porsche@@YIXPAX0I@Z
//   (void* __fastcall(void*, void*, unsigned int)), matching the frontier
//   reference exposed by Run2230 (0047a8c0) and its owner-header ABI note.
// Target owner conflicts: 0040efa0 is indexed in functions.jsonl but absent
//   from source/recovered/functions.json and non-probe source/runs
//   definitions; declared transport-only in Run2230 owner header and
//   unresolved in build-game-2250.log. No ABI correction.
// Reused canonical declaration/provider:
//   0059f050 application_release_0059f050 (std::uint32_t __cdecl(void*)):
//            porsche/application_alloc.hpp, exact symbol
//            ?application_release_0059f050@porsche@@YAIPAX@Z; admitted in
//            source/recovered/Porsche.exe/application_alloc.cpp.
// New data owners: none. Exposed unowned direct callees: none (0059f050 is
//   already owned).
#pragma once
#include <cstdint>
#include "porsche/application_alloc.hpp"
namespace porsche {
void* __fastcall sink_0040efa0(void* self, void* unused_edx,
    std::uint32_t flags);
}
