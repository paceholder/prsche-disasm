// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0043c720_2243.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall callee_0043c720(void* ctx, void* unused_edx, void* a1, std::uint32_t a2, int a3) {
    __asm {
        mov eax, dword ptr [esp + 0xc]
        push esi
        mov esi, dword ptr [esp + 0xc]
        push edi
        cmp eax, -1
        mov edi, ecx
        je L_0043c720_019
        and esi, 0xffff0000
        or esi, eax
L_0043c720_019:
        cmp dword ptr [edi + 4], esi
        je L_0043c720_02d
        mov ecx, dword ptr [esp + 0xc]
        push esi
        call entry_lookup_0059f7c0
        mov dword ptr [edi], eax
        mov dword ptr [edi + 4], esi
L_0043c720_02d:
        mov eax, dword ptr [edi]
        pop edi
        pop esi
        ret 0xc
    }
}
}
