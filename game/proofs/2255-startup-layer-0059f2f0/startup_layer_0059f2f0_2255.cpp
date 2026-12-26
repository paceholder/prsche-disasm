// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0059f2f0_2255.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall sink_0059f2f0(void* self, void* unused_edx, const void* source) {
    __asm {
        push esi
        push edi
        mov edi, dword ptr [esp + 0xc]
        mov esi, ecx
        mov eax, dword ptr [edi]
        mov ecx, dword ptr [esi + 4]
        mov dword ptr [esi], eax
        mov eax, dword ptr [edi + 4]
        xor eax, ecx
        and eax, 1
        xor eax, ecx
        and al, 0xfd
        mov dword ptr [esi + 4], eax
        mov ecx, dword ptr [edi + 4]
        xor ecx, eax
        and ecx, 4
        xor ecx, eax
        mov dword ptr [esi + 4], ecx
        mov eax, dword ptr [edi + 4]
        xor eax, ecx
        and eax, 0xf8
        xor eax, ecx
        mov dword ptr [esi + 4], eax
        mov ecx, dword ptr [edi + 4]
        xor eax, ecx
        and eax, 0xff
        xor eax, ecx
        mov dword ptr [esi + 4], eax
        mov ecx, dword ptr [edi + 8]
        test al, 4
        mov dword ptr [esi + 8], ecx
        mov dword ptr [esi + 0xc], 0
        je L_0059f2f0_08d
        mov edx, dword ptr [data_006afbe0]
        push offset data_005e50a4
        shr eax, 8
        push edx
        push eax
        call application_context_member_block_0059ecb0
        mov ecx, dword ptr [esi + 4]
        mov dword ptr [esi + 0xc], eax
        mov edx, dword ptr [edi + 0xc]
        shr ecx, 8
        push ecx
        push edx
        push eax
        call heap_copy_dispatch_005323e0
        add esp, 0x18
        mov eax, esi
        pop edi
        pop esi
        ret 4
L_0059f2f0_08d:
        test byte ptr [edi + 4], 2
        mov eax, dword ptr [edi + 0xc]
        je L_0059f2f0_098
        add eax, edi
L_0059f2f0_098:
        mov dword ptr [esi + 0xc], eax
        mov eax, esi
        pop edi
        pop esi
        ret 4
    }
}
}
