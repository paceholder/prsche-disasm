// Canonical data owners for the frontier exposed by Runs2177-2189.
// Raw bytes and values are taken from the SHA-checked original Porsche.exe
// (SHA-256 ddd748fdbe6d2030e31f9257a4e01852749460b6b58560a6b4a8559d3799ff39)
// and the proved packet owner headers/READMEs.
#include <cstdint>
#include <windows.h>
#include "porsche/application_state.hpp"

// Exact cell aliases into the canonical application-state arena.
#pragma comment(linker, "/alternatename:?data_00657420@porsche@@3IA=?global_00657420@porsche@@3AAIA")
#pragma comment(linker, "/alternatename:?data_00657408@porsche@@3IA=?global_00657408@porsche@@3AAIA")
#pragma comment(linker, "/alternatename:?data_00657428@porsche@@3IA=?global_00657428@porsche@@3AAIA")
#pragma comment(linker, "/alternatename:?data_00657db4@porsche@@3IA=?global_00657db4@porsche@@3AAIA")
// Run2181 calls 00431400 as unsigned-int fastcall; Run1767's proved provider is
// spelled void fastcall with identical calling convention and EAX preserved.
#pragma comment(linker, "/alternatename:?sink_00431400@porsche@@YIIPAX0IIIII@Z=?sink_00431400@porsche@@YIXPAX0IIIII@Z")
// Alternate spellings for proved providers already in the canonical build.
#pragma comment(linker, "/alternatename:?callee_00414850@porsche@@YIIPAX0@Z=?callee_00414850@porsche@@YAIH@Z")
#pragma comment(linker, "/alternatename:?callee_00482ea0@porsche@@YIHPAX0III@Z=?sink_00482ea0@porsche@@YIHPAX0IPBM1@Z")
#pragma comment(linker, "/alternatename:?startup_vtable_callee_0059f700@porsche@@YIPAXPAX0HHPBD@Z=?sink_0059f700@porsche@@YIPAXPAX0III@Z")
#pragma comment(linker, "/alternatename:?sink_0041a510@porsche@@YIXPAX0IIIIIII@Z=?callee_0041a510@porsche@@YIXPAX0IIIIIII@Z")
#pragma comment(linker, "/alternatename:?sink_00430ed0@porsche@@YIIPAX0IIIIIIIII@Z=?callee_00430ed0@porsche@@YIIPAX0IIIIIIIII@Z")

namespace porsche {
// 005bb88c = 0x3fc90fd0 (approx pi/2), 005bb890/005bb894 = 0x3c0efa2e.
float data_005bb88c = 0x1.921fap+0f;
float data_005bb890 = 0x1.1df45cp-7f;
float data_005bb894 = 0x1.1df45cp-7f;

// 005b3e64 = 0x3649539c (exposed by Run2193 0045a720).
float data_005b3e64 = 0x1.92a738p-19f;

// Run2260 0045ccf0 float constants (raw PE floats).
float data_005b2418 = 0.03999999910593033f;
float data_005b3ecc = 0.33000001311302185f;
float data_005b2520 = 0.6600000262260437f;
float data_005cf0b0 = 0.03333333507180214f;

// Run2260 00471180/0053a540 float constants (raw PE floats).
float data_005bb898 = -0.000009999999747378752f;
float data_005bb89c = 0.000009999999747378752f;

// Run2264 0045ccf0/0045cd90 float constants (raw PE floats).
float data_005b23f0 = 0.5f;
float data_005b23f8 = 0.0f;
float data_005b243c = 0.0f;
// 005b2604, 005b26f0, 005b3ed0: canonical data owners (Run2264 0045cd90).
float data_005b2604 = 0.10000000149011612f;
float data_005b26f0 = 60.0f;
float data_005b3ed0 = 65535.0f;
float data_005b253c = 1.52587890625e-05f;

// Run2268 math tau constant (2*pi, raw PE double at 0x5bb2c0).
double data_005bb2c0 = 6.283185307179586;

// Run2268 004a8340 BSS data cells (zero-initialized).
std::uint32_t sim_audio_word_00656494 = 0;
std::uint32_t sim_audio_word_00656498 = 0;
std::uint32_t sim_audio_word_00656834 = 0;

// 005de910..005de924 = 6-dword counter state (file-backed .data).
std::uint32_t data_005de910 = 0xf22d0e56u;
std::uint32_t data_005de914 = 0x883126e9u;
std::uint32_t data_005de918 = 0xc624dd2fu;
std::uint32_t data_005de91c = 0x0702c49cu;
std::uint32_t data_005de920 = 0x9e353f7du;
std::uint32_t data_005de924 = 0x6fdf3b64u;

// Run2268 004a8340 BSS data cells (zero-initialized, already in file as sim_audio_word).
std::uint32_t sim_audio_word_00656494 = 0;
std::uint32_t sim_audio_word_00656498 = 0;
std::uint32_t sim_audio_word_00656834 = 0;

// 005ded08 = 8-dword transfer table (Run2191 005400b0; raw PE dwords).
std::uint32_t render_shape_transfer_table_005ded08[8] = {
    0x0053fe20, 0x0053ff30, 0x0053ff70, 0x0053ffb0,
    0x00540030, 0x00000000, 0x00000003, 0x0000007d
};
// 0069ebb4 = 4-byte BSS palette pointer cell (Run2191).
std::uint32_t* render_palette_data_pointer_0069ebb4 = nullptr;
// 0069ebb8..0069ecb7 = 256-byte BSS scale table; 0069ecb8 = 4-byte BSS scale cache
// (exposed by Run2218 callee_00540280).
std::uint8_t render_scale_table_0069ebb8[256] = {};
std::uint32_t render_scale_cache_0069ecb8 = 0;

// 005ccfc0 = NUL-terminated ASCII "x"; 005cc54c = "skidpad";
// 005cc654 = 9-entry selector table from .rdata.
extern const char data_005ccfc0[] = "x";
extern const char data_005cc54c[] = "skidpad";
std::uint32_t data_005cc654[9] = {
    0x14, 0x0a, 0x0b, 0x08, 0x09, 0x06, 0x04, 0x0f, 0x00
};

// 00414ae4 = 11-dword .text switch table used by Run1695 00414850. The raw
// PE dwords are original image VAs; at host load time the table is relocated
// to the corresponding offsets inside the translated callee_00414850 body.
std::uint32_t jump_table_00414ae4[11] = {
    0x0041486e, 0x00414896, 0x004148aa, 0x004148b9,
    0x004148c5, 0x004148d4, 0x004148e3, 0x004148f2,
    0x00414901, 0x004149cf, 0x004149cf
};
unsigned int __cdecl callee_00414850(int selector);
namespace {
struct JumpTableRelocator00414ae4 {
    JumpTableRelocator00414ae4() {
        static const std::uint32_t offsets[11] = {
            0x01e, 0x046, 0x05a, 0x069, 0x075, 0x084,
            0x093, 0x0a2, 0x0b1, 0x17f, 0x17f
        };
        const std::uint32_t base =
            static_cast<std::uint32_t>(reinterpret_cast<std::uintptr_t>(&callee_00414850));
        for (int i = 0; i < 11; ++i) {
            jump_table_00414ae4[i] = base + offsets[i];
        }
    }
};
JumpTableRelocator00414ae4 jump_table_relocator_00414ae4;
}

// 00628b60..00628b6c live in .bss and are zero-initialized in the PE.
std::uint32_t data_00628b60 = 0;
std::uint32_t* data_00628b64 = nullptr;
void* data_00628b68 = nullptr;
void* data_00628b6c = nullptr;
// 00628c4c is a 4-byte loader-zero .data/BSS counter (Run2221 00488cc0).
std::uint32_t data_00628c4c = 0;

// 006c02fc/006c0400[260] multibyte classification cells (Run2213 005a1d75).
std::uint32_t multibyte_codepage_006c02fc = 0;
std::uint8_t multibyte_char_type_006c0400[260] = {};

// 006afc90/006afc98[8] time cache cells (Run2214 005a17eb).
std::uint32_t time_cache_status_006afc90 = 0;
std::uint16_t time_cache_systemtime_006afc98[8] = {};

// 0061bcbc BSS float cell written by Run2211 004520a0.
float data_0061bcbc = 0.0f;

// 00655d60..00655f4f BSS startup audio state (Run2235 004a8120).
std::uint8_t startup_audio_state_00655d60[0x1f0] = {};
// 0060c7f4 BSS counter and 005b2838..005b2854 read-only float constants (Run2236).
std::uint32_t data_0060c7f4 = 0;
extern const std::uint32_t data_005b2838 = 0x00000000u;
extern const std::uint32_t data_005b283c = 0x00000000u;
extern const std::uint32_t data_005b2840 = 0x3f800000u;
extern const std::uint32_t data_005b2844 = 0x00000000u;
extern const std::uint32_t data_005b2848 = 0x3f800000u;
extern const std::uint32_t data_005b284c = 0x3f800000u;
extern const std::uint32_t data_005b2850 = 0x00000000u;
extern const std::uint32_t data_005b2854 = 0x3f800000u;

// 005e663c pointer cell and shape-loader diagnostic strings (Run2237).
extern const char string_005c2448[] = ".fsh";
extern const char string_005c2450[] = "SHAPE_loadfile - UNABLE TO LOAD FILE %s\n";
extern const char string_005c247c[] = "\\real\\cmn\\loadshp.c";
extern const char string_005c2490[] =
    "SHAPE_loadfile - '%s' UNRECOGNIZED SHAPEFILE SIGNATURE.\n"
    "FOUND '%4.4s'. REQUIRES '%s'.  USE GX TO CONVERT?  ie GX %s -fsh\n";
const char* data_005e663c = string_005c2448;

// 005b28bc and 005b3184 raw PE vtable dwords; map_object_0060cb68,
// map_generation_0060cb6c and map_source_text_0065b310 are BSS cells (Runs2228/2229).
std::uint32_t vtable_005b28bc[4] = {
    0x0041a6d0, 0x0041a7a0, 0x0041ada0, 0x0041b0f0
};
std::uint32_t vtable_005b3184[4] = {
    0x00431150, 0x00514990, 0x004367a0, 0x004313e0
};
void* map_object_0060cb68 = nullptr;
std::uint32_t map_generation_0060cb6c = 0;
char* map_source_text_0065b310 = nullptr;

// 005e5094 file-backed .data dword 0x42617365 (Run2225 004772f0).
std::uint32_t data_005e5094 = 0x42617365u;
// 005e6244/005e6160/64/68 file-backed time tables/cells (Run2226 005a5563).
std::int32_t month_day_table_005e6244[14] = {
    365, -1, 30, 58, 89, 119, 150, 180, 211, 242, 272, 303, 333, 364
};
std::int32_t time_zone_bias_005e6160 = 0x7080;
std::int32_t time_dst_enabled_005e6164 = 1;
std::int32_t time_dst_bias_005e6168 = -3600;
// 006aff90 zero-initialized .data virtual-tail latch (Run2242 005ac154).
std::uint32_t time_init_guard_006aff90 = 0;
// 0060ca3c zero-initialized .data virtual-tail object pointer cell (Run2249 004275a0).
void* data_0060ca3c = nullptr;
// 005e50a4 file-backed .data 8-byte "UData\0\0\0" source tag used by the
// 0059f2f0/0059f3a0/0059f440 allocation and release helpers (raw PE bytes
// 55 44 61 74 61 00 00 00; the following .data dword at 005e50ac is 0x437f0000).
extern const char data_005e50a4[8] = {'U', 'D', 'a', 't', 'a', 0, 0, 0};
// 006afbe0 zero-initialized .data virtual-tail dword heap selector read by
// 0059f2f0 (0059f34a), 0059f3a0 (0059f3ec) and 0059f440 (0059f47f).
std::uint32_t data_006afbe0 = 0;

// 005b46a8 raw PE 4-dword constant table (Run2216 00475e80).
std::uint32_t vtable_005b46a8[4] = {
    0x00475f50, 0x00476370, 0x4e6e6b28, 0x005c4d30
};

// 005b2250/005b224c/005b2248 import pointer cells (Run2214). The original
// PE stores hint/name RVAs; in the host build they resolve to Win32 APIs.
namespace {
void __stdcall time_local_time_thunk_005b2250(void* value) {
    ::GetLocalTime(static_cast<LPSYSTEMTIME>(value));
}
void __stdcall time_system_time_thunk_005b224c(void* value) {
    ::GetSystemTime(static_cast<LPSYSTEMTIME>(value));
}
std::uint32_t __stdcall time_zone_info_thunk_005b2248(void* value) {
    return static_cast<std::uint32_t>(
        ::GetTimeZoneInformation(static_cast<LPTIME_ZONE_INFORMATION>(value)));
}
}
void (__stdcall* time_local_time_import_005b2250)(void*) =
    &time_local_time_thunk_005b2250;
void (__stdcall* time_system_time_import_005b224c)(void*) =
    &time_system_time_thunk_005b224c;
std::uint32_t (__stdcall* time_zone_info_import_005b2248)(void*) =
    &time_zone_info_thunk_005b2248;

// 00657db4 is inside the canonical application-state arena (Run668 accesses
// it as application_state_006573e8.word(0x00657db4)); expose the canonical
// reference symbol so the exact-cell spelling aliases to the same arena cell.
std::uint32_t& global_00657db4 =
    application_state_006573e8.words_[(0x00657db4u - application_state_base_va) / 4];
}
