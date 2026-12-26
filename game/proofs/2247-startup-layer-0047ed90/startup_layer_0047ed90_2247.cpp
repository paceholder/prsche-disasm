// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0047ed90_2247.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall callee_0047ed90(void* self, void* unused_edx, unsigned int key) {
    __asm {
        mov eax, dword ptr [ecx]
        push ebx
        push ebp
        push esi
        test eax, eax
        push edi
        je L_0047ed90_051
        mov edi, dword ptr [esp + 0x14]
        test edi, edi
        je L_0047ed90_051
        mov edx, dword ptr [eax + 4]
        mov ebx, dword ptr [eax]
        sub edx, ebx
        xor ecx, ecx
        sar edx, 2
        je L_0047ed90_03c
        mov esi, ebx
        mov edx, esi
L_0047ed90_024:
        mov ebx, dword ptr [edx]
        cmp dword ptr [ebx], edi
        je L_0047ed90_047
        mov ebx, dword ptr [eax + 4]
        mov ebp, dword ptr [eax]
        sub ebx, ebp
        inc ecx
        sar ebx, 2
        add edx, 4
        cmp ecx, ebx
        jb L_0047ed90_024
L_0047ed90_03c:
        mov eax, dword ptr [eax]
        pop edi
        pop esi
        pop ebp
        mov eax, dword ptr [eax]
        pop ebx
        ret 4
L_0047ed90_047:
        mov eax, dword ptr [esi + ecx*4]
        pop edi
        pop esi
        pop ebp
        pop ebx
        ret 4
L_0047ed90_051:
        pop edi
        pop esi
        pop ebp
        xor eax, eax
        pop ebx
        ret 4
    }
}
}
