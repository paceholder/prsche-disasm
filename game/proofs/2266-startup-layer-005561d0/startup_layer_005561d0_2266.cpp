// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_005561d0_2266.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __cdecl callee_005561d0(void*) {
    __asm {
        sub esp, 8
        call callee_00538040
        and eax, 0xffff
        mov dword ptr [esp + 4], 0
        mov dword ptr [esp], eax
        fild qword ptr [esp]
        fmul dword ptr [data_005b253c]
        add esp, 8
        ret
    }
}
}
