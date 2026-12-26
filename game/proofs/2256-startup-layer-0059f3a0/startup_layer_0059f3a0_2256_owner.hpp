// Owner declarations for Run2256 (body of 0059f3a0).
//
// Original body 0059f3a0..0059f419 (122 bytes, pinned in scope-evidence.json):
//   void* __fastcall sink_0059f3a0(void* self, void* unused_edx,
//       std::uint32_t a1, std::uint32_t a2, std::uint32_t a3,
//       std::uint32_t a4, std::uint32_t a5)
//   ECX=self, EDX ignored, five stack dwords consumed by RET 0x14, EAX returns
//   self. Body:
//   - eax=a4; save ESI; ecx=a5; if a5 != 0xffffffff then
//     [self]=(a4 & 0xffff0000) | a5 else [self]=a4;
//   - stores old [self+4] into the caller's a4 stack slot ([esp+0x14] after
//     push esi), an observable original stack write;
//   - ecx=a2; edx=a3; [self+0xc]=0; flags =
//     (a2<<8) | (a5 != 0xffffffff ? 1 : 0) | 4; [self+8]=a3; [self+4]=flags;
//   - calls canonical 0059ecb0(bytes=flags>>8 == a2, heap=[data_006afbe0],
//     source_va=0x005e50a4 data_005e50a4); stores result at [self+0xc];
//     calls canonical 005323e0(dst=result, src=a1, n=flags>>8 == a2);
//     cleans both three-dword cdecl argument lists with add esp,0x18;
//   - returns self. No x87.
// Exact symbol: ?sink_0059f3a0@porsche@@YIPAXPAX0IIIII@Z
//   matching Run2238 owner header/fixture and build-game-2253.log frontier.
// Target owner conflicts: 0059f3a0 is indexed in functions.jsonl but absent
//   from source/recovered/functions.json and non-probe source/runs
//   definitions; exposed by Run2238 and unresolved in build-game-2253.log.
//   No ABI correction.
// Reused canonical declarations/providers:
//   0059ecb0 application_context_member_block_0059ecb0 and
//   005323e0 heap_copy_dispatch_005323e0, as documented in Run2255.
// New data cells: 006afbe0 data_006afbe0 (zero-initialized .data virtual-tail
//   std::uint32_t heap selector) and 005e50a4 data_005e50a4 (file-backed
//   .data const char[8] "UData\0\0\0"), both canonical in
//   game/src/startup_data_owners_2195.cpp.
// Exposed unowned direct callees on admission: none.
#pragma once
#include <cstdint>
#include "porsche/application_context_base.hpp"
#include "porsche/heap.hpp"
namespace porsche {
extern std::uint32_t data_006afbe0;
extern const char data_005e50a4[8];
}
