// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0045a910_2244.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) float __fastcall callee_0045a910(void* self, void* unused_edx, float value) {
    __asm {
        mov edx, dword ptr [ecx + 0xc]
        mov eax, dword ptr [ecx]
        fld dword ptr [_DAT_005b24a8]
        fsub dword ptr [esp + 4]
        mov ecx, dword ptr [ecx + 8]
        lea edx, [edx + edx*2]
        shl edx, 4
        fmul dword ptr [edx + eax + 0x1c]
        fld dword ptr [esp + 4]
        lea ecx, [ecx + ecx*2]
        shl ecx, 4
        fmul dword ptr [ecx + eax + 0x1c]
        faddp st(1),st
        ret 4
    }
}
}
