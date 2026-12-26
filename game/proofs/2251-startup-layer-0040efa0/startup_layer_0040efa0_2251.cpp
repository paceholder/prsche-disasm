// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0040efa0_2251.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall sink_0040efa0(void* self, void* unused_edx, unsigned int flags) {
    __asm {
        push ebx
        mov bl, byte ptr [esp + 8]
        push esi
        mov esi, ecx
        test bl, 2
        je L_0040efa0_055
        mov eax, dword ptr [esi - 4]
        push ebp
        lea ebp, [esi - 4]
        lea ecx, [eax + eax*4]
        dec eax
        lea ecx, [esi + ecx*4]
        js L_0040efa0_03f
        push edi
        lea esi, [ecx + 4]
        lea edi, [eax + 1]
L_0040efa0_024:
        mov edx, dword ptr [esi - 0x10]
        sub esi, 0x14
        push edx
        call application_release_0059f050
        mov eax, dword ptr [esi]
        push eax
        call application_release_0059f050
        add esp, 8
        dec edi
        jne L_0040efa0_024
        pop edi
L_0040efa0_03f:
        test bl, 1
        je L_0040efa0_04d
        push ebp
        call application_release_0059f050
        add esp, 4
L_0040efa0_04d:
        mov eax, ebp
        pop ebp
        pop esi
        pop ebx
        ret 4
L_0040efa0_055:
        mov ecx, dword ptr [esi + 8]
        push ecx
        call application_release_0059f050
        mov edx, dword ptr [esi + 4]
        push edx
        call application_release_0059f050
        add esp, 8
        test bl, 1
        je L_0040efa0_078
        push esi
        call application_release_0059f050
        add esp, 4
L_0040efa0_078:
        mov eax, esi
        pop esi
        pop ebx
        ret 4
    }
}
}
