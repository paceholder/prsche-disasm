// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0044bf40_2254.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall sink_0044bf40(void* self, void* unused_edx, const void* source) {
    __asm {
        push esi
        push edi
        mov edi, dword ptr [esp + 0xc]
        mov esi, ecx
        push edi
        call sink_0059f2f0
        mov eax, dword ptr [edi + 0x10]
        mov dword ptr [esi + 0x10], eax
        xor eax, eax
        mov dword ptr [esi + 0x14], eax
        mov dword ptr [esi + 0x1c], eax
        mov ecx, dword ptr [edi + 0x20]
        mov dword ptr [esi + 0x28], eax
        mov dword ptr [esi + 0x2c], eax
        mov dword ptr [esi + 0x20], ecx
        mov eax, esi
        pop edi
        pop esi
        ret 4
    }
}
}
