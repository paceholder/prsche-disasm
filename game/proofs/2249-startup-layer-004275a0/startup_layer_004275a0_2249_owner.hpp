// Owner declarations for Run2249 (body of 004275a0).
//
// Original body 004275a0..004275c1 (34 bytes, pinned in scope-evidence.json):
//   unsigned char __cdecl callee_004275a0(void): no stack args, plain RET,
//   result in AL (full EAX written on both paths); ECX/EDX are scratch inputs.
//   call 0041e840; test al,al; je false; mov ecx,[0060ca3c]; mov eax,[ecx];
//   call [eax+0x18]; cmp eax,3; jne false; mov eax,1; ret; false: xor eax,eax;
//   ret. The body invokes 0041e840 and, when its byte result is nonzero,
//   dispatches the +0x18 virtual method on the object pointed to by global
//   0060ca3c and returns 1 iff that method returns exactly 3, else 0. No x87.
// Exact symbol: ?callee_004275a0@porsche@@YAEXZ
//   (unsigned char __cdecl(void)), matching Run2233 owner header/fixture stub
//   and the exposed frontier reference (called by Run2233 body 00468ca0).
// Target owner conflicts: 004275a0 is indexed in functions.jsonl but absent
//   from source/recovered/functions.json and non-probe source/runs definitions;
//   exposed by Run2233 and unresolved in build-game-2248.log. No ABI correction.
// Reused canonical declarations/providers:
//   0041e840 sink_0041e840 (Run1795, unsigned int __cdecl(void)): 6-byte body
//            writes AL from zero-filled BSS byte data_0060c970 and returns;
//            canonical provider iterations/.../1795-startup-layer-0041e840.
// New data cell (no prior canonical owner or header declaration):
//   0060ca3c data_0060ca3c (void*): zero-filled .data virtual-tail pointer
//            cell. References: WRITE 004249f9 in 00424460; READ/WRITE
//            00425439/00425455 in 00425330; READ 00427455/004274f4 in
//            004273b0, 00427573/0042758f in 00427550, and 004275a9 in this
//            body. Ghidra DAT_0060ca3c. Stored in canonical
//            game/src/startup_data_owners_2195.cpp as void* data_0060ca3c.
// Exposed unowned direct callees on admission: none (0041e840 is owned).
#pragma once
#include <cstdint>
namespace porsche {
extern void* data_0060ca3c;
unsigned int __cdecl sink_0041e840();
}
