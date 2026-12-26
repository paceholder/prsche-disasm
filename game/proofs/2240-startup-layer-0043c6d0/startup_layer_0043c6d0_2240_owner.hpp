// Owner declarations for Run2240 (body of 0043c6d0).
//
// Original body 0043c6d0..0043c6db (12 bytes, pinned in scope-evidence.json):
//   test byte ptr [ecx + 4], 2
//   mov eax, dword ptr [ecx + 0xc]
//   je +2 (to ret)
//   add eax, ecx
//   ret
// fastcall void* callee_0043c6d0(void* self, void* unused_edx):
//   ECX=self receiver; EDX ignored; no stack args; EAX result; plain RET.
//   Returns ([ecx+0xc] + ecx) when (byte[ecx+4] & 2) != 0, else [ecx+0xc].
//   Reads only self+4 (byte) and self+0xc (dword); writes no memory; no
//   callees, no absolute data operands, no x87.
// Exact symbol: ?callee_0043c6d0@porsche@@YIPAXPAX0@Z
//   (void* __fastcall(void*, void*)), matching Run2225 owner header, fixture
//   stub and unresolved call sites.
// Target owner conflicts: 0043c6d0 absent from source/recovered/functions.json
//   and non-probe source/runs; only declared/called by Run2225 004772f0 and
//   unresolved in build-game-974.log (35 indexed callers include
//   0043c4be/0043c523/0043d897/0043e48b/0043e4cc/etc.). No ABI correction.
#pragma once
#include <cstdint>
namespace porsche {
}
