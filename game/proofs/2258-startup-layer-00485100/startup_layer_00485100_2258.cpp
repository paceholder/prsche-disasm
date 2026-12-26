// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_00485100_2258.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall sink_00485100(void* self, void* unused_edx, const void* source, unsigned int scale) {
    __asm {
        mov eax, dword ptr [esp + 4]
        sub esp, 0x18
        lea edx, [ecx + 0xc]
        mov dword ptr [ecx], 0x5b484c
        push ebx
        push ebp
        push esi
        mov esi, eax
        push edi
        mov edi, edx
        mov ebx, dword ptr [esi]
        mov dword ptr [edi], ebx
        mov ebx, dword ptr [esi + 4]
        mov dword ptr [edi + 4], ebx
        mov ebx, dword ptr [esi + 8]
        mov dword ptr [edi + 8], ebx
        mov esi, dword ptr [esi + 0xc]
        mov dword ptr [edi + 0xc], esi
        lea edi, [eax + 0x10]
        lea esi, [ecx + 0x1c]
        mov eax, edi
        mov ebx, esi
        mov ebp, dword ptr [eax]
        mov dword ptr [ebx], ebp
        mov ebp, dword ptr [eax + 4]
        mov dword ptr [ebx + 4], ebp
        mov ebp, dword ptr [eax + 8]
        mov dword ptr [ebx + 8], ebp
        mov eax, dword ptr [eax + 0xc]
        mov dword ptr [ebx + 0xc], eax
        fld dword ptr [edx]
        fcomp dword ptr [esi]
        fnstsw ax
        test ah, 1
        je L_00485100_05d
        fld dword ptr [edx]
        jmp L_00485100_05f
L_00485100_05d:
        fld dword ptr [esi]
L_00485100_05f:
        fld dword ptr [edx]
        fcomp dword ptr [esi]
        fnstsw ax
        test ah, 0x41
        jne L_00485100_06e
        fld dword ptr [edx]
        jmp L_00485100_070
L_00485100_06e:
        fld dword ptr [esi]
L_00485100_070:
        fld dword ptr [ecx + 0x14]
        fcomp dword ptr [ecx + 0x24]
        fnstsw ax
        test ah, 1
        je L_00485100_082
        mov eax, dword ptr [ecx + 0x14]
        jmp L_00485100_085
L_00485100_082:
        mov eax, dword ptr [ecx + 0x24]
L_00485100_085:
        fld dword ptr [ecx + 0x14]
        fcomp dword ptr [ecx + 0x24]
        mov dword ptr [esp + 0x24], eax
        fnstsw ax
        test ah, 0x41
        jne L_00485100_09b
        mov eax, dword ptr [ecx + 0x14]
        jmp L_00485100_09e
L_00485100_09b:
        mov eax, dword ptr [ecx + 0x24]
L_00485100_09e:
        fsub st,st(1)
        mov dword ptr [esp + 0x18], eax
        fcomp dword ptr [startup_limit_005b242c]
        fnstsw ax
        test ah, 0x41
        fstp st(0)
        je L_00485100_0c8
        fld dword ptr [esp + 0x18]
        fsub dword ptr [esp + 0x24]
        fcomp dword ptr [startup_limit_005b242c]
        fnstsw ax
        test ah, 0x41
        jne L_00485100_0e8
L_00485100_0c8:
        mov eax, dword ptr [edi]
        fld dword ptr [esi]
        fadd dword ptr [_DAT_005b24a8]
        mov dword ptr [edx], eax
        mov eax, dword ptr [edi + 4]
        mov dword ptr [edx + 4], eax
        mov eax, dword ptr [edi + 8]
        mov dword ptr [edx + 8], eax
        mov eax, dword ptr [edi + 0xc]
        fstp dword ptr [esi]
        mov dword ptr [edx + 0xc], eax
L_00485100_0e8:
        mov dx, word ptr [esp + 0x30]
        pop edi
        pop esi
        pop ebp
        mov byte ptr [ecx + 4], 2
        mov word ptr [ecx + 8], dx
        mov eax, ecx
        pop ebx
        add esp, 0x18
        ret 8
    }
}
}
