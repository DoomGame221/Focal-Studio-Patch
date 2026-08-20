/**
 * ============================================================================
 * test_challenger_m1_stress.cpp
 * Challenger Milestone 1 Empirical Stress & Boundary Harness
 * 
 * Exercises:
 * 1. Boundary packed addresses (bank = 0..25, offset = 0..4095, invalid banks/offsets)
 * 2. Rapid CallDLL(12) iterations with arbitrary text sizes and speaker names
 * 3. RealLive Host Memory writebacks to simulated and live strS/intA banks
 * 4. Full opcode dispatcher coverage and return code verification
 * 5. Empirical demonstration of packed address routing vs direct pointers
 * ============================================================================
 */

#include "rlbabel_thai.h"

#include <iostream>
#include <vector>
#include <string>
#include <cstring>
#include <chrono>
#include <cstdint>
#include <cassert>

static int g_pass_count = 0;
static int g_fail_count = 0;

#define CH_ASSERT(cond, msg) \
    do { \
        if (!(cond)) { \
            std::cerr << "[-] FAILURE in " << __func__ << " (" << __FILE__ << ":" << __LINE__ << "): " << msg << std::endl; \
            g_fail_count++; \
            return; \
        } \
    } while (0)

#define TEST_RUN(fn) \
    do { \
        std::cout << "[TEST RUN ] " << #fn << "..." << std::endl; \
        int before = g_fail_count; \
        fn(); \
        if (g_fail_count == before) { \
            std::cout << "[TEST PASS] " << #fn << std::endl; \
            g_pass_count++; \
        } else { \
            std::cout << "[TEST FAIL] " << #fn << std::endl; \
        } \
    } while (0)

// ============================================================================
// 1. Boundary Packed Addresses Testing (GetIvar & GetSvar)
// ============================================================================

void Test_GetIvar_AllBanksAndBoundaries() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    // Test banks 0..25 with offsets 0, 1, 100, 2048, 4094, 4095
    for (int bank = 0; bank < 26; ++bank) {
        int offsets[] = {0, 1, 100, 2048, 4094, 4095};
        for (int offset : offsets) {
            intptr_t addr = (static_cast<intptr_t>(bank) << 16) | offset;
            int32_t* ptr = dll.GetIvar(addr);
            CH_ASSERT(ptr != nullptr, "GetIvar returned nullptr for bank " + std::to_string(bank) + " offset " + std::to_string(offset));
            
            // Write distinct test value
            int32_t test_val = (bank * 100000) + offset + 77;
            *ptr = test_val;

            // Re-read to ensure value persisted
            int32_t* ptr2 = dll.GetIvar(addr);
            CH_ASSERT(ptr2 == ptr, "Pointer identity mismatch for bank " + std::to_string(bank));
            CH_ASSERT(*ptr2 == test_val, "Value mismatch for bank " + std::to_string(bank) + " offset " + std::to_string(offset));
        }
    }
}

void Test_GetSvar_AllRealLiveBanksAndBoundaries() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    // String banks in RealLive: STRS_LOCATION (0x12 = 18), STRM_LOCATION (0x0C = 12), STRK_LOCATION (0x0A = 10), and bytecode banks 1, 2, 3
    int valid_banks[] = {RealLiveMemory::STRS_LOCATION, RealLiveMemory::STRM_LOCATION, RealLiveMemory::STRK_LOCATION, 1, 2, 3};
    int offsets[] = {0, 1, 100, 2048, 4094, 4095};

    for (int bank : valid_banks) {
        for (int offset : offsets) {
            intptr_t addr = (static_cast<intptr_t>(bank) << 16) | offset;
            char* ptr = dll.GetSvar(addr);
            CH_ASSERT(ptr != nullptr, "GetSvar returned nullptr for bank " + std::to_string(bank) + " offset " + std::to_string(offset));

            // Write distinct test string
            std::string test_str = "STR_" + std::to_string(bank) + "_" + std::to_string(offset);
            std::strncpy(ptr, test_str.c_str(), RealLiveMemory::SIZE_OF_STR_SLOT - 1);
            ptr[RealLiveMemory::SIZE_OF_STR_SLOT - 1] = '\0';

            // Re-read
            char* ptr2 = dll.GetSvar(addr);
            CH_ASSERT(ptr2 == ptr, "String pointer identity mismatch for bank " + std::to_string(bank));
            CH_ASSERT(std::string(ptr2) == test_str, "String content mismatch for bank " + std::to_string(bank) + " offset " + std::to_string(offset));
        }
    }
}

void Test_GetIvar_GetSvar_InvalidBanksAndOverflowOffsets() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    // Offset out of bounds (>= 4096)
    intptr_t overflow_addr = (0 << 16) | 4096;
    int32_t* ptr_int_overflow = dll.GetIvar(overflow_addr);
    CH_ASSERT(ptr_int_overflow != nullptr, "GetIvar should return fallback for overflow offset");

    char* ptr_str_overflow = dll.GetSvar(overflow_addr);
    CH_ASSERT(ptr_str_overflow != nullptr, "GetSvar should return fallback for overflow offset");

    // Negative/Zero/Null addresses
    char* str_null = dll.GetSvar(0);
    CH_ASSERT(str_null != nullptr && str_null[0] == '\0', "GetSvar(0) must return valid empty fallback");

    char* str_neg = dll.GetSvar(-1);
    CH_ASSERT(str_neg != nullptr && str_neg[0] == '\0', "GetSvar(-1) must return valid empty fallback");

    // Direct pointers (>= 0x10000 that do not match packed bank criteria)
    int direct_val = 12345;
    int32_t* direct_ptr = dll.GetIvar(reinterpret_cast<intptr_t>(&direct_val));
    CH_ASSERT(direct_ptr == &direct_val, "Direct pointer resolution failed");
    CH_ASSERT(*direct_ptr == 12345, "Direct pointer value failed");
}

// ============================================================================
// 2. Mock Live RealLive Host Memory Context (host_p1_)
// ============================================================================

void Test_LiveHostContext_Dereference() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    
    // Construct mock live host context
    RealLiveHostContext mock_ctx;
    std::memset(&mock_ctx, 0, sizeof(mock_ctx));
    mock_ctx.magic = 0x524C4956;
    mock_ctx.version = 1;

    // Allocate memory for intA (bank 0) and intB (bank 1)
    std::vector<int32_t> intA_mem(100, 0);
    std::vector<int32_t> intB_mem(200, 0);
    mock_ctx.int_banks[0] = intA_mem.data();
    mock_ctx.int_bank_sizes[0] = intA_mem.size();
    mock_ctx.int_banks[1] = intB_mem.data();
    mock_ctx.int_bank_sizes[1] = intB_mem.size();

    // Allocate memory for strS (norm_bank 1)
    std::vector<std::vector<char>> strS_storage(10, std::vector<char>(256, 0));
    for (int i = 0; i < 10; ++i) {
        mock_ctx.str_banks[1][i] = strS_storage[i].data();
    }
    mock_ctx.str_slot_capacity = 256;

    // Attach host interface
    dll.SetHostInterface(&mock_ctx, nullptr);
    CH_ASSERT(dll.GetHostInterface() == &mock_ctx, "Host interface not retained");

    // Test GetIvar to live host context
    int32_t* p_intA_5 = dll.GetIvar((0 << 16) | 5);
    CH_ASSERT(p_intA_5 == &intA_mem[5], "Live host GetIvar intA[5] resolution failed");
    *p_intA_5 = 998877;
    CH_ASSERT(intA_mem[5] == 998877, "Live host memory write failed");

    // Test GetSvar to live host context
    char* p_strS_3 = dll.GetSvar((RealLiveMemory::STRS_LOCATION << 16) | 3);
    CH_ASSERT(p_strS_3 == strS_storage[3].data(), "Live host GetSvar strS[3] resolution failed");
    std::strcpy(p_strS_3, "NagisaLiveHostTest");
    CH_ASSERT(std::string(strS_storage[3].data()) == "NagisaLiveHostTest", "Live host string write failed");

    // Detach host interface and verify fallback
    dll.SetHostInterface(nullptr, nullptr);
    CH_ASSERT(dll.GetHostInterface() == nullptr, "Host interface reset failed");
}

// ============================================================================
// 3. Stress-Test CallDLL(12) with Direct Pointers (Engine Stability)
// ============================================================================

void Test_CallDLL12_RapidIterations_DirectPointers() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    // Test sizes: 10, 50, 200, 1000, 5000 characters
    int test_sizes[] = {10, 50, 200, 1000, 5000};
    const std::string base_pattern = "ทดสอบการทำงานของระบบตัดคำและจัดช่องไฟ ";

    char out_buf[256];
    int out_xmod = 0;

    for (int size_repeat : test_sizes) {
        std::string full_text;
        for (int r = 0; r < size_repeat; ++r) {
            full_text += base_pattern;
        }

        // Initialize engine
        dll.CallDLL(dllInitialise, 0, 0, 0, 0);

        // Feed text via dllTextoutStart
        int ret_start = dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(full_text.c_str()), 0, 0, 0);
        CH_ASSERT(ret_start == 1, "dllTextoutStart failed for size " + std::to_string(full_text.size()));

        int chars_printed = 0;
        int line_breaks = 0;
        int new_screens = 0;
        int max_steps = static_cast<int>(full_text.size() * 5);
        int step = 0;

        while (step++ < max_steps) {
            std::memset(out_buf, 0, sizeof(out_buf));
            int code = dll.CallDLL(dllTextoutGetChar, reinterpret_cast<intptr_t>(out_buf), reinterpret_cast<intptr_t>(&out_xmod), 0, 0);
            if (code == getcEndOfString) {
                break;
            } else if (code == getcPrintChar) {
                chars_printed++;
                CH_ASSERT(out_buf[0] != '\0', "Output string empty on getcPrintChar");
                CH_ASSERT(out_xmod >= 0, "Invalid xmod coordinate");
            } else if (code == getcNewLine) {
                line_breaks++;
            } else if (code == getcNewScreen) {
                new_screens++;
            }
        }

        CH_ASSERT(chars_printed > 0, "No characters printed for text size " + std::to_string(full_text.size()));
        CH_ASSERT(step <= max_steps, "Infinite loop detected during CallDLL(12) draining");
    }
}

void Test_CallDLL_SpeakerSwitchingUnderStress() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    std::vector<std::string> speakers = {
        "โทโมยะ", "นางิสะ", "เคียว", "เรียว", "โคโตมิ", "โทโมโยะ", "ยูคิเนะ", "ฟูโกะ",
        "Tomoya", "Nagisa", "Kyou", "Ryou", "Kotomi", "Tomoyo", "Yukine", "Fuko"
    };

    char out_buf[256];
    int out_xmod = 0;

    for (int iter = 0; iter < 100; ++iter) {
        const std::string& spk = speakers[iter % speakers.size()];
        std::string dialogue = "【" + spk + "】 สวัสดีครับ/ค่ะ วันนี้เรามาทดสอบระบบรันไทม์ครั้งที่ " + std::to_string(iter);

        dll.CallDLL(dllInitialise, 0, 0, 0, 0);
        dll.CallDLL(dllSetNameMod, 0, 0, 0, 0); // Inline mode
        dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(dialogue.c_str()), 0, 0, 0);

        int printed = 0;
        int step = 0;
        while (step++ < 500) {
            std::memset(out_buf, 0, sizeof(out_buf));
            int code = dll.CallDLL(dllTextoutGetChar, reinterpret_cast<intptr_t>(out_buf), reinterpret_cast<intptr_t>(&out_xmod), 0, 0);
            if (code == getcEndOfString) break;
            if (code == getcPrintChar) printed++;
        }
        CH_ASSERT(printed > 5, "Failed to print dialogue under speaker switching iteration " + std::to_string(iter));
    }
}

// ============================================================================
// 4. Opcode Dispatcher Coverage
// ============================================================================

void Test_AllOpcodes_DispatchCoverage() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    // dllInitialise (0)
    CH_ASSERT(dll.CallDLL(dllInitialise, 0, 0, 0, 0) == 1, "dllInitialise failed");

    // dllSetNameMod (14 / 100) & dllGetNameMod (15 / 101)
    dll.CallDLL(dllSetNameMod, 1, 0, 0, 0);
    CH_ASSERT(dll.CallDLL(dllGetNameMod, 0, 0, 0, 0) == 1, "dllGetNameMod should return 1");
    dll.CallDLL(14, 0, 0, 0, 0);
    CH_ASSERT(dll.CallDLL(15, 0, 0, 0, 0) == 0, "dllGetNameMod should return 0");

    // dllSetWindowName (17 / 102) & dllGetTextWindow (16 / 103)
    std::string test_name = "อุชิโอะ";
    dll.CallDLL(dllSetWindowName, reinterpret_cast<intptr_t>(test_name.c_str()), 0, 0, 0);
    CH_ASSERT(dll.Engine().GetWindowName() == test_name, "dllSetWindowName failed");
    CH_ASSERT(dll.CallDLL(dllGetTextWindow, 0, 0, 0, 0) == 0, "dllGetTextWindow failed");

    // dllClearGlosses (20), dllNewGloss (21), dllAddGloss (22), dllTestGlosses (23), dllSelectAdd (200)
    CH_ASSERT(dll.CallDLL(dllClearGlosses, 0, 0, 0, 0) == 1, "dllClearGlosses failed");
    CH_ASSERT(dll.CallDLL(dllNewGloss, 0, 0, 0, 0) == 1, "dllNewGloss failed");
    CH_ASSERT(dll.CallDLL(dllAddGloss, 0, 0, 0, 0) == 1, "dllAddGloss failed");
    CH_ASSERT(dll.CallDLL(dllTestGlosses, 0, 0, 0, 0) == 1, "dllTestGlosses failed");
    CH_ASSERT(dll.CallDLL(dllSelectAdd, 0, 0, 0, 0) == 1, "dllSelectAdd failed");

    // Invalid opcodes (-1, 999)
    CH_ASSERT(dll.CallDLL(-1, 0, 0, 0, 0) == -1, "Invalid opcode -1 should return -1");
    CH_ASSERT(dll.CallDLL(999, 0, 0, 0, 0) == -1, "Invalid opcode 999 should return -1");
}

int main() {
    std::cout << "=================================================================" << std::endl;
    std::cout << "CHALLENGER MILESTONE 1 EMPIRICAL STRESS & BOUNDARY SUITE" << std::endl;
    std::cout << "=================================================================" << std::endl;

    auto start_time = std::chrono::high_resolution_clock::now();

    TEST_RUN(Test_GetIvar_AllBanksAndBoundaries);
    TEST_RUN(Test_GetSvar_AllRealLiveBanksAndBoundaries);
    TEST_RUN(Test_GetIvar_GetSvar_InvalidBanksAndOverflowOffsets);
    TEST_RUN(Test_LiveHostContext_Dereference);
    TEST_RUN(Test_CallDLL12_RapidIterations_DirectPointers);
    TEST_RUN(Test_CallDLL_SpeakerSwitchingUnderStress);
    TEST_RUN(Test_AllOpcodes_DispatchCoverage);

    auto elapsed = std::chrono::duration_cast<std::chrono::microseconds>(
        std::chrono::high_resolution_clock::now() - start_time).count();

    std::cout << "=================================================================" << std::endl;
    std::cout << "STRESS SUITE SUMMARY: " << g_pass_count << " PASSED, " << g_fail_count << " FAILED in "
              << elapsed / 1000.0 << " ms" << std::endl;
    std::cout << "=================================================================" << std::endl;

    return g_fail_count > 0 ? 1 : 0;
}
