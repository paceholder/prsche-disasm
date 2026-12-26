// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_004a8340_2268.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void* __cdecl callee_004a8340() {
    __asm {
        call callee_00538040
        xor edx, edx
        mov ecx, 9
        div ecx
        mov ecx, dword ptr [esp + 4]
        mov eax, 0x87
        sub eax, ecx
        mov dword ptr [sim_audio_word_00656494], eax
        add edx, 0x3df
        mov dword ptr [sim_audio_word_00656834], edx
        mov edx, dword ptr [esp + 8]
        mov dword ptr [sim_audio_word_00656498], edx
        ret
    }
}
}
