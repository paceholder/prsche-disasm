// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_00538040_2267.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __cdecl callee_00538040(void*) {
    __asm {
        mov ecx, dword ptr [data_005de920]
        push esi
        mov esi, dword ptr [data_005de924]
        lea eax, [ecx + esi]
        cmp eax, esi
        jb L_00538040_01c
        cmp eax, ecx
        jb L_00538040_01c
        xor edx, edx
        jmp L_00538040_021
L_00538040_01c:
        mov edx, 1
L_00538040_021:
        mov ecx, dword ptr [data_005de91c]
        mov dword ptr [data_005de920], eax
        add edx, ecx
        add eax, edx
        mov edx, dword ptr [data_005de918]
        cmp eax, ecx
        mov dword ptr [data_005de91c], eax
        sbb ecx, ecx
        neg ecx
        add ecx, edx
        add eax, ecx
        cmp eax, edx
        mov edx, dword ptr [data_005de914]
        sbb ecx, ecx
        mov dword ptr [data_005de918], eax
        neg ecx
        add ecx, edx
        add eax, ecx
        cmp eax, edx
        mov dword ptr [data_005de914], eax
        sbb ecx, ecx
        neg ecx
        lea edx, [eax + ecx]
        mov eax, dword ptr [data_005de910]
        add eax, edx
        inc esi
        mov dword ptr [data_005de924], esi
        mov dword ptr [data_005de910], eax
        pop esi
        jne L_00538040_0c0
        mov ecx, dword ptr [data_005de920]
        inc ecx
        mov dword ptr [data_005de920], ecx
        jne L_00538040_0c0
        mov ecx, dword ptr [data_005de91c]
        inc ecx
        mov dword ptr [data_005de91c], ecx
        jne L_00538040_0c0
        mov ecx, dword ptr [data_005de918]
        inc ecx
        mov dword ptr [data_005de918], ecx
        jne L_00538040_0c0
        mov ecx, dword ptr [data_005de914]
        inc ecx
        mov dword ptr [data_005de914], ecx
        jne L_00538040_0c0
        inc eax
        mov dword ptr [data_005de910], eax
L_00538040_0c0:
        ret
    }
}
}
