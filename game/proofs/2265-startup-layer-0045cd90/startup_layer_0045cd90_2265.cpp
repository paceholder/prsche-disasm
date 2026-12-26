// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0045cd90_2265.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __fastcall callee_0045cd90(void*, void*, float, int) {
    __asm {
        push ebp
        mov ebp, esp
        sub esp, 0x1c
        push esi
        mov esi, ecx
        push edi
        mov eax, dword ptr [esi + 0x18]
        mov ecx, dword ptr [eax + 0x104]
        mov edx, dword ptr [ecx + 0x40]
        mov dword ptr [ebp - 8], edx
        fld dword ptr [ebp - 8]
        fmul dword ptr [render_surface_half_005b23f0]
        fstp dword ptr [ebp - 4]
        call callee_005561d0
        fadd dword ptr [_DAT_005b24a8]
        mov eax, dword ptr [esi + 4]
        mov dword ptr [esi + 8], eax
        fmul dword ptr [data_005b26f0]
        fstp dword ptr [ebp - 0x10]
        fld dword ptr [ebp - 0x10]
        fistp dword ptr [ebp - 0xc]
        mov ecx, dword ptr [ebp - 0xc]
        mov edx, dword ptr [esi + 4]
        mov edi, dword ptr [esi + 0x10]
        add ecx, edx
        mov dword ptr [esi + 0xc], ecx
        shl edi, 2
        call callee_005561d0
        fmul dword ptr [edi + 0x5cf0d4]
        fadd dword ptr [edi + 0x5cf0c8]
        fmul dword ptr [ebp - 4]
        fstp dword ptr [ebp - 0xc]
        call callee_005561d0
        fstp dword ptr [ebp - 0x10]
        mov edi, dword ptr [ebp - 0x10]
        push edi
        call math_fcos_tau_005327f0
        fstp dword ptr [ebp - 0x14]
        push edi
        call math_fsin_tau_005327e0
        fmul dword ptr [ebp - 0xc]
        add esp, 8
        fstp dword ptr [ebp - 0x1c]
        fld dword ptr [ebp - 0x14]
        fmul dword ptr [ebp - 0xc]
        fstp dword ptr [ebp - 0x18]
        fld dword ptr [ebp - 0x10]
        fmul dword ptr [data_005b3ed0]
        fstp dword ptr [ebp - 0x14]
        fld dword ptr [ebp - 0x14]
        fistp dword ptr [ebp - 0x10]
        call callee_005561d0
        fcomp dword ptr [data_005b2604]
        fnstsw ax
        test ah, 1
        je L_0045cd90_0d4
        mov eax, dword ptr [esi + 0x10]
        mov edx, dword ptr [ebp - 0x10]
        push edx
        mov ecx, dword ptr [eax*4 + 0x5cf104]
        push ecx
        call callee_004a8340
        add esp, 8
L_0045cd90_0d4:
        fld dword ptr [ebp - 4]
        fsub dword ptr [ebp - 0x1c]
        mov edx, 0x41700000
        fdiv dword ptr [ebp - 8]
        fmul dword ptr [data_005b243c]
        fst dword ptr [esi + 0x1c]
        fld dword ptr [ebp - 0x18]
        fadd dword ptr [ebp - 4]
        fdiv dword ptr [ebp - 8]
        fmul dword ptr [data_005b243c]
        fst dword ptr [ebp - 0x14]
        fstp dword ptr [esi + 0x20]
        fcomp dword ptr [data_005b243c]
        fnstsw ax
        test ah, 1
        jne L_0045cd90_110
        mov dword ptr [esi + 0x1c], edx
L_0045cd90_110:
        fld dword ptr [esi + 0x1c]
        fcomp dword ptr [rectangle_zero_005b23f8]
        xor ecx, ecx
        fnstsw ax
        test ah, 1
        je L_0045cd90_125
        mov dword ptr [esi + 0x1c], ecx
L_0045cd90_125:
        fld dword ptr [ebp - 0x14]
        fcomp dword ptr [data_005b243c]
        fnstsw ax
        test ah, 1
        jne L_0045cd90_138
        mov dword ptr [esi + 0x20], edx
L_0045cd90_138:
        fld dword ptr [esi + 0x20]
        fcomp dword ptr [rectangle_zero_005b23f8]
        fnstsw ax
        test ah, 1
        je L_0045cd90_14b
        mov dword ptr [esi + 0x20], ecx
L_0045cd90_14b:
        mov byte ptr [esi], 1
        pop edi
        pop esi
        mov esp, ebp
        pop ebp
        ret
    }
}
}
