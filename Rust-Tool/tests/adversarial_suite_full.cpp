/**
 * ============================================================================
 * adversarial_suite_full.cpp - Comprehensive Empirical Adversarial Test Suite
 * Exhaustive Edge Case Testing for C++ rlbabel Thai Textout Engine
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
#include <iomanip>

static int g_pass = 0;
static int g_fail = 0;

#define ADV_ASSERT(cond, msg) \
    do { \
        if (!(cond)) { \
            std::cerr << "[-] TEST FAILURE: " << msg << "\n    Location: " << __FILE__ << ":" << __LINE__ << std::endl; \
            g_fail++; \
            return; \
        } \
    } while (0)

#define ADV_RUN(fn) \
    do { \
        std::cout << "[RUN ] " << #fn << std::endl; \
        int f_before = g_fail; \
        fn(); \
        if (g_fail == f_before) { \
            std::cout << "[PASS] " << #fn << std::endl; \
            g_pass++; \
        } else { \
            std::cout << "[FAIL] " << #fn << std::endl; \
        } \
    } while (0)

struct TestDrain {
    std::string text;
    std::vector<int> codes;
    std::vector<int> xmods;
    std::vector<std::string> chunks;
    int line_breaks = 0;
    int screen_clears = 0;
    int char_count = 0;
};

static TestDrain Drain(ThaiTextoutEngine& eng, int max_iter = 100000) {
    TestDrain d;
    char buf[512];
    int xmod = 0;
    int iter = 0;

    while (iter++ < max_iter) {
        std::memset(buf, 0, sizeof(buf));
        int code = eng.TextoutGetChar(buf, &xmod);
        d.codes.push_back(code);
        d.xmods.push_back(xmod);

        if (code == getcEndOfString) {
            break;
        } else if (code == getcPrintChar) {
            d.text += buf;
            d.chunks.push_back(buf);
            d.char_count++;
        } else if (code == getcNewLine) {
            d.line_breaks++;
        } else if (code == getcNewScreen) {
            d.screen_clears++;
        }
    }
    return d;
}

// ============================================================================
// SECTION 1: Zero-Width Combining Marks and Anomalous Mark Stacking
// ============================================================================

void Test_Adv_OrphanedAllCombiningMarks() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Sequence of all Thai combining marks in Unicode range without any consonant:
    // 0x0E31 (ั), 0x0E34..0x0E3A (ิ ี ึ ื ุ ู ฺ), 0x0E47..0x0E4E (็ ่ ้ ๊ ๋ ์ ํ ๎)
    std::u32string marks_u32 = {
        0x0E31, 0x0E34, 0x0E35, 0x0E36, 0x0E37, 0x0E38, 0x0E39, 0x0E3A,
        0x0E47, 0x0E48, 0x0E49, 0x0E4A, 0x0E4B, 0x0E4C, 0x0E4D, 0x0E4E
    };

    std::string utf8_marks;
    for (char32_t cp : marks_u32) {
        // Convert to UTF-8
        if (cp <= 0x7FF) {
            utf8_marks.push_back(static_cast<char>(0xC0 | ((cp >> 6) & 0x1F)));
            utf8_marks.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
        } else {
            utf8_marks.push_back(static_cast<char>(0xE0 | ((cp >> 12) & 0x0F)));
            utf8_marks.push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
            utf8_marks.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
        }
    }

    engine.TextoutStart(utf8_marks.c_str());
    TestDrain d = Drain(engine);

    ADV_ASSERT(d.text == utf8_marks, "All combining marks must be emitted verbatim");
    ADV_ASSERT(d.codes.back() == getcEndOfString, "Must terminate with getcEndOfString");
    ADV_ASSERT(d.line_breaks == 0, "No line breaks for zero-width marks");
}

void Test_Adv_CombiningMarksAttachedToAsciiAndCjk() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // ASCII + Thai combining mark (e.g. 'A' + Mai Tho 0x0E49)
    // CJK + Thai combining mark (e.g. '漢' + Mai Ek 0x0E48)
    std::string text = "A\xE0\xB9\x89 漢\xE0\xB9\x88";
    engine.TextoutStart(text.c_str());
    TestDrain d = Drain(engine);

    ADV_ASSERT(d.text == text, "ASCII and CJK with Thai combining marks must survive roundtrip");
}

void Test_Adv_OverstackedMarks() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Base consonant 'ก' followed by 10 upper vowels and 10 tone marks
    std::string crazy_stack = "ก";
    for (int i = 0; i < 10; ++i) crazy_stack += "\xE0\xB8\xB4"; // Sara I
    for (int i = 0; i < 10; ++i) crazy_stack += "\xE0\xB9\x89"; // Mai Tho

    engine.TextoutStart(crazy_stack.c_str());
    TestDrain d = Drain(engine);

    ADV_ASSERT(d.text == crazy_stack, "Overstacked marks must match input");
    ADV_ASSERT(d.chunks.size() == 5, "Crazy stacked marks bounded to max 4 marks per cluster (1 base+4 marks + 4x4 marks = 5 clusters)");
    ADV_ASSERT(d.xmods.back() > 0, "Advance width must be base consonant width");
}

// ============================================================================
// SECTION 2: Long Thai Words Exceeding Window Width (>640px)
// ============================================================================

void Test_Adv_LongWordInDictionaryExceedingWindow() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(300, 200, 24, 32);

    // Insert a massive single word into dictionary (e.g. 50 characters)
    std::string super_long_word = "กรุงเทพมหานครอมรรัตนโกสินทร์มหินทรายุธยามหาดิลกภพนพรัตนราชธานีบูรีรมย์";
    engine.AddDictionaryWord(super_long_word);

    engine.TextoutStart(super_long_word.c_str());
    TestDrain d = Drain(engine);

    ADV_ASSERT(d.text == super_long_word, "Super long dictionary word must be emitted completely");
    ADV_ASSERT(d.line_breaks >= 2, "Super long word must break into multiple lines in 300px window");
    ADV_ASSERT(d.codes.back() == getcEndOfString, "Must finish with getcEndOfString");
}

void Test_Adv_LongWordNotInDictionaryExceedingWindow() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(400, 200, 24, 32);

    // Long unknown word
    std::string unknown_long = "การพัฒนาโปรแกรมคอมพิวเตอร์สำหรับการแปลภาษาและประมวลผลข้อความขั้นสูงระดับอุตสาหกรรม";
    engine.TextoutStart(unknown_long.c_str());
    TestDrain d = Drain(engine);

    ADV_ASSERT(d.text == unknown_long, "Unknown long word must output completely");
    ADV_ASSERT(d.line_breaks >= 2, "Must break lines properly");
}

void Test_Adv_RepeatedSingleConsonantsNoBreakPoints() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(200, 200, 24, 32);

    // 60 consecutive 'ก's
    std::string repeated(60 * 3, '\0');
    std::string single_ko = "ก";
    std::string rep_str;
    for (int i = 0; i < 60; ++i) rep_str += single_ko;

    engine.TextoutStart(rep_str.c_str());
    TestDrain d = Drain(engine);

    ADV_ASSERT(d.text == rep_str, "Repeated consonants must match");
    ADV_ASSERT(d.line_breaks >= 2, "Must break lines when exceeding 200px");
}

// ============================================================================
// SECTION 3: 4-Level Vertical Stacking Verification
// ============================================================================

void Test_Adv_4LevelStackingExhaustive() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Test cases:
    // 1. Base (ข) + Upper Vowel (ึ) + Tone (้) -> ขึ้
    // 2. Base (ห) + Base (ร) + Upper (ี) + Tone (่) -> หรี่
    // 3. Base (ส) + Upper (ิ) + Tone (่) -> สิ่
    // 4. Base (ก) + Mai Han-Akat (ั) + Tone (้) -> กั้
    // 5. Base (ผ) + Lower Vowel (ู) + Tone (้) -> ผู้
    // 6. Base (ป) + Lower Vowel (ู) + Tone (่) -> ปู่
    // 7. Base (ญ) + Lower Vowel (ุ) -> ญุ (Cut-foot)
    // 8. Base (ฐ) + Lower Vowel (ุ) -> ฐุ (Cut-foot)
    // 9. Base (ศ) + Upper Vowel (ิ) + Tone (์) -> ศิ์ (Thanthakhat)
    // 10. Base (ก) + Maitaikhu (็) -> ก็
    std::vector<std::string> stack_cases = {
        "ขึ้", "หรี่", "สิ่", "กั้", "ผู้", "ปู่", "ญุ", "ฐุ", "ศิ์", "ก็", "สิทธิ์", "ฟิล์ม"
    };

    for (const auto& sc : stack_cases) {
        engine.TextoutStart(sc.c_str());
        TestDrain d = Drain(engine);
        ADV_ASSERT(d.text == sc, "Stacking cluster failed match: " + sc);
        ADV_ASSERT(d.xmods.back() > 0, "Cluster must have non-zero advance: " + sc);
    }
}

// ============================================================================
// SECTION 4: Narrow Leading Vowels and Sara-Am
// ============================================================================

void Test_Adv_LeadingVowelsAndCombinations() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Leading vowels: เ (0x0E40), แ (0x0E41), โ (0x0E42), ใ (0x0E43), ไ (0x0E44)
    std::vector<std::string> cases = {
        "เ", "แ", "โ", "ใ", "ไ",            // Standalone leading vowels
        "เก", "แม่", "โต", "ใจ", "ไป",        // Leading vowel + consonant
        "เก่ง", "แกล้ง", "โพล่ง", "ใคร", "ไหม้", // Leading vowel + consonant cluster + tone marks
        "เA", "แ1", "โ ", "ใ?", "ไ."        // Leading vowel + non-Thai
    };

    for (const auto& c : cases) {
        engine.TextoutStart(c.c_str());
        TestDrain d = Drain(engine);
        ADV_ASSERT(d.text == c, "Leading vowel case failed: " + c);
    }
}

void Test_Adv_SaraAmVariations() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Sara-Am variations:
    // 1. Standalone Sara-Am: ำ
    // 2. Consonant + Sara-Am: จำ, ทำ, นำ, คำ
    // 3. Consonant + Tone + Sara-Am: น้ำ, ย้ำ, ช้ำ, ล้ำ
    // 4. Consonant + Sara-Am + Tone (non-standard sequence): นำ้, คำ่
    std::vector<std::string> am_cases = {
        "ำ", "จำ", "ทำ", "นำ", "คำ", "น้ำ", "ย้ำ", "ช้ำ", "ล้ำ", "นำ้", "คำ่"
    };

    for (const auto& ac : am_cases) {
        engine.TextoutStart(ac.c_str());
        TestDrain d = Drain(engine);
        ADV_ASSERT(d.text == ac, "Sara-Am case failed: " + ac);
        ADV_ASSERT(d.xmods.back() > 0, "Sara-Am advance must be positive: " + ac);
    }
}

// ============================================================================
// SECTION 5: Buffer Starts, Appends, Screen Resets, and Lifecycle
// ============================================================================

void Test_Adv_StartAppendAndClearCycles() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // 100 cycles of Start -> Append -> Clear -> Start
    for (int i = 0; i < 100; ++i) {
        engine.TextoutStart("สวัสดี ");
        engine.TextoutAppend("รอบที่ ");
        std::string s = std::to_string(i);
        engine.TextoutAppend(s.c_str());

        ADV_ASSERT(engine.GetBufferedClusterCount() > 0, "Buffer should not be empty");
        engine.TextoutClear();
        ADV_ASSERT(engine.GetBufferedClusterCount() == 0, "Buffer should be empty after clear");
        ADV_ASSERT(engine.IsBufferExhausted(), "Buffer should be exhausted after clear");
    }
}

void Test_Adv_NewScreenMidDialoguePreservation() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(840, 240, 24, 32);

    std::string full_text = "นี่คือข้อความส่วนที่หนึ่ง และนี่คือข้อความส่วนที่สอง";
    engine.TextoutStart(full_text.c_str());

    // Read first 5 tokens
    std::string part1;
    char buf[256];
    int xmod = 0;
    for (int i = 0; i < 5; ++i) {
        engine.TextoutGetChar(buf, &xmod);
        part1 += buf;
    }

    // Now call StartNewScreen with speaker name
    engine.StartNewScreen("นางิสะ");

    TestDrain d = Drain(engine);
    ADV_ASSERT(d.char_count > 0, "StartNewScreen must preserve remainder of text");
    // Verify that part1 + remainder reconstructed full dialogue content
    ADV_ASSERT(d.text.find("ส่วนที่สอง") != std::string::npos, "Remainder must contain part 2");
}

// ============================================================================
// SECTION 6: Speaker Name Tagging and Indentation (\{...})
// ============================================================================

void Test_Adv_SpeakerTagsAndUnmatchedBrackets() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // 1. Normal speaker tag
    engine.SetNameMod(0);
    engine.TextoutStart("\x01โทโมยะ\x02สวัสดี");
    TestDrain d1 = Drain(engine);
    ADV_ASSERT(engine.GetWindowName() == "โทโมยะ", "Speaker name must be โทโมยะ");
    ADV_ASSERT(d1.text.find("【โทโมยะ】") != std::string::npos, "Must format inline name");

    // 2. Speaker tag without closing token (EOF inside tag)
    engine.TextoutStart("\x01สึโนฮาระ");
    TestDrain d2 = Drain(engine);
    ADV_ASSERT(engine.GetWindowName() == "สึโนฮาระ", "Unclosed speaker tag must consume to end of stream");

    // 3. Empty speaker tag
    engine.TextoutStart("\x01\x02ข้อความ");
    TestDrain d3 = Drain(engine);
    ADV_ASSERT(engine.GetWindowName() == "", "Empty speaker tag must set empty name");
}

void Test_Adv_IndentationWrappingOffset() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(300, 240, 24, 32);

    // Text with TokenSetIndent (\x04) at 50px offset, then long text that wraps
    std::string text = "หัวข้อ:\x04 ข้อความที่ยาวมากจนต้องตัดขึ้นบรรทัดใหม่เพื่อทดสอบการเยื้อง";
    engine.TextoutStart(text.c_str());

    TestDrain d = Drain(engine);
    ADV_ASSERT(d.line_breaks > 0, "Must wrap onto next line");
    ADV_ASSERT(engine.Metrics().current_indent > 0, "Indent must be positive");
}

// ============================================================================
// SECTION 7: CP932 / PUA / Shift-JIS Ingestion & Malformed Stream Safety
// ============================================================================

void Test_Adv_MalformedUtf8AndShiftJisSafety() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Incomplete UTF-8 byte sequences:
    // \xE0 alone, \xE0\xB8 alone, \xC0 alone, \xFF \xFE
    std::string bad_bytes = "\xE0\xB8 Hello \xFF\xFE World \xC0\x80";
    engine.TextoutStart(bad_bytes.c_str());
    TestDrain d = Drain(engine);

    ADV_ASSERT(d.codes.back() == getcEndOfString, "Engine must not hang or crash on malformed UTF-8/CP932");
}

void Test_Adv_PuaGaijiCodepoints() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // PUA codepoints in UTF-8: 0xE000 (0xEE 0x80 0x80), 0xE001, 0xE020
    std::string pua_str = "\xEE\x80\x80\xEE\x80\x81\xEE\x80\xA0";
    engine.TextoutStart(pua_str.c_str());
    TestDrain d = Drain(engine);

    ADV_ASSERT(d.text == pua_str, "PUA Thai clusters must survive buffering and output");
    ADV_ASSERT(d.char_count == 3, "Must produce 3 PUA clusters");
}

// ============================================================================
// MAIN RUNNER
// ============================================================================

int main() {
    std::cout << "=================================================================" << std::endl;
    std::cout << "EXHAUSTIVE ADVERSARIAL VERIFICATION SUITE: C++ Thai Engine" << std::endl;
    std::cout << "=================================================================" << std::endl;

    // Section 1: Zero-width & Stacked Combining Marks
    ADV_RUN(Test_Adv_OrphanedAllCombiningMarks);
    ADV_RUN(Test_Adv_CombiningMarksAttachedToAsciiAndCjk);
    ADV_RUN(Test_Adv_OverstackedMarks);

    // Section 2: Long Thai Words & Window Boundary Wraps
    ADV_RUN(Test_Adv_LongWordInDictionaryExceedingWindow);
    ADV_RUN(Test_Adv_LongWordNotInDictionaryExceedingWindow);
    ADV_RUN(Test_Adv_RepeatedSingleConsonantsNoBreakPoints);

    // Section 3: 4-Level Vertical Stacking
    ADV_RUN(Test_Adv_4LevelStackingExhaustive);

    // Section 4: Narrow Leading Vowels & Sara-Am
    ADV_RUN(Test_Adv_LeadingVowelsAndCombinations);
    ADV_RUN(Test_Adv_SaraAmVariations);

    // Section 5: Buffer Starts, Appends, Resets, and Lifecycle
    ADV_RUN(Test_Adv_StartAppendAndClearCycles);
    ADV_RUN(Test_Adv_NewScreenMidDialoguePreservation);

    // Section 6: Speaker Tags & Indentation
    ADV_RUN(Test_Adv_SpeakerTagsAndUnmatchedBrackets);
    ADV_RUN(Test_Adv_IndentationWrappingOffset);

    // Section 7: Malformed Inputs & PUA
    ADV_RUN(Test_Adv_MalformedUtf8AndShiftJisSafety);
    ADV_RUN(Test_Adv_PuaGaijiCodepoints);

    std::cout << "=================================================================" << std::endl;
    std::cout << "FINAL RESULTS: " << g_pass << " PASSED, " << g_fail << " FAILED." << std::endl;
    std::cout << "=================================================================" << std::endl;

    return g_fail > 0 ? 1 : 0;
}
