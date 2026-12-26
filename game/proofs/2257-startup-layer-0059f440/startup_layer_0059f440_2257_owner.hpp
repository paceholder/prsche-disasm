// Owner declarations for Run2257 (body of 0059f440).
//
// Original body 0059f440..0059f4be (127 bytes, pinned in scope-evidence.json):
//   std::uint32_t __fastcall sink_0059f440(void* self, void* unused_edx,
//       std::uint32_t a1, std::uint32_t a2, std::uint32_t a3)
//   ECX=self, EDX ignored, three stack dwords consumed by RET 0xc, EAX returns
//   the final stored flags dword. Body:
//   - old = [self+4]; old_size = old>>8; compare old_size with a2:
//     if old_size < a2 OR old_size - a2 > 0x100, reallocate:
//       - if old low byte bit2 is set ([self+4]&4) and old pointer
//         [self+0xc]!=0: call canonical 0059ecd0(old pointer);
//       - set low byte bit2 of [self+4] via or al,4; call canonical 0059ecb0(
//         bytes=a2, heap=[data_006afbe0], source_va=0x005e50a4 data_005e50a4),
//         store result at [self+0xc];
//     otherwise keep [self+0xc].
//   - always call canonical 005323e0(dst=[self+0xc], src=a1, n=a2);
//   - final flags = (a2<<8) | (low8([self+4])), then store a3 at [self+8],
//     final flags at [self+4], and return final flags in EAX. No x87.
// Exact symbol: ?sink_0059f440@porsche@@YIIPAX0III@Z
//   matching Run2238 owner header/fixture and build-game-2253.log frontier.
// Target owner conflicts: 0059f440 is indexed in functions.jsonl but absent
//   from source/recovered/functions.json and non-probe source/runs
//   definitions; exposed by Run2238 and unresolved in build-game-2253.log.
//   No ABI correction.
// Reused canonical declarations/providers:
//   0059ecd0 context_table_release_0059ecd0 (void __cdecl(void*)):
//            porsche/context_effects.hpp, source/recovered/Porsche.exe/
//            context_effects.cpp, symbol
//            ?context_table_release_0059ecd0@porsche@@YAXPAX@Z.
//   0059ecb0 application_context_member_block_0059ecb0 and
//   005323e0 heap_copy_dispatch_005323e0, as documented in Run2255.
// New data cells: 006afbe0 data_006afbe0 (zero-initialized .data virtual-tail
//   std::uint32_t heap selector) and 005e50a4 data_005e50a4 (file-backed
//   .data const char[8] "UData\0\0\0"), both canonical in
//   game/src/startup_data_owners_2195.cpp.
// Exposed unowned direct callees on admission: none.
#pragma once
#include <cstdint>
#include "porsche/context_effects.hpp"
#include "porsche/application_context_base.hpp"
#include "porsche/heap.hpp"
namespace porsche {
extern std::uint32_t data_006afbe0;
extern const char data_005e50a4[8];
}
