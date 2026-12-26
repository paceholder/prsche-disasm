// Owner declarations for Run2250 (body of 004a8380).
//
// Original body 004a8380..004a83db (92 bytes, pinned in scope-evidence.json):
//   void __cdecl callee_004a8380(void): no args, plain RET, void.
//   eax=[00656494]; if (signed eax > 0) { ecx=eax; eax=[00656834];
//   push 0; push eax; push 0; [00656494]=ecx-1; call 004a8570; add esp,0xc;
//   ret; } else { eax=[00656834]; if (signed eax > -1) { ecx=[00656498];
//   edx=[006564f0]; push 7f,10000,40,7f,ecx,eax,edx; call 004a98e0;
//   add esp,0x1c; [00656834]=-1; } ret; } No x87; no stack args.
// Exact symbol: ?callee_004a8380@porsche@@YAXXZ
//   (void __cdecl(void)), matching Run2235 owner header/call site and the
//   build-2249 unresolved frontier reference.
// Target owner conflicts: 004a8380 is indexed in functions.jsonl but absent
//   from source/recovered/functions.json and non-probe source/runs definitions;
//   exposed by Run2235 and unresolved in build-game-2249.log. No ABI correction.
// Reused canonical declarations/providers:
//   004a8570 application_sim_boundary_004a8570 (Run691/Run790,
//            std::int32_t __cdecl(int32,int32,int32)): 239-byte provider
//            admitted in iterations/runs/790-sim-audio-queue-and-record-evict.
//   00656494 sim_audio_word_00656494 (std::uint32_t, Run981 boundary state)
//   00656498 sim_audio_word_00656498 (std::uint32_t, Run981 boundary state)
//   00656834 sim_audio_word_00656834 (std::int32_t, Run981 boundary state)
//   006564f0 = application_audio_records_006564a0[5].raw_00
//            (std::uint32_t, canonical run128 application_services.cpp record
//            array at 006564a0, 8 x 0x10 bytes; Run981 helper 004a8660 also
//            writes this field). No separate storage created.
// Already-exposed unowned direct callee (no new name):
//   004a98e0 sink_004a98e0: std::uint32_t __cdecl with seven dword arguments;
//            808-byte indexed body 004a98e0..004a9c07; Run1940 already declared
//            this exact seven-argument ABI in startup_layer_004aae50_1940_owner.hpp
//            and build-game-2249.log already lists the name as unresolved.
// No new data owner or owner conflict; no exposed unowned name beyond 004a98e0.
#pragma once
#include <cstdint>
#include "porsche/application_services.hpp"
namespace porsche {
extern std::uint32_t sim_audio_word_00656494;
extern std::uint32_t sim_audio_word_00656498;
extern std::int32_t sim_audio_word_00656834;
std::int32_t __cdecl application_sim_boundary_004a8570(std::int32_t first,
    std::int32_t second, std::int32_t flag);
std::uint32_t __cdecl sink_004a98e0(std::uint32_t a, std::uint32_t b,
    std::uint32_t c, std::uint32_t d, std::uint32_t e, std::uint32_t f,
    std::uint32_t g);
}
