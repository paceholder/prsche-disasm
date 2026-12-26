// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_00466220_2246.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __fastcall callee_00466220(void* self, void* unused_edx, void* arg) {
    __asm {
        sub esp, 0xc
        mov edx, dword ptr [esp + 0x10]
        lea eax, [ecx + 0x54]
        push esi
        push edi
        mov edi, dword ptr [edx]
        mov esi, eax
        mov dword ptr [esi], edi
        mov edi, dword ptr [edx + 4]
        mov dword ptr [esi + 4], edi
        mov edx, dword ptr [edx + 8]
        mov dword ptr [esi + 8], edx
        fld dword ptr [eax]
        fchs
        fstp dword ptr [esp + 8]
        fld dword ptr [ecx + 0x58]
        fchs
        fstp dword ptr [esp + 0xc]
        fld dword ptr [ecx + 0x5c]
        lea eax, [ecx + 0x24]
        push eax
        push ecx
        lea ecx, [esp + 0x10]
        fchs
        fstp dword ptr [esp + 0x18]
        push ecx
        push 1
        call transform_vectors_00532a40
        add esp, 0x10
        pop edi
        pop esi
        add esp, 0xc
        ret 4
    }
}
}
