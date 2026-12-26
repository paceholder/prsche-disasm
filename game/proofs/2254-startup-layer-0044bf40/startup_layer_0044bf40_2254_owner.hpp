// Owner declarations for Run2254 (body of 0044bf40).
//
// Original body 0044bf40..0044bf6e (47 bytes, pinned in scope-evidence.json):
//   void* __fastcall sink_0044bf40(void* self, void* unused_edx,
//                                 const void* source)
//   ECX=self, EDX ignored, one stack pointer argument consumed by RET 4,
//   EAX returns self. Body: save ESI/EDI; edi=[esp+0xc]=source; esi=ECX;
//   push edi; call sink_0059f2f0(self, EDX, source) (RET 4); copy
//   [source+0x10] -> [self+0x10]; zero self+0x14, self+0x1c, self+0x28 and
//   self+0x2c; copy [source+0x20] -> [self+0x20]; return self. No x87.
// Exact symbol: ?sink_0044bf40@porsche@@YIPAXPAX0PBX@Z
//   matching Run2238 owner header/fixture and build-game-2253.log frontier.
// Target owner conflicts: 0044bf40 is indexed in functions.jsonl but absent
//   from source/recovered/functions.json and non-probe source/runs
//   definitions; exposed by Run2238 and unresolved in build-game-2253.log.
//   No ABI correction.
// Reused canonical declaration/provider:
//   0059f2f0 sink_0059f2f0 (void* __fastcall(void*, void*, const void*)):
//            proved by Run2255 in the same frozen batch; 162 bytes,
//            0059f2f0..0059f391, RET 4, returns self. It initializes
//            self+0..0xc from source and is the only direct callee here.
// New data owners: none. Exposed unowned direct callees on admission: none.
#pragma once
#include <cstdint>
namespace porsche {
void* __fastcall sink_0059f2f0(void* self, void* unused_edx,
    const void* source);
}
