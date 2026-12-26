// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0053a6c0_2261.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __cdecl callee_0053a6c0() {
    __asm {
        sub esp, 0x4c
        push edi
        mov edi, dword ptr [esp + 0x58]
        cmp edi, 1
        jne L_0053a6c0_018
        mov eax, dword ptr [esp + 0x54]
        pop edi
        fld dword ptr [eax]
        add esp, 0x4c
        ret
L_0053a6c0_018:
        push ebx
        xor ebx, ebx
        test edi, edi
        mov dword ptr [esp + 0xc], 0
        mov dword ptr [esp + 8], 0x3f800000
        mov dword ptr [esp + 0x10], ebx
        jle L_0053a6c0_0b0
        push ebp
        mov ebp, dword ptr [esp + 0x5c]
        push esi
        mov dword ptr [esp + 0x60], ebp
L_0053a6c0_03d:
        xor edx, edx
        xor esi, esi
L_0053a6c0_041:
        xor ecx, ecx
        test edx, edx
        je L_0053a6c0_06c
        xor eax, eax
L_0053a6c0_049:
        cmp eax, ebx
        je L_0053a6c0_064
        lea edi, [eax + edx*4]
        lea ebx, [esi + ecx]
        inc ecx
        mov edi, dword ptr [ebp + edi*4]
        mov dword ptr [esp + ebx*4 + 0x1c], edi
        mov edi, dword ptr [esp + 0x64]
        mov ebx, dword ptr [esp + 0x18]
L_0053a6c0_064:
        inc eax
        cmp eax, edi
        jl L_0053a6c0_049
        add esi, 4
L_0053a6c0_06c:
        inc edx
        cmp edx, edi
        jl L_0053a6c0_041
        lea ecx, [edi - 1]
        lea edx, [esp + 0x1c]
        push ecx
        push edx
        call callee_0053a6c0
        mov eax, dword ptr [esp + 0x68]
        add esp, 8
        inc ebx
        fmul dword ptr [eax]
        add eax, 4
        cmp ebx, edi
        mov dword ptr [esp + 0x18], ebx
        mov dword ptr [esp + 0x60], eax
        fmul dword ptr [esp + 0x10]
        fadd dword ptr [esp + 0x14]
        fstp dword ptr [esp + 0x14]
        fld dword ptr [esp + 0x10]
        fchs
        fstp dword ptr [esp + 0x10]
        jl L_0053a6c0_03d
        pop esi
        pop ebp
L_0053a6c0_0b0:
        fld dword ptr [esp + 0xc]
        pop ebx
        pop edi
        add esp, 0x4c
        ret
    }
}
}
