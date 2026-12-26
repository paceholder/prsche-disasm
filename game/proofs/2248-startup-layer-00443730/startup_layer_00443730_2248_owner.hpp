// Owner declarations for Run2248 (body of 00443730).
//
// Original body 00443730..0044375a (43 bytes, pinned in scope-evidence.json):
//   fastcall void* callee_00443730(void* self, void* unused_edx, void* out):
//   ECX=self receiver (may be null), EDX ignored, one stack out pointer at
//   [esp+4] consumed by RET 4, result in EAX.
//   xor edx,edx; cmp ecx,edx; je null_path.
//   Non-null path: eax=out; ecx=self+0xc; [out]=ecx; byte[out+4]=0;
//   word[out+6]=0; return EAX=out; RET 4.
//   Null path: eax=out; ecx=0; [out]=0; byte[out+4]=0; word[out+6]=0;
//   return EAX=out; RET 4.
//   Byte [out+5] and all other bytes are untouched. No callees, absolute data
//   operands or x87.
// Exact symbol: ?callee_00443730@porsche@@YIPAXPAX00@Z
//   (void* __fastcall(void*, void*, void*)), matching Run2232 owner header and
//   unresolved frontier reference (called by Run2232 body 004430a0).
// Target owner conflicts: 00443730 absent from functions.json and non-probe
//   source/runs definitions; exposed by Run2232 and unresolved in
//   build-game-2247.log. No ABI correction.
// Reused canonical declarations/providers: none (no callees or data cells).
#pragma once
namespace porsche {
void* __fastcall callee_00443730(void* self, void* unused_edx, void* out);
}
