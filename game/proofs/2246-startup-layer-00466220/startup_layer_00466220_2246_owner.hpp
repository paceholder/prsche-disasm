// Owner declarations for Run2246 (body of 00466220).
//
// Original body 00466220..00466273 (84 bytes, exact SHA-256 in
// scope-evidence.json):
//   sub esp,0xc; arg=[esp+0x10]; copy 12 bytes from arg to self+0x54..0x60;
//   negate the three copied floats into stack locals at S-0xc/S-8/S-4 using
//   fld/fchs/fstp; call cdecl 00532a40 with (1, &negated, self, self+0x24);
//   add esp,0x10; pop edi/esi; add esp,0xc; ret 4.
//   fastcall ECX=receiver self, EDX ignored, one stack pointer arg consumed by
//   RET 4, void result. Exact frontier symbol:
//   ?callee_00466220@porsche@@YIXPAX00@Z. Caller 0045d1a0 sets ECX=objb,
//   pushes &local_vec, calls and does not clean the argument (RET 4).
//
// Reused canonical callee (defined by the admitted build):
//   00532a40 transform_vectors_00532a40 (allied Run848 camera-transform proof,
//            symbol ?transform_vectors_00532a40@porsche@@YAXHPBMPBXPAM@Z):
//            void __cdecl(int count, const float* source, const void* matrix,
//            float* destination); four stack args, caller cleans.
#pragma once
#include <cstdint>
namespace porsche {
void __cdecl transform_vectors_00532a40(std::int32_t count,
    const float* source, const void* matrix, float* destination);
}
