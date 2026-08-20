/**
 * ============================================================================
 * test_challenger_empirical_harness.cpp
 * Challenger Gate 1 Empirical Adversarial Stress & Corner-Case Harness
 * ============================================================================
 */

#include "rlbabel_thai.h"

#include <iostream>
#include <vector>
#include <string>
#include <sstream>
#include <cassert>
#include <cstring>
#include <chrono>
#include <iomanip>

static int g_harness_pass = 0;
static int g_harness_fail = 0;

#define HARNESS_ASSERT(cond, msg) \
    do { \
        if (!(cond)) { \
            std::cerr << "[-] HARNESS FAILED: " << msg << "\n    At " << __FILE__ << ":" << __LINE__ << std::endl; \
            g_harness_fail++; \
            return; \
        } \
    } while (0)

#define HARNESS_RUN(fn) \
    do { \
        std::cout << "[HARNESS RUN ] " << #fn << "..." << std::endl; \
        int before = g_harness_fail; \
        fn(); \
        if (g_harness_fail == before) { \
            std::cout << "[HARNESS PASS] " << #fn << std::endl; \
            g_harness_pass++; \
        } else { \
            std::cout << "[HARNESS FAIL] " << #fn << std::endl; \
        } \
    } while (0)

struct FullDrainResult {
    std::string text;
    std::vector<int> codes;
    std::vector<int> xmods;
    std::vector<std::string> chunks;
    int line_breaks = 0;
    int screen_clears = 0;
    int max_xmod = 0;
    int total_chars = 0;
};

static FullDrainResult DrainWithAudit(ThaiTextoutEngine& engine, int window_width, int max_steps = 200000) {
    FullDrainResult res;
    char buf[512];
    int xmod = 0;
    int steps = 0;

    while (steps++ < max_steps) {
        std::memset(buf, 0, sizeof(buf));
        int code = engine.TextoutGetChar(buf, &xmod);
        res.codes.push_back(code);
        res.xmods.push_back(xmod);

        if (code == getcEndOfString) {
            break;
        } else if (code == getcPrintChar) {
            res.text += buf;
            res.chunks.push_back(buf);
            res.total_chars++;
            if (xmod > res.max_xmod) {
                res.max_xmod = xmod;
            }
            if (xmod > window_width) {
                std::cerr << "[-] OVERFLOW ERROR: xmod (" << xmod << ") > window_width (" << window_width 
                          << ") on chunk [" << buf << "]" << std::endl;
            }
        } else if (code == getcNewLine) {
            res.line_breaks++;
        } else if (code == getcNewScreen) {
            res.screen_clears++;
        }
    }
    return res;
}

// ============================================================================
// SUITE 1: Oversized Dictionary Words (500+ Chars) Without Word Boundaries
// ============================================================================

void Harness_OversizedThaiWord_500Chars() {
    ThaiTextoutEngine engine;
    
    // Create 700-character monolithic Thai word (50 repetitions of "พวกเขาทั้งหลาย")
    std::string long_word;
    for (int i = 0; i < 50; ++i) {
        long_word += "พวกเขาทั้งหลาย";
    }
    engine.AddDictionaryWord(long_word);

    int widths[] = {100, 250, 400, 640, 840};
    for (int w : widths) {
        engine.SetWindowMetrics(w, 480, 24, 32);
        engine.Initialize(0, 0);
        engine.TextoutStart(long_word.c_str());

        FullDrainResult res = DrainWithAudit(engine, w);

        HARNESS_ASSERT(res.text == long_word, "Text reconstruction mismatch for width " + std::to_string(w));
        HARNESS_ASSERT(res.max_xmod <= w, "Max xmod exceeded window width " + std::to_string(w));
        HARNESS_ASSERT(res.line_breaks > 0 || res.screen_clears > 0, "No line wraps occurred for oversized word");
        HARNESS_ASSERT(res.codes.back() == getcEndOfString, "Stream did not end cleanly with getcEndOfString");
    }
}

void Harness_OversizedThaiWord_1500Chars_MultiPage() {
    ThaiTextoutEngine engine;
    
    // 1500-character monolithic word
    std::string giant_word;
    for (int i = 0; i < 100; ++i) {
        giant_word += "มหัศจรรย์แห่งความรัก";
    }
    engine.AddDictionaryWord(giant_word);

    // 400x200 window: with font_size=24, line_height=32, window fits ~6 lines before screen clear
    engine.SetWindowMetrics(400, 200, 24, 32);
    engine.Initialize(0, 0);
    engine.TextoutStart(giant_word.c_str());

    FullDrainResult res = DrainWithAudit(engine, 400);

    HARNESS_ASSERT(res.text == giant_word, "1500-char word reconstruction mismatch");
    HARNESS_ASSERT(res.max_xmod <= 400, "Max xmod exceeded 400px window");
    HARNESS_ASSERT(res.screen_clears > 0, "Expected screen clears (getcNewScreen) for 1500-char word in 200px height window");
    HARNESS_ASSERT(res.line_breaks > 0, "Expected line breaks for 1500-char word");
}

void Harness_OversizedWord_WithIndentation() {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(300, 480, 24, 32);
    engine.Initialize(0, 0);

    std::string long_word;
    for (int i = 0; i < 30; ++i) {
        long_word += "ทดสอบการตัดคำยาว";
    }
    engine.AddDictionaryWord(long_word);

    // Pre-indent 80px
    engine.TextoutStart(long_word.c_str());
    engine.Metrics().current_indent = 80;
    engine.Metrics().use_indent = true;
    engine.Metrics().insertion_x = 80;

    FullDrainResult res = DrainWithAudit(engine, 300);

    HARNESS_ASSERT(res.text == long_word, "Indented oversized word text mismatch");
    HARNESS_ASSERT(res.max_xmod <= 300, "Max xmod exceeded 300px with 80px indent");
    HARNESS_ASSERT(res.line_breaks > 0, "Line breaks must occur");
}

// ============================================================================
// SUITE 2: Repeated & Orphaned Combining Marks (100 to 1,000 Marks)
// ============================================================================

void Harness_ConsecutiveOrphanedMarks_100to1000() {
    ThaiTextoutEngine engine;
    
    int counts[] = {100, 500, 1000};
    for (int count : counts) {
        engine.Initialize(0, 0);
        
        std::string marks_str;
        for (int i = 0; i < count; ++i) {
            // Alternate between Mai Ek (0x0E48), Mai Tho (0x0E49), Sara I (0x0E34), Phinthu (0x0E3A)
            switch (i % 4) {
                case 0: marks_str += "\xE0\xB9\x88"; break;
                case 1: marks_str += "\xE0\xB9\x89"; break;
                case 2: marks_str += "\xE0\xB8\xB4"; break;
                case 3: marks_str += "\xE0\xB8\xBA"; break;
            }
        }

        engine.TextoutStart(marks_str.c_str());
        FullDrainResult res = DrainWithAudit(engine, 640);

        HARNESS_ASSERT(res.text == marks_str, "Orphaned marks (" + std::to_string(count) + ") text mismatch");
        HARNESS_ASSERT(res.max_xmod == 0, "Orphaned marks must have 0 horizontal advance");
        HARNESS_ASSERT(res.codes.back() == getcEndOfString, "End of string expected");
    }
}

void Harness_OverstackedMarksOnConsonant_100Marks() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Consonant 'ก' followed by 100 upper vowels and tone marks
    std::string stacked = "ก";
    for (int i = 0; i < 50; ++i) {
        stacked += "\xE0\xB8\xB4"; // Sara I
        stacked += "\xE0\xB9\x89"; // Mai Tho
    }

    engine.TextoutStart(stacked.c_str());
    FullDrainResult res = DrainWithAudit(engine, 640);

    HARNESS_ASSERT(res.text == stacked, "Overstacked 100 marks on consonant text mismatch");
    HARNESS_ASSERT(res.max_xmod > 0, "Base consonant width must be positive");
    HARNESS_ASSERT(res.codes.back() == getcEndOfString, "Clean termination");
}

void Harness_OrphanedMarksBetweenWords() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    // Word + 20 orphaned marks + Word
    std::string text = "สวัสดี";
    for (int i = 0; i < 20; ++i) {
        text += "\xE0\xB9\x88"; // Mai Ek
    }
    text += "ครับ";

    engine.TextoutStart(text.c_str());
    FullDrainResult res = DrainWithAudit(engine, 640);

    HARNESS_ASSERT(res.text == text, "Orphaned marks between words text mismatch");
    HARNESS_ASSERT(res.codes.back() == getcEndOfString, "Clean termination");
}

// ============================================================================
// SUITE 3: Multi-Page Dialogue Transitions & Speaker Name Continuation
// ============================================================================

void Harness_StartNewScreen_InlineMode() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetNameMod(0); // Inline mode
    engine.SetWindowMetrics(640, 240, 24, 32);

    engine.TextoutStart("สวัสดีตอนเช้าครับทุกคน");

    // Fetch first 2 clusters
    char buf[128];
    int xmod = 0;
    engine.TextoutGetChar(buf, &xmod);
    engine.TextoutGetChar(buf, &xmod);

    // Call StartNewScreen with speaker "นางิสะ"
    int ret = engine.StartNewScreen("นางิสะ");
    HARNESS_ASSERT(ret == 1, "StartNewScreen returned error");

    // First emitted token must be inline speaker tag: 【นางิสะ】
    int code1 = engine.TextoutGetChar(buf, &xmod);
    HARNESS_ASSERT(code1 == getcPrintChar, "Expected getcPrintChar for inline speaker tag");
    HARNESS_ASSERT(std::string(buf) == "【นางิสะ】", "Expected 【นางิสะ】, got: " + std::string(buf));
    HARNESS_ASSERT(engine.GetWindowName() == "นางิสะ", "window_name not updated to 'นางิสะ'");

    // Subsequent tokens must be the remaining dialogue
    std::string remaining;
    while (true) {
        std::memset(buf, 0, sizeof(buf));
        int code = engine.TextoutGetChar(buf, &xmod);
        if (code == getcEndOfString) break;
        if (code == getcPrintChar) {
            HARNESS_ASSERT(std::string(buf).find('\x01') == std::string::npos, "Control byte 0x01 leaked");
            HARNESS_ASSERT(std::string(buf).find('\x02') == std::string::npos, "Control byte 0x02 leaked");
            remaining += buf;
        }
    }

    HARNESS_ASSERT(remaining.find("ทุกคน") != std::string::npos, "Remaining dialogue corrupted: " + remaining);
}

void Harness_StartNewScreen_DedicatedWindowMode() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetNameMod(1); // Dedicated window mode
    engine.SetWindowMetrics(640, 240, 24, 32);

    engine.TextoutStart("ยินดีต้อนรับสู่คลานนาด");

    char buf[128];
    int xmod = 0;
    engine.TextoutGetChar(buf, &xmod);

    // StartNewScreen with speaker "โทโมยะ"
    int ret = engine.StartNewScreen("โทโมยะ");
    HARNESS_ASSERT(ret == 1, "StartNewScreen returned error");

    // In dedicated window mode (name_mod == 1), inline tag 【โทโมยะ】 is suppressed!
    // The first TextoutGetChar consumes the token block, sets window_name, and returns next dialogue char
    std::string dialogue;
    bool first = true;
    while (true) {
        std::memset(buf, 0, sizeof(buf));
        int code = engine.TextoutGetChar(buf, &xmod);
        if (code == getcEndOfString) break;
        if (first) {
            HARNESS_ASSERT(engine.GetWindowName() == "โทโมยะ", "window_name not updated to 'โทโมยะ'");
            first = false;
        }
        if (code == getcPrintChar) {
            HARNESS_ASSERT(std::string(buf) != "【โทโมยะ】", "Speaker tag must not be printed inline in mode 1");
            HARNESS_ASSERT(std::string(buf).find('\x01') == std::string::npos, "Control byte 0x01 leaked");
            HARNESS_ASSERT(std::string(buf).find('\x02') == std::string::npos, "Control byte 0x02 leaked");
            dialogue += buf;
        }
    }

    HARNESS_ASSERT(dialogue.find("คลานนาด") != std::string::npos, "Dialogue continuation mismatch: " + dialogue);
}

void Harness_MultiPageSpeakerContinuation_5Pages() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetNameMod(0);
    engine.SetWindowMetrics(300, 100, 24, 32); // Small window causing frequent page clears

    std::string monologue = "\x01นางิสะ\x02อันปัง... วันนี้เป็นวันที่อากาศดีมากเลยนะคะ พวกเราทุกคนกำลังเตรียมตัวสำหรับงานเทศกาลโรงเรียนที่กำลังจะมาถึงในสัปดาห์หน้า ฉันหวังว่าทุกคนจะมีความสุขและสนุกไปด้วยกัน";
    engine.TextoutStart(monologue.c_str());

    int pages = 0;
    int steps = 0;
    std::string full_accumulated;
    char buf[256];
    int xmod = 0;

    while (steps++ < 10000) {
        std::memset(buf, 0, sizeof(buf));
        int code = engine.TextoutGetChar(buf, &xmod);
        if (code == getcEndOfString) {
            break;
        } else if (code == getcNewScreen) {
            pages++;
            // Simulate RealLive script page turn handler: call StartNewScreen with current speaker
            engine.StartNewScreen(engine.GetWindowName());
        } else if (code == getcPrintChar) {
            full_accumulated += buf;
        }
    }

    HARNESS_ASSERT(pages >= 2, "Expected at least 2 page transitions in small window");
    HARNESS_ASSERT(engine.GetWindowName() == "นางิสะ", "Speaker name must persist across all pages");
    HARNESS_ASSERT(full_accumulated.find("เทศกาลโรงเรียน") != std::string::npos, "Monologue body preserved");
}

// ============================================================================
// MAIN HARNESS ENTRY POINT
// ============================================================================

int main() {
    std::cout << "=================================================================" << std::endl;
    std::cout << "CHALLENGER GATE 1 EMPIRICAL ADVERSARIAL STRESS HARNESS" << std::endl;
    std::cout << "=================================================================" << std::endl;

    auto start_time = std::chrono::high_resolution_clock::now();

    // Suite 1: Oversized Words
    HARNESS_RUN(Harness_OversizedThaiWord_500Chars);
    HARNESS_RUN(Harness_OversizedThaiWord_1500Chars_MultiPage);
    HARNESS_RUN(Harness_OversizedWord_WithIndentation);

    // Suite 2: Repeated & Orphaned Combining Marks
    HARNESS_RUN(Harness_ConsecutiveOrphanedMarks_100to1000);
    HARNESS_RUN(Harness_OverstackedMarksOnConsonant_100Marks);
    HARNESS_RUN(Harness_OrphanedMarksBetweenWords);

    // Suite 3: Multi-Page & Speaker Continuation
    HARNESS_RUN(Harness_StartNewScreen_InlineMode);
    HARNESS_RUN(Harness_StartNewScreen_DedicatedWindowMode);
    HARNESS_RUN(Harness_MultiPageSpeakerContinuation_5Pages);

    auto elapsed = std::chrono::duration_cast<std::chrono::microseconds>(
        std::chrono::high_resolution_clock::now() - start_time).count();

    std::cout << "=================================================================" << std::endl;
    std::cout << "HARNESS SUMMARY: " << g_harness_pass << " PASSED, " << g_harness_fail << " FAILED in " 
              << elapsed / 1000.0 << " ms" << std::endl;
    std::cout << "=================================================================" << std::endl;

    return g_harness_fail > 0 ? 1 : 0;
}
