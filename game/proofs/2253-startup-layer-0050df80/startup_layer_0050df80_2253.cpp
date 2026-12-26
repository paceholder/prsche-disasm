// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_0050df80_2253.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __fastcall sink_0050df80(void* self, void* unused_edx) {
    __asm {
        push ecx
        push ebp
        push esi
        mov esi, ecx
        push edi
        mov dword ptr [esi], 0
        mov eax, dword ptr [heap_manager_005e4fe8]
        mov ecx, dword ptr [eax + 0x28]
        lea edi, [eax + 0x28]
        push ecx
        call heap_enter_005322b0
        mov eax, dword ptr [edi + 0x18]
        add esp, 4
        test eax, eax
        jne L_0050df80_033
        push 0
        push 3
        call application_context_new_head_0059eeb0
        add esp, 8
L_0050df80_033:
        mov ebp, dword ptr [edi + 0x18]
        mov edx, dword ptr [ebp + 4]
        mov dword ptr [edi + 0x18], edx
        mov eax, dword ptr [edi]
        push eax
        call heap_leave_005322c0
        mov cl, byte ptr [esp + 0x13]
        mov dword ptr [esi], ebp
        mov dword ptr [esi + 4], 0
        mov byte ptr [esi + 8], cl
        mov byte ptr [ebp], 0
        mov edx, dword ptr [esi]
        add esp, 4
        mov dword ptr [edx + 4], 0
        mov eax, dword ptr [esi]
        pop edi
        mov dword ptr [eax + 8], eax
        mov eax, dword ptr [esi]
        mov dword ptr [eax + 0xc], eax
        mov eax, esi
        pop esi
        pop ebp
        pop ecx
        ret
    }
}
}
