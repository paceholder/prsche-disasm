// Owner declarations for Run2255 (body of 0059f2f0).
//
// Original body 0059f2f0..0059f391 (162 bytes, pinned in scope-evidence.json):
//   void* __fastcall sink_0059f2f0(void* self, void* unused_edx,
//                                 const void* source)
//   ECX=self, EDX ignored, one stack pointer argument consumed by RET 4,
//   EAX returns self. Body:
//   - copies [source] to [self]; computes the low-byte flags sequence ending
//     in (source flags & 0xfffffffd), i.e. bit1 is cleared and all other bits
//     come from source. The intermediate `and al,0xfd` is material when old
//     bit1=1 (without it final bit1 would follow old bit1); the initial old-
//     flag load/stages are superseded in the final result and old flags have
//     no effect on the original output;
//   - copies [source+8] -> [self+8], clears [self+0xc]=0;
//   - if final flags bit2 is set: loads heap selector [data_006afbe0], calls
//     canonical 0059ecb0(bytes=flags>>8, heap=selector,
//     source_va=0x005e50a4 data_005e50a4), stores the result at self+0xc,
//     then calls canonical 005323e0(dst=result, src=[source+0xc],
//     n=flags>>8) and cleans the six cdecl argument dwords with add esp,0x18;
//   - otherwise: if byte [source+4] bit1 is set, adds source pointer to
//     [source+0xc], then stores the resulting dword at self+0xc.
//   Returns self. No x87.
// Exact symbol: ?sink_0059f2f0@porsche@@YIPAXPAX0PBX@Z
//   Matches the ABI of its callers 0044bf40 (Run2254), 0044cc50 and 0044ce60
//   (indexed callers) and Run2238's sink_0044bf40 declaration shape.
// Target owner conflicts: 0059f2f0 is indexed in functions.jsonl but absent
//   from source/recovered/functions.json and non-probe source/runs
//   definitions; there was no compiled caller before Run2254. No ABI
//   correction.
// Reused canonical declarations/providers:
//   0059ecb0 application_context_member_block_0059ecb0
//            (void* __cdecl(uint32 bytes, uint32 heap, uint32 source_va)):
//            porsche/application_context_base.hpp, source/recovered/Porsche.exe/
//            context_effects.cpp, symbol
//            ?application_context_member_block_0059ecb0@porsche@@YAPAXIII@Z.
//   005323e0 heap_copy_dispatch_005323e0
//            (void __cdecl(void* dst, const void* src, uint32 bytes)):
//            porsche/heap.hpp, source/recovered/Porsche.exe/heap.cpp, symbol
//            ?heap_copy_dispatch_005323e0@porsche@@YAXPAXPBXI@Z.
// New data cells (canonical definitions added to
// game/src/startup_data_owners_2195.cpp):
//   006afbe0 data_006afbe0 (std::uint32_t): zero-initialized .data virtual
//            tail heap selector, read here at 0059f34a and by 0059f3a0/
//            0059f440. Only three references in the module, all reads.
//   005e50a4 data_005e50a4 (const char[8]): file-backed .data bytes
//            55 44 61 74 61 00 00 00 ("UData\0\0\0"), passed as the source tag
//            to 0059ecb0 at 0059f350 and by 0059f3a0/0059f440. The following
//            dword at 005e50ac is 0x437f0000 and is not part of this cell.
// Exposed unowned direct callees on admission: none.
#pragma once
#include <cstdint>
#include "porsche/application_context_base.hpp"
#include "porsche/heap.hpp"
namespace porsche {
extern std::uint32_t data_006afbe0;
extern const char data_005e50a4[8];
}
