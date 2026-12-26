// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_00443730_2248.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall callee_00443730(void* self, void* unused_edx, void* out) {
    __asm {
        xor edx, edx
        cmp ecx, edx
        je L_00443730_019
        mov eax, dword ptr [esp + 4]
        add ecx, 0xc
        mov dword ptr [eax], ecx
        mov byte ptr [eax + 4], dl
        mov word ptr [eax + 6], dx
        ret 4
L_00443730_019:
        mov eax, dword ptr [esp + 4]
        xor ecx, ecx
        mov dword ptr [eax], ecx
        mov byte ptr [eax + 4], dl
        mov word ptr [eax + 6], dx
        ret 4
    }
}
}
