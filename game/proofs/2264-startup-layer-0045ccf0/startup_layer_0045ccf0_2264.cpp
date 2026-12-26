// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0045ccf0_2264.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __fastcall callee_0045ccf0(void*, void*, float, int) {
    __asm {
        mov eax, dword ptr [esp + 8]
        push esi
        mov esi, ecx
        mov edx, dword ptr [esi + 4]
        mov cl, byte ptr [esi]
        add edx, eax
        test cl, cl
        mov dword ptr [esi + 4], edx
        mov eax, edx
        je L_0045ccf0_023
        cmp eax, dword ptr [esi + 0xc]
        jbe L_0045ccf0_092
        mov byte ptr [esi], 0
        pop esi
        ret 8
L_0045ccf0_023:
        fld dword ptr [esp + 8]
        fcomp dword ptr [data_005b2418]
        fnstsw ax
        test ah, 1
        jne L_0045ccf0_092
        fld dword ptr [esp + 8]
        fcomp dword ptr [data_005b3ecc]
        fnstsw ax
        test ah, 1
        je L_0045ccf0_04e
        mov dword ptr [esi + 0x10], 0
        jmp L_0045ccf0_06f
L_0045ccf0_04e:
        fld dword ptr [esp + 8]
        fcomp dword ptr [data_005b2520]
        fnstsw ax
        test ah, 1
        je L_0045ccf0_068
        mov dword ptr [esi + 0x10], 1
        jmp L_0045ccf0_06f
L_0045ccf0_068:
        mov dword ptr [esi + 0x10], 2
L_0045ccf0_06f:
        call callee_005561d0
        fild dword ptr [esp + 0xc]
        mov ecx, dword ptr [esi + 0x10]
        fmul dword ptr [ecx*4 + 0x5cf0b0]
        fcompp
        fnstsw ax
        test ah, 0x41
        jne L_0045ccf0_092
        mov ecx, esi
        call callee_0045cd90
L_0045ccf0_092:
        pop esi
        ret 8
    }
}
}
