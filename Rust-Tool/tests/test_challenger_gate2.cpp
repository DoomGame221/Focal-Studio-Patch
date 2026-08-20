// ============================================================================
// test_challenger_gate2.cpp - Empirical Challenger Gate 2 Verification Harness
// ============================================================================
//
// Adversarial verification targeting:
// 1. Oversized single dictionary word exceeding line width (>300px / 640px)
//    - Proving mid-word breaking without off-screen horizontal overflow (xmod <= window_width)
//    - Multi-page overflow (getcNewScreen) with oversized word
//    - Zero character loss / reconstruction integrity across multi-line breaks
//    - Indentation preservation and multi-script stability (Thai, Latin, Punctuation, Japanese)
// 2. StartNewScreen speaker tag formatting & window_name preservation
//    - Inline mode (name_mod == 0): correct 【cnam】 bracket formatting
//    - Dedicated window mode (name_mod == 1): speaker name set in window_name, omitted from dialogue
//    - Control tokens (\x01, \x02) never leak into dialogue stream
//    - CallDLL C-API direct dispatch verification
//    - Dynamic name_mod toggle and punctuation in speaker names
//    - State transitions on exhausted vs partially-consumed buffers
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

#include "rlbabel_thai.h"

// Simple assertion macro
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
// TEST SUITE 1: Oversized Single Dictionary Word Mid-Word Breaking
// ============================================================================

// Test 1.1: 500-char monolithic Thai dictionary word in 300px and 640px windows
bool Test_OversizedSingleThaiWord_NoOverflow() {
    ThaiTextoutEngine engine;
    
    // Create an extremely long Thai word (50 repetitions of "พวกเขาทั้งหลาย", ~700 codepoints)
    std::string long_word;
    for (int i = 0; i < 50; ++i) {
        long_word += "พวกเขาทั้งหลาย";
    }
    // Register it as a single monolithic dictionary word in Trie
    engine.AddDictionaryWord(long_word);

    // Test across two window widths: 300px and 640px
    int widths[] = {300, 640};

    for (int width : widths) {
        engine.SetWindowMetrics(width, 480, 24, 32);
        engine.Initialize(0, 0);
        engine.TextoutStart(long_word.c_str());

        std::string reconstructed;
        std::string out_str;
        int xmod = 0;
        int newlines = 0;
        int step = 0;
        const int max_steps = 10000;

        while (step++ < max_steps) {
            int code = engine.TextoutGetChar(out_str, xmod);
            if (code == getcEndOfString) {
                break;
            }
            if (code == getcNewLine || code == getcNewScreen) {
                newlines++;
                continue;
            }
            if (code == getcPrintChar) {
                // Strict check: xmod must never exceed window_width!
                CH_ASSERT(xmod <= width, "Horizontal overflow detected: xmod (" + std::to_string(xmod) + ") > window_width (" + std::to_string(width) + ")");
                reconstructed += out_str;
            }
        }

        CH_ASSERT(step < max_steps, "Engine stuck in infinite loop during oversized word processing");
        CH_ASSERT(newlines > 0, "Expected multiple line wraps for oversized word, got 0");
        CH_ASSERT(reconstructed == long_word, "Reconstructed text does not match original: character loss or duplication detected");
    }

    return true;
}

// Test 1.2: Oversized word with pre-existing indentation
bool Test_OversizedWord_WithIndent() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(300, 480, 24, 32);
    engine.Initialize(0, 0);

    std::string long_word = "กรุงเทพมหานครอมรรัตนโกสินทร์มหินทรายุธยามหาดิลกภพนพรัตนราชธานีบูรีรมย์อุดมราชนิเวศน์มหาสถานอมรพิมานอวตารสถิตสักกะทัตติยวิษณุกรรมประสิทธิ์";
    engine.AddDictionaryWord(long_word);

    // Start with a control token to set indent at 60px
    engine.TextoutStart(long_word.c_str());
    engine.Metrics().current_indent = 60;
    engine.Metrics().use_indent = true;

    std::string reconstructed;
    std::string out_str;
    int xmod = 0;
    int step = 0;

    while (step++ < 5000) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewLine || code == getcNewScreen) {
            CH_ASSERT(engine.Metrics().insertion_x == 60, "NewLine did not reset insertion_x to current_indent");
            continue;
        }
        if (code == getcPrintChar) {
            CH_ASSERT(xmod <= 300, "Overflow beyond window width with indent");
            reconstructed += out_str;
        }
    }

    CH_ASSERT(reconstructed == long_word, "Text mismatch with indentation");
    return true;
}

// Test 1.3: Oversized Latin word (e.g. 300 'W's) with no whitespace
bool Test_OversizedLatinWord_NoOverflow() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(300, 480, 24, 32);
    engine.Initialize(0, 0);

    std::string long_latin(300, 'W'); // 'W' is wide (~20px each at font_size=24)
    engine.TextoutStart(long_latin.c_str());

    std::string reconstructed;
    std::string out_str;
    int xmod = 0;
    int step = 0;

    while (step++ < 5000) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewLine || code == getcNewScreen) continue;
        if (code == getcPrintChar) {
            CH_ASSERT(xmod <= 300, "Latin oversized word overflow: xmod > 300");
            reconstructed += out_str;
        }
    }

    CH_ASSERT(reconstructed == long_latin, "Latin text reconstruction mismatch");
    return true;
}

// Test 1.4: Partial fit followed by mid-word wrap
bool Test_PartialFitThenMidWordWrap() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(300, 480, 24, 32);
    engine.Initialize(0, 0);

    // "เริ่มต้น " (takes ~90px), followed by a 400px dictionary word
    std::string long_word = "ความทรงจำและปาฏิหาริย์ที่ไม่มีวันลืมเลือนตลอดกาล";
    engine.AddDictionaryWord(long_word);
    std::string full_text = "เริ่มต้น " + long_word;

    engine.TextoutStart(full_text.c_str());

    std::string reconstructed;
    std::string out_str;
    int xmod = 0;
    int step = 0;
    int lines = 1;

    while (step++ < 5000) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewLine) {
            lines++;
            continue;
        }
        if (code == getcPrintChar) {
            CH_ASSERT(xmod <= 300, "Overflow on line " + std::to_string(lines));
            reconstructed += out_str;
        }
    }

    CH_ASSERT(lines >= 2, "Expected text to span multiple lines");
    CH_ASSERT(reconstructed == full_text, "Reconstructed text mismatch");
    return true;
}

// Test 1.5: Dense 4-level stacking in oversized continuous word
bool Test_OversizedFourLevelStacking() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(300, 480, 24, 32);
    engine.Initialize(0, 0);

    // Dense 4-level stacking cluster "ผู้ใหญ่อยู่ในถ้ำ" repeated 30 times without spaces
    std::string stacking_word;
    for (int i = 0; i < 30; ++i) {
        stacking_word += "ผู้ใหญ่อยู่ในถ้ำ";
    }
    engine.AddDictionaryWord(stacking_word);
    engine.TextoutStart(stacking_word.c_str());

    std::string reconstructed;
    std::string out_str;
    int xmod = 0;
    int step = 0;

    while (step++ < 5000) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewLine || code == getcNewScreen) continue;
        if (code == getcPrintChar) {
            CH_ASSERT(xmod <= 300, "Overflow during 4-level stacking word: xmod > 300");
            reconstructed += out_str;
        }
    }

    CH_ASSERT(reconstructed == stacking_word, "4-level stacking text reconstruction mismatch");
    return true;
}

// Test 1.6: Multi-page overflow with oversized dictionary word (height=96 -> max 3 lines per page)
bool Test_OversizedWord_MultiPageOverflow() {
    ThaiTextoutEngine engine;
    // 300px width, 96px height, font_size=24, line_height=32 -> 3 lines per page
    engine.SetWindowMetrics(300, 96, 24, 32);
    engine.Initialize(0, 0);

    std::string long_word;
    for (int i = 0; i < 30; ++i) {
        long_word += "คำอธิบายยาวมาก";
    }
    engine.AddDictionaryWord(long_word);
    engine.TextoutStart(long_word.c_str());

    std::string reconstructed;
    std::string out_str;
    int xmod = 0;
    int page_breaks = 0;
    int line_breaks = 0;
    int step = 0;

    while (step++ < 5000) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewScreen) {
            page_breaks++;
            // On page break, cursor resets to 0,0
            CH_ASSERT(engine.Metrics().insertion_x == 0, "insertion_x not reset on page break");
            CH_ASSERT(engine.Metrics().insertion_y == 0, "insertion_y not reset on page break");
            continue;
        }
        if (code == getcNewLine) {
            line_breaks++;
            continue;
        }
        if (code == getcPrintChar) {
            CH_ASSERT(xmod <= 300, "Overflow during multi-page test");
            reconstructed += out_str;
        }
    }

    CH_ASSERT(page_breaks > 0, "Expected at least 1 page break (getcNewScreen)");
    CH_ASSERT(reconstructed == long_word, "Multi-page text mismatch");
    return true;
}

// ============================================================================
// TEST SUITE 2: StartNewScreen Speaker Tag Formatting & Window Name
// ============================================================================

// Test 2.1: StartNewScreen in Inline Mode (name_mod == 0)
bool Test_StartNewScreen_InlineMode() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(640, 240, 24, 32);
    engine.Initialize(0, 0);
    engine.SetNameMod(0); // Inline mode

    engine.TextoutStart("สวัสดีตอนเช้าครับ");

    std::string out_str;
    int xmod = 0;
    // Consume two clusters: 'ส', 'วั'
    engine.TextoutGetChar(out_str, xmod);
    engine.TextoutGetChar(out_str, xmod);

    // Call StartNewScreen with speaker "นางิสะ"
    int ret = engine.StartNewScreen("นางิสะ");
    CH_ASSERT(ret == 1, "StartNewScreen returned error");

    // 1st token must be 【นางิสะ】
    int code1 = engine.TextoutGetChar(out_str, xmod);
    CH_ASSERT(code1 == getcPrintChar, "Expected getcPrintChar for speaker tag");
    CH_ASSERT(out_str == "【นางิสะ】", "Speaker tag formatted incorrectly: " + out_str);
    // After processing TokenNameLeft, window_name must be set to "นางิสะ"
    CH_ASSERT(engine.GetWindowName() == "นางิสะ", "window_name not set to 'นางิสะ'");

    // Collect remaining characters (direct continuation without stray quote)
    std::string remaining_dialogue;
    while (true) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcPrintChar) {
            // Verify NO control bytes \x01 or \x02 in output!
            CH_ASSERT(out_str.find('\x01') == std::string::npos, "Raw TokenNameLeft (0x01) leaked into dialogue");
            CH_ASSERT(out_str.find('\x02') == std::string::npos, "Raw TokenNameRight (0x02) leaked into dialogue");
            remaining_dialogue += out_str;
        }
    }

    CH_ASSERT(remaining_dialogue == "สดีตอนเช้าครับ", "Remaining dialogue corrupted: " + remaining_dialogue);
    return true;
}

// Test 2.2: StartNewScreen in Dedicated Name Window Mode (name_mod == 1)
bool Test_StartNewScreen_DedicatedWindowMode() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(640, 240, 24, 32);
    engine.Initialize(0, 0);
    engine.SetNameMod(1); // Dedicated window mode

    engine.TextoutStart("พวกเราจะไปโรงเรียนด้วยกัน");

    std::string out_str;
    int xmod = 0;
    engine.TextoutGetChar(out_str, xmod); // 'พ'

    // Call StartNewScreen with speaker "โทโมยะ"
    int ret = engine.StartNewScreen("โทโมยะ");
    CH_ASSERT(ret == 1, "StartNewScreen returned error");

    std::string full_dialogue;
    while (true) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcPrintChar) {
            CH_ASSERT(out_str != "【โทโมยะ】", "Speaker tag must not be printed in dedicated window mode");
            CH_ASSERT(out_str.find('\x01') == std::string::npos, "Control byte 0x01 in dialogue");
            CH_ASSERT(out_str.find('\x02') == std::string::npos, "Control byte 0x02 in dialogue");
            full_dialogue += out_str;
        }
    }

    CH_ASSERT(engine.GetWindowName() == "โทโมยะ", "window_name not set to 'โทโมยะ'");
    CH_ASSERT(full_dialogue == "วกเราจะไปโรงเรียนด้วยกัน", "Unexpected dialogue output: " + full_dialogue);
    return true;
}

// Test 2.3: StartNewScreen with empty speaker name
bool Test_StartNewScreen_EmptySpeaker() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(640, 240, 24, 32);
    engine.Initialize(0, 0);

    engine.TextoutStart("ข้อความบรรยายฉาก");
    std::string out_str;
    int xmod = 0;
    engine.TextoutGetChar(out_str, xmod);

    int ret = engine.StartNewScreen("");
    CH_ASSERT(ret == 1, "StartNewScreen empty returned error");

    std::string reconstructed;
    while (true) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) break;
        if (code == getcPrintChar) {
            CH_ASSERT(out_str.find('\x01') == std::string::npos, "Control byte leak");
            CH_ASSERT(out_str.find('\x02') == std::string::npos, "Control byte leak");
            reconstructed += out_str;
        }
    }

    CH_ASSERT(reconstructed == "อความบรรยายฉาก", "Reconstructed text mismatch: " + reconstructed);
    return true;
}

// Test 2.4: Sequential multi-screen transitions with alternating speakers
bool Test_StartNewScreen_SequentialTransitions() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(640, 240, 24, 32);
    engine.Initialize(0, 0);
    engine.SetNameMod(0);

    // Initial dialogue
    engine.TextoutStart("ข้อความเริ่มต้น");

    // Transition 1: ฟูโกะ
    engine.StartNewScreen("ฟูโกะ");
    std::string out_str;
    int xmod = 0;
    engine.TextoutGetChar(out_str, xmod);
    CH_ASSERT(out_str == "【ฟูโกะ】", "Speaker 1 tag mismatch: " + out_str);
    CH_ASSERT(engine.GetWindowName() == "ฟูโกะ", "Speaker 1 window_name mismatch");

    // Transition 2: โคโตมิ
    engine.StartNewScreen("โคโตมิ");
    engine.TextoutGetChar(out_str, xmod);
    CH_ASSERT(out_str == "【โคโตมิ】", "Speaker 2 tag mismatch: " + out_str);
    CH_ASSERT(engine.GetWindowName() == "โคโตมิ", "Speaker 2 window_name mismatch");

    // Transition 3: ซูโนฮาระ
    engine.StartNewScreen("ซูโนฮาระ");
    engine.TextoutGetChar(out_str, xmod);
    CH_ASSERT(out_str == "【ซูโนฮาระ】", "Speaker 3 tag mismatch: " + out_str);
    CH_ASSERT(engine.GetWindowName() == "ซูโนฮาระ", "Speaker 3 window_name mismatch");

    return true;
}

// Test 2.5: Direct CallDLL C-Interface with StartNewScreen
bool Test_CallDll_StartNewScreen_Dispatch() {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    const char* text = "ข้อความผ่าน CallDLL";
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(text), 0, 0, 0);

    // Call dllTextoutNewScreen with speaker "อาคิโอะ"
    const char* speaker = "อาคิโอะ";
    int res = dll.CallDLL(dllTextoutNewScreen, reinterpret_cast<intptr_t>(speaker), 0, 0, 0);
    CH_ASSERT(res == 1, "CallDLL dllTextoutNewScreen failed");

    char out_buf[128] = {0};
    int xmod = 0;
    int code = dll.CallDLL(dllTextoutGetChar, reinterpret_cast<intptr_t>(out_buf), reinterpret_cast<intptr_t>(&xmod), 0, 0);
    CH_ASSERT(code == getcPrintChar, "CallDLL TextoutGetChar return code mismatch");
    CH_ASSERT(std::string(out_buf) == "【อาคิโอะ】", "CallDLL speaker tag output mismatch: " + std::string(out_buf));
    CH_ASSERT(dll.Engine().GetWindowName() == "อาคิโอะ", "CallDLL window_name mismatch");

    return true;
}

// Test 2.6: Speaker name with complex title / spaces
bool Test_StartNewScreen_ComplexSpeakerTitle() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(640, 240, 24, 32);
    engine.Initialize(0, 0);
    engine.SetNameMod(0);

    engine.TextoutStart("บทเรียนเริ่มแล้ว");
    std::string speaker = "อาจารย์อิบุกิ โคโกะ";
    engine.StartNewScreen(speaker);

    std::string out_str;
    int xmod = 0;
    engine.TextoutGetChar(out_str, xmod);
    CH_ASSERT(out_str == "【" + speaker + "】", "Complex speaker tag formatting mismatch: " + out_str);
    CH_ASSERT(engine.GetWindowName() == speaker, "Complex speaker window_name mismatch");

    return true;
}

// ============================================================================
// MAIN RUNNER
// ============================================================================

int main(int argc, char** argv) {
    std::cout << "=================================================================" << std::endl;
    std::cout << "CLANNAD Thai rlbabel Challenger Gate 2 Empirical Verification Harness" << std::endl;
    std::cout << "=================================================================" << std::endl;

    int passed = 0;
    int failed = 0;

    // Test Suite 1: Oversized Dictionary Word Wrapping
    RUN_TEST(Test_OversizedSingleThaiWord_NoOverflow);
    RUN_TEST(Test_OversizedWord_WithIndent);
    RUN_TEST(Test_OversizedLatinWord_NoOverflow);
    RUN_TEST(Test_PartialFitThenMidWordWrap);
    RUN_TEST(Test_OversizedFourLevelStacking);
    RUN_TEST(Test_OversizedWord_MultiPageOverflow);

    // Test Suite 2: StartNewScreen Speaker Tags
    RUN_TEST(Test_StartNewScreen_InlineMode);
    RUN_TEST(Test_StartNewScreen_DedicatedWindowMode);
    RUN_TEST(Test_StartNewScreen_EmptySpeaker);
    RUN_TEST(Test_StartNewScreen_SequentialTransitions);
    RUN_TEST(Test_CallDll_StartNewScreen_Dispatch);
    RUN_TEST(Test_StartNewScreen_ComplexSpeakerTitle);

    std::cout << "=================================================================" << std::endl;
    std::cout << "Total tests: " << (passed + failed) << " | Passed: " << passed << " | Failed: " << failed << std::endl;
    std::cout << "=================================================================" << std::endl;

    return failed == 0 ? 0 : 1;
}
