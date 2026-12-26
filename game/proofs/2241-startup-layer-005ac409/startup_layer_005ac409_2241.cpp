// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_005ac409_2241.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) unsigned int __cdecl callee_005ac409(void* out) {
    __asm {
        push esi
        push 0xb
        call exit_registry_lock_api_005a4ba4
        push dword ptr [esp + 0xc]
        call callee_005ac42a
        push 0xb
        mov esi, eax
        call exit_registry_unlock_api_005a4c05
        add esp, 0xc
        mov eax, esi
        pop esi
        ret
    }
}
}
