// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_00473100_2271.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __fastcall callee_00473100(void*, void*) {
    __asm {
        mov eax, ecx
        mov edx, 0x3f800000
        mov cx, word ptr [esp + 4]
        mov word ptr [eax], cx
        xor ecx, ecx
        mov byte ptr [eax + 2], cl
        mov dword ptr [eax + 4], 0xffffffff
        mov byte ptr [eax + 8], cl
        mov byte ptr [eax + 9], cl
        mov byte ptr [eax + 0xa], cl
        mov word ptr [eax + 0x24], cx
        mov dword ptr [eax + 0x28], ecx
        mov dword ptr [eax + 0x2c], ecx
        mov dword ptr [eax + 0x14], ecx
        mov dword ptr [eax + 0xc], ecx
        mov dword ptr [eax + 0x10], edx
        mov dword ptr [eax + 0x1c], ecx
        mov dword ptr [eax + 0x18], ecx
        mov dword ptr [eax + 0x20], edx
        ret 4
    }
}
}
