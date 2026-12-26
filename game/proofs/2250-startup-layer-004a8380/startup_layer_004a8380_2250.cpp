// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_004a8380_2250.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __cdecl callee_004a8380(void) {
    __asm {
        mov eax, dword ptr [sim_audio_word_00656494]
        test eax, eax
        jle L_004a8380_025
        mov ecx, eax
        mov eax, dword ptr [sim_audio_word_00656834]
        push 0
        dec ecx
        push eax
        push 0
        mov dword ptr [sim_audio_word_00656494], ecx
        call application_sim_boundary_004a8570
        add esp, 0xc
        ret
L_004a8380_025:
        mov eax, dword ptr [sim_audio_word_00656834]
        cmp eax, -1
        jle L_004a8380_05b
        mov ecx, dword ptr [sim_audio_word_00656498]
        mov edx, dword ptr [application_audio_records_006564a0+0x50]
        push 0x7f
        push 0x10000
        push 0x40
        push 0x7f
        push ecx
        push eax
        push edx
        call sink_004a98e0
        add esp, 0x1c
        mov dword ptr [sim_audio_word_00656834], 0xffffffff
L_004a8380_05b:
        ret
    }
}
}
