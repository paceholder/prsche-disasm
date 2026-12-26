// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_005ac154_2242.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __cdecl callee_005ac154(void) {
    __asm {
        cmp dword ptr [time_init_guard_006aff90], 0
        jne L_005ac154_02d
        push 0xb
        call exit_registry_lock_api_005a4ba4
        cmp dword ptr [time_init_guard_006aff90], 0
        pop ecx
        jne L_005ac154_025
        call callee_005ac182
        inc dword ptr [time_init_guard_006aff90]
L_005ac154_025:
        push 0xb
        call exit_registry_unlock_api_005a4c05
        pop ecx
L_005ac154_02d:
        ret
    }
}
}
