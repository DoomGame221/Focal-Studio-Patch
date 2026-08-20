/**
 * ============================================================================
 * adversarial_thai_stress_test.cpp - Empirical Challenger Stress Test Suite
 * Directly testing Dsound-dll/rlbabel_thai.h and rlbabel_thai.cpp
 * ============================================================================
 */

#include "../Dsound-dll/rlbabel_thai.h"

#include <iostream>
#include <vector>
#include <string>
#include <sstream>
#include <cassert>
#include <cstring>
#include <chrono>

// Lightweight Test Harness
static int g_tests_passed = 0;
static int g_tests_failed = 0;

#define TEST_ASSERT(cond, msg) \
    do { \
        if (!(cond)) { \
            std::cerr << "[-] ASSERTION FAILED: " << msg << " (" << __FILE__ << ":" << __LINE__ << ")" << std::endl; \
            g_tests_failed++; \
            return; \
        } \
    } while (0)

#define RUN_TEST(fn) \
    do { \
        std::cout << "[RUN] " << #fn << "..." << std::endl; \
        int before = g_tests_failed; \
        fn(); \
        if (g_tests_failed == before) { \
            std::cout << "[OK ] " << #fn << std::endl; \
            g_tests_passed++; \
        } else { \
            std::cout << "[FAIL] " << #fn << std::endl; \
        } \
    } while (0)

// Helper: Drain engine and collect all output characters and codes
struct DrainResult {
    std::string text;
    std::vector<int> return_codes;
    std::vector<int> xmods;
    std::vector<std::string> tokens;
    int line_breaks = 0;
    int new_screens = 0;
    int char_count = 0;
};

DrainResult DrainEngine(ThaiTextoutEngine& engine, int max_iterations = 10000) {
    DrainResult res;
    char buf[256];
    int xmod = 0;
    int iterations = 0;

    while (iterations++ < max_iterations) {
        std::memset(buf, 0, sizeof(buf));
        int code = engine.TextoutGetChar(buf, &xmod);
        res.return_codes.push_back(code);
        res.xmods.push_back(xmod);

        if (code == getcEndOfString) {
            break;
        } else if (code == getcPrintChar) {
            res.text += buf;
            res.tokens.push_back(buf);
            res.char_count++;
        } else if (code == getcNewLine) {
            res.line_breaks++;
        } else if (code == getcNewScreen) {
            res.new_screens++;
        }
    }
    return res;
}

// ============================================================================
// SUITE 1: Zero-Width Combining Marks without Base Consonant
// ============================================================================

void Test_OrphanedToneMarks() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Test orphaned tone marks: Mai Ek, Mai Tho, Mai Tri, Mai Chattawa, Thanthakhat
    // 0x0E48 (่), 0x0E49 (้), 0x0E4A (๊), 0x0E4B (๋), 0x0E4C (์)
    const char* orphan_tones = "\xE0\xB9\x88\xE0\xB9\x89\xE0\xB9\x8A\xE0\xB9\x8B\xE0\xB9\x8C"; // ่้๊๋์
    engine.TextoutStart(orphan_tones);

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(res.char_count > 0, "Should output orphaned marks as print chars without crashing");
    TEST_ASSERT(res.text == orphan_tones, "Output text should match orphaned marks sequence");
    // All orphaned combining marks must have 0 advance width
    for (size_t i = 0; i < res.tokens.size(); ++i) {
        // xmod should stay at initial position (0) since width is 0
        TEST_ASSERT(res.xmods[i] == 0, "Orphaned combining mark xmod must be 0");
    }
}

void Test_OrphanedUpperAndLowerVowels() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Upper/lower vowels: Sara I (ิ), Sara II (ี), Sara Ue (ึ), Sara Uee (ื), Sara U (ุ), Sara Uu (ู)
    const char* orphan_vowels = "\xE0\xB8\xB4\xE0\xB8\xB5\xE0\xB8\xB6\xE0\xB8\xB7\xE0\xB8\xB8\xE0\xB8\xB9";
    engine.TextoutStart(orphan_vowels);

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(res.char_count > 0, "Should output orphaned vowels without crashing");
    TEST_ASSERT(res.text == orphan_vowels, "Output text must match orphaned vowels");
}

void Test_OrphanedMarksAtStringBoundaries() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Leading orphan mark before valid word: ้สวัสดี
    std::string text = "\xE0\xB9\x89สวัสดี";
    engine.TextoutStart(text.c_str());

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(res.text == text, "Output must contain orphaned mark followed by full word");
    TEST_ASSERT(res.xmods.back() > 0, "Total advance must be positive");
}

void Test_RepeatedConsecutiveOrphanedMarks() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // 100 consecutive tone marks
    std::string stress_marks;
    for (int i = 0; i < 100; ++i) {
        stress_marks += "\xE0\xB9\x88"; // Mai Ek
    }
    engine.TextoutStart(stress_marks.c_str());

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(res.text == stress_marks, "100 consecutive tone marks must be processed without buffer overrun");
    TEST_ASSERT(res.char_count > 0, "Should emit clusters without buffer overrun");
}

// ============================================================================
// SUITE 2: Long Thai Words Exceeding Window Width (>640px) Without Spaces
// ============================================================================

void Test_LongThaiWordExceedingWindowWidth() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(640, 240, 24, 32);

    // Long continuous Thai sentence (>640px)
    std::string long_thai = "การทดสอบระบบการแสดงผลข้อความภาษาไทยในเกมแคลนนาดที่มีความยาวมากเป็นพิเศษและไม่มีการเว้นวรรคเลยแม้แต่น้อย";
    engine.TextoutStart(long_thai.c_str());

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(res.char_count > 0, "Characters must be output");
    TEST_ASSERT(res.line_breaks > 0 || res.new_screens > 0, "Line breaks or screen breaks must occur for text exceeding 640px");
    TEST_ASSERT(res.text == long_thai, "Entire Thai text must be preserved across line breaks");
}

void Test_NarrowWindowForcedBreak() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    // Extremely narrow window: 50px (each character is ~14px, so at most 3-4 chars fit per line)
    engine.SetWindowMetrics(50, 400, 24, 32);

    std::string word = "โรงเรียนมัธยมปลาย";
    engine.TextoutStart(word.c_str());

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(res.text == word, "Full word must be output despite tiny window");
    TEST_ASSERT(res.line_breaks >= 2, "Must trigger multiple line breaks in 50px window");
}

void Test_MassiveContinuousMonologueNoSpace() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(840, 240, 24, 32);

    // Build 1000-character continuous Thai string
    std::string massive;
    for (int i = 0; i < 50; ++i) {
        massive += "ความทรงจำและปาฏิหาริย์แห่งความรัก";
    }
    engine.TextoutStart(massive.c_str());

    DrainResult res = DrainEngine(engine, 50000);
    TEST_ASSERT(res.text == massive, "Massive 1000+ char monologue must match perfectly");
    TEST_ASSERT(res.line_breaks > 0 || res.new_screens > 0, "Must wrap or page multiple times");
}

// ============================================================================
// SUITE 3: 4-Level Vertical Stacking Clusters (ขึ้, หรี่, สิ่, กั้)
// ============================================================================

void Test_4LevelVerticalStacking() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    std::vector<std::string> sample_clusters = {
        "ขึ้",  // Consonant (ข) + Upper vowel (ึ) + Tone mark (้)
        "หรี่", // Consonant (ห) + Consonant (ร) + Upper vowel (ี) + Tone mark (่)
        "สิ่",  // Consonant (ส) + Upper vowel (ิ) + Tone mark (่)
        "กั้",  // Consonant (ก) + Upper vowel (ั) + Tone mark (้)
        "ผู้",  // Consonant (ผ) + Lower vowel (ู) + Tone mark (้)
        "ปู่",  // Consonant (ป) + Lower vowel (ู) + Tone mark (่)
        "ฟิล์ม", // Ascender (ฟ) + Upper (ิ) + Consonant (ล) + Thanthakhat (์) + Consonant (ม)
        "ญุ",   // Cut-foot consonant (ญ) + Lower vowel (ุ)
        "ฐิ"    // Cut-foot consonant (ฐ) + Upper vowel (ิ)
    };

    for (const auto& sample : sample_clusters) {
        engine.TextoutStart(sample.c_str());
        DrainResult res = DrainEngine(engine);
        TEST_ASSERT(res.text == sample, "Cluster must match input exactly: " + sample);
        TEST_ASSERT(res.xmods.back() > 0, "Cluster advance width must be positive: " + sample);
    }
}

void Test_AscenderConsonantsWithMarks() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Ascender consonants: ป, ฝ, ฟ, ฬ with upper vowels and tone marks
    std::string text = "ปิ้ ฝี่ ฟิ้ ฬิ่";
    engine.TextoutStart(text.c_str());

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(res.text == text, "Ascender clusters must match");
}

// ============================================================================
// SUITE 4: Narrow Leading Vowels (เ, แ, โ, ไ, ใ) and Sara-Am (ำ)
// ============================================================================

void Test_LeadingVowels() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    std::vector<std::string> leading_samples = {
        "เก่ง",   // เ + ก + ่ + ง
        "แม่",    // แ + ม + ่
        "โชคดี",  // โ + ช + ค + ด + ี
        "ไปไหน", // ไ + ป + ห + น + ไ + ห + น
        "ในใจ",   // ใ + น + ใ + จ
        "เ"       // Standalone leading vowel
    };

    for (const auto& sample : leading_samples) {
        engine.TextoutStart(sample.c_str());
        DrainResult res = DrainEngine(engine);
        TEST_ASSERT(res.text == sample, "Leading vowel text must match: " + sample);
    }
}

void Test_SaraAmClustering() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Sara-Am variations:
    // น้ำ (น + ้ + ำ), ทำ (ท + ำ), คำ (ค + ำ), นำ้ (non-standard sequence น + ำ + ้)
    std::vector<std::string> sara_am_samples = {
        "น้ำ", "ทำ", "คำ", "ลำปาง", "นำ้", "ย้ำ", "ช้ำ"
    };

    for (const auto& sample : sara_am_samples) {
        engine.TextoutStart(sample.c_str());
        DrainResult res = DrainEngine(engine);
        TEST_ASSERT(res.text == sample, "Sara-Am text must match: " + sample);
        TEST_ASSERT(res.xmods.back() > 0, "Sara-Am advance must be positive: " + sample);
    }
}

// ============================================================================
// SUITE 5: Multiple Buffer Starts, Appends, and Screen Resets
// ============================================================================

void Test_TextoutStartAndMultipleAppends() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    engine.TextoutStart("สวัสดี");
    engine.TextoutAppend("ครับ");
    engine.TextoutAppend(" ");
    engine.TextoutAppend("คุณ");
    engine.TextoutAppend("โทโมยะ");

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(res.text == "สวัสดีครับ คุณโทโมยะ", "Start + multiple appends must concatenate correctly");
}

void Test_NullAndEmptyBufferHandling() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    engine.TextoutStart(nullptr);
    DrainResult r1 = DrainEngine(engine);
    TEST_ASSERT(r1.char_count == 0, "Null start must result in empty drain");
    TEST_ASSERT(r1.return_codes.size() == 1 && r1.return_codes[0] == getcEndOfString, "Must return getcEndOfString immediately");

    engine.TextoutStart("");
    DrainResult r2 = DrainEngine(engine);
    TEST_ASSERT(r2.char_count == 0, "Empty start must result in empty drain");
}

void Test_ExhaustionAndRepeatedGetCharCalls() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    engine.TextoutStart("ก");
    char buf[64];
    int xmod = 0;

    int c1 = engine.TextoutGetChar(buf, &xmod);
    TEST_ASSERT(c1 == getcPrintChar, "First char must be print char");
    TEST_ASSERT(std::string(buf) == "ก", "Char must be ก");

    int c2 = engine.TextoutGetChar(buf, &xmod);
    TEST_ASSERT(c2 == getcEndOfString, "Second call must be getcEndOfString");

    // Call 50 more times to ensure it never crashes or changes state
    for (int i = 0; i < 50; ++i) {
        int c = engine.TextoutGetChar(buf, &xmod);
        TEST_ASSERT(c == getcEndOfString, "Repeated calls after exhaustion must remain getcEndOfString");
    }
}

void Test_StartNewScreenReset() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(840, 240, 24, 32);

    engine.TextoutStart("ข้อความหน้าแรกที่ยาวมาก และข้อความหน้าที่สอง");

    // Fetch first 3 chars
    char buf[64];
    int xmod = 0;
    for (int i = 0; i < 3; ++i) {
        engine.TextoutGetChar(buf, &xmod);
    }

    // Call StartNewScreen with speaker name
    engine.StartNewScreen("นางิสะ");

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(res.char_count > 0, "StartNewScreen must resume remaining buffer");
}

void Test_StressStartAppendLoop() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    auto start_time = std::chrono::high_resolution_clock::now();

    for (int i = 0; i < 500; ++i) {
        engine.TextoutClear();
        engine.Initialize(0, 0);
        engine.TextoutStart("ทดสอบ ");
        engine.TextoutAppend("รอบที่ ");
        std::string num = std::to_string(i);
        engine.TextoutAppend(num.c_str());

        DrainResult res = DrainEngine(engine);
        TEST_ASSERT(res.text == "ทดสอบ รอบที่ " + num, "Stress loop text mismatch at iteration " + num);
    }

    auto elapsed = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::high_resolution_clock::now() - start_time).count();
    std::cout << "       [Stress 500 iterations took " << elapsed << " ms]" << std::endl;
}

// ============================================================================
// SUITE 6: Speaker Name Tagging & Indentation (\{...})
// ============================================================================

void Test_SpeakerNameTagMode0_Inline() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetNameMod(0); // Inline mode

    // Using \x01 ... \x02 control tokens
    std::string tagged = "\x01นางิสะ\x02สวัสดีค่ะ";
    engine.TextoutStart(tagged.c_str());

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(engine.GetWindowName() == "นางิสะ", "Speaker name must be extracted to window_name");
    TEST_ASSERT(res.text.find("【นางิสะ】") != std::string::npos, "Mode 0 must output formatted inline name 【นางิสะ】");
    TEST_ASSERT(res.text.find("สวัสดีค่ะ") != std::string::npos, "Dialogue must follow inline name");
}

void Test_SpeakerNameTagMode1_Window() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetNameMod(1); // Dedicated window mode

    std::string tagged = "\x01โทโมยะ\x02สวัสดีครับ";
    engine.TextoutStart(tagged.c_str());

    DrainResult res = DrainEngine(engine);
    TEST_ASSERT(engine.GetWindowName() == "โทโมยะ", "Speaker name must be extracted to window_name");
    TEST_ASSERT(res.text.find("【") == std::string::npos, "Mode 1 must NOT output inline brackets");
    TEST_ASSERT(res.text == "สวัสดีครับ", "Mode 1 output text should only contain dialogue");
}

void Test_IndentationControlTokens() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(840, 240, 24, 32);

    // String with TokenSetIndent (\x04) and TokenClearIndent (\x05)
    std::string text = "หัวข้อ:\x04 ย่อหน้าที่มีการเยื้องข้อความ\x05บรรทัดใหม่";
    engine.TextoutStart(text.c_str());

    DrainResult res = DrainEngine(engine);
    bool saw_set_indent = false;
    bool saw_clear_indent = false;
    for (int code : res.return_codes) {
        if (code == getcSetIndent) saw_set_indent = true;
        if (code == getcClearIndent) saw_clear_indent = true;
    }
    TEST_ASSERT(saw_set_indent, "Must emit getcSetIndent return code");
    TEST_ASSERT(saw_clear_indent, "Must emit getcClearIndent return code");
}

// ============================================================================
// SUITE 7: Direct CallDLL C-Export Dispatcher Verification
// ============================================================================

void Test_CallDLLDirectDispatch() {
    // Test CallDLL entry point
    int init_res = CallDLL(dllInitialise, 0, 0, 0, 0);
    TEST_ASSERT(init_res == 1, "CallDLL(dllInitialise) must return 1");

    const char* sample = "ทดสอบ CallDLL";
    int start_res = CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(sample), 0, 0, 0);
    TEST_ASSERT(start_res == 1, "CallDLL(dllTextoutStart) must return 1");

    char buf[128];
    int xmod = 0;
    int code = CallDLL(dllTextoutGetChar, reinterpret_cast<intptr_t>(buf), reinterpret_cast<intptr_t>(&xmod), 0, 0);
    TEST_ASSERT(code == getcPrintChar, "CallDLL(dllTextoutGetChar) must return getcPrintChar");
    TEST_ASSERT(xmod > 0, "xmod must be updated");

    int old_mod = CallDLL(dllSetNameMod, 0, 1, 0, 0);
    int curr_mod = CallDLL(dllGetNameMod, 0, 0, 0, 0);
    TEST_ASSERT(curr_mod == 1, "CallDLL(dllGetNameMod) must return updated mode");

    // Invalid function code
    int invalid_res = CallDLL(99999, 0, 0, 0, 0);
    TEST_ASSERT(invalid_res == -1, "CallDLL with invalid func must return -1");
}

// ============================================================================
// MAIN RUNNER
// ============================================================================

int main() {
    std::cout << "=================================================================" << std::endl;
    std::cout << "ADVERSARIAL STRESS TEST SUITE: C++ Thai Engine (rlbabel_thai)" << std::endl;
    std::cout << "=================================================================" << std::endl;

    // Suite 1: Zero-Width Combining Marks
    RUN_TEST(Test_OrphanedToneMarks);
    RUN_TEST(Test_OrphanedUpperAndLowerVowels);
    RUN_TEST(Test_OrphanedMarksAtStringBoundaries);
    RUN_TEST(Test_RepeatedConsecutiveOrphanedMarks);

    // Suite 2: Long Thai Words & Window Boundaries
    RUN_TEST(Test_LongThaiWordExceedingWindowWidth);
    RUN_TEST(Test_NarrowWindowForcedBreak);
    RUN_TEST(Test_MassiveContinuousMonologueNoSpace);

    // Suite 3: 4-Level Vertical Stacking
    RUN_TEST(Test_4LevelVerticalStacking);
    RUN_TEST(Test_AscenderConsonantsWithMarks);

    // Suite 4: Narrow Leading Vowels & Sara-Am
    RUN_TEST(Test_LeadingVowels);
    RUN_TEST(Test_SaraAmClustering);

    // Suite 5: Buffer Management & Stress Cycles
    RUN_TEST(Test_TextoutStartAndMultipleAppends);
    RUN_TEST(Test_NullAndEmptyBufferHandling);
    RUN_TEST(Test_ExhaustionAndRepeatedGetCharCalls);
    RUN_TEST(Test_StartNewScreenReset);
    RUN_TEST(Test_StressStartAppendLoop);

    // Suite 6: Speaker Tags & Indentation
    RUN_TEST(Test_SpeakerNameTagMode0_Inline);
    RUN_TEST(Test_SpeakerNameTagMode1_Window);
    RUN_TEST(Test_IndentationControlTokens);

    // Suite 7: Direct CallDLL Dispatch
    RUN_TEST(Test_CallDLLDirectDispatch);

    std::cout << "=================================================================" << std::endl;
    std::cout << "RESULTS: " << g_tests_passed << " PASSED, " << g_tests_failed << " FAILED." << std::endl;
    std::cout << "=================================================================" << std::endl;

    return g_tests_failed > 0 ? 1 : 0;
}
