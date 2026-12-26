// Owner declarations for Run2245 (body of 00483320).
//
// Original body 00483320..00483354 (53 bytes, exact SHA-256 in
// scope-evidence.json):
//   mov eax,ecx; xor ecx,ecx; zero dwords at self+0xc,+0x10,+0x14,+0x20,+0x24
//   and byte self+0x1c; load three dwords from 005bb2b0/b4/b8 and store them
//   at self+0x58,+0x5c,+0x60; ret (EDX input ignored, EAX=self, ECX=self+0x58,
//   EDX=last loaded global dword). fastcall ECX=receiver self, EDX ignored,
//   no stack arguments, plain RET, returns EAX=self. Exact frontier symbol:
//   ?callee_00483320@porsche@@YIPAXPAX0@Z. Sole indexed caller 004772f0
//   allocates 0x70 bytes, sets ECX=allocation and calls with no stack args.
//
// Reused canonical data owner (defined by the admitted build):
//   005bb2b0 session_player_fallback_vector_005bb2b0 (const float[3], zeros;
//            Run1015 definition, symbol
//            ?session_player_fallback_vector_005bb2b0@porsche@@3QBMB).
//            The body reads the three contiguous array dwords at +0/+4/+8.
#pragma once
#include <cstdint>
namespace porsche {
extern const float session_player_fallback_vector_005bb2b0[3];
}
