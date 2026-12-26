// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0059f3a0_2256.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall sink_0059f3a0(void* self, void* unused_edx, std::uint32_t a1, std::uint32_t a2, std::uint32_t a3, std::uint32_t a4, std::uint32_t a5) {
    __asm {
        mov eax, dword ptr [esp + 0x10]
        push esi
        mov esi, ecx
        mov ecx, dword ptr [esp + 0x18]
        cmp ecx, -1
        je L_0059f3a0_017
        and eax, 0xffff0000
        or eax, ecx
L_0059f3a0_017:
        mov dword ptr [esi], eax
        mov eax, dword ptr [esi + 4]
        mov dword ptr [esp + 0x14], eax
        xor eax, eax
        cmp ecx, -1
        mov ecx, dword ptr [esp + 0xc]
        mov edx, dword ptr [esp + 0x10]
        mov dword ptr [esi + 0xc], 0
        setne al
        and eax, 1
        mov dword ptr [esi + 8], edx
        shl ecx, 8
        or eax, ecx
        push offset data_005e50a4
        or al, 4
        mov dword ptr [esi + 4], eax
        mov ecx, dword ptr [data_006afbe0]
        shr eax, 8
        push ecx
        push eax
        call application_context_member_block_0059ecb0
        mov edx, dword ptr [esi + 4]
        mov ecx, dword ptr [esp + 0x14]
        shr edx, 8
        push edx
        push ecx
        push eax
        mov dword ptr [esi + 0xc], eax
        call heap_copy_dispatch_005323e0
        add esp, 0x18
        mov eax, esi
        pop esi
        ret 0x14
    }
}
}
