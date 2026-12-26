// Owner declarations for Run2252 (body of 005367d0).
//
// Original body 005367d0..00536838 (105 bytes, pinned in scope-evidence.json):
//   void* __fastcall sink_005367d0(void* self, void* unused_edx, void* arg1,
//                                  std::uint32_t arg2, std::uint32_t arg3)
//   ECX=self, EDX passed through to the first callee, three stack dwords
//   consumed by RET 0xc, EAX returns self. Body: push esi; esi=self;
//   call 005379d0(&self+8, EDX); ecx=[esp+8] (arg1); eax=[esp+0xc] (arg2);
//   [self]=vtable_005bb708; push ecx; [0069de48]=eax;
//   call 0053c6c0(arg1); push eax; [self+4]=eax; call 00571a10(font);
//   xor eax,eax; add esp,8; [self+0x24]=0; [self+0x28]=0;
//   cmp byte ptr [0069de4c],al; je done;
//   call 0053e890(font,0x14,bits 0xbf000000);
//   call 0053e890(font,0x15,bits 0xbf000000); add esp,0x18;
//   done: eax=esi; pop esi; ret 0xc. arg3 is unused. No x87.
// Exact symbol: ?sink_005367d0@porsche@@YIPAXPAX00II@Z
//   (void* __fastcall(void*, void*, void*, unsigned int, unsigned int)),
//   matching Run2229 caller declaration and build-game-2251.log frontier.
// Source-level correction after gen-body: the relocated vtable store was
//   emitted as `mov dword ptr [esi], render_calibration_vtable_005bb708`
//   (memory contents) and corrected to `offset render_calibration_vtable_
//   005bb708` so the original vtable address immediate is preserved.
// Target owner conflicts: 005367d0 is indexed in functions.jsonl but absent
//   from source/recovered/functions.json and non-probe source/runs
//   definitions; declared transport-only in Run2229 owner header and
//   unresolved in build-game-2251.log. No ABI correction.
// Reused canonical declarations/providers:
//   005379d0 render_resource_node_state_ctor_005379d0 (Run536 admitted
//            provider `render_resource_node_536.cpp`; void* __fastcall(void*,
//            void*) plain RET, returns self after zero/one state writes).
//   0053c6c0 render_debug_font_create_0053c6c0 (Run793 admitted provider
//            `render_debug_font_create_793.cpp`; void* __cdecl(const void*)).
//   00571a10 render_font_prepare_00571a10 (Run787 admitted provider
//            `render_font_destroy_787.cpp`; void __cdecl(void*)).
//   0053e890 font_setstatef_0053e890 (Run671 admitted provider
//            `font_state_vec3_671.cpp`; void __cdecl(void*, int, float)).
//   0069de48 render_calibration_cookie_0069de48 (std::uint32_t, Run782
//            `render_calibrate_service_782.cpp`, canonical cell).
//   0069de4c render_calibration_flag_0069de4c (std::uint8_t, Run782 same
//            provider).
//   005bb708 render_calibration_vtable_005bb708[1] (const std::uint32_t,
//            Run787 `render_font_destroy_787.cpp`, canonical vtable array).
// New data owners: none. Exposed unowned direct callees: none.
#pragma once
#include <cstdint>
namespace porsche {
extern std::uint32_t render_calibration_cookie_0069de48;
extern std::uint8_t render_calibration_flag_0069de4c;
extern const std::uint32_t render_calibration_vtable_005bb708[1];
void* __fastcall render_resource_node_state_ctor_005379d0(void*, void*);
void* __cdecl render_debug_font_create_0053c6c0(const void* font_data);
void __cdecl render_font_prepare_00571a10(void* font);
void __cdecl font_setstatef_0053e890(void* font, std::int32_t state,
    float value);
void* __fastcall sink_005367d0(void* self, void* unused_edx, void* arg1,
    std::uint32_t arg2, std::uint32_t arg3);
}
