// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_00483320_2245.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall callee_00483320(void* self, void* unused_edx) {
    __asm {
        mov eax, ecx
        xor ecx, ecx
        mov dword ptr [eax + 0xc], ecx
        mov dword ptr [eax + 0x10], ecx
        mov dword ptr [eax + 0x14], ecx
        mov byte ptr [eax + 0x1c], cl
        mov dword ptr [eax + 0x20], ecx
        mov dword ptr [eax + 0x24], ecx
        mov edx, dword ptr [session_player_fallback_vector_005bb2b0]
        lea ecx, [eax + 0x58]
        mov dword ptr [eax + 0x58], edx
        mov edx, dword ptr [session_player_fallback_vector_005bb2b0 + 4]
        mov dword ptr [ecx + 4], edx
        mov edx, dword ptr [session_player_fallback_vector_005bb2b0 + 8]
        mov dword ptr [ecx + 8], edx
        ret
    }
}
}
