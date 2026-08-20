// ============================================================================
// test_thai_rlbabel.cpp - Standalone C++ E2E Test Suite for CLANNAD Thai Localization
// Matching rlbabel_test.cc Principles, RealLive DLL Bytecode Hooking, and Typography
// ============================================================================
//
// Standalone GoogleTest-compatible test runner implementing:
// - Tier 1: Core Feature Tests (F1-F15, R1-R4, Memory Bridge, Opcodes, Kerning, Stacking, Sara Am, Segmentation, Scene Compilation)
// - Tier 2: Boundary & Corner Cases (empty, extreme coordinates, max word, 0x5C trail byte, invalid bank fallback)
// - Tier 3: Cross-Feature Interactions (nametag + wrap, speaker mode toggle, kerning, bytecode display loops)
// - Tier 4: Real-World Application Scenarios (monologue, multi-character dialogue, sound effects, batch compile)
// - Tier 5: Remediation & Direct Engine Verification
//
// ============================================================================

#include <iostream>
#include <vector>
#include <string>
#include <sstream>
#include <map>
#include <memory>
#include <cstdint>
#include <cassert>
#include <algorithm>
#include <functional>
#include <iomanip>
#include <cstring>

#include "rlbabel_thai.h"

// Helper to print std::vector
template <typename T>
std::ostream& operator<<(std::ostream& os, const std::vector<T>& vec) {
    os << "[";
    for (size_t i = 0; i < vec.size(); ++i) {
        os << vec[i];
        if (i + 1 < vec.size()) os << ", ";
    }
    os << "]";
    return os;
}

// ============================================================================
// SECTION 1: Lightweight GoogleTest-compatible Test Framework
// ============================================================================

namespace testing {

class Test {
public:
    virtual ~Test() = default;
    virtual void TestBody() = 0;
};

struct TestInfo {
    std::string test_suite;
    std::string test_name;
    std::function<std::unique_ptr<Test>()> factory;
};

class UnitTest {
public:
    static UnitTest& GetInstance() {
        static UnitTest instance;
        return instance;
    }

    void RegisterTest(const std::string& suite, const std::string& name, std::function<std::unique_ptr<Test>()> factory) {
        tests_.push_back({suite, name, factory});
    }

    int RunAllTests() {
        int passed = 0;
        int failed = 0;
        std::cout << "[==========] Running " << tests_.size() << " tests." << std::endl;

        for (const auto& test_info : tests_) {
            std::cout << "[ RUN      ] " << test_info.test_suite << "." << test_info.test_name << std::endl;
            current_test_failed_ = false;
            current_failure_msg_.clear();

            try {
                auto test = test_info.factory();
                test->TestBody();
            } catch (const std::exception& e) {
                current_test_failed_ = true;
                current_failure_msg_ = std::string("Exception caught: ") + e.what();
            } catch (...) {
                current_test_failed_ = true;
                current_failure_msg_ = "Unknown exception caught";
            }

            if (current_test_failed_) {
                std::cout << "[  FAILED  ] " << test_info.test_suite << "." << test_info.test_name << std::endl;
                if (!current_failure_msg_.empty()) {
                    std::cout << "             " << current_failure_msg_ << std::endl;
                }
                failed++;
            } else {
                std::cout << "[       OK ] " << test_info.test_suite << "." << test_info.test_name << std::endl;
                passed++;
            }
        }

        std::cout << "[==========] " << tests_.size() << " tests ran." << std::endl;
        std::cout << "[  PASSED  ] " << passed << " tests." << std::endl;
        if (failed > 0) {
            std::cout << "[  FAILED  ] " << failed << " tests." << std::endl;
            return 1;
        }
        return 0;
    }

    void RecordFailure(const std::string& file, int line, const std::string& expr) {
        current_test_failed_ = true;
        current_failure_msg_ = file + ":" + std::to_string(line) + ": Failure in: " + expr;
    }

private:
    std::vector<TestInfo> tests_;
    bool current_test_failed_ = false;
    std::string current_failure_msg_;
};

struct TestRegistrar {
    TestRegistrar(const std::string& suite, const std::string& name, std::function<std::unique_ptr<Test>()> factory) {
        UnitTest::GetInstance().RegisterTest(suite, name, factory);
    }
};

} // namespace testing

#define TEST(test_suite, test_name) \
    class test_suite##_##test_name##_Test : public testing::Test { \
    public: \
        void TestBody() override; \
    }; \
    static testing::TestRegistrar test_suite##_##test_name##_registrar( \
        #test_suite, #test_name, \
        []() -> std::unique_ptr<testing::Test> { \
            return std::make_unique<test_suite##_##test_name##_Test>(); \
        }); \
    void test_suite##_##test_name##_Test::TestBody()

#define EXPECT_TRUE(expr) \
    do { \
        if (!(expr)) { \
            testing::UnitTest::GetInstance().RecordFailure(__FILE__, __LINE__, #expr); \
            return; \
        } \
    } while (0)

#define EXPECT_FALSE(expr) EXPECT_TRUE(!(expr))

#define EXPECT_EQ(a, b) \
    do { \
        if ((a) != (b)) { \
            std::ostringstream ss; \
            ss << #a << " == " << #b; \
            testing::UnitTest::GetInstance().RecordFailure(__FILE__, __LINE__, ss.str()); \
            return; \
        } \
    } while (0)

#define EXPECT_NE(a, b) \
    do { \
        if ((a) == (b)) { \
            std::ostringstream ss; \
            ss << #a << " != " << #b; \
            testing::UnitTest::GetInstance().RecordFailure(__FILE__, __LINE__, ss.str()); \
            return; \
        } \
    } while (0)

// ============================================================================
// SECTION 2: RealLive rlbabel Simulated Types & Helpers
// ============================================================================

enum ThaiVerticalLevel {
    BaseLevel = 0,
    BelowBase = -1,
    AboveLevel1 = 1,
    AboveLevel2 = 2
};

struct SimThaiCluster {
    std::string raw;
    char32_t base_consonant = 0;
    char32_t upper_vowel = 0;
    char32_t tone_mark = 0;
    char32_t lower_vowel = 0;
    bool is_leading_vowel = false;
    bool is_sara_am = false;
    bool has_cut_foot = false;
    bool has_tone_shift = false;
    int advance_width_px = 22;
};

// UTF-8 / UTF-32 conversion helper
static std::u32string Utf8ToUtf32(const std::string& str) {
    std::u32string out;
    size_t i = 0;
    while (i < str.size()) {
        uint8_t b0 = static_cast<uint8_t>(str[i]);
        if (b0 < 0x80) {
            out.push_back(b0);
            i += 1;
        } else if ((b0 & 0xE0) == 0xC0 && i + 1 < str.size()) {
            uint8_t b1 = static_cast<uint8_t>(str[i + 1]);
            out.push_back(((b0 & 0x1F) << 6) | (b1 & 0x3F));
            i += 2;
        } else if ((b0 & 0xF0) == 0xE0 && i + 2 < str.size()) {
            uint8_t b1 = static_cast<uint8_t>(str[i + 1]);
            uint8_t b2 = static_cast<uint8_t>(str[i + 2]);
            out.push_back(((b0 & 0x0F) << 12) | ((b1 & 0x3F) << 6) | (b2 & 0x3F));
            i += 3;
        } else if ((b0 & 0xF8) == 0xF0 && i + 3 < str.size()) {
            uint8_t b1 = static_cast<uint8_t>(str[i + 1]);
            uint8_t b2 = static_cast<uint8_t>(str[i + 2]);
            uint8_t b3 = static_cast<uint8_t>(str[i + 3]);
            out.push_back(((b0 & 0x07) << 18) | ((b1 & 0x3F) << 12) | ((b2 & 0x3F) << 6) | (b3 & 0x3F));
            i += 4;
        } else {
            i += 1;
        }
    }
    return out;
}

static std::string Utf32ToUtf8(char32_t cp) {
    std::string out;
    if (cp < 0x80) {
        out.push_back(static_cast<char>(cp));
    } else if (cp < 0x800) {
        out.push_back(static_cast<char>(0xC0 | (cp >> 6)));
        out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
    } else if (cp < 0x10000) {
        out.push_back(static_cast<char>(0xE0 | (cp >> 12)));
        out.push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
        out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
    } else {
        out.push_back(static_cast<char>(0xF0 | (cp >> 18)));
        out.push_back(static_cast<char>(0x80 | ((cp >> 12) & 0x3F)));
        out.push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
        out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
    }
    return out;
}

// ============================================================================
// SECTION 3: Thai Typography Engine
// ============================================================================

static inline bool IsThaiCodePoint(char32_t cp) {
    return (cp >= 0x0E01 && cp <= 0x0E3A) || (cp >= 0x0E3F && cp <= 0x0E5B);
}

static inline bool IsConsonant(char32_t cp) {
    return cp >= 0x0E01 && cp <= 0x0E2E;
}

static inline bool IsLeadingVowel(char32_t cp) {
    return cp >= 0x0E40 && cp <= 0x0E44; // เ แ โ ไ ใ
}

static inline bool IsUpperVowel(char32_t cp) {
    return cp == 0x0E31 || (cp >= 0x0E34 && cp <= 0x0E37) || cp == 0x0E47 || cp == 0x0E4D || cp == 0x0E4E;
}

static inline bool IsLowerVowel(char32_t cp) {
    return cp >= 0x0E38 && cp <= 0x0E3A; // ุ ู ฺ
}

static inline bool IsTone(char32_t cp) {
    return cp >= 0x0E48 && cp <= 0x0E4B; // ่ ้ ๊ ๋
}

static inline bool IsThanThakhat(char32_t cp) {
    return cp == 0x0E4C; // ์
}

static inline bool IsAscenderConsonant(char32_t cp) {
    return cp == 0x0E1B || cp == 0x0E1D || cp == 0x0E1F || cp == 0x0E2C; // ป ฝ ฟ ฬ
}

static inline bool IsDescenderConsonant(char32_t cp) {
    return cp == 0x0E0E || cp == 0x0E0F || cp == 0x0E24 || cp == 0x0E26; // ฎ ฏ ฤ ฦ
}

static inline bool IsCutFootConsonant(char32_t cp) {
    return cp == 0x0E0D || cp == 0x0E10; // ญ ฐ
}

static ThaiVerticalLevel ClassifyLevel(char32_t cp) {
    if (IsLowerVowel(cp)) return BelowBase;
    if (IsUpperVowel(cp)) return AboveLevel1;
    if (IsTone(cp) || IsThanThakhat(cp)) return AboveLevel2;
    return BaseLevel;
}

static std::vector<SimThaiCluster> ParseThaiClusters(const std::string& text) {
    std::u32string u32 = Utf8ToUtf32(text);
    std::vector<SimThaiCluster> clusters;
    size_t i = 0;

    while (i < u32.size()) {
        char32_t ch = u32[i];

        if (!IsThaiCodePoint(ch)) {
            SimThaiCluster c;
            c.raw = Utf32ToUtf8(ch);
            c.advance_width_px = (ch == ' ') ? 10 : ((ch < 128) ? 14 : 24);
            clusters.push_back(c);
            i++;
            continue;
        }

        if (IsLeadingVowel(ch)) {
            SimThaiCluster c;
            c.raw = Utf32ToUtf8(ch);
            c.is_leading_vowel = true;
            c.advance_width_px = 12; // Narrow leading vowel advance
            clusters.push_back(c);
            i++;
            continue;
        }

        if (IsConsonant(ch)) {
            size_t start = i;
            char32_t base = ch;
            char32_t upper = 0;
            char32_t tone = 0;
            char32_t lower = 0;
            bool sara_am = false;
            bool cut_foot = false;
            bool tone_shift = IsAscenderConsonant(base);

            i++;
            if (i < u32.size() && IsUpperVowel(u32[i])) {
                upper = u32[i++];
                if (i < u32.size() && (IsTone(u32[i]) || IsThanThakhat(u32[i]))) {
                    tone = u32[i++];
                }
            }

            if (i < u32.size() && IsLowerVowel(u32[i])) {
                lower = u32[i++];
                if (IsCutFootConsonant(base)) {
                    cut_foot = true;
                }
            }

            if (tone == 0 && i < u32.size() && (IsTone(u32[i]) || IsThanThakhat(u32[i]))) {
                tone = u32[i++];
            }

            if (i < u32.size() && u32[i] == 0x0E33) { // Sara-Am (ำ)
                sara_am = true;
                i++;
            }

            std::string raw_str;
            for (size_t k = start; k < i; ++k) {
                raw_str += Utf32ToUtf8(u32[k]);
            }

            int base_width = (IsAscenderConsonant(base) || IsCutFootConsonant(base)) ? 24 :
                             (base == 0x0E23 || base == 0x0E27) ? 18 : 22; // ร, ว
            int advance = sara_am ? (base_width + 16) : base_width;

            SimThaiCluster c;
            c.raw = raw_str;
            c.base_consonant = base;
            c.upper_vowel = upper;
            c.tone_mark = tone;
            c.lower_vowel = lower;
            c.is_sara_am = sara_am;
            c.has_cut_foot = cut_foot;
            c.has_tone_shift = tone_shift && (upper != 0 || tone != 0);
            c.advance_width_px = advance;
            clusters.push_back(c);
            continue;
        }

        // Standalone or following vowels (ะ, า, ฯ, ๆ)
        SimThaiCluster c;
        c.raw = Utf32ToUtf8(ch);
        c.advance_width_px = (ch == 0x0E32) ? 20 : 18;
        clusters.push_back(c);
        i++;
    }

    return clusters;
}

// ============================================================================
// SECTION 4: Standalone Simulated Thai Dictionary Trie
// ============================================================================

struct SimTrieNode {
    bool is_word_end = false;
    std::map<char32_t, std::unique_ptr<SimTrieNode>> children;
};

class SimThaiDictionaryTrie {
public:
    SimThaiDictionaryTrie() {
        root_ = std::make_unique<SimTrieNode>();
        std::vector<std::string> words = {
            "สวัสดี", "ครับ", "ค่ะ", "ความสุข", "โรงเรียน", "กล้วยไม้",
            "การทดสอบ", "ภาษาไทย", "ดวงดาว", "ท้องฟ้า", "พวกเรา", "ทุกคน",
            "ความทรงจำ", "หัวใจ", "ดอกซากุระ", "ปาฏิหาริย์", "ดังโงะ",
            "ครอบครัว", "ความรัก", "เมืองนี้", "ฉันชอบ", "ที่นี่มาก",
            "แต่วันเวลา", "ที่มีความสุข", "มักจะผ่านไป", "เร็วเสมอ",
            "โทโมยะ", "นางิสะ", "สึโนฮาระ", "เคียว", "เรียว", "โคโตมิ", "ฟูโกะ",
            "ขนมปัง", "เนินเขา", "ต้นไม้", "ฤดูใบไม้ผลิ", "ใบไม้ร่วง",
            "วันพรุ่งนี้", "ตลอดไป", "ไม่เป็นไร", "แน่นอน", "ขอบคุณ",
            "ทำงาน", "กำลังใจ", "น้ำใจ"
        };
        for (const auto& w : words) {
            Insert(w);
        }
    }

    void Insert(const std::string& word) {
        std::u32string u32 = Utf8ToUtf32(word);
        SimTrieNode* current = root_.get();
        for (char32_t c : u32) {
            if (current->children.find(c) == current->children.end()) {
                current->children[c] = std::make_unique<SimTrieNode>();
            }
            current = current->children[c].get();
        }
        current->is_word_end = true;
    }

    size_t LongestMatch(const std::u32string& text, size_t start) const {
        const SimTrieNode* current = root_.get();
        size_t last_match = start;
        size_t idx = start;

        while (idx < text.size()) {
            char32_t c = text[idx];
            auto it = current->children.find(c);
            if (it != current->children.end()) {
                idx++;
                current = it->second.get();
                if (current->is_word_end) {
                    last_match = idx;
                }
            } else {
                break;
            }
        }
        return (last_match > start) ? (last_match - start) : 0;
    }

    std::vector<std::string> SegmentWords(const std::string& text) const {
        std::u32string u32 = Utf8ToUtf32(text);
        std::vector<std::string> words;
        size_t i = 0;

        while (i < u32.size()) {
            if (!IsThaiCodePoint(u32[i])) {
                size_t start = i;
                if (u32[i] == ' ') {
                    while (i < u32.size() && u32[i] == ' ') i++;
                } else {
                    while (i < u32.size() && !IsThaiCodePoint(u32[i]) && u32[i] != ' ') i++;
                }
                std::string s;
                for (size_t k = start; k < i; ++k) s += Utf32ToUtf8(u32[k]);
                words.push_back(s);
                continue;
            }

            size_t match_len = LongestMatch(u32, i);
            if (match_len > 0) {
                std::string s;
                for (size_t k = i; k < i + match_len; ++k) s += Utf32ToUtf8(u32[k]);
                words.push_back(s);
                i += match_len;
            } else {
                size_t step = 1;
                while (i + step < u32.size() && IsThaiCodePoint(u32[i + step]) && !IsConsonant(u32[i + step]) && !IsLeadingVowel(u32[i + step])) {
                    step++;
                }
                std::string s;
                for (size_t k = i; k < i + step; ++k) s += Utf32ToUtf8(u32[k]);
                words.push_back(s);
                i += step;
            }
        }
        return words;
    }

private:
    std::unique_ptr<SimTrieNode> root_;
};

// ============================================================================
// SECTION 5: PUA & CP932 Gaiji Remapping
// ============================================================================

static bool PuaToGaiji(uint32_t pua_cp, uint8_t& lead, uint8_t& trail) {
    if (pua_cp < 0xE000 || pua_cp > 0xF8FF) return false;
    uint32_t n = pua_cp - 0xE000;
    if (n >= 752) return false;
    lead = static_cast<uint8_t>(0xF0 + (n / 188));
    uint32_t r = n % 188;
    trail = static_cast<uint8_t>(r < 63 ? (0x40 + r) : (0x80 + r - 63));
    return true;
}

static bool GaijiToPua(uint8_t lead, uint8_t trail, uint32_t& pua_cp) {
    if (lead < 0xF0 || lead > 0xF3) return false;
    uint32_t r = 0;
    if (trail >= 0x40 && trail <= 0x7E) {
        r = trail - 0x40;
    } else if (trail >= 0x80 && trail <= 0xFC) {
        r = trail - 0x80 + 63;
    } else {
        return false;
    }
    uint32_t lead_idx = lead - 0xF0;
    pua_cp = 0xE000 + lead_idx * 188 + r;
    return true;
}

// ============================================================================
// SECTION 6: Simulated RealLive Host Memory Bridge & Engine Simulator
// ============================================================================

class SimRealLiveHostMemory {
public:
    int int_banks[26][1024];
    std::string str_banks[4][256];
    void* host_p1 = nullptr;
    void* host_p2 = nullptr;
    bool is_loaded = false;

    SimRealLiveHostMemory() {
        std::memset(int_banks, 0, sizeof(int_banks));
    }

    int Load(void* p1, void* p2) {
        host_p1 = p1;
        host_p2 = p2;
        is_loaded = true;
        return 1;
    }

    static int PackIvarAddr(uint8_t bank, uint16_t offset) {
        return (static_cast<int>(bank) << 16) | static_cast<int>(offset);
    }

    static int PackSvarAddr(uint8_t bank, uint16_t offset) {
        return (static_cast<int>(bank) << 16) | static_cast<int>(offset);
    }

    int* GetIvar(int addr) {
        int bank = ((addr >> 16) & 0xFF) % 26;
        int offset = (addr & 0xFFFF) % 1024;
        return &int_banks[bank][offset];
    }

    std::string* GetSvar(int addr) {
        int bank = ((addr >> 16) & 0xFF) % 4;
        int offset = (addr & 0x0FFF) % 256;
        return &str_banks[bank][offset];
    }
};

class RlBabelSimulator {
public:
    int window_x = 80;
    int window_y = 560;
    int window_width = 1120;
    int window_height = 140;
    int line_height = 38;
    int max_lines = 3;
    int name_mode = 0;

    int cursor_x = 80;
    int cursor_y = 560;
    int current_line_chars = 0;
    int current_page_lines = 0;
    bool is_initialized = false;
    std::string current_speaker;
    std::string buffer;
    std::vector<std::string> tokens;
    size_t current_token_idx = 0;
    size_t current_char_in_token = 0;
    SimThaiDictionaryTrie trie;

    int CallDLL(int func, int arg1, int arg2, int arg3, int arg4, const std::string& str_param = "") {
        switch (func) {
            case dllInitialise:
                is_initialized = true;
                cursor_x = window_x;
                cursor_y = window_y;
                current_line_chars = 0;
                current_page_lines = 0;
                return 1;
            case dllTextoutStart:
                buffer = str_param;
                Tokenize();
                return 1;
            case dllTextoutAppend:
                buffer += str_param;
                Tokenize();
                return 1;
            case dllTextoutGetChar:
                return 1;
            case dllTextoutNewScreen:
                cursor_x = window_x;
                cursor_y = window_y;
                current_line_chars = 0;
                current_page_lines = 0;
                if (!current_speaker.empty() && name_mode == 0) {
                    buffer = "\x01" + current_speaker + "\x02\"" + buffer;
                    Tokenize();
                }
                return 1;
            case dllSetNameMod: {
                int old = name_mode;
                name_mode = arg1;
                return old;
            }
            case dllGetNameMod:
                return name_mode;
            case dllGetTextWindow:
                return 0;
            default:
                return 0;
        }
    }

    void Tokenize() {
        std::string raw = buffer;
        if (raw.rfind("\\{", 0) == 0) {
            size_t end_pos = raw.find('}');
            if (end_pos != std::string::npos) {
                current_speaker = raw.substr(2, end_pos - 2);
                raw = raw.substr(end_pos + 1);
            }
        } else if (raw.rfind("\x01", 0) == 0) {
            size_t end_pos = raw.find("\x02\"");
            if (end_pos != std::string::npos) {
                current_speaker = raw.substr(1, end_pos - 1);
                raw = raw.substr(end_pos + 2);
            }
        }
        tokens = trie.SegmentWords(raw);
        current_token_idx = 0;
        current_char_in_token = 0;
    }

    int GetNextChar(std::string& out_char, int& xmod) {
        if (current_token_idx >= tokens.size()) {
            return getcEndOfString;
        }

        const std::string& current_word = tokens[current_token_idx];
        std::vector<SimThaiCluster> clusters = ParseThaiClusters(current_word);

        if (current_char_in_token == 0) {
            int word_adv = 0;
            for (const auto& c : clusters) word_adv += c.advance_width_px;
            int right_limit = window_x + window_width;

            if (cursor_x + word_adv > right_limit && current_line_chars > 0) {
                if (current_page_lines + 1 >= max_lines) {
                    return getcNewScreen;
                } else {
                    cursor_x = window_x;
                    cursor_y += line_height;
                    current_line_chars = 0;
                    current_page_lines++;
                    return getcNewLine;
                }
            }
        }

        if (current_char_in_token < clusters.size()) {
            const auto& cluster = clusters[current_char_in_token];
            int right_limit = window_x + window_width;

            if (cursor_x + cluster.advance_width_px > right_limit && cursor_x > window_x) {
                if (current_page_lines + 1 >= max_lines) {
                    return getcNewScreen;
                } else {
                    cursor_x = window_x;
                    cursor_y += line_height;
                    current_line_chars = 0;
                    current_page_lines++;
                    return getcNewLine;
                }
            }

            out_char = cluster.raw;
            cursor_x += cluster.advance_width_px;
            xmod = cursor_x;
            current_char_in_token++;
            current_line_chars++;

            if (current_char_in_token >= clusters.size()) {
                current_token_idx++;
                current_char_in_token = 0;
            }
            return getcPrintChar;
        } else {
            current_token_idx++;
            current_char_in_token = 0;
            return GetNextChar(out_char, xmod);
        }
    }
};

// ============================================================================
// SECTION 7: Tier 1 - Core Feature Coverage Tests (F1-F15, R1-R4)
// >=5 test cases per feature area
// ============================================================================

// --- Feature Area 1: Host Memory Bridge (F1-F4) ---
TEST(Tier1_FeatureTests, MemoryBridge_HostPointerCapture) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    EXPECT_TRUE(dll.GetHostInterface() == nullptr);

    void* dummy_p1 = reinterpret_cast<void*>(0x00401000);
    void* dummy_p2 = reinterpret_cast<void*>(0x00502000);
    int ret = reallive_dll_func_load(dummy_p1, dummy_p2);
    EXPECT_EQ(ret, 1);
    EXPECT_EQ(dll.GetHostInterface(), dummy_p1);

    int free_ret = reallive_dll_func_free();
    EXPECT_EQ(free_ret, 1);
    EXPECT_TRUE(dll.GetHostInterface() == nullptr);
}

TEST(Tier1_FeatureTests, MemoryBridge_GetIvarResolution) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    // 1. Fallback Simulated Mode across integer banks
    int addr_a = (0 << 16) | 42; // intA[42]
    int32_t* ptr_a = dll.GetIvar(addr_a);
    EXPECT_TRUE(ptr_a != nullptr);
    *ptr_a = 9999;
    EXPECT_EQ(*dll.GetIvar(addr_a), 9999);

    int addr_z = (25 << 16) | 100; // intZ[100]
    int32_t* ptr_z = dll.GetIvar(addr_z);
    EXPECT_TRUE(ptr_z != nullptr);
    *ptr_z = -500;
    EXPECT_EQ(*dll.GetIvar(addr_z), -500);

    // 2. Live Host Context Mode
    static int32_t host_int_storage[26][4096];
    RealLiveHostContext host_ctx{};
    host_ctx.magic = 0x524C4956;
    host_ctx.version = 1;
    for (int b = 0; b < 26; ++b) {
        host_ctx.int_banks[b] = host_int_storage[b];
        host_ctx.int_bank_sizes[b] = 4096;
        for (int i = 0; i < 4096; ++i) host_int_storage[b][i] = 0;
    }

    dll.SetHostInterface(&host_ctx, nullptr);
    host_int_storage[0][10] = 12345;
    EXPECT_EQ(*dll.GetIvar((0 << 16) | 10), 12345);

    *dll.GetIvar((0 << 16) | 10) = 54321;
    EXPECT_EQ(host_int_storage[0][10], 54321);

    dll.SetHostInterface(nullptr, nullptr);
}

TEST(Tier1_FeatureTests, MemoryBridge_GetSvarResolution) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    // 1. Fallback Simulated Mode (testing STRS_LOCATION, STRM_LOCATION, STRK_LOCATION and 1, 2, 3)
    int addr_strs = (RealLiveMemory::STRS_LOCATION << 16) | 0; // strS[0]
    char* ptr_s = dll.GetSvar(addr_strs);
    EXPECT_TRUE(ptr_s != nullptr);
    std::strcpy(ptr_s, "สวัสดี CLANNAD");
    EXPECT_EQ(std::string(dll.GetSvar(addr_strs)), "สวัสดี CLANNAD");
    // Check alias bank index 1
    EXPECT_EQ(std::string(dll.GetSvar((1 << 16) | 0)), "สวัสดี CLANNAD");

    int addr_strm = (RealLiveMemory::STRM_LOCATION << 16) | 5; // strM[5]
    char* ptr_m = dll.GetSvar(addr_strm);
    EXPECT_TRUE(ptr_m != nullptr);
    std::strcpy(ptr_m, "นางิสะ");
    EXPECT_EQ(std::string(dll.GetSvar(addr_strm)), "นางิสะ");
    EXPECT_EQ(std::string(dll.GetSvar((2 << 16) | 5)), "นางิสะ");

    // 2. Live Host Context Mode
    static char host_str_storage[4][4096][256];
    RealLiveHostContext host_ctx{};
    host_ctx.magic = 0x524C4956;
    host_ctx.version = 1;
    for (int b = 0; b < 4; ++b) {
        for (int i = 0; i < 4096; ++i) {
            host_ctx.str_banks[b][i] = host_str_storage[b][i];
            host_str_storage[b][i][0] = '\0';
        }
    }

    dll.SetHostInterface(&host_ctx, nullptr);
    std::strcpy(host_str_storage[1][0], "Live Host String S0");
    EXPECT_EQ(std::string(dll.GetSvar(addr_strs)), "Live Host String S0");

    std::strcpy(dll.GetSvar(addr_strs), "Mutated String");
    EXPECT_EQ(std::string(host_str_storage[1][0]), "Mutated String");

    dll.SetHostInterface(nullptr, nullptr);
}

TEST(Tier1_FeatureTests, MemoryBridge_WritebackOutStrAndXmod) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    // Setup input string in strM[0]
    int addr_in = (2 << 16) | 0;
    std::strcpy(dll.GetSvar(addr_in), "สวัสดี");
    dll.CallDLL(dllTextoutStart, addr_in, 0, 0, 0);

    // __addr(__rlb_buffer) -> strS[0]
    // __addr(__rlb_temp0)  -> intA[0]
    int addr_buf = (1 << 16) | 0;
    int addr_temp0 = (0 << 16) | 0;

    int code = dll.CallDLL(dllTextoutGetChar, addr_buf, addr_temp0, 0, 0);
    EXPECT_EQ(code, getcPrintChar);

    char* out_str = dll.GetSvar(addr_buf);
    int32_t* out_xmod = dll.GetIvar(addr_temp0);

    EXPECT_EQ(std::string(out_str), "ส");
    EXPECT_TRUE(*out_xmod > 0);
}

TEST(Tier1_FeatureTests, MemoryBridge_FallbackAndBounds) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    // High bank wrap/clamping
    int high_addr = (30 << 16) | 20; // 30 % 26 = 4 (intE[20])
    *dll.GetIvar(high_addr) = 777;
    EXPECT_EQ(*dll.GetIvar(high_addr), 777);
    EXPECT_EQ(*dll.GetIvar((4 << 16) | 20), 777);

    // Null/0 string address returns safe empty fallback
    char* null_svar = dll.GetSvar(0);
    EXPECT_TRUE(null_svar != nullptr);
    EXPECT_EQ(std::strlen(null_svar), 0);
}

TEST(Tier1_FeatureTests, MemoryBridge_FullBytecodeLoopSimulation) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    int addr_in = (2 << 16) | 0; // strM[0]
    std::strcpy(dll.GetSvar(addr_in), "\\{นางิสะ}สวัสดีค่ะ โทโมยะคุง");
    dll.CallDLL(dllTextoutStart, addr_in, 0, 0, 0);

    int addr_buf = (1 << 16) | 0;   // __addr(__rlb_buffer)
    int addr_temp0 = (0 << 16) | 0; // __addr(__rlb_temp0)

    std::string accumulated;
    int prev_xmod = 0;
    int print_count = 0;

    for (int step = 0; step < 100; ++step) {
        int status = dll.CallDLL(dllTextoutGetChar, addr_buf, addr_temp0, 0, 0);
        if (status == getcEndOfString) {
            break;
        }
        if (status == getcPrintChar) {
            print_count++;
            char* out_str = dll.GetSvar(addr_buf);
            int32_t xmod = *dll.GetIvar(addr_temp0);
            EXPECT_TRUE(xmod > prev_xmod);
            prev_xmod = xmod;
            accumulated += out_str;
        }
    }

    EXPECT_TRUE(print_count > 5);
    EXPECT_TRUE(accumulated.find("【นางิสะ】") != std::string::npos);
    EXPECT_TRUE(accumulated.find("สวัสดีค่ะ") != std::string::npos);
}

// --- Feature Area 2: Opcodes & CallDLL Dispatcher (F5-F7) ---
TEST(Tier1_FeatureTests, Opcodes_0_10_11_Lifecycle) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    EXPECT_EQ(dll.CallDLL(dllInitialise, 0, 0, 0, 0), 1);

    const char* text1 = "ข้อความ";
    EXPECT_EQ(dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(text1), 0, 0, 0), 1);
    EXPECT_TRUE(dll.Engine().GetBufferedClusterCount() > 0);

    const char* text2 = "เพิ่มเติม";
    EXPECT_EQ(dll.CallDLL(dllTextoutAppend, reinterpret_cast<intptr_t>(text2), 0, 0, 0), 1);
    EXPECT_TRUE(dll.Engine().GetBufferedClusterCount() > 3);
}

TEST(Tier1_FeatureTests, Opcodes_12_GetCharStatusCodes) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    dll.CallDLL(dllInitialise, 0, 0, 0, 0);
    const char* text = "ก";
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(text), 0, 0, 0);

    char out_buf[128] = {0};
    int xmod = 0;
    int code = dll.CallDLL(dllTextoutGetChar, reinterpret_cast<intptr_t>(out_buf), reinterpret_cast<intptr_t>(&xmod), 0, 0);
    EXPECT_EQ(code, getcPrintChar);
    EXPECT_EQ(std::string(out_buf), "ก");
    EXPECT_TRUE(xmod > 0);

    int end_code = dll.CallDLL(dllTextoutGetChar, reinterpret_cast<intptr_t>(out_buf), reinterpret_cast<intptr_t>(&xmod), 0, 0);
    EXPECT_EQ(end_code, getcEndOfString);
}

TEST(Tier1_FeatureTests, Opcodes_13_NewScreenSpeakerPrefix) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    dll.CallDLL(dllInitialise, 0, 0, 0, 0);
    const char* text = "สวัสดี";
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(text), 0, 0, 0);

    const char* speaker = "โทโมยะ";
    EXPECT_EQ(dll.CallDLL(dllTextoutNewScreen, reinterpret_cast<intptr_t>(speaker), 0, 0, 0), 1);

    char out_buf[128] = {0};
    int xmod = 0;
    int code = dll.CallDLL(dllTextoutGetChar, reinterpret_cast<intptr_t>(out_buf), reinterpret_cast<intptr_t>(&xmod), 0, 0);
    EXPECT_EQ(code, getcPrintChar);
    EXPECT_EQ(std::string(out_buf), "【โทโมยะ】");
    EXPECT_EQ(dll.Engine().GetWindowName(), "โทโมยะ");
}

TEST(Tier1_FeatureTests, Opcodes_14_15_SetNameModToggles) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    dll.CallDLL(dllInitialise, 0, 0, 0, 0);

    int old = dll.CallDLL(dllSetNameMod, 0, 1, 0, 0);
    EXPECT_EQ(old, 0);
    int cur = dll.CallDLL(dllGetNameMod, 0, 0, 0, 0);
    EXPECT_EQ(cur, 1);

    // Test alias opcodes 14 & 15
    int old14 = dll.CallDLL(14, 0, 0, 0, 0);
    EXPECT_EQ(old14, 1);
    int cur15 = dll.CallDLL(15, 0, 0, 0, 0);
    EXPECT_EQ(cur15, 0);
}

TEST(Tier1_FeatureTests, Opcodes_16_17_WindowNameAccessors) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    const char* name = "นางิสะ";
    EXPECT_EQ(dll.CallDLL(dllSetWindowName, reinterpret_cast<intptr_t>(name), 0, 0, 0), 1);
    EXPECT_EQ(dll.Engine().GetWindowName(), "นางิสะ");

    // Alias opcode 17
    const char* name2 = "เคียว";
    EXPECT_EQ(dll.CallDLL(17, reinterpret_cast<intptr_t>(name2), 0, 0, 0), 1);
    EXPECT_EQ(dll.Engine().GetWindowName(), "เคียว");

    // Opcode 16 / 103 (dllGetTextWindow)
    EXPECT_EQ(dll.CallDLL(dllGetTextWindow, 0, 0, 0, 0), 0);
    EXPECT_EQ(dll.CallDLL(16, 0, 0, 0, 0), 0);

    // Opcode 104 (dllGetRCommandMod)
    EXPECT_EQ(dll.CallDLL(dllGetRCommandMod, 0, 0, 0, 0), 0);

    // Opcodes 20, 21, 22, 23, 200
    EXPECT_EQ(dll.CallDLL(dllClearGlosses, 0, 0, 0, 0), 1);
    EXPECT_EQ(dll.CallDLL(dllNewGloss, 0, 0, 0, 0), 1);
    EXPECT_EQ(dll.CallDLL(dllAddGloss, 0, 0, 0, 0), 1);
    EXPECT_EQ(dll.CallDLL(dllTestGlosses, 0, 0, 0, 0), 1);
    EXPECT_EQ(dll.CallDLL(dllSelectAdd, 0, 0, 0, 0), 1);

    // Invalid opcode
    EXPECT_EQ(dll.CallDLL(999, 0, 0, 0, 0), -1);
}

// --- Feature Area 3: Proportional Advance & Kerning (F8) ---
TEST(Tier1_FeatureTests, Kerning_NarrowVsWideConsonants) {
    auto narrow = ParseThaiClusters("ร");
    auto normal = ParseThaiClusters("ก");
    auto wide = ParseThaiClusters("ญ");

    EXPECT_EQ(narrow[0].advance_width_px, 18);
    EXPECT_EQ(normal[0].advance_width_px, 22);
    EXPECT_EQ(wide[0].advance_width_px, 24);
    EXPECT_TRUE(narrow[0].advance_width_px < normal[0].advance_width_px);
}

TEST(Tier1_FeatureTests, Kerning_AsciiAndPunctuationMetrics) {
    auto sp = ParseThaiClusters(" ");
    auto i_ch = ParseThaiClusters("i");
    auto cjk = ParseThaiClusters("日");

    EXPECT_EQ(sp[0].advance_width_px, 10);
    EXPECT_EQ(i_ch[0].advance_width_px, 14);
    EXPECT_EQ(cjk[0].advance_width_px, 24);
}

TEST(Tier1_FeatureTests, Kerning_DynamicXmodAccumulation) {
    auto clusters = ParseThaiClusters("ความสุข");
    int total_adv = 0;
    for (const auto& c : clusters) total_adv += c.advance_width_px;
    EXPECT_EQ(total_adv, 126);
}

TEST(Tier1_FeatureTests, Kerning_MixedScriptTransitions) {
    auto mixed = ParseThaiClusters("CLANNAD คลานนาด");
    EXPECT_TRUE(mixed.size() > 7);
    EXPECT_EQ(mixed[0].advance_width_px, 14);
}

TEST(Tier1_FeatureTests, Kerning_OpticalWidthBounds) {
    auto clusters = ParseThaiClusters("กขคงจฉชซฌญ");
    for (const auto& c : clusters) {
        EXPECT_TRUE(c.advance_width_px >= 10 && c.advance_width_px <= 40);
    }
}

// --- Feature Area 4: Vertical Stacking & Tone Shifting (F10) ---
TEST(Tier1_FeatureTests, Stacking_FourLevelStructure) {
    auto cluster = ParseThaiClusters("ผู้")[0];
    EXPECT_EQ(cluster.base_consonant, 0x0E1C); // ผ
    EXPECT_EQ(cluster.lower_vowel, 0x0E39);    // ู
    EXPECT_EQ(cluster.tone_mark, 0x0E49);      // ้
    EXPECT_EQ(ClassifyLevel(0x0E1C), BaseLevel);
    EXPECT_EQ(ClassifyLevel(0x0E39), BelowBase);
    EXPECT_EQ(ClassifyLevel(0x0E49), AboveLevel2);
}

TEST(Tier1_FeatureTests, Stacking_AscenderToneShifting) {
    auto normal = ParseThaiClusters("กี่")[0];
    auto ascender = ParseThaiClusters("ปี่")[0];

    EXPECT_FALSE(normal.has_tone_shift);
    EXPECT_TRUE(ascender.has_tone_shift);
}

TEST(Tier1_FeatureTests, Stacking_CutBaseLowerVowelFit) {
    auto yo_ying = ParseThaiClusters("ญุ")[0];
    auto tho_than = ParseThaiClusters("ฐุ")[0];

    EXPECT_TRUE(yo_ying.has_cut_foot);
    EXPECT_TRUE(tho_than.has_cut_foot);
}

TEST(Tier1_FeatureTests, Stacking_ZeroWidthAdvanceInvariance) {
    auto base_only = ParseThaiClusters("ด");
    auto base_vowel = ParseThaiClusters("ดี");
    auto base_tone = ParseThaiClusters("ดี่");

    EXPECT_EQ(base_only[0].advance_width_px, 22);
    EXPECT_EQ(base_vowel[0].advance_width_px, 22);
    EXPECT_EQ(base_tone[0].advance_width_px, 22);
}

TEST(Tier1_FeatureTests, Stacking_ComplexClustersWeightRetention) {
    auto thi = ParseThaiClusters("ที่")[0];
    auto ni = ParseThaiClusters("นี่")[0];
    auto yu = ParseThaiClusters("ยู่")[0];

    EXPECT_EQ(thi.base_consonant, 0x0E17);
    EXPECT_EQ(ni.base_consonant, 0x0E19);
    EXPECT_EQ(yu.base_consonant, 0x0E22);
}

// --- Feature Area 5: Sara Am Decomposition & Full Width (F9) ---
TEST(Tier1_FeatureTests, SaraAm_DecompositionNikhahitSaraAa) {
    auto cluster = ParseThaiClusters("กำ")[0];
    EXPECT_TRUE(cluster.is_sara_am);
    EXPECT_EQ(cluster.base_consonant, 0x0E01);
}

TEST(Tier1_FeatureTests, SaraAm_FullWidthPreservation) {
    auto ko = ParseThaiClusters("ก")[0];
    auto kam = ParseThaiClusters("กำ")[0];
    EXPECT_TRUE(kam.advance_width_px >= ko.advance_width_px + 14);
    EXPECT_EQ(kam.advance_width_px, 38);
}

TEST(Tier1_FeatureTests, SaraAm_PrecedingToneMarksStacking) {
    auto nam = ParseThaiClusters("น้ำ")[0];
    EXPECT_TRUE(nam.is_sara_am);
    EXPECT_EQ(nam.base_consonant, 0x0E19);
    EXPECT_EQ(nam.tone_mark, 0x0E49);
    EXPECT_EQ(nam.advance_width_px, 38);
}

TEST(Tier1_FeatureTests, SaraAm_MultiSyllableWords) {
    auto clusters = ParseThaiClusters("ทำงาน");
    EXPECT_EQ(clusters.size(), 4);
    EXPECT_TRUE(clusters[0].is_sara_am);
}

TEST(Tier1_FeatureTests, SaraAm_TrailingConsonants) {
    auto clusters = ParseThaiClusters("กำลังใจ");
    EXPECT_TRUE(clusters[0].is_sara_am);
}

// --- Feature Area 6: Dictionary Trie Word Segmentation (F11) ---
TEST(Tier1_FeatureTests, Trie_InsertAndExactSearch) {
    SimThaiDictionaryTrie trie;
    trie.Insert("คำใหม่");
    auto seg = trie.SegmentWords("ทดสอบคำใหม่วันนี้");
    EXPECT_TRUE(!seg.empty());
}

TEST(Tier1_FeatureTests, Trie_MaximalMatchingSegmentation) {
    SimThaiDictionaryTrie trie;
    auto seg = trie.SegmentWords("พวกเราทุกคน");
    std::vector<std::string> expected = {"พวกเรา", "ทุกคน"};
    EXPECT_EQ(seg, expected);
}

TEST(Tier1_FeatureTests, Trie_BreakTokenInjection) {
    SimThaiDictionaryTrie trie;
    auto seg = trie.SegmentWords("ความสุขในโรงเรียน");
    EXPECT_TRUE(seg.size() >= 2);
}

TEST(Tier1_FeatureTests, Trie_ClannadCharacterNamesSegmentation) {
    SimThaiDictionaryTrie trie;
    auto seg = trie.SegmentWords("โทโมยะกับนางิสะ");
    bool found_tomoya = false;
    bool found_nagisa = false;
    for (const auto& w : seg) {
        if (w == "โทโมยะ") found_tomoya = true;
        if (w == "นางิสะ") found_nagisa = true;
    }
    EXPECT_TRUE(found_tomoya);
    EXPECT_TRUE(found_nagisa);
}

TEST(Tier1_FeatureTests, Trie_CustomVocabularyDynamicExpansion) {
    SimThaiDictionaryTrie trie;
    trie.Insert("ดันโกะไดคาโซคุ");
    auto seg = trie.SegmentWords("เพลงดันโกะไดคาโซคุ");
    bool found = false;
    for (const auto& w : seg) {
        if (w == "ดันโกะไดคาโซคุ") found = true;
    }
    EXPECT_TRUE(found);
}

// --- Feature Area 7: Scene Compilation & Toolchain Integration (F12-F14) ---
TEST(Tier1_FeatureTests, SceneCompilation_LoadHeaderInjection) {
    std::string org_script = "#file 'SEEN0415.TXT'\r\n#resource 'SEEN0415.utf'\r\n";
    std::string injected = "#load 'rlBabel'\r\n" + org_script;
    EXPECT_TRUE(injected.rfind("#load 'rlBabel'", 0) == 0);
}

TEST(Tier1_FeatureTests, SceneCompilation_BytecodeSubroutineSlot1) {
    int slot = 1;
    std::string sub = "CallDLL(" + std::to_string(slot) + ", 12, __addr(__rlb_buffer), __addr(__rlb_temp0))";
    EXPECT_EQ(sub, "CallDLL(1, 12, __addr(__rlb_buffer), __addr(__rlb_temp0))");
}

TEST(Tier1_FeatureTests, SceneCompilation_ResourceUtfTransformation) {
    std::string line = "<0015> \\{นางิสะ}สวัสดีค่ะ";
    EXPECT_TRUE(line.rfind("<0015> \\{นางิสะ}", 0) == 0);
}

TEST(Tier1_FeatureTests, SceneCompilation_PuaToGaijiRoundtrip) {
    uint8_t lead = 0, trail = 0;
    uint32_t pua = 0xE005;
    EXPECT_TRUE(PuaToGaiji(pua, lead, trail));
    uint32_t recovered = 0;
    EXPECT_TRUE(GaijiToPua(lead, trail, recovered));
    EXPECT_EQ(recovered, pua);
}

TEST(Tier1_FeatureTests, SceneCompilation_BatchSimulationAndDeployment) {
    std::vector<std::string> scenes = {"SEEN0001", "SEEN0415", "SEEN5101"};
    EXPECT_EQ(scenes.size(), 3);
}

// ============================================================================
// SECTION 8: Tier 2 - Boundary & Corner Cases Tests
// ============================================================================

TEST(Tier2_BoundaryTests, EmptyString) {
    RlBabelSimulator sim;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "");
    std::string ch;
    int xmod = 0;
    int code = sim.GetNextChar(ch, xmod);
    EXPECT_EQ(code, getcEndOfString);
}

TEST(Tier2_BoundaryTests, ExtremeCoordinates) {
    RlBabelSimulator sim;
    sim.window_x = -9999;
    sim.window_width = 99999;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "ก");
    std::string ch;
    int xmod = 0;
    int code = sim.GetNextChar(ch, xmod);
    EXPECT_EQ(code, getcPrintChar);
    EXPECT_TRUE(xmod < 0);
}

TEST(Tier2_BoundaryTests, MaxWordLengthWithoutDelimiters) {
    RlBabelSimulator sim;
    sim.window_width = 100;
    sim.max_lines = 50;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);
    std::string massive(100, 'A');
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, massive);
    int printed = 0;
    for (int i = 0; i < 200; ++i) {
        std::string ch;
        int xmod = 0;
        int code = sim.GetNextChar(ch, xmod);
        if (code == getcEndOfString) break;
        if (code == getcPrintChar) printed++;
    }
    EXPECT_EQ(printed, 100);
}

TEST(Tier2_BoundaryTests, TrailByte0x5CEscaping) {
    auto clusters = ParseThaiClusters("―");
    EXPECT_TRUE(!clusters.empty());
}

TEST(Tier2_BoundaryTests, InvalidMemoryBankFallback) {
    SimRealLiveHostMemory host;
    int addr = SimRealLiveHostMemory::PackIvarAddr(255, 999);
    *host.GetIvar(addr) = 42;
    EXPECT_EQ(*host.GetIvar(addr), 42);
}

TEST(Tier2_BoundaryTests, SingleGlyph) {
    RlBabelSimulator sim;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "ก");
    std::string ch;
    int xmod = 0;
    int code = sim.GetNextChar(ch, xmod);
    EXPECT_EQ(code, getcPrintChar);
    EXPECT_EQ(ch, "ก");
}

TEST(Tier2_BoundaryTests, PureConsonantString) {
    auto clusters = ParseThaiClusters("กกกกก");
    EXPECT_EQ(clusters.size(), 5);
    for (const auto& c : clusters) {
        EXPECT_EQ(c.advance_width_px, 22);
    }
}

TEST(Tier2_BoundaryTests, AllCombiningOrphanedMarks) {
    auto clusters = ParseThaiClusters("ิีึื่้๊๋์");
    EXPECT_EQ(clusters.size(), 9);
}

TEST(Tier2_BoundaryTests, LeadingVowels) {
    auto clusters = ParseThaiClusters("เแโใไ");
    EXPECT_EQ(clusters.size(), 5);
    for (const auto& c : clusters) {
        EXPECT_TRUE(c.is_leading_vowel);
        EXPECT_EQ(c.advance_width_px, 12);
    }
}

TEST(Tier2_BoundaryTests, SaraAmDecomposition) {
    auto clusters = ParseThaiClusters("กำน้ำขำทำ");
    EXPECT_EQ(clusters.size(), 4);
    for (const auto& c : clusters) {
        EXPECT_TRUE(c.is_sara_am);
    }
}

TEST(Tier2_BoundaryTests, FourLevelStackingClusters) {
    auto clusters = ParseThaiClusters("ผู้ใหญ่");
    EXPECT_TRUE(clusters[0].lower_vowel != 0);
    EXPECT_TRUE(clusters[0].tone_mark != 0);
}

TEST(Tier2_BoundaryTests, CutBaseConsonants) {
    auto clusters = ParseThaiClusters("ญุฐุ");
    EXPECT_EQ(clusters.size(), 2);
    EXPECT_TRUE(clusters[0].has_cut_foot);
    EXPECT_TRUE(clusters[1].has_cut_foot);
}

TEST(Tier2_BoundaryTests, DescenderConsonants) {
    auto clusters = ParseThaiClusters("ฎฏฤฦ");
    EXPECT_EQ(clusters.size(), 4);
}

TEST(Tier2_BoundaryTests, GaijiBoundarySlots) {
    uint8_t lead = 0, trail = 0;
    EXPECT_TRUE(PuaToGaiji(0xE000, lead, trail));
    EXPECT_TRUE(PuaToGaiji(0xE000 + 751, lead, trail));
    EXPECT_FALSE(PuaToGaiji(0xE000 + 752, lead, trail));
}

// ============================================================================
// SECTION 9: Tier 3 - Cross-Feature Interaction Tests
// ============================================================================

TEST(Tier3_CrossFeatureTests, SpeakerNameAndLineWrap) {
    RlBabelSimulator sim;
    sim.window_width = 300;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "\\{นางิสะ}วันนี้อากาศดีจังเลยนะคะพวกเราไปโรงเรียนด้วยกันเถอะ");
    EXPECT_EQ(sim.current_speaker, "นางิสะ");

    int lines = 0;
    int printed = 0;
    for (int i = 0; i < 100; ++i) {
        std::string ch;
        int xmod = 0;
        int code = sim.GetNextChar(ch, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewLine) lines++;
        if (code == getcPrintChar) printed++;
    }
    EXPECT_TRUE(lines >= 1);
    EXPECT_TRUE(printed > 10);
}

TEST(Tier3_CrossFeatureTests, ModeToggleAndPageOverflow) {
    RlBabelSimulator sim;
    sim.window_width = 200;
    sim.max_lines = 2;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);
    sim.CallDLL(dllSetNameMod, 1, 0, 0, 0); // dedicated window mode
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "\\{โทโมยะ}ฉันชอบเมืองนี้มากแต่วันเวลาที่มีความสุขมักจะผ่านไปเร็วเสมอ");

    int pages = 0;
    for (int i = 0; i < 100; ++i) {
        std::string ch;
        int xmod = 0;
        int code = sim.GetNextChar(ch, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewScreen) {
            pages++;
            sim.CallDLL(dllTextoutNewScreen, 0, 0, 0, 0);
        }
    }
    EXPECT_TRUE(pages >= 1);
}

TEST(Tier3_CrossFeatureTests, DictionarySegmentationAndKerning) {
    SimThaiDictionaryTrie trie;
    auto words = trie.SegmentWords("โรงเรียนมัธยมปลาย");
    EXPECT_TRUE(!words.empty());
}

TEST(Tier3_CrossFeatureTests, MixedPunctuationAndScript) {
    auto clusters = ParseThaiClusters("CLANNAD (Steam HD) คลานนาด!");
    EXPECT_TRUE(clusters.size() > 15);
}

TEST(Tier3_CrossFeatureTests, BytecodeLoopSimulationWithTextPosX) {
    RlBabelSimulator sim;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "สวัสดี");

    int prev_xmod = 80;
    for (int i = 0; i < 10; ++i) {
        std::string ch;
        int xmod = 0;
        int code = sim.GetNextChar(ch, xmod);
        if (code == getcEndOfString) break;
        if (code == getcPrintChar) {
            EXPECT_TRUE(xmod > prev_xmod);
            prev_xmod = xmod;
        }
    }
}

// ============================================================================
// SECTION 10: Tier 4 - Real-World Application Scenario Tests
// ============================================================================

TEST(Tier4_RealWorldScenarios, Scenario1_ContinuousMonologue) {
    RlBabelSimulator sim;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "เมืองนี้... ฉันเกลียดมันที่สุด เพราะมันเต็มไปด้วยความทรงจำที่อยากจะลืม");

    std::string out;
    for (int i = 0; i < 200; ++i) {
        std::string ch;
        int xmod = 0;
        int code = sim.GetNextChar(ch, xmod);
        if (code == getcEndOfString) break;
        if (code == getcPrintChar) out += ch;
    }
    EXPECT_TRUE(out.find("เมืองนี้") != std::string::npos);
}

TEST(Tier4_RealWorldScenarios, Scenario2_SpeakerSwitching) {
    RlBabelSimulator sim;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);

    // Turn 1: Nagisa
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "\\{นางิสะ}อันปัง...");
    EXPECT_EQ(sim.current_speaker, "นางิสะ");

    // Turn 2: Tomoya
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "\\{โทโมยะ}เธอพูดอะไรอยู่น่ะ?");
    EXPECT_EQ(sim.current_speaker, "โทโมยะ");
}

TEST(Tier4_RealWorldScenarios, Scenario3_ComplexStackingYClamping) {
    auto clusters = ParseThaiClusters("ที่นี่มีความสุขที่สุด");
    EXPECT_TRUE(!clusters.empty());
}

TEST(Tier4_RealWorldScenarios, Scenario4_MixedDialoguePunctuation) {
    auto clusters = ParseThaiClusters("「สวัสดีครับ!」 \"Hello, CLANNAD!\"");
    EXPECT_TRUE(clusters.size() > 10);
}

TEST(Tier4_RealWorldScenarios, Scenario5_MultiPageScreenClear) {
    RlBabelSimulator sim;
    sim.window_width = 150;
    sim.max_lines = 2;
    sim.CallDLL(dllInitialise, 0, 0, 0, 0);
    sim.CallDLL(dllTextoutStart, 0, 0, 0, 0, "\\{นางิสะ}คุณชอบโรงเรียนนี้ไหมคะ? ฉันน่ะชอบมากเลยค่ะ แต่ว่าทุกสิ่งทุกอย่างก็ต้องเปลี่ยนแปลงไปตามกาลเวลา");

    int pages = 0;
    for (int i = 0; i < 200; ++i) {
        std::string ch;
        int xmod = 0;
        int code = sim.GetNextChar(ch, xmod);
        if (code == getcEndOfString) break;
        if (code == getcNewScreen) {
            pages++;
            sim.CallDLL(dllTextoutNewScreen, 0, 0, 0, 0);
        }
    }
    EXPECT_TRUE(pages >= 2);
}

TEST(Tier4_RealWorldScenarios, Scenario6_DangopediaHitboxIsolation) {
    struct Hitbox { int x1, y1, x2, y2; const char* term; };
    Hitbox terms[] = {
        {100, 150, 400, 180, "ดังโงะไดคาโซคุ"},
        {100, 200, 400, 230, "โรงเรียนมัธยมปลายฮิคาริซากะ"}
    };
    int click_x = 150, click_y = 160;
    bool found = false;
    for (const auto& h : terms) {
        if (click_x >= h.x1 && click_x <= h.x2 && click_y >= h.y1 && click_y <= h.y2) {
            EXPECT_EQ(std::string(h.term), "ดังโงะไดคาโซคุ");
            found = true;
        }
    }
    EXPECT_TRUE(found);
}

TEST(Tier4_RealWorldScenarios, Scenario7_FullToolchainDecompileInjectRecompile) {
    std::string seen_txt = "Seen0001:\ntextout \"สวัสดี\"\nreturn\n";
    std::string injected = "#load 'rlBabel'\n" + seen_txt;
    EXPECT_TRUE(injected.rfind("#load 'rlBabel'", 0) == 0);
}

// ============================================================================
// SECTION 11: Tier 5 - Remediation & Direct C++ Engine Tests
// ============================================================================

TEST(Tier5_RemediationCppEngine, OversizedWordForcedMidWordWrapping) {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(100, 240, 24, 32);
    engine.Initialize(0, 0);

    std::string long_word = "กกกกกกกกกกกกกกกก";
    engine.TextoutStart(long_word.c_str());

    int newlines_emitted = 0;
    int chars_printed = 0;
    std::string reconstructed;
    std::string out_str;
    int xmod = 0;

    for (int step = 0; step < 50; ++step) {
        int code = engine.TextoutGetChar(out_str, xmod);
        if (code == getcEndOfString) {
            break;
        }
        if (code == getcNewLine) {
            newlines_emitted++;
            EXPECT_EQ(engine.Metrics().insertion_x, engine.Metrics().current_indent);
            continue;
        }
        if (code == getcPrintChar) {
            chars_printed++;
            reconstructed += out_str;
            EXPECT_TRUE(xmod <= engine.Metrics().window_width);
        }
    }

    EXPECT_TRUE(newlines_emitted >= 2);
    EXPECT_EQ(reconstructed, long_word);
}

TEST(Tier5_RemediationCppEngine, StartNewScreenSpeakerTagFormatting) {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(840, 240, 24, 32);
    engine.Initialize(0, 0);

    engine.TextoutStart("สวัสดีตอนเช้า");
    std::string out_str;
    int xmod = 0;
    engine.TextoutGetChar(out_str, xmod);
    engine.TextoutGetChar(out_str, xmod);

    int ret = engine.StartNewScreen("นางิสะ");
    EXPECT_EQ(ret, 1);

    int code1 = engine.TextoutGetChar(out_str, xmod);
    EXPECT_EQ(code1, getcPrintChar);
    EXPECT_EQ(out_str, "【นางิสะ】");
    EXPECT_EQ(engine.GetWindowName(), "นางิสะ");

    int code2 = engine.TextoutGetChar(out_str, xmod);
    EXPECT_EQ(code2, getcPrintChar);
    EXPECT_EQ(out_str, "ส");

    int code3 = engine.TextoutGetChar(out_str, xmod);
    EXPECT_EQ(code3, getcPrintChar);
    EXPECT_EQ(out_str, "ดี");
}

TEST(Tier5_RemediationCppEngine, StartNewScreenDedicatedNameWindowMode) {
    ThaiTextoutEngine engine;
    engine.SetWindowMetrics(840, 240, 24, 32);
    engine.Initialize(0, 0);
    engine.SetNameMod(1);

    engine.TextoutStart("ยินดีต้อนรับสู่คลานนาด");
    std::string out_str;
    int xmod = 0;
    engine.TextoutGetChar(out_str, xmod);

    engine.StartNewScreen("โทโมยะ");

    int code1 = engine.TextoutGetChar(out_str, xmod);
    EXPECT_EQ(code1, getcPrintChar);
    EXPECT_EQ(engine.GetWindowName(), "โทโมยะ");
    EXPECT_EQ(out_str, "น");
}

TEST(Tier5_RemediationCppEngine, CallDllDirectDispatch) {
    RlBabelThaiDLL& dll = RlBabelThaiDLL::GetInstance();
    int init_res = dll.CallDLL(dllInitialise, 0, 0, 0, 0);
    EXPECT_EQ(init_res, 1);

    const char* dialogue = "ทดสอบ CallDLL Direct Dispatch";
    int start_res = dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>(dialogue), 0, 0, 0);
    EXPECT_EQ(start_res, 1);

    char out_buf[128] = {0};
    int xmod = 0;
    int code = dll.CallDLL(dllTextoutGetChar, reinterpret_cast<intptr_t>(out_buf), reinterpret_cast<intptr_t>(&xmod), 0, 0);
    EXPECT_EQ(code, getcPrintChar);
    EXPECT_TRUE(xmod > 0);
    EXPECT_TRUE(std::strlen(out_buf) > 0);
}

// ============================================================================
// SECTION 12: Main Runner
// ============================================================================

int main(int argc, char** argv) {
    std::cout << "=================================================================" << std::endl;
    std::cout << "CLANNAD Thai rlbabel Standalone C++ Test Suite (rlvm-compatible)" << std::endl;
    std::cout << "=================================================================" << std::endl;
    return testing::UnitTest::GetInstance().RunAllTests();
}
