// Owner declarations for Run2244 (body of 0045a910).
//
// Original body 0045a910..0045a93e (47 bytes, exact SHA-256 in
// scope-evidence.json):
//   mov edx,[ecx+0xc]; mov eax,[ecx]; fld dword ptr [005b24a8];
//   fsub dword ptr [esp+4]; mov ecx,[ecx+8]; lea edx,[edx+edx*2];
//   shl edx,4; fmul dword ptr [edx+eax+0x1c]; fld dword ptr [esp+4];
//   lea ecx,[ecx+ecx*2]; shl ecx,4; fmul dword ptr [ecx+eax+0x1c];
//   faddp st(1),st; ret 4.
//   fastcall ECX=receiver self, EDX ignored, one stack float consumed by RET 4,
//   result in ST0: interpolates base[48*[self+0xc]+0x1c] and
//   base[48*[self+8]+0x1c] with weight t as (1-t)*A + t*B, where 1-t comes
//   from the read-only global 1.0f at 005b24a8. Caller 0045d030 pushes the
//   float, sets ECX=[self+0x48], calls and captures ST0 with fstp; the exact
//   frontier symbol is ?callee_0045a910@porsche@@YIMPAX0M@Z.
//
// Reused canonical data owner (defined by the admitted build):
//   005b24a8 global ::_DAT_005b24a8 (Run221 original .orig$fc read-only float
//            1.0f, raw 0x3f800000; symbol ?_DAT_005b24a8@@3MA).
#pragma once
extern float _DAT_005b24a8;
