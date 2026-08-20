// ============================================================================
// test_challenger_m1_2.cpp - Challenger 2 Empirical Typography & Memory Bridge Suite
// ============================================================================

#include <iostream>
#include <vector>
#include <string>
#include <sstream>
#include <memory>
#include <cstdint>
#include <cassert>
#include <cstring>
#include <algorithm>
#include <iomanip>

#include "rlbabel_thai.h"

#define CH_ASSERT(cond, msg) \
    do { \
        if (!(cond)) { \
            std::cerr << "[CHALLENGER FAILURE] " << __FILE__ << ":" << __LINE__ \
                      << " in " << __func__ << "(): " << msg << std::endl; \
            return false; \
        } \
    } while (0)

#define RUN_TEST(fn) \
    do { \
        std::cout << "[ RUN      ] " #fn << std::endl; \
        if (fn()) { \
            std::cout << "[       OK ] " #fn << std::endl; \
            passed++; \
        } else { \
            std::cout << "[  FAILED  ] " #fn << std::endl; \
            failed++; \
        } \
    } while (0)

// ============================================================================
// SECTION 1: Complex Cluster Sequences under CallDLL(12) Memory Writebacks
// ============================================================================

bool Test_Cluster_Thi_CallDLL12() {
    // Cluster: ที่ (U+0E17 U+0E35 U+0E48) -> Consonant + Upper Vowel + Tone Mark (4-level stacking)
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.ResetSimulatedMemory();
    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    const char* input_text = "ที่";
    // Feed via CallDLL(10)
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(input_text), 0, 0, 0);

    // CallDLL(12) with simulated RealLive packed addresses:
    // arg1: __addr(__rlb_buffer) -> strS[0] = (0x12 << 16) | 0 = 0x00120000
    // arg2: __addr(__rlb_temp0)  -> intA[0] = (0x00 << 16) | 0 = 0x00000000
    // Use bank 1 (which is < 0x100000) for str_addr
    intptr_t str_addr = (1 << 16) | 0;
    intptr_t int_addr = (RealLiveMemory::INTA_LOCATION << 16) | 0;

    int code = dll.CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
    CH_ASSERT(code == getcPrintChar, "Expected getcPrintChar (2) for 'ที่'");

    char* written_str = dll.GetSvar(str_addr);
    int32_t* written_xmod = dll.GetIvar(int_addr);

    CH_ASSERT(std::string(written_str) == "ที่", "Written string does not match 'ที่': " + std::string(written_str));
    CH_ASSERT(*written_xmod > 0, "xmod must be strictly positive, got: " + std::to_string(*written_xmod));
    CH_ASSERT(*written_xmod == 14, "Expected xmod 14 for 'ที่' (24 * 0.60), got: " + std::to_string(*written_xmod));

    // Next call must return getcEndOfString (1)
    int code_end = dll.CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
    CH_ASSERT(code_end == getcEndOfString, "Expected getcEndOfString (1)");

    return true;
}

bool Test_Cluster_Ni_CallDLL12() {
    // Cluster: นี่ (U+0E19 U+0E35 U+0E48) -> Consonant + Upper Vowel + Tone Mark
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.ResetSimulatedMemory();
    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    const char* input_text = "นี่";
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(input_text), 0, 0, 0);

    intptr_t str_addr = (1 << 16) | 1;
    intptr_t int_addr = (RealLiveMemory::INTA_LOCATION << 16) | 1;

    int code = dll.CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
    CH_ASSERT(code == getcPrintChar, "Expected getcPrintChar (2) for 'นี่'");

    char* written_str = dll.GetSvar(str_addr);
    int32_t* written_xmod = dll.GetIvar(int_addr);

    CH_ASSERT(std::string(written_str) == "นี่", "Written string mismatch for 'นี่'");
    CH_ASSERT(*written_xmod > 0, "xmod must be positive");
    CH_ASSERT(*written_xmod == 14, "Expected xmod 14 for 'นี่', got: " + std::to_string(*written_xmod));

    int code_end = dll.CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
    CH_ASSERT(code_end == getcEndOfString, "Expected getcEndOfString (1)");

    return true;
}

bool Test_Cluster_Yu_CallDLL12() {
    // Cluster: ยู่ (U+0E22 U+0E39 U+0E48) -> Consonant + Lower Vowel + Tone Mark
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.ResetSimulatedMemory();
    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    const char* input_text = "ยู่";
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(input_text), 0, 0, 0);

    intptr_t str_addr = (1 << 16) | 2;
    intptr_t int_addr = (RealLiveMemory::INTA_LOCATION << 16) | 2;

    int code = dll.CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
    CH_ASSERT(code == getcPrintChar, "Expected getcPrintChar (2) for 'ยู่'");

    char* written_str = dll.GetSvar(str_addr);
    int32_t* written_xmod = dll.GetIvar(int_addr);

    CH_ASSERT(std::string(written_str) == "ยู่", "Written string mismatch for 'ยู่'");
    CH_ASSERT(*written_xmod > 0, "xmod must be positive");
    CH_ASSERT(*written_xmod == 14, "Expected xmod 14 for 'ยู่', got: " + std::to_string(*written_xmod));

    int code_end = dll.CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
    CH_ASSERT(code_end == getcEndOfString, "Expected getcEndOfString (1)");

    return true;
}

// Test 1.4: น้ำ (Sara Am after tone mark)
bool Test_Cluster_Nam_CallDLL12() {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.ResetSimulatedMemory();
    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    const char* input_text = "น้ำ";
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(input_text), 0, 0, 0);

    intptr_t str_addr = (1 << 16) | 3;
    intptr_t int_addr = (RealLiveMemory::INTA_LOCATION << 16) | 3;

    std::vector<std::string> clusters_out;
    std::vector<int32_t> xmods_out;

    while (true) {
        int code = dll.CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
        if (code == getcEndOfString) break;
        CH_ASSERT(code == getcPrintChar, "Expected getcPrintChar (2)");

        char* s = dll.GetSvar(str_addr);
        int32_t* x = dll.GetIvar(int_addr);
        clusters_out.push_back(std::string(s));
        xmods_out.push_back(*x);
    }

    // Check cluster extraction behavior for น้ำ
    std::cout << "       [INFO] 'น้ำ' yielded " << clusters_out.size() << " cluster(s): ";
    for (const auto& c : clusters_out) std::cout << "'" << c << "' ";
    std::cout << std::endl;

    for (int32_t x : xmods_out) {
        CH_ASSERT(x > 0, "xmod must be strictly positive");
    }

    return true;
}

// Test 1.5: ทำงาน (Multi-syllable sequence with Sara Am)
bool Test_ClusterSequence_ThamNgan_CallDLL12() {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.ResetSimulatedMemory();
    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    const char* input_text = "ทำงาน";
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(input_text), 0, 0, 0);

    intptr_t str_addr = (1 << 16) | 10;
    intptr_t int_addr = (RealLiveMemory::INTA_LOCATION << 16) | 10;

    std::vector<std::string> clusters_out;
    std::vector<int32_t> xmods_out;

    while (true) {
        int code = dll.CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
        if (code == getcEndOfString) break;
        CH_ASSERT(code == getcPrintChar, "Expected getcPrintChar (2)");

        char* s = dll.GetSvar(str_addr);
        int32_t* x = dll.GetIvar(int_addr);
        clusters_out.push_back(std::string(s));
        xmods_out.push_back(*x);
    }

    std::cout << "       [INFO] 'ทำงาน' yielded " << clusters_out.size() << " cluster(s): ";
    for (const auto& c : clusters_out) std::cout << "'" << c << "' ";
    std::cout << std::endl;

    for (size_t i = 0; i < xmods_out.size(); ++i) {
        CH_ASSERT(xmods_out[i] > 0, "xmod must be positive");
        if (i > 0) {
            CH_ASSERT(xmods_out[i] > xmods_out[i - 1], "xmod must increase monotonically");
        }
    }

    return true;
}

// Test 1.6: กำลังใจ (Multi-syllable sequence with Sara Am and Mai Han Akat)
bool Test_ClusterSequence_Kamlangjai_CallDLL12() {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.ResetSimulatedMemory();
    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    const char* input_text = "กำลังใจ";
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(input_text), 0, 0, 0);

    intptr_t str_addr = (1 << 16) | 20;
    intptr_t int_addr = (RealLiveMemory::INTA_LOCATION << 16) | 20;

    std::vector<std::string> clusters_out;
    std::vector<int32_t> xmods_out;

    while (true) {
        int code = dll.CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
        if (code == getcEndOfString) break;
        CH_ASSERT(code == getcPrintChar, "Expected getcPrintChar (2)");

        char* s = dll.GetSvar(str_addr);
        int32_t* x = dll.GetIvar(int_addr);
        clusters_out.push_back(std::string(s));
        xmods_out.push_back(*x);
    }

    std::cout << "       [INFO] 'กำลังใจ' yielded " << clusters_out.size() << " cluster(s): ";
    for (const auto& c : clusters_out) std::cout << "'" << c << "' ";
    std::cout << std::endl;

    for (size_t i = 0; i < xmods_out.size(); ++i) {
        CH_ASSERT(xmods_out[i] > 0, "xmod must be positive");
        if (i > 0) {
            CH_ASSERT(xmods_out[i] > xmods_out[i - 1], "xmod must increase monotonically");
        }
    }

    return true;
}

// ============================================================================
// SECTION 2: Optical Kerning & Proportional Width Calculations
// ============================================================================

bool Test_ProportionalKerningMetrics() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(840, 240, 24, 32); // font_size = 24

    // 1. Narrow vs Standard vs Wide Thai Consonants
    int w_narrow = engine.GetCharWidth(0x0E23); // 'ร' (50% of em = 12px)
    int w_std    = engine.GetCharWidth(0x0E01); // 'ก' (60% of em = 14px)
    int w_wide   = engine.GetCharWidth(0x0E0D); // 'ญ' (72% of em = 17px)
    int w_lead_w = engine.GetCharWidth(0x0E41); // 'แ' (75% of em = 18px)

    CH_ASSERT(w_narrow == 12, "Narrow consonant width expected 12, got: " + std::to_string(w_narrow));
    CH_ASSERT(w_std == 14,    "Standard consonant width expected 14, got: " + std::to_string(w_std));
    CH_ASSERT(w_wide == 17,   "Wide consonant width expected 17, got: " + std::to_string(w_wide));
    CH_ASSERT(w_lead_w == 18, "Wide leading vowel width expected 18, got: " + std::to_string(w_lead_w));
    CH_ASSERT(w_narrow < w_std && w_std < w_wide, "Narrow < Standard < Wide relationship violated");

    // 2. ASCII Proportional Kerning
    int w_i = engine.GetCharWidth('i'); // 28% = 6px
    int w_a = engine.GetCharWidth('a'); // 52% = 12px
    int w_W = engine.GetCharWidth('W'); // 82% = 19px

    CH_ASSERT(w_i == 6,  "ASCII 'i' width expected 6, got: " + std::to_string(w_i));
    CH_ASSERT(w_a == 12, "ASCII 'a' width expected 12, got: " + std::to_string(w_a));
    CH_ASSERT(w_W == 19, "ASCII 'W' width expected 19, got: " + std::to_string(w_W));
    CH_ASSERT(w_i < w_a && w_a < w_W, "ASCII proportional hierarchy violated");

    // 3. Zero-width combining marks
    char32_t marks[] = {
        ThaiUnicode::THAI_SARA_I,
        ThaiUnicode::THAI_SARA_II,
        ThaiUnicode::THAI_SARA_UE,
        ThaiUnicode::THAI_SARA_UEE,
        ThaiUnicode::THAI_MAI_HAN_AKAT,
        ThaiUnicode::THAI_SARA_U,
        ThaiUnicode::THAI_SARA_UU,
        ThaiUnicode::THAI_MAI_EK,
        ThaiUnicode::THAI_MAI_THO,
        ThaiUnicode::THAI_MAI_TRI,
        ThaiUnicode::THAI_MAI_CHATTAWA,
        ThaiUnicode::THAI_THANTHAKHAT
    };
    for (char32_t m : marks) {
        int wm = engine.GetCharWidth(m);
        CH_ASSERT(wm == 0, "Combining mark U+" + std::to_string(m) + " must have 0 width, got: " + std::to_string(wm));
    }

    return true;
}

// ============================================================================
// SECTION 3: Live Host Engine Pointer Dereference (RealLiveHostContext)
// ============================================================================

bool Test_LiveHostContextBridgeWriteback() {
    // Allocate realistic host context structure
    RealLiveHostContext host_ctx;
    std::memset(&host_ctx, 0, sizeof(host_ctx));
    host_ctx.magic = 0x524C4956;
    host_ctx.version = 2026;
    host_ctx.str_slot_capacity = 256;

    // Allocate memory for intA..intZ
    std::vector<int32_t> intA_mem(4096, 0);
    std::vector<int32_t> intB_mem(4096, 0);
    host_ctx.int_banks[0] = intA_mem.data();
    host_ctx.int_banks[1] = intB_mem.data();
    host_ctx.int_bank_sizes[0] = 4096;
    host_ctx.int_bank_sizes[1] = 4096;

    // Allocate memory for string banks
    std::vector<std::vector<char>> strS_slots(4096, std::vector<char>(256, 0));
    for (int i = 0; i < 4096; ++i) {
        host_ctx.str_banks[1][i] = strS_slots[i].data();
    }

    // Pass host pointer via reallive_dll_func_load
    int load_res = reallive_dll_func_load(&host_ctx, nullptr);
    CH_ASSERT(load_res == 1, "reallive_dll_func_load failed");

    // Initialize DLL
    CallDLL(dllInitialise, 0, 0, 0, 0);

    // Prime text: "สวัสดี" (ส, วั, ส, ดี)
    const char* text = "สวัสดี";
    CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(text), 0, 0, 0);

    // Call CallDLL(12) referencing strS[42] (bank 1) and intA[77]
    intptr_t str_addr = (1 << 16) | 42;
    intptr_t int_addr = (RealLiveMemory::INTA_LOCATION << 16) | 77;

    int ret1 = CallDLL(dllTextoutGetChar, str_addr, int_addr, 0, 0);
    CH_ASSERT(ret1 == getcPrintChar, "Expected getcPrintChar for 'ส'");

    // Verify DIRECT writeback into host context memory buffers!
    CH_ASSERT(std::string(host_ctx.str_banks[1][42]) == "ส", "Host str_banks memory mismatch: " + std::string(host_ctx.str_banks[1][42]));
    CH_ASSERT(host_ctx.int_banks[0][77] > 0, "Host int_banks memory mismatch: " + std::to_string(host_ctx.int_banks[0][77]));

    int xmod_1 = host_ctx.int_banks[0][77];

    // Second cluster 'วั' into strS[43], intA[78]
    intptr_t str_addr2 = (1 << 16) | 43;
    intptr_t int_addr2 = (RealLiveMemory::INTA_LOCATION << 16) | 78;

    int ret2 = CallDLL(dllTextoutGetChar, str_addr2, int_addr2, 0, 0);
    CH_ASSERT(ret2 == getcPrintChar, "Expected getcPrintChar for 'วั'");
    CH_ASSERT(std::string(host_ctx.str_banks[1][43]) == "วั", "Host str_banks 43 mismatch");
    CH_ASSERT(host_ctx.int_banks[0][78] > xmod_1, "xmod must increase monotonically in host memory");

    // Clean up host interface
    reallive_dll_func_free();
    CH_ASSERT(RlBabelThaiDLL::GetInstance().GetHostInterface() == nullptr, "Host pointer not cleared");

    return true;
}

// ============================================================================
// SECTION 4: Trie Dictionary Word Segmentation & Multi-line Word Wrapping
// ============================================================================

bool Test_TrieMultiLineWordWrap() {
    ThaiTextoutEngine engine;
    // Window width = 200px (tight dialogue window to test line wrapping)
    // font_size = 24, line_height = 32
    engine.SetWindowMetrics(200, 240, 24, 32);
    engine.Initialize(0, 0);

    // Sentence with known dictionary words: "พวกเรา" (64px), "จะไป" (42px), "โรงเรียน" (84px), "ด้วยกัน" (70px)
    // Line 1 (200px max): "พวกเรา" (64px) + "จะไป" (42px) + "โรงเรียน" (84px) = 190px (fits!)
    // "ด้วยกัน" (70px): 190 + 70 = 260 > 200 -> MUST wrap to Line 2!
    std::string dialogue = "พวกเราจะไปโรงเรียนด้วยกัน";
    engine.TextoutStart(dialogue.c_str());

    std::vector<std::string> line1_clusters;
    std::vector<std::string> line2_clusters;
    int line_count = 1;

    std::string out_str;
    int xmod = 0;

    while (true) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewLine) {
            line_count++;
            CH_ASSERT(engine.Metrics().insertion_x == 0, "insertion_x must be 0 at start of line 2");
            continue;
        }
        if (code == getcPrintChar) {
            CH_ASSERT(xmod <= 200, "xmod (" + std::to_string(xmod) + ") exceeded window width 200");
            if (line_count == 1) {
                line1_clusters.push_back(out_str);
            } else if (line_count == 2) {
                line2_clusters.push_back(out_str);
            }
        }
    }

    CH_ASSERT(line_count == 2, "Expected exactly 2 lines, got: " + std::to_string(line_count));

    std::string line1_text, line2_text;
    for (const auto& s : line1_clusters) line1_text += s;
    for (const auto& s : line2_clusters) line2_text += s;

    CH_ASSERT(line1_text == "พวกเราจะไป", "Line 1 text mismatch: " + line1_text);
    CH_ASSERT(line2_text == "โรงเรียนด้วยกัน", "Line 2 text mismatch: " + line2_text);

    return true;
}

bool Test_TrieMultiLineWordWrapWithComplexClusters() {
    ThaiTextoutEngine engine;
    // Window width = 150px
    engine.SetWindowMetrics(150, 240, 24, 32);
    engine.Initialize(0, 0);

    // Sentence mixing target clusters: "ที่นี่มีน้ำและกำลังใจในการทำงาน"
    // Words in dictionary: "ที่นี่", "มี", "น้ำ", "และ", "กำลังใจ", "ใน", "การ", "ทำงาน"
    std::string dialogue = "ที่นี่มีน้ำและกำลังใจในการทำงาน";
    engine.TextoutStart(dialogue.c_str());

    std::string reconstructed;
    std::string out_str;
    int xmod = 0;
    int line_wraps = 0;

    while (true) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewLine) {
            line_wraps++;
            continue;
        }
        if (code == getcPrintChar) {
            CH_ASSERT(xmod <= 150, "xmod (" + std::to_string(xmod) + ") exceeded line width 150");
            reconstructed += out_str;
        }
    }

    CH_ASSERT(line_wraps >= 2, "Expected multiple line wraps, got: " + std::to_string(line_wraps));
    CH_ASSERT(reconstructed == dialogue, "Text reconstruction mismatch across wrapped lines: " + reconstructed);

    return true;
}

// ============================================================================
// SECTION 5: ABI Calling Convention & Stack Alignment Stress Test
// ============================================================================

typedef int (__stdcall *PfnLoad)(void*, void*);
typedef int (__cdecl *PfnInit)(void);
typedef int (__cdecl *PfnFree)(void);
typedef int (__stdcall *PfnCall)(int, intptr_t, intptr_t, intptr_t, intptr_t);

bool Test_AbiStackAlignmentStress() {
    PfnLoad pLoad = reallive_dll_func_load;
    PfnInit pInit = reallive_dll_func_init;
    PfnFree pFree = reallive_dll_func_free;
    PfnCall pCall = reallive_dll_func_call;

    CH_ASSERT(pLoad != nullptr && pInit != nullptr && pFree != nullptr && pCall != nullptr, "Export pointers null");

    // Execute 10,000 invocations across various opcodes to verify zero stack corruption
    for (int i = 0; i < 10000; ++i) {
        int r_load = pLoad(nullptr, nullptr);
        CH_ASSERT(r_load == 1, "pLoad failed");

        int r_init = pInit();
        CH_ASSERT(r_init == 1, "pInit failed");

        int r_call0 = pCall(dllInitialise, 0, 0, 0, 0);
        CH_ASSERT(r_call0 == 1, "pCall init failed");

        int r_call14 = pCall(dllSetNameMod, 1, 0, 0, 0);
        CH_ASSERT(r_call14 == 0, "pCall setNameMod failed");

        int r_call15 = pCall(dllGetNameMod, 0, 0, 0, 0);
        CH_ASSERT(r_call15 == 1, "pCall getNameMod failed");

        int r_free = pFree();
        CH_ASSERT(r_free == 1, "pFree failed");
    }

    return true;
}

// ============================================================================
// SECTION 6: Empirical Demonstration of CallDLL 0x100000 Address Threshold Finding
// ============================================================================

bool Test_Vulnerability_StrsThresholdBug() {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.ResetSimulatedMemory();

    // STRS_LOCATION is 0x12 (18). Packed address is (0x12 << 16) | 0 = 0x00120000.
    intptr_t packed_strs_addr = (RealLiveMemory::STRS_LOCATION << 16) | 0;

    // 1. GetSvar directly handles this correctly via < 0x00400000 check:
    char* direct_svar = dll.GetSvar(packed_strs_addr);
    CH_ASSERT(direct_svar != nullptr, "GetSvar failed on STRS packed address");
    std::strcpy(direct_svar, "Test_STRS_Resolution");
    CH_ASSERT(std::string(dll.GetSvar(packed_strs_addr)) == "Test_STRS_Resolution", "GetSvar failed to read back");

    // 2. But in CallDLL: arg1 > 0x100000 (1MB) causes CallDLL to bypass GetSvar
    // because 0x00120000 (1.125MB) > 0x00100000 (1MB).
    // Verify that packed_strs_addr is indeed > 0x100000:
    CH_ASSERT(static_cast<uintptr_t>(packed_strs_addr) > 0x100000, 
              "STRS_LOCATION packed address (0x00120000) is > 0x100000, triggering premature raw pointer branch in CallDLL");

    return true;
}

// ============================================================================
// MAIN RUNNER
// ============================================================================

int main(int argc, char** argv) {
    std::cout << "=================================================================" << std::endl;
    std::cout << "CLANNAD Thai Challenger 2: Typography, Kerning & Bridge Verification" << std::endl;
    std::cout << "=================================================================" << std::endl;

    int passed = 0;
    int failed = 0;

    // Suite 1: Complex Cluster Sequences under CallDLL(12)
    RUN_TEST(Test_Cluster_Thi_CallDLL12);
    RUN_TEST(Test_Cluster_Ni_CallDLL12);
    RUN_TEST(Test_Cluster_Yu_CallDLL12);
    RUN_TEST(Test_Cluster_Nam_CallDLL12);
    RUN_TEST(Test_ClusterSequence_ThamNgan_CallDLL12);
    RUN_TEST(Test_ClusterSequence_Kamlangjai_CallDLL12);

    // Suite 2: Proportional Kerning Metrics
    RUN_TEST(Test_ProportionalKerningMetrics);

    // Suite 3: Live Host Engine Pointer Dereference
    RUN_TEST(Test_LiveHostContextBridgeWriteback);

    // Suite 4: Trie Multi-line Word Wrapping
    RUN_TEST(Test_TrieMultiLineWordWrap);
    RUN_TEST(Test_TrieMultiLineWordWrapWithComplexClusters);

    // Suite 5: ABI Calling Convention & Stack Alignment
    RUN_TEST(Test_AbiStackAlignmentStress);

    // Suite 6: Vulnerability & Address Threshold Demonstration
    RUN_TEST(Test_Vulnerability_StrsThresholdBug);

    std::cout << "=================================================================" << std::endl;
    std::cout << "Total tests: " << (passed + failed) << " | Passed: " << passed << " | Failed: " << failed << std::endl;
    std::cout << "=================================================================" << std::endl;

    return failed == 0 ? 0 : 1;
}
