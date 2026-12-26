// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_00471180_2263.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall callee_00471180(void*, void*, void*) {
    __asm {
        mov eax, dword ptr [esp + 4]
        push esi
        mov esi, ecx
        push edi
        xor ecx, ecx
        mov byte ptr [esi + 4], cl
        mov dword ptr [esi + 0xc], ecx
        mov dword ptr [esi + 0x54], ecx
        mov dword ptr [esi], 0x5b45bc
        mov dword ptr [esi + 0x10], eax
        mov edx, dword ptr [session_player_fallback_vector_005bb2b0]
        lea ecx, [esi + 0x58]
        lea edi, [esi + 0x14]
        mov dword ptr [ecx], edx
        mov edx, dword ptr [session_player_fallback_vector_005bb2b0+4]
        mov dword ptr [ecx + 4], edx
        mov edx, dword ptr [session_player_fallback_vector_005bb2b0+8]
        mov dword ptr [esi], 0x5b45e4
        mov dword ptr [ecx + 8], edx
        lea ecx, [eax + 0x28]
        add eax, 0x34
        push ecx
        push eax
        mov ecx, edi
        call startup_vtable_callee_00539cd0
        mov ecx, edi
        call callee_0053a540
        mov eax, esi
        pop edi
        pop esi
        ret 4
    }
}
}
