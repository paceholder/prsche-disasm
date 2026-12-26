// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0053a540_2262.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void callee_0053a540() {
    __asm {
        sub esp, 0xd0
        push esi
        mov esi, ecx
        push edi
        mov ecx, 0x10
        lea edi, [esp + 0x18]
        lea eax, [esp + 0x18]
        mov dword ptr [esp + 0x14], esi
        push 4
        rep movsd
        push eax
        call callee_0053a6c0
        fst dword ptr [esp + 0x10]
        fcomp dword ptr [data_005bb89c]
        add esp, 8
        fnstsw ax
        test ah, 1
        je L_0053a540_04e
        fld dword ptr [esp + 8]
        fcomp dword ptr [data_005bb898]
        fnstsw ax
        test ah, 0x41
        je L_0053a540_0fa
L_0053a540_04e:
        push ebx
        lea ecx, [esp + 0x5c]
        push ebp
        lea edx, [esp + 0x20]
        push ecx
        push edx
        call callee_0053a650
        add esp, 8
        xor ebx, ebx
        mov dword ptr [esp + 0x18], ebx
L_0053a540_068:
        xor edi, edi
L_0053a540_06a:
        lea eax, [edi + ebx]
        and eax, 0x80000001
        jns L_0053a540_079
        dec eax
        or eax, 0xfffffffe
        inc eax
L_0053a540_079:
        mov dword ptr [esp + 0x14], 0x3f800000
        je L_0053a540_08b
        mov dword ptr [esp + 0x14], 0xbf800000
L_0053a540_08b:
        xor edx, edx
        xor esi, esi
L_0053a540_08f:
        cmp edx, ebx
        je L_0053a540_0ba
        xor ecx, ecx
        xor eax, eax
L_0053a540_097:
        cmp eax, edi
        je L_0053a540_0b1
        lea ebx, [eax + edx*4]
        lea ebp, [esi + ecx]
        inc ecx
        mov ebx, dword ptr [esp + ebx*4 + 0x60]
        mov dword ptr [esp + ebp*4 + 0xa0], ebx
        mov ebx, dword ptr [esp + 0x18]
L_0053a540_0b1:
        inc eax
        cmp eax, 4
        jl L_0053a540_097
        add esi, 4
L_0053a540_0ba:
        inc edx
        cmp edx, 4
        jl L_0053a540_08f
        lea ecx, [esp + 0xa0]
        push 3
        push ecx
        call callee_0053a6c0
        fmul dword ptr [esp + 0x1c]
        mov eax, dword ptr [esp + 0x24]
        add esp, 8
        lea edx, [edi + ebx*4]
        inc edi
        fdiv dword ptr [esp + 0x10]
        cmp edi, 4
        fstp dword ptr [eax + edx*4]
        jl L_0053a540_06a
        inc ebx
        cmp ebx, 4
        mov dword ptr [esp + 0x18], ebx
        jl L_0053a540_068
        pop ebp
        pop ebx
L_0053a540_0fa:
        pop edi
        pop esi
        add esp, 0xd0
        ret
    }
}
}
