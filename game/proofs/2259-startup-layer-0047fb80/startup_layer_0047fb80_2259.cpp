// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0047fb80_2259.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __fastcall callee_0047fb80(void*, void*, void*, void*) {
    __asm {
        sub esp, 8
        push ebx
        push ebp
        push esi
        mov esi, ecx
        push edi
        mov eax, dword ptr [esi + 4]
        mov ecx, dword ptr [esi + 8]
        cmp eax, ecx
        je L_0047fb80_05c
        test eax, eax
        je L_0047fb80_01c
        mov ecx, dword ptr [eax - 4]
        mov dword ptr [eax], ecx
L_0047fb80_01c:
        mov ebp, dword ptr [esi + 4]
        mov edx, dword ptr [esp + 0x20]
        add ebp, 4
        mov dword ptr [esi + 4], ebp
        mov edi, dword ptr [edx]
        mov esi, ebp
        lea ecx, [esi - 8]
        lea edx, [esi - 4]
        mov esi, dword ptr [esp + 0x1c]
        mov eax, ecx
        sub eax, esi
        sar eax, 2
        test eax, eax
        jle L_0047fb80_050
L_0047fb80_042:
        mov ebx, dword ptr [ecx - 4]
        sub ecx, 4
        sub edx, 4
        dec eax
        mov dword ptr [edx], ebx
        jne L_0047fb80_042
L_0047fb80_050:
        mov dword ptr [esi], edi
        pop edi
        pop esi
        pop ebp
        pop ebx
        add esp, 8
        ret 8
L_0047fb80_05c:
        sub eax, dword ptr [esi]
        sar eax, 2
        je L_0047fb80_073
        add eax, eax
        test eax, eax
        mov dword ptr [esp + 0x14], eax
        jne L_0047fb80_07b
        mov dword ptr [esp + 0x10], eax
        jmp L_0047fb80_095
L_0047fb80_073:
        mov dword ptr [esp + 0x14], 1
L_0047fb80_07b:
        mov eax, dword ptr [esp + 0x14]
        push 0
        lea ecx, [eax*4]
        push ecx
        call application_context_member_storage_004211d0
        add esp, 8
        mov dword ptr [esp + 0x10], eax
L_0047fb80_095:
        mov ecx, dword ptr [esi]
        mov edx, dword ptr [esp + 0x1c]
        mov eax, dword ptr [esp + 0x10]
        cmp ecx, edx
        je L_0047fb80_0b5
L_0047fb80_0a3:
        test eax, eax
        je L_0047fb80_0ab
        mov edi, dword ptr [ecx]
        mov dword ptr [eax], edi
L_0047fb80_0ab:
        add ecx, 4
        add eax, 4
        cmp ecx, edx
        jne L_0047fb80_0a3
L_0047fb80_0b5:
        test eax, eax
        je L_0047fb80_0c1
        mov ecx, dword ptr [esp + 0x20]
        mov ecx, dword ptr [ecx]
        mov dword ptr [eax], ecx
L_0047fb80_0c1:
        mov ecx, dword ptr [esi + 4]
        lea edi, [eax + 4]
        cmp edx, ecx
        je L_0047fb80_0e5
        mov ebx, edi
        sub ebx, eax
        lea eax, [ebx + edx - 4]
L_0047fb80_0d3:
        test edi, edi
        je L_0047fb80_0db
        mov edx, dword ptr [eax]
        mov dword ptr [edi], edx
L_0047fb80_0db:
        add eax, 4
        add edi, 4
        cmp eax, ecx
        jne L_0047fb80_0d3
L_0047fb80_0e5:
        mov eax, dword ptr [esi + 4]
        mov ebp, dword ptr [esi]
        mov dword ptr [esp + 0x1c], eax
        mov eax, dword ptr [esi + 8]
        sub eax, ebp
        mov dword ptr [esp + 0x1c], ebp
        sar eax, 2
        je L_0047fb80_144
        mov ecx, dword ptr [heap_manager_005e4fe8]
        shl eax, 2
        cmp eax, 0x100
        mov dword ptr [esp + 0x1c], eax
        lea ebx, [ecx + 0x28]
        jbe L_0047fb80_11e
        push ebp
        call context_table_release_0059ecd0
        add esp, 4
        jmp L_0047fb80_144
L_0047fb80_11e:
        mov edx, dword ptr [ebx]
        push edx
        call heap_enter_005322b0
        mov eax, dword ptr [esp + 0x20]
        dec eax
        shr eax, 3
        mov ecx, dword ptr [ebx + eax*4 + 0xc]
        mov dword ptr [ebp + 4], ecx
        mov dword ptr [ebx + eax*4 + 0xc], ebp
        mov edx, dword ptr [ebx]
        push edx
        call heap_leave_005322c0
        add esp, 8
L_0047fb80_144:
        mov eax, dword ptr [esp + 0x10]
        mov ecx, dword ptr [esp + 0x14]
        mov dword ptr [esi + 4], edi
        mov dword ptr [esi], eax
        lea edx, [eax + ecx*4]
        pop edi
        mov dword ptr [esi + 8], edx
        pop esi
        pop ebp
        pop ebx
        add esp, 8
        ret 8
    }
}
}
