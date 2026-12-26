// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0043c6d0_2240.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall callee_0043c6d0(void* self, void* unused_edx) {
    __asm {
        test byte ptr [ecx + 4], 2
        mov eax, dword ptr [ecx + 0xc]
        je L_0043c6d0_00b
        add eax, ecx
L_0043c6d0_00b:
        ret
    }
}
}
