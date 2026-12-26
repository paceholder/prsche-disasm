// Owner declarations for Run2253 (body of 0050df80).
//
// Original body 0050df80..0050dff5 (117 bytes, pinned in scope-evidence.json):
//   void* __fastcall sink_0050df80(void* self, void* unused_edx)
//   ECX=self, EDX ignored, plain RET (no stack arguments), EAX returns self.
//   Body: push ecx/ebp/esi/edi; esi=self; [self]=0;
//   eax=[heap_manager_005e4fe8]; ecx=[eax+0x28]; edi=eax+0x28;
//   heap_enter_005322b0(ecx); eax=[edi+0x18]; add esp,4; if eax==0:
//   application_context_new_head_0059eeb0(3,0); add esp,8;
//   ebp=[edi+0x18]; edx=[ebp+4]; [edi+0x18]=edx; eax=[edi];
//   heap_leave_005322c0(eax);
//   cl = byte ptr [esp+0x13] (top byte of the entry `push ecx` slot, i.e.
//   bits 24..31 of the entry ECX/self pointer);
//   [self]=ebp; [self+4]=0; byte [self+8]=cl; byte [ebp]=0;
//   edx=[self]; add esp,4; [edx+4]=0; eax=[self]; pop edi; [eax+8]=eax;
//   eax=[self]; [eax+0xc]=eax; eax=esi; pop esi; pop ebp; pop ecx; ret.
//   No x87. Note the `[edi+0x18]` field is manager+0x40
//   (0x28 + 0x0c + 3*4), the kind=3 free-list head refilled by
//   application_context_new_head_0059eeb0(3,0).
// Exact symbol: ?sink_0050df80@porsche@@YIPAXPAX0@Z
//   (void* __fastcall(void*, void*)), matching Run2229 caller declaration
//   and build-game-2252.log frontier.
// Target owner conflicts: 0050df80 is indexed in functions.jsonl but absent
//   from source/recovered/functions.json and non-probe source/runs
//   definitions; exposed by Run2229 and unresolved in build-game-2252.log.
//   No ABI correction.
// Reused canonical declarations/providers:
//   005322b0 heap_enter_005322b0 (void __cdecl(void*); porsche/heap.hpp,
//            admitted heap_locks provider).
//   005322c0 heap_leave_005322c0 (void __cdecl(void*); same provider).
//   0059eeb0 application_context_new_head_0059eeb0 (void __cdecl(uint32,
//            uint32); porsche/application_context_base.hpp, admitted
//            context_ranges provider).
//   005e4fe8 heap_manager_005e4fe8 (void*, exact symbol
//            ?heap_manager_005e4fe8@porsche@@3PAXA; defined by Run1068
//            closure_data_1068.cpp; same canonical cell used by Runs2196,
//            2229, 2231).
// New data owners: none. Exposed unowned direct callees: none.
#pragma once
#include <cstdint>
#include "porsche/heap.hpp"
#include "porsche/application_context_base.hpp"
namespace porsche {
extern void* heap_manager_005e4fe8;
void* __fastcall sink_0050df80(void* self, void* unused_edx);
}
