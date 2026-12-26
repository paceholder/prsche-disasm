// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0059f440_2257.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) std::uint32_t __fastcall sink_0059f440(void* self, void* unused_edx, std::uint32_t a1, std::uint32_t a2, std::uint32_t a3) {
    __asm {
        push esi
        mov esi, ecx
        push edi
        mov edi, dword ptr [esp + 0x10]
        mov ecx, dword ptr [esi + 4]
        mov eax, ecx
        shr eax, 8
        cmp eax, edi
        jb L_0059f440_01d
        sub eax, edi
        cmp eax, 0x100
        jbe L_0059f440_051
L_0059f440_01d:
        test cl, 4
        je L_0059f440_032
        mov eax, dword ptr [esi + 0xc]
        test eax, eax
        je L_0059f440_032
        push eax
        call context_table_release_0059ecd0
        add esp, 4
L_0059f440_032:
        mov eax, dword ptr [esi + 4]
        push offset data_005e50a4
        or al, 4
        mov dword ptr [esi + 4], eax
        mov eax, dword ptr [data_006afbe0]
        push eax
        push edi
        call application_context_member_block_0059ecb0
        add esp, 0xc
        mov dword ptr [esi + 0xc], eax
L_0059f440_051:
        mov ecx, dword ptr [esp + 0xc]
        mov edx, dword ptr [esi + 0xc]
        push edi
        push ecx
        push edx
        call heap_copy_dispatch_005323e0
        mov eax, dword ptr [esi + 4]
        mov ecx, dword ptr [esp + 0x20]
        and eax, 0xff
        add esp, 0xc
        shl edi, 8
        or eax, edi
        mov dword ptr [esi + 8], ecx
        mov dword ptr [esi + 4], eax
        pop edi
        pop esi
        ret 0xc
    }
}
}
