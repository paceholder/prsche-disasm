// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_005367d0_2252.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall sink_005367d0(void* self, void* unused_edx, void* arg1, std::uint32_t arg2, std::uint32_t arg3) {
    __asm {
        push esi
        mov esi, ecx
        lea ecx, [esi + 8]
        call render_resource_node_state_ctor_005379d0
        mov ecx, dword ptr [esp + 8]
        mov eax, dword ptr [esp + 0xc]
        mov dword ptr [esi], offset render_calibration_vtable_005bb708
        push ecx
        mov dword ptr [render_calibration_cookie_0069de48], eax
        call render_debug_font_create_0053c6c0
        push eax
        mov dword ptr [esi + 4], eax
        call render_font_prepare_00571a10
        xor eax, eax
        add esp, 8
        mov dword ptr [esi + 0x24], eax
        mov dword ptr [esi + 0x28], eax
        cmp byte ptr [render_calibration_flag_0069de4c], al
        je L_005367d0_063
        mov edx, dword ptr [esi + 4]
        push 0xbf000000
        push 0x14
        push edx
        call font_setstatef_0053e890
        mov eax, dword ptr [esi + 4]
        push 0xbf000000
        push 0x15
        push eax
        call font_setstatef_0053e890
        add esp, 0x18
L_005367d0_063:
        mov eax, esi
        pop esi
        ret 0xc
    }
}
}
