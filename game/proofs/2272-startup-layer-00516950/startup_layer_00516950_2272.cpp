// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_00516950_2272.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) void __fastcall callee_00516950(void*, void*) {
    __asm {
        ret
    }
}
}
