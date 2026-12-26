// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0053a650_2260.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __cdecl callee_0053a650(void*, void*) {
    __asm {
        mov eax, dword ptr [esp + 4]
        mov ecx, dword ptr [esp + 8]
        mov edx, dword ptr [eax]
        mov dword ptr [ecx], edx
        mov edx, dword ptr [eax + 0x10]
        mov dword ptr [ecx + 4], edx
        mov edx, dword ptr [eax + 0x20]
        mov dword ptr [ecx + 8], edx
        mov edx, dword ptr [eax + 0x30]
        mov dword ptr [ecx + 0xc], edx
        mov edx, dword ptr [eax + 4]
        mov dword ptr [ecx + 0x10], edx
        mov edx, dword ptr [eax + 0x14]
        mov dword ptr [ecx + 0x14], edx
        mov edx, dword ptr [eax + 0x24]
        mov dword ptr [ecx + 0x18], edx
        mov edx, dword ptr [eax + 0x34]
        mov dword ptr [ecx + 0x1c], edx
        mov edx, dword ptr [eax + 8]
        mov dword ptr [ecx + 0x20], edx
        mov edx, dword ptr [eax + 0x18]
        mov dword ptr [ecx + 0x24], edx
        mov edx, dword ptr [eax + 0x28]
        mov dword ptr [ecx + 0x28], edx
        mov edx, dword ptr [eax + 0x38]
        mov dword ptr [ecx + 0x2c], edx
        mov edx, dword ptr [eax + 0xc]
        mov dword ptr [ecx + 0x30], edx
        mov edx, dword ptr [eax + 0x1c]
        mov dword ptr [ecx + 0x34], edx
        mov edx, dword ptr [eax + 0x2c]
        mov dword ptr [ecx + 0x38], edx
        mov eax, dword ptr [eax + 0x3c]
        mov dword ptr [ecx + 0x3c], eax
        ret
    }
}
}
