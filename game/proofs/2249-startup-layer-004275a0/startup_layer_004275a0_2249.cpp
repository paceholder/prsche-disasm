// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_004275a0_2249.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) unsigned char __cdecl callee_004275a0(void) {
    __asm {
        call sink_0041e840
        test al, al
        je L_004275a0_01f
        mov ecx, dword ptr [data_0060ca3c]
        mov eax, dword ptr [ecx]
        call dword ptr [eax + 0x18]
        cmp eax, 3
        jne L_004275a0_01f
        mov eax, 1
        ret
L_004275a0_01f:
        xor eax, eax
        ret
    }
}
}
