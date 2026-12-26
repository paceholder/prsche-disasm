// Owner declarations for Run2247 (body of 0047ed90).
//
// Original body 0047ed90..0047ede9 (90 bytes, exact SHA-256 in
// scope-evidence.json):
//   fastcall ECX=container self, EDX ignored, one stack key dword consumed by
//   RET 4, returns void* in EAX. Loads p=[self]; if p==NULL or key==0 returns
//   NULL. Otherwise treats p as a vector header {begin=[p], end=[p+4]} of
//   4-byte record pointers: count=(end-begin)/4; if count==0 takes the
//   fallback path; scans records from begin, comparing record->[0] dword with
//   key; on match returns the matching record pointer; after the loop (no
//   match) or when count==0 returns the fallback first dword `[begin]` (the
//   first record pointer, or the dword at begin when empty). Pops edi/esi/ebp,
//   and results in EAX. Exact frontier symbol:
//   ?callee_0047ed90@porsche@@YIPAXPAX0I@Z.
//   Indexed callers: 00476280, 004750b0, 004772f0 (plus calls.jsonl sites
//   004501aa/00482c36) pass ECX=[00628ba0] and push one key.
//
// Data cells: none. Direct callees: none. No unowned callees exposed.
#pragma once
#include <cstdint>
namespace porsche {
}
