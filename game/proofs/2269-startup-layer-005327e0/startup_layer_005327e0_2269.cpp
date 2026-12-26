// Complete instruction-preserving C++/MSVC-x86 translation of one original body.
#include "startup_layer_005327e0_2269.hpp"
#if !defined(_MSC_VER) || !defined(_M_IX86)
#error Original instruction ABI requires MSVC x86
#endif
namespace porsche {
__declspec(naked) double __cdecl math_fsin_tau_005327e0(float turns) {
    __asm {
        fld dword ptr [esp + 4]
        fmul qword ptr [data_005bb2c0]
        fsin
        ret
    }
}
}
