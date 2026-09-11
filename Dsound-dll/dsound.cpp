#include <windows.h>
#include <shlwapi.h>
#include <stdio.h>
#include <string>
#include <vector>
#include <map>
#include <utility>
#include <algorithm>
#include <set>
#include <fstream>

#pragma comment(lib, "shlwapi.lib")

// --- Globals ---
HMODULE g_RealDll = nullptr;
std::wstring g_DllDir;
std::wstring g_FontName = L"MigMix 1M"; // Default custom font name (matches the actual font's `name` table)
std::wstring g_ModPath = L"vn";
std::wstring g_FolderRedirect = L"data";
std::wstring g_FolderRedirectPath = L""; // ModPath + "\" + FolderRedirect (e.g. "vn\data"), used by the CreateFile/FindFirstFile redirect hooks
std::wstring g_FolderSeenInject = L""; // Separate "FolderSeenInject" ini key (ModPath + "\" + value), config-parity only
std::wstring g_TblFName = L"table.tbl";
std::wstring g_UiFName = L"UI.txt";
std::wstring g_FolderExFont = L"Font";  // Sub-folder (under ModPath) scanned for .ttf/.otf/.ttc files
bool g_ApiOnly = false;                 // "APIOnly" ini flag: when true, only install the file-redirect hooks (CreateFile*/FindFirstFile*), skip all UI/text/font translation hooks
std::wstring g_DllBaseDir = L"";        // Absolute directory of this DLL, used as the redirect match-prefix (mirrors DAT_1007cec0 in the original)

// Character Translation Map (loaded from table.tbl)
std::map<wchar_t, wchar_t> g_TranslationMap;

// Moved up from its original spot near LoadGameExeIni() (further down this file)
// because DetourDefWindowProcA/DetourCreateWindowExA/DetourSetWindowTextA - all
// defined earlier in the file than LoadGameExeIni() - now reference this global
// directly for the title-override fix. Populated later by LoadGameExeIni() once
// Gameexe.ini has been read; stays empty (and all the override checks below are
// simple no-ops) until then.
std::wstring g_WindowCaptionOverride = L"";

// Diagnostic-only kill switch for CaptionEnforcerThread, added 2026-07-16 while
// investigating the Dangopedia/Achievements click bug. The debug log shows the
// SetWindowTextW inside that thread failing its own readback check ("C"
// instead of the real caption) on effectively every single attempt, ~2x/sec,
// for the whole session, against SiglusEngine_Steam.exe's main window
// ("VisualArts_System2000_SIGLUSENGINE_STEAM"). That is a confirmed, 100%-
// reproducing bug on its own - but whether repeatedly hammering this window
// with a WM_SETTEXT the engine's own WndProc mishandles is *also* the cause
// of the click issue (as opposed to being a separate, unrelated cosmetic bug)
// is still unconfirmed. Set EnableCaptionEnforcer=0 in PatchConfig.ini to
// disable this thread entirely and isolate that variable in testing.
// Default changed 2026-09-11 from true to false: confirmed against the
// decompiled 2026-08-05 known-good dsound.dll (dsound-decompile.c) that the
// original default is "0" (off). CaptionEnforcerThread's SetWindowTextW
// readback check was already documented above as failing on effectively
// every attempt (~2x/sec) - it was stomping the correct title that
// SetInitialCaptionThread had already set once at startup, which is what
// broke the window title after this default was flipped to true at some
// point after 2026-08-05. Re-enable via PatchConfig.ini
// (EnableCaptionEnforcer=1) only if a specific title-desync symptom needs
// it and the readback bug above has actually been fixed first.
bool g_EnableCaptionEnforcer = false;

// Diagnostic-only: when true, log EVERY CreateFileA/FindFirstFileA call, not
// just Gameexe.ini, plus extra window/message tracing added for the
// Dangopedia/Achievements investigation (SetWindowLongA GWL_WNDPROC calls,
// CreateWindowExA Unicode-flag at creation, and click-relevant messages
// flowing through CallWindowProcA). Turn on via PatchConfig.ini
// ("VerboseFileLog=1") for a repro session; log volume is large, leave off
// ("0") for normal play. Declared here (moved up from its original spot near
// DetourCreateFileA) because DetourCreateWindowExA now references it too, and
// needs the declaration to appear before that use.
bool g_VerboseFileLog = false;

// Reference (FUN_1001f850 in the decompiled Italian dsound.dll.c) confirms
// AddFontResourceExW-based loading (see LoadFonts() further down) already gives
// our custom font the exact same load-time status as any font the original game
// itself would ship in a private font folder - that part is not the gap.
//
// The actual gap is on the CONSUMING side: the original binary made this work
// end-to-end by patching a hardcoded in-process buffer (DAT_1007cef0) so its own
// internal CreateFontIndirectW calls request the private font BY NAME
// ("DFRule71" in that decompile) - meaning Windows' normal font resolution finds
// it naturally, and nothing else in the process is touched. That hardcoded
// buffer address is specific to that exact original binary build and cannot be
// safely reproduced against a different build (CLANNAD Steam HD here) without
// redoing that reverse-engineering from scratch against THIS binary - risky to
// guess at.
//
// DetourCreateFontA below compensates for not having that patch by substituting
// the face name on every single CreateFontA call in the process - which is the
// most likely reason other in-process modules (e.g. RealLiveSteam.dll's own UI)
// get their fonts hijacked too. g_TargetFontNames narrows that: if non-empty,
// only requests whose pszFaceName matches an entry in this list get substituted;
// everything else passes through untouched, same as the vanilla game. Left empty
// by default so behavior doesn't change until it's deliberately configured - see
// DetourCreateFontA's diagnostic logging for how to find the real name(s) to put
// here.
std::vector<std::wstring> g_TargetFontNames;
std::set<std::wstring> g_SeenFontNames; // for the one-time-per-name diagnostic log below
std::set<std::wstring> g_SeenMetricsFontNames; // same idea, for ApplyCustomFontIfTargeted's GetTextMetricsA path

// --- Function Pointers for Proxy ---
typedef BOOL(WINAPI* VerQueryValueA_t)(LPCVOID, LPCSTR, LPVOID*, PUINT);
typedef BOOL(WINAPI* VerQueryValueW_t)(LPCVOID, LPCWSTR, LPVOID*, PUINT);
typedef BOOL(WINAPI* GetFileVersionInfoA_t)(LPCSTR, DWORD, DWORD, LPVOID);
typedef BOOL(WINAPI* GetFileVersionInfoW_t)(LPCWSTR, DWORD, DWORD, LPVOID);
typedef DWORD(WINAPI* GetFileVersionInfoSizeA_t)(LPCSTR, LPDWORD);
typedef DWORD(WINAPI* GetFileVersionInfoSizeW_t)(LPCWSTR, LPDWORD);
typedef HRESULT(WINAPI* DirectSoundCreate_t)(LPCGUID, LPVOID*, LPUNKNOWN);

VerQueryValueA_t OriginalVerQueryValueA = nullptr;
VerQueryValueW_t OriginalVerQueryValueW = nullptr;
GetFileVersionInfoA_t OriginalGetFileVersionInfoA = nullptr;
GetFileVersionInfoW_t OriginalGetFileVersionInfoW = nullptr;
GetFileVersionInfoSizeA_t OriginalGetFileVersionInfoSizeA = nullptr;
GetFileVersionInfoSizeW_t OriginalGetFileVersionInfoSizeW = nullptr;
DirectSoundCreate_t OriginalDirectSoundCreate = nullptr;

// --- Custom Detour Hook Engine ---
struct HookInfo {
    void* originalFunc;
    void* detourFunc;
    void* trampoline;
    size_t patchSize;
};
std::vector<HookInfo> g_Hooks;

void* InstallInlineHook(void* targetFunc, void* detourFunc, size_t patchSize) {
    if (patchSize < 5) return nullptr;

    // Allocate memory for the trampoline
    void* trampoline = VirtualAlloc(nullptr, patchSize + 5, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    if (!trampoline) return nullptr;

    // Copy the original bytes to the trampoline
    memcpy(trampoline, targetFunc, patchSize);

    // Append jump instruction back to the target function (after patched bytes)
    unsigned char* trampBytes = (unsigned char*)trampoline;
    trampBytes[patchSize] = 0xE9; // JMP opcode
    intptr_t jmpBackOffset = ((intptr_t)targetFunc + patchSize) - ((intptr_t)trampoline + patchSize + 5);
    *(int*)(trampBytes + patchSize + 1) = (int)jmpBackOffset;

    // Patch the target function to jump to the detour
    DWORD oldProtect;
    VirtualProtect(targetFunc, patchSize, PAGE_EXECUTE_READWRITE, &oldProtect);
    memset(targetFunc, 0x90, patchSize); // NOP out original bytes
    unsigned char* targetBytes = (unsigned char*)targetFunc;
    targetBytes[0] = 0xE9; // JMP opcode
    intptr_t jmpToDetourOffset = (intptr_t)detourFunc - ((intptr_t)targetFunc + 5);
    *(int*)(targetBytes + 1) = (int)jmpToDetourOffset;
    VirtualProtect(targetFunc, patchSize, oldProtect, &oldProtect);

    // Save metadata
    HookInfo info = { targetFunc, detourFunc, trampoline, patchSize };
    g_Hooks.push_back(info);

    return trampoline;
}

// --- Font and Path Helpers ---

// --- Debug logging (new) ---
// Writes to the debugger output stream so it's visible with a tool like
// Sysinternals DebugView (no need to attach a real debugger - DebugView just
// listens for OutputDebugString calls system-wide). Use this to check exactly
// where the Gameexe.ini/caption/redirect pipeline is failing on the target
// machine without needing to rebuild with a debugger attached.
// Moved up from its original spot further down the file (near
// ContainsWildcard()) because ApplyCustomFontIfTargeted() - defined right below
// - now calls this directly for its diagnostic logging.
void Log(const std::wstring& msg) {
    // Fully gated on g_VerboseFileLog now - when it's off (the default),
    // this function is a true no-op: no OutputDebugStringW, no file created,
    // no file touched at all. Previously this always ran regardless of the
    // flag (only individual call sites decided whether to call Log() at
    // all), and one call site - the config-load confirmation below - was
    // deliberately unconditional, so ThaiPatch_debug.log kept appearing with
    // content even after setting VerboseFileLog=0. That confirmation line is
    // still written on every startup, but now goes to OutputDebugStringW
    // only (still visible in DebugView if needed) rather than creating a
    // file, so "off" now means nothing gets written to disk at all.
    if (!g_VerboseFileLog) {
        return;
    }

    std::wstring line = L"[dsound-patch] " + msg + L"\n";
    OutputDebugStringW(line.c_str());

    // Also write to ThaiPatch_debug.log next to the DLL - OutputDebugStringW
    // alone requires DebugView (run as Administrator, with "Capture Global
    // Win32" enabled) to see anything, which is a common silent-failure
    // point. A plain file needs no extra tooling.
    // g_DllDir may not be populated yet on the very first few log calls
    // (before LoadProxyDLL runs), so fall back to the current directory then.
    static std::wofstream logFile;
    static bool triedOpen = false;
    if (!triedOpen) {
        triedOpen = true;
        std::wstring logPath = (g_DllDir.empty() ? L"." : g_DllDir) + L"\\ThaiPatch_debug.log";
        logFile.open(logPath.c_str(), std::ios::app);
        if (logFile.is_open()) {
            logFile << L"\n[dsound-patch] ===== New session, log file opened at: "
                    << logPath << L" =====\n";
            logFile.flush();
        }
    }
    if (logFile.is_open()) {
        logFile << line;
        logFile.flush(); // flush every line - if a click hangs the process,
                          // we still want the buffered tail on disk
    }
}

// Startup-only, OutputDebugStringW-only announcement that bypasses the
// g_VerboseFileLog gate in Log() above - used solely for the one config-load
// confirmation line so it's still checkable live in DebugView without it
// causing ThaiPatch_debug.log to be created when verbose logging is off.
void LogAlways(const std::wstring& msg) {
    std::wstring line = L"[dsound-patch] " + msg + L"\n";
    OutputDebugStringW(line.c_str());
}

// Font handle cache, keyed by (face name, height) - mirrors the reference
// decompiles' FUN_1001cee0 (lookup) / FUN_1001cf90 (store) pair, which both the
// Italian and Vietnamese dsound.dll builds use around their font-substitution
// call. Without this, every single GetTextMetricsA call (extremely frequent -
// routine Win32 layout code calls this constantly) and every PUA-range
// GetGlyphOutlineA call (once per Thai character rendered) was calling
// CreateFontIndirectW to make a BRAND NEW HFONT and never releasing the
// previous one - an unbounded GDI handle leak. Windows caps a process at 10,000
// GDI handles by default; once a long play session leaks past that ceiling,
// EVERY module in the process (including RealLiveSteam.dll) silently fails to
// create any further GDI objects, which is a very plausible root cause for
// dangopedia/achievements becoming unresponsive only after playing for a while
// rather than immediately on launch.
std::map<std::pair<std::wstring, int>, HFONT> g_FontCache;

HFONT GetOrCreateCachedFont(const std::wstring& faceName, const LOGFONTW& templateLf) {
    auto key = std::make_pair(faceName, (int)templateLf.lfHeight);
    auto it = g_FontCache.find(key);
    if (it != g_FontCache.end()) {
        return it->second;
    }
    LOGFONTW lf = templateLf;
    lf.lfCharSet = DEFAULT_CHARSET;
    wcscpy_s(lf.lfFaceName, faceName.c_str());
    HFONT h = CreateFontIndirectW(&lf);
    if (h) {
        g_FontCache[key] = h;
    }
    return h;
}

// Helper function to dynamically swap active font in HDC to the custom translation font
void ApplyCustomFont(HDC hdc) {
    HFONT currentFont = (HFONT)GetCurrentObject(hdc, OBJ_FONT);
    if (currentFont) {
        LOGFONTW lf;
        GetObjectW(currentFont, sizeof(LOGFONTW), &lf);
        // Same early-out as the reference: if this HDC's font is already our
        // target font, there's nothing to do - skip the cache lookup entirely.
        if (_wcsicmp(lf.lfFaceName, g_FontName.c_str()) == 0) {
            return;
        }
        HFONT hNewFont = GetOrCreateCachedFont(g_FontName, lf);
        if (hNewFont) {
            SelectObject(hdc, hNewFont);
        }
    }
}

// Same as ApplyCustomFont, but only substitutes when g_TargetFontNames is
// configured AND the HDC's CURRENTLY selected font matches an entry in it -
// otherwise it's a no-op and the caller's own font is left completely alone.
// If g_TargetFontNames is empty (the default/unconfigured state), this falls
// back to the old unconditional ApplyCustomFont() behavior so nothing changes
// unless deliberately opted in.
//
// Reference comparison: neither the Italian nor the Vietnamese decompiled
// dsound.dll blanket-substitutes fonts anywhere - both rely entirely on
// AddFontResourceExW + patching the engine's own internal font-name buffer so
// CreateFontIndirectW naturally resolves to their custom font by name, and
// touch nothing else. This project's ApplyCustomFont() (called unconditionally
// from DetourGetTextMetricsA below) is the most likely of our two remaining
// substitution points to be hijacking fonts process-wide (broader trigger than
// GetGlyphOutlineA, which is already gated to PUA-range characters only), since
// GetTextMetricsA is routinely called by ordinary Win32 layout code for almost
// any window - including RealLiveSteam.dll's own dangopedia/achievements UI.
// Return value: true if this call actually swapped hdc's selected font to our
// Thai-capable g_FontName (either because it matched g_TargetFontNames, or
// because g_TargetFontNames is unconfigured and we fell back to blanket
// substitution). false means hdc's font was left completely alone - callers
// (e.g. DetourGetTextMetricsA) MUST use this to scope any metric adjustments
// (like the tmAveCharWidth spacing compensation) to only the substituted
// font, instead of applying them to every window in the process. Confirmed
// against the Vietnamese reference (FUN_1001d4b0/FUN_1001d090): it never
// applies any width scaling regardless of match, so any such adjustment on
// our side must be strictly narrower than "every GetTextMetricsA call" or it
// silently corrupts hit-testing/layout metrics for unrelated engine UI (this
// is the confirmed root cause of Dangopedia/Achievements clicks not
// registering - see 2026-07-16 investigation).
bool ApplyCustomFontIfTargeted(HDC hdc) {
    HFONT currentFont = (HFONT)GetCurrentObject(hdc, OBJ_FONT);
    if (!currentFont) return false;
    LOGFONTW lf;
    GetObjectW(currentFont, sizeof(LOGFONTW), &lf);

    // Same early-out as ApplyCustomFont: nothing to do if already correct.
    // Note this counts as "substituted" for the caller's purposes - the HDC's
    // font IS our target font, whether we just set it or it already was.
    if (_wcsicmp(lf.lfFaceName, g_FontName.c_str()) == 0) {
        return true;
    }

    if (g_TargetFontNames.empty()) {
        // Unconfigured: preserve the exact prior behavior (always substitute),
        // now going through the cache instead of leaking a fresh HFONT.
        HFONT hNewFont = GetOrCreateCachedFont(g_FontName, lf);
        if (hNewFont) SelectObject(hdc, hNewFont);
        return hNewFont != nullptr;
    }

    // Diagnostic: log every DISTINCT face name seen selected in an HDC that
    // reaches GetTextMetricsA, exactly once each - same idea as the
    // DetourCreateFontA logging, but this catches fonts created via
    // CreateFontIndirectW/CreateFontW too (anything already selected into the
    // DC), which the CreateFontA-only log can miss entirely.
    std::wstring currentName = lf.lfFaceName;
    if (!currentName.empty() && g_SeenMetricsFontNames.insert(currentName).second) {
        Log(L"ApplyCustomFontIfTargeted: HDC's current font is \"" + currentName + L"\"");
    }

    for (const auto& target : g_TargetFontNames) {
        if (_wcsicmp(currentName.c_str(), target.c_str()) == 0) {
            HFONT hNewFont = GetOrCreateCachedFont(g_FontName, lf);
            if (hNewFont) SelectObject(hdc, hNewFont);
            return hNewFont != nullptr;
        }
    }
    // No match: leave hdc's font exactly as the caller set it.
    return false;
}

// Returns true if the given filename contains wildcard characters ('*' or '?').
// The original DLL (FUN_10021f50) explicitly bypasses redirection for wildcard
// searches (e.g. "vn\data\g00\*.g00" enumeration) and hands them straight to the
// real FindFirstFileA/W - it never tries to remap a search pattern.
bool ContainsWildcard(const std::wstring& filename) {
    return filename.find(L'*') != std::wstring::npos || filename.find(L'?') != std::wstring::npos;
}

// Helper to resolve redirected paths (for table.tbl, UI.txt, g00 CG files under vn/data/g00, Seen.txt, etc.)
//
// This mirrors the ORIGINAL algorithm found in the decompiled CreateFileA/W and
// FindFirstFileA hooks (FUN_10021190 / FUN_10021f50), which is prefix-based on the
// DLL's own directory, NOT content-based on the string "vn\data\" appearing inside
// the requested filename:
//   1. Normalize the incoming path.
//   2. Check whether it starts with the DLL's own absolute directory (g_DllBaseDir).
//      This is how the engine's own absolute file requests (it resolves everything
//      relative to the game's install directory, e.g. "C:\Game\CG\image.g00") get
//      caught at all - a request like "CG\image.g00" that never contains "data\"
//      literally in its text would NOT have matched the old content-prefix-strip
//      logic, but DOES match here.
//   3. If it matches, take the remainder after the DLL directory and re-root it
//      under g_FolderRedirectPath (ModPath\FolderRedirect, e.g. "vn\data"), so a
//      request for "C:\Game\CG\image.g00" becomes "vn\data\CG\image.g00" - this is
//      how files placed under vn/data/g00/*.g00 actually get picked up.
//   4. The caller is responsible for trying to open the redirected path first and
//      falling back to the original request if that open fails (this matches the
//      original, which does a real CreateFile/FindFirstFile attempt rather than a
//      PathFileExistsW pre-check).
std::wstring GetRedirectPath(const std::wstring& filename) {
    bool isGameexe = filename.find(L"Gameexe.ini") != std::wstring::npos ||
                      filename.find(L"gameexe.ini") != std::wstring::npos ||
                      filename.find(L"GAMEEXE.INI") != std::wstring::npos;

    if (g_FolderRedirectPath.empty() || g_DllBaseDir.empty()) {
        if (isGameexe) Log(L"GetRedirectPath: g_FolderRedirectPath/g_DllBaseDir empty, request=\"" + filename + L"\"");
        return L"";
    }
    if (ContainsWildcard(filename)) return L""; // let wildcard searches pass through untouched

    std::wstring cleanName = filename;
    std::replace(cleanName.begin(), cleanName.end(), L'/', L'\\');

    std::wstring lowerClean = cleanName;
    std::wstring lowerBase = g_DllBaseDir;
    std::transform(lowerClean.begin(), lowerClean.end(), lowerClean.begin(), ::tolower);
    std::transform(lowerBase.begin(), lowerBase.end(), lowerBase.begin(), ::tolower);

    std::wstring suffix;
    if (lowerClean.rfind(lowerBase, 0) == 0 && cleanName.size() > g_DllBaseDir.size()) {
        // Absolute path under the game/DLL directory -> strip the base, keep the relative tail
        suffix = cleanName.substr(g_DllBaseDir.size());
        if (!suffix.empty() && suffix.front() == L'\\') suffix = suffix.substr(1);
    } else {
        // Strip a leading ".\" or "\" FIRST - this must happen before the
        // bare-filename check below, otherwise a very common engine convention
        // like ".\Gameexe.ini" still "contains a backslash" and never reaches
        // the bare-filename branch at all. (This was the actual bug: the old
        // code only stripped ".\" inside the content-prefix fallback further
        // down, by which point the bare-filename check had already missed it.)
        if (cleanName.rfind(L".\\", 0) == 0) cleanName = cleanName.substr(2);
        else if (cleanName.rfind(L"\\", 0) == 0) cleanName = cleanName.substr(1);

        if (cleanName.find(L'\\') == std::wstring::npos) {
            // Bare filename, no directory component left at all (e.g.
            // "Gameexe.ini" or ".\Gameexe.ini" after stripping) - the engine
            // resolves these relative to its own working directory (the game
            // root), so redirect the whole filename under vn/data too.
            suffix = cleanName;
        } else {
            // Fallback for engines that pass a relative "data\..." or
            // "vn\data\..." style path (content-based match, kept for
            // compatibility with the previous approach).
            std::wstring lc = cleanName;
            std::transform(lc.begin(), lc.end(), lc.begin(), ::tolower);

            std::wstring prefix = L"vn\\data\\";
            if (lc.rfind(prefix, 0) == 0) {
                suffix = cleanName.substr(prefix.length());
            } else {
                std::wstring dataPrefix = L"data\\";
                if (lc.rfind(dataPrefix, 0) == 0) {
                    suffix = cleanName.substr(dataPrefix.length());
                } else {
                    if (isGameexe) Log(L"GetRedirectPath: no match for \"" + filename + L"\", not redirecting");
                    return L""; // no match at all, don't redirect
                }
            }
        }
    }

    std::wstring result = g_FolderRedirectPath + L"\\" + suffix;
    if (isGameexe) Log(L"GetRedirectPath: request=\"" + filename + L"\" -> redirect=\"" + result + L"\"");
    return result;
}

// Convert ANSI string (interpreted using CP932) to Wide Char, then apply an
// optional per-codepoint override from table.tbl if one was loaded.
//
// IMPORTANT (found while investigating the caption bug): this project's own
// build pipeline (clannad_thai_compiler.py + thai_pua_mapping.json, from the
// rldev2026-go toolkit) does NOT use a runtime translation table at all -
// Thai text is encoded directly into the compiled script as PUA (Private Use
// Area) Unicode codepoints, baked in at compile time. table.tbl/TBLFName was
// ported over from the Italian dsound_dll.c's own architecture (which DOES
// rely on a runtime SJIS-code lookup table), but doesn't correspond to
// anything this project's toolchain actually produces. In practice
// g_TranslationMap should end up empty (LoadTranslationTable() fails to find
// the file and silently no-ops) and this function reduces to a plain CP932
// decode, which is exactly what's needed to pass PUA codepoints through
// untouched. Kept for compatibility in case a table.tbl-based project ever
// reuses this code, but don't go looking for a table.tbl file for the
// current Thai project - it isn't part of the pipeline.
std::wstring ConvertAndTranslate(const char* src) {
    if (!src) return L"";
    
    int wideLen = MultiByteToWideChar(932, 0, src, -1, nullptr, 0);
    std::wstring wstr(wideLen, L'\0');
    MultiByteToWideChar(932, 0, src, -1, &wstr[0], wideLen);
    
    if (!wstr.empty() && wstr.back() == L'\0') {
        wstr.pop_back();
    }
    
    for (size_t i = 0; i < wstr.length(); i++) {
        auto it = g_TranslationMap.find(wstr[i]);
        if (it != g_TranslationMap.end()) {
            wstr[i] = it->second;
        }
    }
    
    // UI replacements matching Italian/Thai UI
    if (wstr == L"フォント設定") return L"Select Font";
    if (wstr == L"再生しない") return L"Cancel";
    
    return wstr;
}

// --- PUA -> real Thai Unicode decode, for text bound for native Win32 UI
// chrome (window title, MessageBox) rather than the game's own dialogue
// rendering path. ---
//
// ConvertAndTranslate() above correctly produces PUA (Private Use Area)
// codepoints for our compiled Thai text - that's exactly what the game's own
// custom-patched font (loaded via LoadFonts()) has real glyphs for, and it's
// the right output for anything drawn through the game's own text renderer.
// But native OS-drawn UI (the window title bar, MessageBoxW) never touches
// that custom font - it uses whatever font the current Windows theme
// provides for its own chrome, which has no glyphs at our PUA codepoints,
// so PUA text shows as tofu boxes there specifically (this is why in-game
// dialogue renders fine but the window title's engine-appended date suffix
// doesn't - see 2026-09-11 dsound.dll investigation notes).
//
// The known-good 2026-08-05 build (see dsound-decompile.c,
// DecodePuaForCaption) had exactly this: a second decode pass, applied only
// to text handed to native Win32 UI, that maps each PUA codepoint back to
// its real Thai Unicode cluster so the OS's own Thai-capable font (e.g.
// Leelawadee UI, bundled since Windows 10) can render it. This is a
// from-scratch reimplementation of that idea against our own pipeline's data
// - not a port of the decompiled machine code - using the SAME
// thai_pua_mapping.json "pua_to_cluster" table the Rust build pipeline
// already syncs to the game root (see compile-all's "[OK] Synced
// thai_pua_mapping.json" step), so there's exactly one source of truth for
// the PUA<->Thai relationship.
std::map<wchar_t, std::wstring> g_PuaToThaiMap;

std::wstring Utf8ToWide(const std::string& s) {
    if (s.empty()) return L"";
    int len = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), (int)s.size(), nullptr, 0);
    if (len <= 0) return L"";
    std::wstring w(len, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.c_str(), (int)s.size(), &w[0], len);
    return w;
}

// Minimal ad-hoc parser for the flat {"0xXXXX": "cluster", ...} shape of
// thai_pua_mapping.json's "pua_to_cluster" object - not a general JSON
// parser, deliberately: this project's build pipeline controls the exact
// shape of this file (see Rust-Tool's own writer), so a full JSON library
// dependency isn't worth it for one flat string->string table.
void LoadPuaToThaiMap() {
    std::wstring path = L".\\thai_pua_mapping.json";
    FILE* f = nullptr;
    if (_wfopen_s(&f, path.c_str(), L"rb") != 0 || !f) {
        Log(L"LoadPuaToThaiMap: FAILED to open " + path + L" - caption text with Thai will show as tofu");
        return;
    }
    std::string content;
    char buf[4096];
    size_t n;
    while ((n = fread(buf, 1, sizeof(buf), f)) > 0) {
        content.append(buf, n);
    }
    fclose(f);

    size_t sectionPos = content.find("\"pua_to_cluster\"");
    if (sectionPos == std::string::npos) {
        Log(L"LoadPuaToThaiMap: \"pua_to_cluster\" key not found in thai_pua_mapping.json");
        return;
    }
    size_t braceStart = content.find('{', sectionPos);
    size_t braceEnd = (braceStart == std::string::npos) ? std::string::npos : content.find('}', braceStart);
    if (braceStart == std::string::npos || braceEnd == std::string::npos) {
        Log(L"LoadPuaToThaiMap: malformed \"pua_to_cluster\" object");
        return;
    }

    size_t pos = braceStart + 1;
    int count = 0;
    while (pos < braceEnd) {
        size_t keyStart = content.find('"', pos);
        if (keyStart == std::string::npos || keyStart > braceEnd) break;
        size_t keyEnd = content.find('"', keyStart + 1);
        if (keyEnd == std::string::npos || keyEnd > braceEnd) break;
        std::string key = content.substr(keyStart + 1, keyEnd - keyStart - 1);

        size_t valStart = content.find('"', keyEnd + 1);
        if (valStart == std::string::npos || valStart > braceEnd) break;
        size_t valEnd = content.find('"', valStart + 1);
        if (valEnd == std::string::npos || valEnd > braceEnd) break;
        std::string val = content.substr(valStart + 1, valEnd - valStart - 1);

        wchar_t codepoint = (wchar_t)strtoul(key.c_str(), nullptr, 16);
        if (codepoint != 0) {
            g_PuaToThaiMap[codepoint] = Utf8ToWide(val);
            count++;
        }

        pos = valEnd + 1;
    }
    Log(L"LoadPuaToThaiMap: loaded " + std::to_wstring(count) + L" PUA->Thai entries");
}

// Decode PUA codepoints back to real Unicode Thai text. Characters not in
// the map (ASCII, punctuation, kanji, etc.) pass through unchanged, so this
// is always safe to call even on text with no Thai in it at all.
std::wstring DecodePuaForCaption(const std::wstring& input) {
    if (g_PuaToThaiMap.empty()) return input;
    std::wstring out;
    out.reserve(input.size());
    for (wchar_t c : input) {
        auto it = g_PuaToThaiMap.find(c);
        out += (it != g_PuaToThaiMap.end()) ? it->second : std::wstring(1, c);
    }
    return out;
}

// --- Detoured Hook Definitions ---

// 0. DefWindowProcA detour (previously a raw byte-patch redirect straight into
// DefWindowProcW with no C-level detour function at all, kept only to force
// Unicode message semantics process-wide the same way the original engine's own
// dsound.dll did). That blind redirect can't inspect or rewrite message
// parameters, so it can't help with WM_SETTEXT specifically.
//
// WM_SETTEXT is the actual choke point almost every caption-setting path funnels
// through eventually - SetWindowTextA/W both boil down to sending WM_SETTEXT to
// the window's own WndProc, and if that WndProc doesn't fully handle it, it falls
// through to DefWindowProc(A/W) to do the real work of updating the caption. That
// makes this hook the most reliable place to guarantee the main window's title
// stays what we want, regardless of whether the engine sets it via
// CreateWindowExA's initial lpWindowName, SetWindowTextA, or a raw
// SendMessageA(hwnd, WM_SETTEXT, ...) call that never goes through either of the
// hooked API entry points above - all three eventually reach here.
//
// FIX (2026-07-16, Dangopedia/Achievements investigation): this used to (1)
// hijack WM_SETTEXT for ANY owner-less top-level window in the whole process
// (not just the main game window - if Dangopedia/Achievements ever create their
// own top-level window and legitimately call SetWindowText for internal
// bookkeeping unrelated to the visible caption, we were silently overwriting it
// with garbage), and (2) route every OTHER message, for every window in the
// process, through DefWindowProcW even though the main window is confirmed ANSI
// (IsWindowUnicode == false per the debug log) - despite already having a live
// trampoline back to the real, untouched DefWindowProcA sitting right here
// unused. Both are now fixed: the caption override only applies to
// g_MainWindowHwnd (captured once in DetourCreateWindowExA), and every other
// call - for every window - now goes through the real OriginalDefWindowProcA
// instead of being blanket-forced through the W path.
typedef LRESULT(WINAPI* DefWindowProcA_t)(HWND, UINT, WPARAM, LPARAM);
DefWindowProcA_t OriginalDefWindowProcA = nullptr; // trampoline back to the real DefWindowProcA bytes - now actually used below
typedef LRESULT(WINAPI* DefWindowProcW_t)(HWND, UINT, WPARAM, LPARAM);
DefWindowProcW_t RealDefWindowProcW = nullptr; // resolved via GetProcAddress in SetupHooks, NOT hooked - kept only for the caption-override case
HWND g_MainWindowHwnd = nullptr; // captured once in DetourCreateWindowExA

LRESULT WINAPI DetourDefWindowProcA(HWND hWnd, UINT Msg, WPARAM wParam, LPARAM lParam) {
    // FIX (2026-07-16, round 2): now that RegisterClassExA is hooked and the
    // engine's window class is genuinely registered as Unicode
    // (RegisterClassExW), this must always route through DefWindowProcW to
    // stay consistent with that - routing through the real ANSI
    // DefWindowProcA (as an earlier fix did, back when the class was still
    // ANSI-registered and that was the consistent choice) reintroduced the
    // "C" title-truncation bug once the class became Unicode, because now
    // it's DefWindowProcA that's the mismatched one, not DefWindowProcW.
    // This matches the reference exactly: DefWindowProcA_exref is a plain
    // blind jump straight to DefWindowProcW_exref, no special-casing at all.
    return RealDefWindowProcW(hWnd, Msg, wParam, lParam);
}

// 1. CreateFontA detour (FUN_1001f640)
typedef HFONT(WINAPI* CreateFontA_t)(int, int, int, int, int, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, LPCSTR);
CreateFontA_t OriginalCreateFontA = nullptr;

HFONT WINAPI DetourCreateFontA(
    int cHeight, int cWidth, int cEscapement, int cOrientation, int cWeight,
    DWORD bItalic, DWORD bUnderline, DWORD bStrikeOut, DWORD iCharSet,
    DWORD iOutPrecision, DWORD iClipPrecision, DWORD iQuality,
    DWORD iPitchAndFamily, LPCSTR pszFaceName
) {
    // KNOWN DEVIATION FROM THE ORIGINAL: the decompiled FUN_1001f640 does NOT
    // force-substitute the face name here - it only converts CP932 -> Unicode and
    // forces DEFAULT_CHARSET. The actual font swap in the original happens via a
    // separate mechanism in FUN_1001f850 (LoadFonts): a VirtualProtect + memcpy
    // that overwrites a hardcoded in-process buffer with the configured font name
    // (found writing the literal default "DFRule71" into a fixed address,
    // DAT_1007cef0). That address is specific to the exact original binary build
    // and isn't something that can be safely/portably reproduced from decompiled
    // source alone (wrong offset = memory corruption in the host game process).
    //
    // This port keeps the simpler, safer approach of substituting the face name
    // directly inside this hook, which achieves the same visible result (all
    // GDI text ends up in the configured font) for any text path that goes
    // through CreateFontA - which covers ordinary VN engines. If the target
    // engine caches a font handle once at startup and never calls CreateFontA
    // again for later screens, this hook won't catch that case the way the
    // original's memory patch would.
    int wideLen = MultiByteToWideChar(932, 0, pszFaceName, -1, nullptr, 0);
    std::wstring faceNameW(wideLen, L'\0');
    MultiByteToWideChar(932, 0, pszFaceName, -1, &faceNameW[0], wideLen);

    // Diagnostic (harmless, always on): log every DISTINCT face name any part of
    // the process asks CreateFontA for, exactly once each. Use DebugView to
    // capture these on a fresh launch - the game's own dialogue font request
    // (probably something like "MS Gothic"/"MS PGothic" or the original bundled
    // private font's real internal name) is the one to put in g_TargetFontNames
    // once identified, to narrow substitution away from everything else
    // (RealLiveSteam.dll's own UI in particular).
    if (pszFaceName && pszFaceName[0] != '\0' && g_SeenFontNames.insert(faceNameW).second) {
        Log(L"DetourCreateFontA: first time seeing requested face name \"" + faceNameW + L"\"");
    }

    LPCWSTR finalFaceName = faceNameW.c_str();
    if (pszFaceName && strlen(pszFaceName) > 0) {
        if (g_TargetFontNames.empty()) {
            // No allow-list configured: preserve the original blanket-substitution
            // behavior exactly (safe default - nothing changes unless opted in).
            finalFaceName = g_FontName.c_str();
        } else {
            for (const auto& target : g_TargetFontNames) {
                if (_wcsicmp(faceNameW.c_str(), target.c_str()) == 0) {
                    finalFaceName = g_FontName.c_str();
                    break;
                }
            }
            // If it didn't match anything in the list, finalFaceName stays as
            // faceNameW (the caller's original request) - passed through
            // untouched, same as the vanilla game would see.
        }
    }

    return CreateFontW(
        cHeight, cWidth, cEscapement, cOrientation, cWeight,
        bItalic, bUnderline, bStrikeOut, DEFAULT_CHARSET,
        iOutPrecision, iClipPrecision, iQuality, iPitchAndFamily, finalFaceName
    );
}

// 1b. RegisterClassExA detour - discovered missing entirely from our hook set
// by diffing against a known-working compiled Vietnamese CLANNAD dsound.dll
// (confirmed via its VERSIONINFO resource to target this exact game, not a
// different engine/title as previously assumed). This is the actual root
// cause of the Dangopedia/Achievements investigation: every other A->W
// redirect hook in this file (SetWindowLongA, GetWindowLongA, CallWindowProcA,
// DefWindowProcA) assumes the window it's operating on is Unicode-registered -
// but without hooking RegisterClassExA, the engine's own window class stays
// ANSI-registered (confirmed via debug log: IsWindowUnicode == false on the
// main window), making every one of those other hooks internally
// inconsistent with the window's real type for the entire session. The
// reference fixes this by hooking RegisterClassExA and re-registering the
// exact same class via RegisterClassExW instead, so every window created
// from it is genuinely Unicode from the start and the OS's own automatic
// ANSI<->Unicode message thunking works correctly and consistently
// everywhere - which is what all the other hooks were relying on without
// actually providing.
typedef ATOM(WINAPI* RegisterClassExA_t)(const WNDCLASSEXA*);
RegisterClassExA_t OriginalRegisterClassExA = nullptr;

ATOM WINAPI DetourRegisterClassExA(const WNDCLASSEXA* lpwcx) {
    if (!lpwcx) return 0;

    WNDCLASSEXW wcW = { 0 };
    wcW.cbSize = sizeof(WNDCLASSEXW);
    wcW.style = lpwcx->style;
    wcW.lpfnWndProc = lpwcx->lpfnWndProc;
    wcW.cbClsExtra = lpwcx->cbClsExtra;
    wcW.cbWndExtra = lpwcx->cbWndExtra;
    wcW.hInstance = lpwcx->hInstance;
    wcW.hIcon = lpwcx->hIcon;
    wcW.hCursor = lpwcx->hCursor;
    wcW.hbrBackground = lpwcx->hbrBackground;
    wcW.hIconSm = lpwcx->hIconSm;

    // lpszClassName/lpszMenuName can each be either a plain ANSI string or an
    // atom (small integer via MAKEINTRESOURCE) referencing an existing
    // resource - pass atoms through untouched, only CP932-decode real strings.
    std::wstring classNameW, menuNameW;
    if (lpwcx->lpszClassName && !IS_INTRESOURCE(lpwcx->lpszClassName)) {
        int len = MultiByteToWideChar(932, 0, lpwcx->lpszClassName, -1, nullptr, 0);
        classNameW.resize(len);
        MultiByteToWideChar(932, 0, lpwcx->lpszClassName, -1, &classNameW[0], len);
        wcW.lpszClassName = classNameW.c_str();
    } else {
        wcW.lpszClassName = (LPCWSTR)lpwcx->lpszClassName;
    }
    if (lpwcx->lpszMenuName && !IS_INTRESOURCE(lpwcx->lpszMenuName)) {
        int len = MultiByteToWideChar(932, 0, lpwcx->lpszMenuName, -1, nullptr, 0);
        menuNameW.resize(len);
        MultiByteToWideChar(932, 0, lpwcx->lpszMenuName, -1, &menuNameW[0], len);
        wcW.lpszMenuName = menuNameW.c_str();
    } else {
        wcW.lpszMenuName = (LPCWSTR)lpwcx->lpszMenuName;
    }

    if (g_VerboseFileLog) {
        Log(L"DetourRegisterClassExA: registering class=\"" + classNameW +
            L"\" as Unicode (RegisterClassExW)");
    }
    return RegisterClassExW(&wcW);
}

// 2. CreateWindowExA detour (FUN_10020110)
typedef HWND(WINAPI* CreateWindowExA_t)(DWORD, LPCSTR, LPCSTR, DWORD, int, int, int, int, HWND, HMENU, HINSTANCE, LPVOID);
CreateWindowExA_t OriginalCreateWindowExA = nullptr;

HWND WINAPI DetourCreateWindowExA(
    DWORD dwExStyle, LPCSTR lpClassName, LPCSTR lpWindowName, DWORD dwStyle,
    int X, int Y, int nWidth, int nHeight, HWND hWndParent, HMENU hMenu,
    HINSTANCE hInstance, LPVOID lpParam
) {
    std::wstring classNameW;
    if (lpClassName) {
        int len = MultiByteToWideChar(932, 0, lpClassName, -1, nullptr, 0);
        classNameW.resize(len);
        MultiByteToWideChar(932, 0, lpClassName, -1, &classNameW[0], len);
    }

    std::wstring windowNameW;
    if (lpWindowName) {
        int len = MultiByteToWideChar(932, 0, lpWindowName, -1, nullptr, 0);
        windowNameW.resize(len);
        MultiByteToWideChar(932, 0, lpWindowName, -1, &windowNameW[0], len);
    }

    // FIX (2026-07-16, Dangopedia/Achievements investigation): removed the
    // force-override that used to replace ANY owner-less window's initial name
    // with g_WindowCaptionOverride at creation time. Confirmed against the
    // Vietnamese reference (FUN_1001e050): it does a plain ANSI->wide decode of
    // lpWindowName and passes it straight to CreateWindowExW, with zero
    // override logic - it only captures the first-created window's handle
    // (matching our g_MainWindowHwnd). Given the SetWindowTextA finding (the
    // engine uses window text as an internal state/identification mechanism,
    // not just a visible caption), forcing this at creation time for every
    // owner-less window risked the same class of corruption for any helper
    // window Dangopedia/Achievements might create with its own meaningful
    // initial name. The desired caption is now applied once, after the fact,
    // in DllMain via a single SetWindowTextW call on g_MainWindowHwnd - not
    // from inside this hook.
    if (lpWindowName && lpWindowName[0] != '\0' && g_VerboseFileLog) {
        Log(L"DetourCreateWindowExA: windowName(raw ansi->wide)=\"" + windowNameW + L"\"");
    }

    HWND hwnd = CreateWindowExW(
        dwExStyle,
        lpClassName ? classNameW.c_str() : nullptr,
        lpWindowName ? windowNameW.c_str() : nullptr,
        dwStyle, X, Y, nWidth, nHeight, hWndParent, hMenu, hInstance, lpParam
    );
    if (g_VerboseFileLog && hwnd && hWndParent == nullptr) {
        Log(L"DetourCreateWindowExA: created top-level hwnd=0x" + std::to_wstring((uintptr_t)hwnd) +
            L" isUnicode=" + (IsWindowUnicode(hwnd) ? L"yes" : L"no"));
    }
    if (hwnd && hWndParent == nullptr && g_MainWindowHwnd == nullptr) {
        // First owner-less top-level window created in the process - treat this
        // as the main game window for caption-override scoping purposes (see
        // DetourDefWindowProcA). If the engine ever creates additional top-level
        // windows later (e.g. for Dangopedia/Achievements), they will NOT be
        // affected by the caption override, unlike before this fix.
        g_MainWindowHwnd = hwnd;
    }
    return hwnd;
}

// 3. CreateFileA/W detours (FUN_10021190 & FUN_10021500)
typedef HANDLE(WINAPI* CreateFileA_t)(LPCSTR, DWORD, DWORD, LPSECURITY_ATTRIBUTES, DWORD, DWORD, HANDLE);
CreateFileA_t OriginalCreateFileA = nullptr;

typedef HANDLE(WINAPI* CreateFileW_t)(LPCWSTR, DWORD, DWORD, LPSECURITY_ATTRIBUTES, DWORD, DWORD, HANDLE);
CreateFileW_t OriginalCreateFileW = nullptr;

HANDLE WINAPI DetourCreateFileW(
    LPCWSTR lpFileName, DWORD dwDesiredAccess, DWORD dwShareMode,
    LPSECURITY_ATTRIBUTES lpSecurityAttributes, DWORD dwCreationDisposition,
    DWORD dwFlagsAndAttributes, HANDLE hTemplateFile
) {
    // NOTE: the original decompiled hook for CreateFileW (FUN_10021500) is a pure
    // tail-call straight to the real CreateFileW with no redirect logic at all -
    // only the ANSI CreateFileA hook (FUN_10021190) does path redirection. Keeping
    // this a passthrough matches that; if a future engine build is found to call
    // CreateFileW directly for vn/data assets, redirection should be added here too.
    if (g_VerboseFileLog && lpFileName) {
        Log(L"DetourCreateFileW: request=\"" + std::wstring(lpFileName) + L"\" disposition=" +
            std::to_wstring(dwCreationDisposition));
    }
    return OriginalCreateFileW(
        lpFileName, dwDesiredAccess, dwShareMode,
        lpSecurityAttributes, dwCreationDisposition, dwFlagsAndAttributes, hTemplateFile
    );
}

// (g_VerboseFileLog is declared earlier in the file, near g_EnableCaptionEnforcer,
// since DetourCreateWindowExA also needs it and appears above this point.)

HANDLE WINAPI DetourCreateFileA(
    LPCSTR lpFileName, DWORD dwDesiredAccess, DWORD dwShareMode,
    LPSECURITY_ATTRIBUTES lpSecurityAttributes, DWORD dwCreationDisposition,
    DWORD dwFlagsAndAttributes, HANDLE hTemplateFile
) {
    int wideLen = MultiByteToWideChar(CP_ACP, 0, lpFileName, -1, nullptr, 0);
    std::wstring wFilename(wideLen, L'\0');
    MultiByteToWideChar(CP_ACP, 0, lpFileName, -1, &wFilename[0], wideLen);

    std::wstring redirectPath = GetRedirectPath(wFilename);
    bool isGameexe = wFilename.find(L"Gameexe.ini") != std::wstring::npos ||
                      wFilename.find(L"gameexe.ini") != std::wstring::npos;
    bool shouldLog = isGameexe || g_VerboseFileLog;
    if (shouldLog && g_VerboseFileLog) {
        Log(L"DetourCreateFileA: request=\"" + wFilename + L"\" disposition=" +
            std::to_wstring(dwCreationDisposition) + L" access=0x" +
            std::to_wstring(dwDesiredAccess) + L" redirect=\"" + redirectPath + L"\"");
    }
    if (!redirectPath.empty()) {
        // Original attempts the redirected open first (via the real CreateFileW
        // trampoline) and only falls back to the untouched original request if
        // that open fails - it does not pre-check existence with PathFileExistsW.
        HANDLE h = OriginalCreateFileW(
            redirectPath.c_str(), dwDesiredAccess, dwShareMode,
            lpSecurityAttributes, dwCreationDisposition, dwFlagsAndAttributes, hTemplateFile
        );
        if (h != INVALID_HANDLE_VALUE) {
            if (shouldLog) Log(L"DetourCreateFileA: opened redirected file successfully (\"" + redirectPath + L"\")");
            return h;
        }
        if (shouldLog) Log(L"DetourCreateFileA: redirected open FAILED (err=" + std::to_wstring(GetLastError()) + L"), falling back to original path");
        // fall through to original path below
    }

    HANDLE h = OriginalCreateFileA(
        lpFileName, dwDesiredAccess, dwShareMode,
        lpSecurityAttributes, dwCreationDisposition, dwFlagsAndAttributes, hTemplateFile
    );
    if (shouldLog) {
        Log(L"DetourCreateFileA: original path result=" + std::wstring(h != INVALID_HANDLE_VALUE ? L"OK" : L"FAILED"));
    }
    return h;
}

// --- FontSpacingScale (dead end - kept only as a dormant config knob) ---
//
// thai_pua_mapping.json (from the project's rldev2026-go build pipeline)
// specifies "adv_scale_factor": 0.78, suggesting the renderer should compress
// PUA glyph advance width by that factor. This WAS applied inside
// DetourGetGlyphOutlineA by scaling gmCellIncX/gmBlackBoxX, but testing
// disproved that this hook is the right place: gmBlackBoxX scaling visibly
// squeezed the glyph bitmap itself (text rendered thinner) with ZERO change
// to on-screen spacing, and gmCellIncX scaling alone also had no visible
// effect. Together this confirms the engine does not consult
// GetGlyphOutlineA's returned metrics for character positioning at all - this
// hook only affects how the glyph bitmap itself is drawn, not layout. Both
// scalings were removed from DetourGetGlyphOutlineA as a result.
//
// The variable/ini key are left in place, unused, in case a future hook
// (e.g. one that intercepts the actual text-layout call, once found) needs a
// tunable compression factor - but as of now nothing reads this value.
double g_FontSpacingScale = 0.78;

typedef DWORD(WINAPI* GetGlyphOutlineA_t)(HDC, UINT, UINT, LPGLYPHMETRICS, DWORD, LPVOID, const MAT2*);
GetGlyphOutlineA_t OriginalGetGlyphOutlineA = nullptr;

DWORD WINAPI DetourGetGlyphOutlineA(
    HDC hdc, UINT uChar, UINT uFormat, LPGLYPHMETRICS lpgm,
    DWORD cbBuffer, LPVOID lpvBuffer, const MAT2* lpmat2
) {
    unsigned char ansiChar[4] = { 0 };
    if (uChar > 0xFF) {
        ansiChar[0] = (uChar >> 8) & 0xFF;
        ansiChar[1] = uChar & 0xFF;
    } else {
        ansiChar[0] = uChar & 0xFF;
    }

    wchar_t unicodeChar = L'\0';
    MultiByteToWideChar(932, 0, (LPCSTR)ansiChar, -1, &unicodeChar, 1);

    bool isPua = (unicodeChar >= 0xE000 && unicodeChar <= 0xF8FF);
    if (isPua) {
        ApplyCustomFont(hdc);
    }

    DWORD result = GetGlyphOutlineW(hdc, unicodeChar, uFormat, lpgm, cbBuffer, lpvBuffer, lpmat2);

    // NOTE: previously scaled gmCellIncX/gmBlackBoxX by g_FontSpacingScale here.
    // Confirmed by testing (screenshot showed glyphs rendering visibly THINNER
    // with zero change in spacing) that this was actively harmful and not
    // helpful: gmBlackBoxX controls the bitmap's target box, so shrinking it
    // squeezes the glyph horizontally without touching layout at all - and
    // gmCellIncX had no visible effect on spacing whatsoever, meaning the
    // engine does not consult GetGlyphOutlineA's metrics for character
    // positioning in the first place. Removed both. The spacing issue is not
    // fixable from this hook - see the comment above g_FontSpacingScale for
    // where the real fix needs to happen (script/text-encoding level).

    if (lpgm && lpgm->gmptGlyphOrigin.x < 0) {
        lpgm->gmptGlyphOrigin.x = 0;
    }

    return result;
}

// 4b. SetWindowLongA detour (was a raw byte-patch to SetWindowLongW - see the
// comment at the SetupHooks install site for why this needed real visibility)
typedef LONG(WINAPI* SetWindowLongW_t)(HWND, int, LONG);
SetWindowLongW_t RealSetWindowLongW = nullptr;

LONG WINAPI DetourSetWindowLongA(HWND hWnd, int nIndex, LONG dwNewLong) {
    if (g_VerboseFileLog) {
        wchar_t cls[128] = { 0 };
        GetClassNameW(hWnd, cls, 128);
        bool wasUnicodeBefore = IsWindowUnicode(hWnd);
        LONG oldValue = RealSetWindowLongW(hWnd, nIndex, dwNewLong);
        bool isUnicodeAfter = IsWindowUnicode(hWnd);
        Log(L"DetourSetWindowLongA: nIndex=" + std::to_wstring(nIndex) +
            L" hwnd=0x" + std::to_wstring((uintptr_t)hWnd) +
            L" class=\"" + cls + L"\" oldValue=0x" + std::to_wstring((uintptr_t)oldValue) +
            L" newValue=0x" + std::to_wstring((uintptr_t)dwNewLong) +
            L" unicodeBefore=" + (wasUnicodeBefore ? L"yes" : L"no") +
            L" unicodeAfter=" + (isUnicodeAfter ? L"yes" : L"no"));
        return oldValue;
    }
    return RealSetWindowLongW(hWnd, nIndex, dwNewLong);
}

// GetWindowLongA detour - was a raw byte-patch straight to GetWindowLongW with
// zero visibility for the entire investigation so far. Sampled logging only
// (each distinct nIndex logged once) since this API can be called extremely
// frequently - full per-call logging would flood the log file.
typedef LONG(WINAPI* GetWindowLongW_t)(HWND, int);
GetWindowLongW_t g_RealGetWindowLongW = nullptr;
std::set<int> g_SeenGetWindowLongIndices;

LONG WINAPI DetourGetWindowLongA(HWND hWnd, int nIndex) {
    if (g_VerboseFileLog && g_SeenGetWindowLongIndices.insert(nIndex).second) {
        wchar_t cls[128] = { 0 };
        GetClassNameW(hWnd, cls, 128);
        Log(L"DetourGetWindowLongA: first-seen nIndex=" + std::to_wstring(nIndex) +
            L" hwnd=0x" + std::to_wstring((uintptr_t)hWnd) + L" class=\"" + cls + L"\"");
    }
    return g_RealGetWindowLongW(hWnd, nIndex);
}

// 5. CallWindowProcA detour (FUN_10021510)
typedef LRESULT(WINAPI* CallWindowProcA_t)(WNDPROC, HWND, UINT, WPARAM, LPARAM);
CallWindowProcA_t OriginalCallWindowProcA = nullptr;

LRESULT WINAPI DetourCallWindowProcA(WNDPROC lpPrevWndFunc, HWND hWnd, UINT Msg, WPARAM wParam, LPARAM lParam) {
    if (g_VerboseFileLog) {
        switch (Msg) {
            case WM_COMMAND:
            case WM_NOTIFY:
            case WM_LBUTTONDOWN:
            case WM_LBUTTONUP:
                Log(L"DetourCallWindowProcA: msg=" + std::to_wstring(Msg) +
                    L" hwnd=0x" + std::to_wstring((uintptr_t)hWnd) +
                    L" wParam=0x" + std::to_wstring((uintptr_t)wParam) +
                    L" lParam=0x" + std::to_wstring((uintptr_t)lParam));
                break;
            default:
                break;
        }
    }
    LRESULT res = CallWindowProcW(lpPrevWndFunc, hWnd, Msg, wParam, lParam);
    if (g_VerboseFileLog) {
        switch (Msg) {
            case WM_COMMAND:
            case WM_NOTIFY:
            case WM_LBUTTONDOWN:
            case WM_LBUTTONUP:
                Log(L"DetourCallWindowProcA: msg=" + std::to_wstring(Msg) + L" returned=0x" + std::to_wstring((uintptr_t)res));
                break;
            default:
                break;
        }
    }
    if (Msg == WM_GETTEXT && lParam) {
        wchar_t* text = (wchar_t*)lParam;
        for (int i = 0; text[i] != L'\0'; i++) {
            auto it = g_TranslationMap.find(text[i]);
            if (it != g_TranslationMap.end()) {
                text[i] = it->second;
            }
        }
    }
    return res;
}

// 6. GetDlgItemTextA detour (FUN_10021560)
typedef UINT(WINAPI* GetDlgItemTextA_t)(HWND, int, LPSTR, int);
GetDlgItemTextA_t OriginalGetDlgItemTextA = nullptr;

UINT WINAPI DetourGetDlgItemTextA(HWND hDlg, int nIDDlgItem, LPSTR lpString, int cchMax) {
    if (g_VerboseFileLog) {
        Log(L"DetourGetDlgItemTextA: hDlg=0x" + std::to_wstring((uintptr_t)hDlg) +
            L" nIDDlgItem=" + std::to_wstring(nIDDlgItem));
    }
    std::vector<wchar_t> wBuffer(cchMax);
    UINT res = GetDlgItemTextW(hDlg, nIDDlgItem, wBuffer.data(), cchMax);
    if (res > 0) {
        for (UINT i = 0; i < res; i++) {
            auto it = g_TranslationMap.find(wBuffer[i]);
            if (it != g_TranslationMap.end()) {
                wBuffer[i] = it->second;
            }
        }
        WideCharToMultiByte(932, 0, wBuffer.data(), res, lpString, cchMax, nullptr, nullptr);
    }
    return res;
}

// 7. SetWindowTextA detour (FUN_100203a0)
typedef BOOL(WINAPI* SetWindowTextA_t)(HWND, LPCSTR);
SetWindowTextA_t OriginalSetWindowTextA = nullptr;

BOOL WINAPI DetourSetWindowTextA(HWND hWnd, LPCSTR lpString) {
    if (g_VerboseFileLog) {
        Log(L"DetourSetWindowTextA: hwnd=0x" + std::to_wstring((uintptr_t)hWnd) +
            L" text=\"" + (lpString ? std::wstring(lpString, lpString + strlen(lpString)) : L"") + L"\"");
    }
    std::wstring translated = ConvertAndTranslate(lpString);
    // FIX (2026-07-16, Dangopedia/Achievements investigation): this used to
    // force-replace ANY owner-less window's title with the fixed
    // g_WindowCaptionOverride text, discarding whatever the engine actually
    // asked to set. The debug log caught the engine calling this with
    // "CLANNAD STEAM HD [...] Main menu" right as it entered the main menu -
    // meaning the engine appends its own state text to the window title as
    // part of normal navigation, and very likely reads it back to verify a
    // screen transition before actually activating it. Silently discarding
    // that suffix on every single call (which the old code did, since the
    // override happened AFTER the diagnostic Log() call - the log looked
    // correct but wasn't what actually got passed to SetWindowTextW) would
    // break that verification for any screen using the same mechanism,
    // including - plausibly - Dangopedia/Achievements. Only the initial
    // caption (set via CreateWindowExA's lpWindowName override, untouched by
    // this function) is force-set now; every later SetWindowTextA call from
    // the engine passes through with Thai translation only, exactly like the
    // real dsound.dll would have let it through.
    //
    // 2026-09-11: this is also the confirmed path for the engine's own
    // date-suffix append to the title bar (same "Main menu" mechanism above,
    // just with a date string instead) - translated is PUA-encoded at this
    // point (see ConvertAndTranslate), which the OS titlebar can't render.
    // Decode it back to real Thai Unicode before it reaches the native UI.
    std::wstring forTitle = DecodePuaForCaption(translated);
    return SetWindowTextW(hWnd, forTitle.c_str());
}

// 8. SetDlgItemTextA detour (FUN_10020770)
typedef BOOL(WINAPI* SetDlgItemTextA_t)(HWND, int, LPCSTR);
SetDlgItemTextA_t OriginalSetDlgItemTextA = nullptr;

BOOL WINAPI DetourSetDlgItemTextA(HWND hDlg, int nIDDlgItem, LPCSTR lpString) {
    if (g_VerboseFileLog) {
        Log(L"DetourSetDlgItemTextA: hDlg=0x" + std::to_wstring((uintptr_t)hDlg) +
            L" nIDDlgItem=" + std::to_wstring(nIDDlgItem) +
            L" text=\"" + (lpString ? std::wstring(lpString, lpString + strlen(lpString)) : L"") + L"\"");
    }
    std::wstring translated = ConvertAndTranslate(lpString);
    return SetDlgItemTextW(hDlg, nIDDlgItem, translated.c_str());
}

// --- Gameexe.ini direct reader (previously entirely missing) ---
//
// The decompiled DLL contains its OWN dedicated Gameexe.ini reader (FUN_10005650,
// called from FUN_10002f80) that is completely separate from the generic
// CreateFileA/FindFirstFileA redirect hooks above. It always opens the hardcoded
// path ".\vn\data\Gameexe.ini" directly - it does not go through GetRedirectPath,
// and does not use g_ModPath/g_FolderRedirect at all (the path is a literal
// string baked into the binary). It's used to pull two specific keys that drive
// the "confirm exit game" dialog:
//   #GAME_END_MESS_STR           - the dialog's message text
//   #GAME_END_MESS_STR_CAPTION   - the dialog's title/caption
// with hardcoded Italian fallback text ("Conferma" / "Sei sicuro di voler
// uscire dal gioco?") if either key is missing - that Italian fallback is
// literally what's embedded in the original binary, kept here for fidelity.
std::map<std::wstring, std::wstring> g_GameExeIni;
std::wstring g_ExitConfirmText = L"";
std::wstring g_ExitConfirmCaption = L"";
// g_WindowCaptionOverride now declared near the top of the file (see comment
// there) - kept out of here to avoid a duplicate/conflicting definition.

std::wstring CP932ToWide(const std::string& s) {
    if (s.empty()) return L"";
    int len = MultiByteToWideChar(932, 0, s.c_str(), -1, nullptr, 0);
    std::wstring w(len, L'\0');
    MultiByteToWideChar(932, 0, s.c_str(), -1, &w[0], len);
    if (!w.empty() && w.back() == L'\0') w.pop_back();
    return w;
}

// Parses the "#KEY=value" / "#KEY=\"value\"" Gameexe.ini line format (RealLive/
// Siglus engine style, distinct from standard Windows [section] ini files).
void LoadGameExeIni() {
    // Hardcoded path, matching the original exactly - not built from
    // g_ModPath/g_FolderRedirect, since the original doesn't build it that way
    // either. If your layout ever moves off "vn\data", this line (not the ini
    // keys above) is what needs to change.
    std::wstring path = L".\\vn\\data\\Gameexe.ini";

    FILE* f = nullptr;
    if (_wfopen_s(&f, path.c_str(), L"rb") != 0 || !f) {
        wchar_t cwd[MAX_PATH] = {0};
        GetCurrentDirectoryW(MAX_PATH, cwd);
        Log(L"LoadGameExeIni: FAILED to open " + path + L" (cwd=" + cwd + L")");
        return; // matches original: DAT_1007cee4 stays null, hook below just passes through
    }
    Log(L"LoadGameExeIni: opened " + path + L" successfully");


    std::string line;
    int c;
    std::string buf;
    auto flushLine = [&](std::string& l) {
        if (l.empty() || l[0] != '#') { l.clear(); return; }
        size_t eq = l.find('=');
        if (eq == std::string::npos) { l.clear(); return; }
        std::string key = l.substr(0, eq);
        std::string val = l.substr(eq + 1);
        // trim whitespace and surrounding quotes
        while (!key.empty() && (key.back() == ' ' || key.back() == '\t')) key.pop_back();
        size_t start = val.find_first_not_of(" \t");
        if (start != std::string::npos) val = val.substr(start); else val.clear();
        if (!val.empty() && val.front() == '"') {
            size_t endQuote = val.find('"', 1);
            val = (endQuote != std::string::npos) ? val.substr(1, endQuote - 1) : val.substr(1);
        } else {
            // unquoted value: cut at first comma (Gameexe.ini often uses "9030,00" style values)
            size_t comma = val.find(',');
            if (comma != std::string::npos) val = val.substr(0, comma);
            while (!val.empty() && (val.back() == '\r' || val.back() == '\n')) val.pop_back();
        }
        g_GameExeIni[CP932ToWide(key)] = CP932ToWide(val);
        l.clear();
    };

    while ((c = fgetc(f)) != EOF) {
        if (c == '\n') {
            flushLine(buf);
        } else if (c != '\r') {
            buf.push_back((char)c);
        }
    }
    flushLine(buf);
    fclose(f);

    auto it = g_GameExeIni.find(L"#GAME_END_MESS_STR");
    g_ExitConfirmText = (it != g_GameExeIni.end()) ? it->second : L"";
    auto it2 = g_GameExeIni.find(L"#GAME_END_MESS_STR_CAPTION");
    g_ExitConfirmCaption = (it2 != g_GameExeIni.end()) ? it2->second : L"ยืนยัน";

    auto it3 = g_GameExeIni.find(L"#CAPTION");
    if (it3 != g_GameExeIni.end()) {
        g_WindowCaptionOverride = it3->second;
        Log(L"LoadGameExeIni: #CAPTION = \"" + g_WindowCaptionOverride + L"\"");
    } else {
        Log(L"LoadGameExeIni: #CAPTION key not found in Gameexe.ini");
    }
}

// --- Active window-title enforcement (defense in depth) ---
//
// The engine reads #CAPTION from Gameexe.ini itself, natively, to set the main
// window's title - our CreateFile hooks only help with that IF they're already
// installed by the time the engine opens the file. If this DLL is only
// lazy-loaded (e.g. the game imports dsound.dll functions but doesn't actually
// call DirectSoundCreate until its audio subsystem spins up, which can happen
// AFTER the window/title is already created), the redirect never gets a chance
// to run for that one early read, and the window ends up with whatever caption
// was in the ORIGINAL (untranslated) Gameexe.ini instead of ours.
//
// LoadGameExeIni() above reads vn/data/Gameexe.ini directly via fopen, which
// doesn't depend on hook installation timing at all - so it's a reliable source
// for the intended caption regardless of when SetupHooks() actually ran. This
// thread just finds this process's main window and force-applies that caption,
// as a backstop independent of whether the CreateFile redirect caught the
// engine's own read.

struct EnumWindowsCtx { DWORD pid; HWND found; long foundArea; };

BOOL CALLBACK FindMainWindowProc(HWND hwnd, LPARAM lParam) {
    EnumWindowsCtx* ctx = (EnumWindowsCtx*)lParam;
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid == ctx->pid && IsWindowVisible(hwnd) && GetWindow(hwnd, GW_OWNER) == nullptr) {
        // Previously took the FIRST match, which could be a short-lived splash/
        // loading window rather than the real game window - now picks the
        // LARGEST visible top-level window belonging to this process instead,
        // and re-evaluates every call rather than caching a single answer, since
        // the real game window may not exist yet on earlier calls.
        RECT rc;
        GetWindowRect(hwnd, &rc);
        long area = (long)(rc.right - rc.left) * (long)(rc.bottom - rc.top);
        if (area > ctx->foundArea) {
            ctx->found = hwnd;
            ctx->foundArea = area;
        }
    }
    return TRUE;
}

BOOL CALLBACK DumpWindowProc(HWND hwnd, LPARAM lp) {
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid == (DWORD)lp) {
        wchar_t cls[128] = {0}, txt[128] = {0};
        GetClassNameW(hwnd, cls, 128);
        GetWindowTextW(hwnd, txt, 128);
        RECT rc = {0}; GetWindowRect(hwnd, &rc);
        wchar_t buf[512];
        swprintf_s(buf, L"CaptionEnforcerThread: window dump - HWND=0x%p class=\"%s\" size=%dx%d owner=%s visible=%s text=\"%s\"",
            hwnd, cls, (int)(rc.right - rc.left), (int)(rc.bottom - rc.top),
            GetWindow(hwnd, GW_OWNER) ? L"yes" : L"no",
            IsWindowVisible(hwnd) ? L"yes" : L"no", txt);
        Log(buf);
    }
    return TRUE;
}

DWORD WINAPI CaptionEnforcerThread(LPVOID) {
    if (g_WindowCaptionOverride.empty()) {
        Log(L"CaptionEnforcerThread: no #CAPTION override loaded, thread exiting");
        return 0;
    }
    Log(L"CaptionEnforcerThread: starting, target caption = \"" + g_WindowCaptionOverride + L"\"");

    DWORD pid = GetCurrentProcessId();

    // Re-search AND re-assert on every iteration for ~30s (60 x 500ms) instead
    // of finding the window once and only re-asserting text on that cached
    // handle - this covers both possibilities we can't tell apart from the log
    // alone: (a) the real game window appears later/replaces an earlier splash
    // window, and (b) the engine keeps resetting its own title. Logs the actual
    // readback after each SetWindowTextW so we can see directly whether
    // something is reverting it (if you see "readback=<wrong text>" after every
    // set, the engine is winning the race, not us finding the wrong window).
    //
    // Also dumps EVERY top-level window belonging to this process once, with
    // HWND/class/size/current text, so it can be cross-referenced against
    // whatever a live inspector tool (Spy++ / Window Detective) finds when
    // pointed at the actual visible title bar - if the HWND we're touching
    // doesn't match what the inspector reports for the visible caption, we're
    // fixing the wrong window (or it's not a native caption at all).
    bool dumpedAll = false;
    HWND lastLogged = nullptr;
    // Previously capped at 60 iterations (~30s) and then exited permanently. If
    // the real game window only appears after a long splash/Steam-DRM-check
    // sequence, or the engine resets the title on later scene changes, the old
    // fixed timeout could stop reasserting before it ever mattered. This is now
    // just a cheap backstop behind the more direct WM_SETTEXT-level fix in
    // DetourDefWindowProcA, so keep it running for the whole session (slower
    // 2s cadence after the first minute to keep this practically free).
    for (int i = 0; ; i++) {
        Sleep(i < 60 ? 0 : 1500); // extra pacing once past the original ~30s window
        EnumWindowsCtx ctx{ pid, nullptr, 0 };
        EnumWindows(FindMainWindowProc, (LPARAM)&ctx);

        if (!dumpedAll && ctx.found) {
            dumpedAll = true;
            EnumWindows(DumpWindowProc, (LPARAM)pid);
        }

        if (ctx.found) {
            if (ctx.found != lastLogged) {
                wchar_t cls[128] = {0};
                GetClassNameW(ctx.found, cls, 128);
                wchar_t buf[256];
                swprintf_s(buf, L"CaptionEnforcerThread: targeting HWND=0x%p class=\"%s\", applying caption", ctx.found, cls);
                Log(buf);
                lastLogged = ctx.found;
            }
            SetWindowTextW(ctx.found, g_WindowCaptionOverride.c_str());

            wchar_t readback[256] = {0};
            GetWindowTextW(ctx.found, readback, 256);
            if (g_WindowCaptionOverride != readback) {
                Log(L"CaptionEnforcerThread: readback MISMATCH after SetWindowTextW -> \"" + std::wstring(readback) + L"\"");
            }
        } else if (i == 0) {
            Log(L"CaptionEnforcerThread: no window found yet, will keep retrying");
        }
        Sleep(500);
    }
    return 0;
}


// --- Exit-confirm dialog button relabeling (previously entirely missing) ---
//
// Found in the fuller decompile of FUN_10021b90: right before calling
// MessageBoxW for the exit-confirmation dialog, the original installs a
// WH_CBT hook (SetWindowsHookExW(5, FUN_1001b2e0, ...) - 5 = WH_CBT) scoped to
// the current thread, and removes it again right after MessageBoxW returns.
// The hook callback (FUN_1001b2e0) fires on HCBT_ACTIVATE (code 5) and calls
// SetDlgItemTextW on the dialog's stock button controls:
//   control ID 6 (IDYES)    -> "OK"
//   control ID 7 (IDNO)     -> "Annulla"
//   control ID 2 (IDCANCEL) -> "Annulla"
// This is the standard Win32 trick for relabeling MessageBoxW's stock button
// text, since MessageBoxW itself has no parameter for custom button captions
// (only which stock button SET to use, e.g. MB_YESNO). The original hardcodes
// Italian text; this port makes it configurable via PatchConfig.ini instead,
// since hardcoding Italian would obviously be wrong for a Thai patch - set
// ExitDialogYesText/ExitDialogNoText to your translated button text.
std::wstring g_ExitDialogYesText = L"ตกลง";
std::wstring g_ExitDialogNoText = L"ยกเลิก";
bool g_ExitConfirmActive = false;

LRESULT CALLBACK ExitDialogCbtHookProc(int nCode, WPARAM wParam, LPARAM lParam) {
    if (nCode == 5 /* HCBT_ACTIVATE */) {
        HWND hDlg = (HWND)wParam;
        if (GetDlgItem(hDlg, 6) != nullptr) SetDlgItemTextW(hDlg, 6, g_ExitDialogYesText.c_str());  // IDYES
        if (GetDlgItem(hDlg, 7) != nullptr) SetDlgItemTextW(hDlg, 7, g_ExitDialogNoText.c_str());   // IDNO
        if (GetDlgItem(hDlg, 2) != nullptr) SetDlgItemTextW(hDlg, 2, g_ExitDialogNoText.c_str());   // IDCANCEL
        return 0;
    }
    return CallNextHookEx(nullptr, nCode, wParam, lParam);
}

typedef int(WINAPI* MessageBoxA_t)(HWND, LPCSTR, LPCSTR, UINT);
MessageBoxA_t OriginalMessageBoxA = nullptr;

int WINAPI DetourMessageBoxA(HWND hWnd, LPCSTR lpText, LPCSTR lpCaption, UINT uType) {
    if (g_VerboseFileLog) {
        Log(L"DetourMessageBoxA: text=\"" + (lpText ? std::wstring(lpText, lpText + strlen(lpText)) : L"") +
            L"\" caption=\"" + (lpCaption ? std::wstring(lpCaption, lpCaption + strlen(lpCaption)) : L"") + L"\"");
    }
    std::wstring text = ConvertAndTranslate(lpText);
    std::wstring caption = ConvertAndTranslate(lpCaption);

    // Previously missing: if this is the engine's native "confirm exit game" box
    // (identified by its text matching Gameexe.ini's own #GAME_END_MESS_STR,
    // which the engine also reads natively), supply the configured caption -
    // the engine doesn't natively apply #GAME_END_MESS_STR_CAPTION itself.
    bool isExitConfirm = !g_ExitConfirmText.empty() && text == g_ExitConfirmText;
    if (isExitConfirm) {
        caption = g_ExitConfirmCaption;
    }

    HHOOK hhk = nullptr;
    if (isExitConfirm) {
        hhk = SetWindowsHookExW(5 /* WH_CBT */, ExitDialogCbtHookProc, nullptr, GetCurrentThreadId());
    }
    int result = MessageBoxW(hWnd, text.c_str(), caption.c_str(), uType);
    if (hhk) {
        UnhookWindowsHookEx(hhk);
    }
    return result;
}

// 10. MessageBoxW detour (FUN_10021f40)
typedef int(WINAPI* MessageBoxW_t)(HWND, LPCWSTR, LPCWSTR, UINT);
MessageBoxW_t OriginalMessageBoxW = nullptr;

int WINAPI DetourMessageBoxW(HWND hWnd, LPCWSTR lpText, LPCWSTR lpCaption, UINT uType) {
    if (g_VerboseFileLog) {
        Log(L"DetourMessageBoxW: text=\"" + std::wstring(lpText ? lpText : L"") +
            L"\" caption=\"" + std::wstring(lpCaption ? lpCaption : L"") + L"\"");
    }
    std::wstring text = lpText ? lpText : L"";
    std::wstring caption = lpCaption ? lpCaption : L"";
    
    for (size_t i = 0; i < text.length(); i++) {
        auto it = g_TranslationMap.find(text[i]);
        if (it != g_TranslationMap.end()) text[i] = it->second;
    }
    for (size_t i = 0; i < caption.length(); i++) {
        auto it = g_TranslationMap.find(caption[i]);
        if (it != g_TranslationMap.end()) caption[i] = it->second;
    }
    
    return OriginalMessageBoxW(hWnd, text.c_str(), caption.c_str(), uType);
}

// 11. DialogBoxParamA detour (FUN_100219d0)
typedef INT_PTR(WINAPI* DialogBoxParamA_t)(HINSTANCE, LPCSTR, HWND, DLGPROC, LPARAM);
DialogBoxParamA_t OriginalDialogBoxParamA = nullptr;

INT_PTR WINAPI DetourDialogBoxParamA(HINSTANCE hInstance, LPCSTR lpTemplateName, HWND hWndParent, DLGPROC lpDialogFunc, LPARAM dwInitParam) {
    if (g_VerboseFileLog) {
        std::wstring idStr = IS_INTRESOURCE(lpTemplateName) ?
            (L"resourceId=" + std::to_wstring((uintptr_t)lpTemplateName)) :
            (L"name=\"" + (lpTemplateName ? std::wstring(lpTemplateName, lpTemplateName + strlen(lpTemplateName)) : L"") + L"\"");
        Log(L"DetourDialogBoxParamA: " + idStr + L" hWndParent=0x" + std::to_wstring((uintptr_t)hWndParent));
    }
    if (IS_INTRESOURCE(lpTemplateName)) {
        return OriginalDialogBoxParamA(hInstance, lpTemplateName, hWndParent, lpDialogFunc, dwInitParam);
    }
    std::wstring templateW = ConvertAndTranslate(lpTemplateName);
    return DialogBoxParamW(hInstance, templateW.c_str(), hWndParent, lpDialogFunc, dwInitParam);
}

// 12. CreateDialogParamA detour (FUN_10021710)
typedef HWND(WINAPI* CreateDialogParamA_t)(HINSTANCE, LPCSTR, HWND, DLGPROC, LPARAM);
CreateDialogParamA_t OriginalCreateDialogParamA = nullptr;

HWND WINAPI DetourCreateDialogParamA(HINSTANCE hInstance, LPCSTR lpTemplateName, HWND hWndParent, DLGPROC lpDialogFunc, LPARAM dwInitParam) {
    if (g_VerboseFileLog) {
        std::wstring idStr = IS_INTRESOURCE(lpTemplateName) ?
            (L"resourceId=" + std::to_wstring((uintptr_t)lpTemplateName)) :
            (L"name=\"" + (lpTemplateName ? std::wstring(lpTemplateName, lpTemplateName + strlen(lpTemplateName)) : L"") + L"\"");
        Log(L"DetourCreateDialogParamA: " + idStr + L" hWndParent=0x" + std::to_wstring((uintptr_t)hWndParent));
    }
    if (IS_INTRESOURCE(lpTemplateName)) {
        return CreateDialogParamW(hInstance, (LPCWSTR)lpTemplateName, hWndParent, lpDialogFunc, dwInitParam);
    }
    std::wstring templateW = ConvertAndTranslate(lpTemplateName);
    return CreateDialogParamW(hInstance, templateW.c_str(), hWndParent, lpDialogFunc, dwInitParam);
}

// 12b. DispatchMessageA detour (was a raw byte-patch straight into
// DispatchMessageW with no C-level wrapper at all - identical in effect, but
// gives us zero visibility into what's actually flowing through the message
// loop. Diagnostic-only addition: added while investigating why Dangopedia/
// Achievements clicks aren't registering - once we have a real DebugView
// capture of a repro, this can either stay (cheap, filtered to a handful of
// message IDs) or be stripped back to the old raw-jump patch.
typedef LRESULT(WINAPI* DispatchMessageW_t)(const MSG*);
DispatchMessageW_t RealDispatchMessageW = nullptr; // resolved via GetProcAddress in SetupHooks, NOT hooked

LRESULT WINAPI DetourDispatchMessageA(const MSG* lpMsg) {
    if (lpMsg) {
        switch (lpMsg->message) {
            case WM_COMMAND:
            case WM_NOTIFY:
            case WM_LBUTTONDOWN:
            case WM_LBUTTONUP:
            case WM_SETCURSOR: {
                wchar_t classNameBuf[256] = { 0 };
                GetClassNameW(lpMsg->hwnd, classNameBuf, 256);
                wchar_t titleBuf[256] = { 0 };
                GetWindowTextW(lpMsg->hwnd, titleBuf, 256);
                Log(L"DispatchMessage: msg=0x" + std::to_wstring(lpMsg->message) +
                    L" hwnd=0x" + std::to_wstring((uintptr_t)lpMsg->hwnd) +
                    L" class=\"" + classNameBuf + L"\"" +
                    L" title=\"" + titleBuf + L"\"" +
                    L" wParam=0x" + std::to_wstring((uintptr_t)lpMsg->wParam) +
                    L" lParam=0x" + std::to_wstring((uintptr_t)lpMsg->lParam));
                break;
            }
            default:
                break;
        }
    }
    return RealDispatchMessageW(lpMsg);
}

// 13. FindFirstFileA detour (FUN_10021f50)
typedef HANDLE(WINAPI* FindFirstFileA_t)(LPCSTR, LPWIN32_FIND_DATAA);
FindFirstFileA_t OriginalFindFirstFileA = nullptr;

HANDLE WINAPI DetourFindFirstFileA(LPCSTR lpFileName, LPWIN32_FIND_DATAA lpFindFileData) {
    int wideLen = MultiByteToWideChar(CP_ACP, 0, lpFileName, -1, nullptr, 0);
    std::wstring wFilename(wideLen, L'\0');
    MultiByteToWideChar(CP_ACP, 0, lpFileName, -1, &wFilename[0], wideLen);

    std::wstring redirectPath = GetRedirectPath(wFilename);
    if (g_VerboseFileLog) {
        Log(L"DetourFindFirstFileA: request=\"" + wFilename + L"\" redirect=\"" + redirectPath + L"\"");
    }
    if (!redirectPath.empty()) {
        WIN32_FIND_DATAW findDataW;
        HANDLE hFind = FindFirstFileW(redirectPath.c_str(), &findDataW);
        if (hFind != INVALID_HANDLE_VALUE) {
            lpFindFileData->dwFileAttributes = findDataW.dwFileAttributes;
            lpFindFileData->ftCreationTime = findDataW.ftCreationTime;
            lpFindFileData->ftLastAccessTime = findDataW.ftLastAccessTime;
            lpFindFileData->ftLastWriteTime = findDataW.ftLastWriteTime;
            lpFindFileData->nFileSizeHigh = findDataW.nFileSizeHigh;
            lpFindFileData->nFileSizeLow = findDataW.nFileSizeLow;
            WideCharToMultiByte(CP_ACP, 0, findDataW.cFileName, -1, lpFindFileData->cFileName, MAX_PATH, nullptr, nullptr);
            WideCharToMultiByte(CP_ACP, 0, findDataW.cAlternateFileName, -1, lpFindFileData->cAlternateFileName, 14, nullptr, nullptr);
            return hFind;
        }
    }
    return OriginalFindFirstFileA(lpFileName, lpFindFileData);
}

// 14. GetTextMetricsA detour (FUN_1001f570)
typedef BOOL(WINAPI* GetTextMetricsA_t)(HDC, LPTEXTMETRICA);
GetTextMetricsA_t OriginalGetTextMetricsA = nullptr;

BOOL WINAPI DetourGetTextMetricsA(HDC hdc, LPTEXTMETRICA lptm) {
    bool substituted = ApplyCustomFontIfTargeted(hdc);
    
    TEXTMETRICW tmW;
    BOOL res = GetTextMetricsW(hdc, &tmW);
    if (res) {
        lptm->tmHeight = tmW.tmHeight;
        lptm->tmAscent = tmW.tmAscent;
        lptm->tmDescent = tmW.tmDescent;
        lptm->tmInternalLeading = tmW.tmInternalLeading;
        lptm->tmExternalLeading = tmW.tmExternalLeading;
        // EXPERIMENTAL FIX for the "characters too far apart" issue: previously
        // this passed tmAveCharWidth/tmMaxCharWidth straight through from the real
        // (Thai) font. DetourGetGlyphOutlineA was confirmed (see comment above
        // g_FontSpacingScale further down the file) NOT to affect on-screen
        // spacing at all - the engine doesn't consult glyph-outline metrics for
        // layout. GetTextMetrics is the only remaining metrics source the engine
        // could be using for a fixed per-character advance/cell width, which is a
        // common technique in RealLive-era engines built for fixed-pitch
        // double-byte Japanese text. Thai glyphs (needing room for stacked
        // vowels/tone marks) report a much wider tmAveCharWidth than the original
        // Japanese font did, which would explain excess spacing if the engine
        // steps the cursor by this value per character. Scaling it down by the
        // same adv_scale_factor (0.78) already used in thai_pua_mapping.json is
        // the first thing to test here - if this doesn't visibly tighten spacing,
        // it means GetTextMetricsA isn't the source either and the real fix is
        // elsewhere (possibly a hardcoded cell-width constant inside RealLive.exe
        // itself, not reachable via any GDI hook).
        //
        // FIX (2026-07-16): this scaling was being applied unconditionally to
        // EVERY GetTextMetricsA call in the process, not just the dialogue
        // textbox's font. The Vietnamese reference (FUN_1001d4b0) never scales
        // these fields at all under any circumstance. Confirmed root cause of
        // Dangopedia/Achievements clicks not registering: those screens are
        // native engine UI that compute button/list hit-test regions from
        // GetTextMetricsA's character width, and shrinking that by 22% process-
        // wide desyncs the clickable area from what's actually drawn on screen,
        // while the drawn graphics themselves are untouched. Now gated so the
        // scaling only ever applies to the HDC we actually swapped to the Thai
        // font - every other window's metrics pass through unmodified, matching
        // the reference architecture.
        if (substituted) {
            lptm->tmAveCharWidth = (LONG)(tmW.tmAveCharWidth * g_FontSpacingScale);
            lptm->tmMaxCharWidth = (LONG)(tmW.tmMaxCharWidth * g_FontSpacingScale);
        } else {
            lptm->tmAveCharWidth = tmW.tmAveCharWidth;
            lptm->tmMaxCharWidth = tmW.tmMaxCharWidth;
        }
        lptm->tmWeight = tmW.tmWeight;
        lptm->tmOverhang = tmW.tmOverhang;
        lptm->tmDigitizedAspectX = tmW.tmDigitizedAspectX;
        lptm->tmDigitizedAspectY = tmW.tmDigitizedAspectY;
        lptm->tmFirstChar = (tmW.tmFirstChar > 0xFF) ? 0x3F : (BYTE)tmW.tmFirstChar;
        lptm->tmLastChar = (tmW.tmLastChar > 0xFF) ? 0x3F : (BYTE)tmW.tmLastChar;
        lptm->tmDefaultChar = (BYTE)tmW.tmDefaultChar;
        lptm->tmBreakChar = (BYTE)tmW.tmBreakChar;
        lptm->tmItalic = tmW.tmItalic;
        lptm->tmUnderlined = tmW.tmUnderlined;
        lptm->tmStruckOut = tmW.tmStruckOut;
        lptm->tmPitchAndFamily = tmW.tmPitchAndFamily;
        lptm->tmCharSet = tmW.tmCharSet;
    }
    return res;
}

// --- Loading Translation Table & Font files ---

void LoadTranslationTable() {
    std::wstring tblPath = g_DllDir + L"\\" + g_ModPath + L"\\" + g_FolderRedirect + L"\\" + g_TblFName;
    FILE* f = nullptr;
    if (_wfopen_s(&f, tblPath.c_str(), L"rb") == 0 && f) {
        std::vector<wchar_t> mapping(65536);
        fread(mapping.data(), sizeof(wchar_t), 65536, f);
        fclose(f);

        for (int i = 0; i < 65536; i++) {
            if (mapping[i] != 0 && mapping[i] != i) {
                g_TranslationMap[(wchar_t)i] = mapping[i];
            }
        }
    }
}

// Automatically scan and register font files (.ttf, .otf, .ttc) in vn/Font (FUN_1001f850)
void LoadFonts() {
    std::wstring fontDir = g_DllDir + L"\\" + g_ModPath + L"\\" + g_FolderExFont + L"\\*";
    WIN32_FIND_DATAW findData;
    HANDLE hFind = FindFirstFileW(fontDir.c_str(), &findData);
    if (hFind != INVALID_HANDLE_VALUE) {
        do {
            if (!(findData.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) {
                std::wstring fileName = findData.cFileName;
                std::wstring ext = fileName.substr(fileName.find_last_of(L".") + 1);
                std::transform(ext.begin(), ext.end(), ext.begin(), ::tolower);
                if (ext == L"ttf" || ext == L"otf" || ext == L"ttc") {
                    std::wstring fontPath = g_DllDir + L"\\" + g_ModPath + L"\\" + g_FolderExFont + L"\\" + fileName;
                    AddFontResourceExW(fontPath.c_str(), FR_PRIVATE, nullptr);
                }
            }
        } while (FindNextFileW(hFind, &findData));
        FindClose(hFind);
    }
}

// --- Initialize Proxy and Hook DLL ---
bool LoadProxyDLL(HMODULE hModule) {
    WCHAR modulePath[MAX_PATH];
    GetModuleFileNameW(hModule, modulePath, MAX_PATH);

    g_DllDir = modulePath;
    size_t lastSlash = g_DllDir.find_last_of(L"\\");
    if (lastSlash != std::wstring::npos) {
        g_DllDir = g_DllDir.substr(0, lastSlash);
    }

    std::wstring configPath = g_DllDir + L"\\PatchConfig.ini";
    WCHAR buffer[MAX_PATH];

    // Default confirmed from the actual font's `name` table (family = "MigMix 1M")
    GetPrivateProfileStringW(L"Initial", L"Font", L"MigMix 1M", buffer, MAX_PATH, configPath.c_str());
    g_FontName = buffer;

    GetPrivateProfileStringW(L"Initial", L"ModPath", L"vn", buffer, MAX_PATH, configPath.c_str());
    g_ModPath = buffer;

    GetPrivateProfileStringW(L"Initial", L"FolderRedirect", L"data", buffer, MAX_PATH, configPath.c_str());
    g_FolderRedirect = buffer;

    GetPrivateProfileStringW(L"Initial", L"TBLFName", L"table.tbl", buffer, MAX_PATH, configPath.c_str());
    g_TblFName = buffer;

    GetPrivateProfileStringW(L"Initial", L"UIFName", L"UI.txt", buffer, MAX_PATH, configPath.c_str());
    g_UiFName = buffer;

    // Previously missing: font sub-folder is configurable, not hardcoded "Font"
    GetPrivateProfileStringW(L"Initial", L"FolderExFont", L"Font", buffer, MAX_PATH, configPath.c_str());
    g_FolderExFont = buffer;

    // Optional, comma-separated. Empty by default (see comment on
    // g_TargetFontNames near the top of this file for why) - fill in only after
    // checking DebugView output from DetourCreateFontA's diagnostic logging.
    // Example: TargetFontNames=MS Gothic,MS PGothic
    GetPrivateProfileStringW(L"Initial", L"TargetFontNames", L"", buffer, MAX_PATH, configPath.c_str());
    {
        std::wstring raw = buffer;
        g_TargetFontNames.clear();
        size_t start = 0;
        while (start <= raw.size()) {
            size_t comma = raw.find(L',', start);
            std::wstring piece = raw.substr(start, comma == std::wstring::npos ? std::wstring::npos : comma - start);
            // trim whitespace
            size_t a = piece.find_first_not_of(L" \t");
            size_t b = piece.find_last_not_of(L" \t");
            if (a != std::wstring::npos) {
                g_TargetFontNames.push_back(piece.substr(a, b - a + 1));
            }
            if (comma == std::wstring::npos) break;
            start = comma + 1;
        }
    }

    // Previously missing: APIOnly mode flag - "1" disables the UI/text/font
    // translation hooks in SetupHooks(), keeping only file redirection.
    GetPrivateProfileStringW(L"Initial", L"APIOnly", L"0", buffer, MAX_PATH, configPath.c_str());
    g_ApiOnly = (buffer[0] == L'1');

    // Diagnostic-only flag - "1" logs every CreateFileA/FindFirstFileA call
    // (not just Gameexe.ini) to ThaiPatch_debug.log. Leave off ("0") for normal
    // play; the log volume is large. See the comment above DetourCreateFileA.
    GetPrivateProfileStringW(L"Initial", L"VerboseFileLog", L"0", buffer, MAX_PATH, configPath.c_str());
    g_VerboseFileLog = (buffer[0] == L'1');
    // Unconditional (not gated by g_VerboseFileLog) so this line always shows
    // up in ThaiPatch_debug.log even when the flag failed to parse as
    // expected - makes the "is the ini even being found/read?" question
    // immediately answerable instead of guessing.
    LogAlways(L"Config loaded from: " + configPath +
        L" | VerboseFileLog raw='" + std::wstring(buffer) +
        L"' parsed=" + (g_VerboseFileLog ? L"ON" : L"off"));

    // Isolation-test flag for the Dangopedia/Achievements investigation - "0"
    // disables CaptionEnforcerThread entirely. See comment above
    // g_EnableCaptionEnforcer's declaration.
    GetPrivateProfileStringW(L"Initial", L"EnableCaptionEnforcer", L"0", buffer, MAX_PATH, configPath.c_str());
    g_EnableCaptionEnforcer = (buffer[0] == L'1');

    // Fixes the "Thai text too spaced out" issue - default confirmed from
    // thai_pua_mapping.json's own "adv_scale_factor", see the comment above
    // g_FontSpacingScale. Override here only if 0.78 needs further tuning.
    GetPrivateProfileStringW(L"Initial", L"FontSpacingScale", L"0.78", buffer, MAX_PATH, configPath.c_str());
    g_FontSpacingScale = _wtof(buffer);
    if (g_FontSpacingScale <= 0.0) g_FontSpacingScale = 0.78;

    // Previously missing: exit-confirmation dialog button text (see the CBT
    // hook comment above ExitDialogCbtHookProc). Original hardcodes Italian
    // "OK"/"Annulla" - defaults kept here only as a fallback; set your own
    // Thai text via these keys.
    GetPrivateProfileStringW(L"Initial", L"ExitDialogYesText", L"ตกลง", buffer, MAX_PATH, configPath.c_str());
    g_ExitDialogYesText = buffer;
    GetPrivateProfileStringW(L"Initial", L"ExitDialogNoText", L"ยกเลิก", buffer, MAX_PATH, configPath.c_str());
    g_ExitDialogNoText = buffer;

    // Previously missing: "FolderSeenInject" is its own ini key in the original
    // (default empty), independent of FolderRedirect - kept here for config
    // parity even though its exact consumer wasn't conclusively traced in the
    // decompiled binary.
    GetPrivateProfileStringW(L"Initial", L"FolderSeenInject", L"", buffer, MAX_PATH, configPath.c_str());
    g_FolderSeenInject = g_ModPath + L"\\" + std::wstring(buffer);

    // g_DllBaseDir is the redirect-hook match prefix (mirrors DAT_1007cec0):
    // requests whose absolute path starts with the DLL's own directory get
    // re-rooted under g_FolderRedirectPath (see GetRedirectPath()).
    g_DllBaseDir = g_DllDir;
    g_FolderRedirectPath = g_DllDir + L"\\" + g_ModPath + L"\\" + g_FolderRedirect;

    LoadTranslationTable();
    LoadFonts();
    LoadGameExeIni();
    LoadPuaToThaiMap();

    std::wstring dllName = modulePath;
    std::transform(dllName.begin(), dllName.end(), dllName.begin(), ::tolower);

    WCHAR systemDir[MAX_PATH];
    GetSystemDirectoryW(systemDir, MAX_PATH);

    if (dllName.find(L"version.dll") != std::wstring::npos) {
        std::wstring realDllPath = std::wstring(systemDir) + L"\\version.dll";
        g_RealDll = LoadLibraryW(realDllPath.c_str());
        if (g_RealDll) {
            OriginalVerQueryValueA = (VerQueryValueA_t)GetProcAddress(g_RealDll, "VerQueryValueA");
            OriginalVerQueryValueW = (VerQueryValueW_t)GetProcAddress(g_RealDll, "VerQueryValueW");
            OriginalGetFileVersionInfoA = (GetFileVersionInfoA_t)GetProcAddress(g_RealDll, "GetFileVersionInfoA");
            OriginalGetFileVersionInfoW = (GetFileVersionInfoW_t)GetProcAddress(g_RealDll, "GetFileVersionInfoW");
            OriginalGetFileVersionInfoSizeA = (GetFileVersionInfoSizeA_t)GetProcAddress(g_RealDll, "GetFileVersionInfoSizeA");
            OriginalGetFileVersionInfoSizeW = (GetFileVersionInfoSizeW_t)GetProcAddress(g_RealDll, "GetFileVersionInfoSizeW");
            return true;
        }
    } else {
        std::wstring realDllPath = std::wstring(systemDir) + L"\\dsound.dll";
        g_RealDll = LoadLibraryW(realDllPath.c_str());
        if (g_RealDll) {
            OriginalDirectSoundCreate = (DirectSoundCreate_t)GetProcAddress(g_RealDll, "DirectSoundCreate");
            return true;
        }
    }

    return false;
}

void SetupHooks() {
    HMODULE hGdi32 = GetModuleHandleW(L"gdi32.dll");
    HMODULE hUser32 = GetModuleHandleW(L"user32.dll");
    HMODULE hKernel32 = GetModuleHandleW(L"kernel32.dll");
    HMODULE hImm32 = LoadLibraryW(L"imm32.dll"); // not always already mapped, unlike user32/gdi32/kernel32

    // "APIOnly" (PatchConfig.ini [Initial] APIOnly=1) mirrors DAT_1007cee8 in the
    // original: when set, only the low-level file-redirect hooks (CreateFile*/
    // FindFirstFile*, at the bottom of this function) are installed. All UI/text/
    // font translation hooks below are skipped entirely.
    if (!g_ApiOnly) {

    // Standard direct Unicode redirect hooks
    if (hUser32) {
        void* defWindowProcA = (void*)GetProcAddress(hUser32, "DefWindowProcA");
        void* defWindowProcW = (void*)GetProcAddress(hUser32, "DefWindowProcW");
        if (defWindowProcA && defWindowProcW) {
            RealDefWindowProcW = (DefWindowProcW_t)defWindowProcW;
            OriginalDefWindowProcA = (DefWindowProcA_t)InstallInlineHook(defWindowProcA, (void*)DetourDefWindowProcA, 6);
        }

        // 12c. SetWindowLongA detour - was a raw byte-patch straight into
        // SetWindowLongW with zero visibility. Converted to a logging wrapper
        // while investigating the Dangopedia/Achievements click bug: this is
        // THE call that would mark SiglusEngine's own window (or any subclass
        // WndProc it installs) as "Unicode" for the OS's automatic ANSI<->Unicode
        // message thunking. If the engine's native WndProc code actually expects
        // ANSI semantics internally (plausible - see the CaptionEnforcerThread
        // "C"-truncation bug, which points at exactly this kind of mismatch),
        // forcing it through the W path here would explain corrupted WM_COMMAND/
        // WM_NOTIFY delivery for custom-drawn UI elements like the system menu.
        void* setWindowLongA = (void*)GetProcAddress(hUser32, "SetWindowLongA");
        void* setWindowLongW = (void*)GetProcAddress(hUser32, "SetWindowLongW");
        if (setWindowLongA && setWindowLongW) {
            RealSetWindowLongW = (SetWindowLongW_t)setWindowLongW;
            InstallInlineHook(setWindowLongA, (void*)DetourSetWindowLongA, 5);
        }

        void* getWindowLongA = (void*)GetProcAddress(hUser32, "GetWindowLongA");
        void* getWindowLongW = (void*)GetProcAddress(hUser32, "GetWindowLongW");
        if (getWindowLongA && getWindowLongW) {
            g_RealGetWindowLongW = (GetWindowLongW_t)getWindowLongW;
            InstallInlineHook(getWindowLongA, (void*)DetourGetWindowLongA, 5);
        }

        void* getMessageA = (void*)GetProcAddress(hUser32, "GetMessageA");
        void* getMessageW = (void*)GetProcAddress(hUser32, "GetMessageW");
        if (getMessageA && getMessageW) {
            InstallInlineHook(getMessageA, getMessageW, 5);
        }

        void* peekMessageA = (void*)GetProcAddress(hUser32, "PeekMessageA");
        void* peekMessageW = (void*)GetProcAddress(hUser32, "PeekMessageW");
        if (peekMessageA && peekMessageW) {
            InstallInlineHook(peekMessageA, peekMessageW, 5);
        }

        void* dispatchMessageA = (void*)GetProcAddress(hUser32, "DispatchMessageA");
        void* dispatchMessageW = (void*)GetProcAddress(hUser32, "DispatchMessageW");
        if (dispatchMessageA && dispatchMessageW) {
            RealDispatchMessageW = (DispatchMessageW_t)dispatchMessageW;
            InstallInlineHook(dispatchMessageA, (void*)DetourDispatchMessageA, 5);
        }

        // Previously missing vs. the decompiled hook list (FUN_100222b0):
        void* isDialogMessageA = (void*)GetProcAddress(hUser32, "IsDialogMessageA");
        void* isDialogMessageW = (void*)GetProcAddress(hUser32, "IsDialogMessageW");
        if (isDialogMessageA && isDialogMessageW) {
            InstallInlineHook(isDialogMessageA, isDialogMessageW, 5);
        }
    }

    // Previously missing vs. the decompiled hook list: SendIMEMessageExA -> W (imm32.dll)
    if (hImm32) {
        void* sendImeMessageExA = (void*)GetProcAddress(hImm32, "SendIMEMessageExA");
        void* sendImeMessageExW = (void*)GetProcAddress(hImm32, "SendIMEMessageExW");
        if (sendImeMessageExA && sendImeMessageExW) {
            InstallInlineHook(sendImeMessageExA, sendImeMessageExW, 5);
        }
    }

    // Custom Translation & Redirection Detours
    if (hGdi32) {
        void* targetCreateFontA = (void*)GetProcAddress(hGdi32, "CreateFontA");
        if (targetCreateFontA) {
            OriginalCreateFontA = (CreateFontA_t)InstallInlineHook(targetCreateFontA, (void*)DetourCreateFontA, 5);
        }

        void* targetGetGlyphOutlineA = (void*)GetProcAddress(hGdi32, "GetGlyphOutlineA");
        if (targetGetGlyphOutlineA) {
            OriginalGetGlyphOutlineA = (GetGlyphOutlineA_t)InstallInlineHook(targetGetGlyphOutlineA, (void*)DetourGetGlyphOutlineA, 5);
        }

        void* targetGetTextMetricsA = (void*)GetProcAddress(hGdi32, "GetTextMetricsA");
        if (targetGetTextMetricsA) {
            OriginalGetTextMetricsA = (GetTextMetricsA_t)InstallInlineHook(targetGetTextMetricsA, (void*)DetourGetTextMetricsA, 5);
        }
    }

    if (hUser32) {
        void* targetRegisterClassExA = (void*)GetProcAddress(hUser32, "RegisterClassExA");
        if (targetRegisterClassExA) {
            OriginalRegisterClassExA = (RegisterClassExA_t)InstallInlineHook(targetRegisterClassExA, (void*)DetourRegisterClassExA, 5);
        }

        void* targetCreateWindowExA = (void*)GetProcAddress(hUser32, "CreateWindowExA");
        if (targetCreateWindowExA) {
            OriginalCreateWindowExA = (CreateWindowExA_t)InstallInlineHook(targetCreateWindowExA, (void*)DetourCreateWindowExA, 5);
        }

        void* targetCallWindowProcA = (void*)GetProcAddress(hUser32, "CallWindowProcA");
        if (targetCallWindowProcA) {
            OriginalCallWindowProcA = (CallWindowProcA_t)InstallInlineHook(targetCallWindowProcA, (void*)DetourCallWindowProcA, 5);
        }

        void* targetGetDlgItemTextA = (void*)GetProcAddress(hUser32, "GetDlgItemTextA");
        if (targetGetDlgItemTextA) {
            OriginalGetDlgItemTextA = (GetDlgItemTextA_t)InstallInlineHook(targetGetDlgItemTextA, (void*)DetourGetDlgItemTextA, 5);
        }

        void* targetSetWindowTextA = (void*)GetProcAddress(hUser32, "SetWindowTextA");
        if (targetSetWindowTextA) {
            OriginalSetWindowTextA = (SetWindowTextA_t)InstallInlineHook(targetSetWindowTextA, (void*)DetourSetWindowTextA, 5);
        }

        void* targetSetDlgItemTextA = (void*)GetProcAddress(hUser32, "SetDlgItemTextA");
        if (targetSetDlgItemTextA) {
            OriginalSetDlgItemTextA = (SetDlgItemTextA_t)InstallInlineHook(targetSetDlgItemTextA, (void*)DetourSetDlgItemTextA, 5);
        }

        void* targetMessageBoxA = (void*)GetProcAddress(hUser32, "MessageBoxA");
        if (targetMessageBoxA) {
            OriginalMessageBoxA = (MessageBoxA_t)InstallInlineHook(targetMessageBoxA, (void*)DetourMessageBoxA, 5);
        }

        void* targetMessageBoxW = (void*)GetProcAddress(hUser32, "MessageBoxW");
        if (targetMessageBoxW) {
            OriginalMessageBoxW = (MessageBoxW_t)InstallInlineHook(targetMessageBoxW, (void*)DetourMessageBoxW, 5);
        }

        void* targetDialogBoxParamA = (void*)GetProcAddress(hUser32, "DialogBoxParamA");
        if (targetDialogBoxParamA) {
            OriginalDialogBoxParamA = (DialogBoxParamA_t)InstallInlineHook(targetDialogBoxParamA, (void*)DetourDialogBoxParamA, 5);
        }

        void* targetCreateDialogParamA = (void*)GetProcAddress(hUser32, "CreateDialogParamA");
        if (targetCreateDialogParamA) {
            OriginalCreateDialogParamA = (CreateDialogParamA_t)InstallInlineHook(targetCreateDialogParamA, (void*)DetourCreateDialogParamA, 5);
        }
    }

    } // !g_ApiOnly

    // File-redirect hooks: these install unconditionally, even when APIOnly=1,
    // since APIOnly only disables the UI/font/text translation layer above.
    if (hKernel32) {
        void* targetCreateFileA = (void*)GetProcAddress(hKernel32, "CreateFileA");
        if (targetCreateFileA) {
            OriginalCreateFileA = (CreateFileA_t)InstallInlineHook(targetCreateFileA, (void*)DetourCreateFileA, 6);
        }

        void* targetCreateFileW = (void*)GetProcAddress(hKernel32, "CreateFileW");
        if (targetCreateFileW) {
            OriginalCreateFileW = (CreateFileW_t)InstallInlineHook(targetCreateFileW, (void*)DetourCreateFileW, 6);
        }

        void* targetFindFirstFileA = (void*)GetProcAddress(hKernel32, "FindFirstFileA");
        if (targetFindFirstFileA) {
            OriginalFindFirstFileA = (FindFirstFileA_t)InstallInlineHook(targetFindFirstFileA, (void*)DetourFindFirstFileA, 6);
        }
    }
}

// --- Font selection persistence (previously missing) ---
// The original DLL contains a "Select Font" flow (WritePrivateProfileStringW(L"Font", ...)
// against PatchConfig.ini, gated by a validation call) that isn't reachable from a
// dialog UI in this port - no dialog resource/proc for it was recovered from the
// decompiled binary. This helper reproduces the persistence half so a future
// font-picker UI has something to call; it is NOT wired to any dialog yet.
bool SaveFontSelection(const std::wstring& fontName) {
    if (fontName.empty()) return false;
    std::wstring configPath = g_DllDir + L"\\PatchConfig.ini";
    if (!WritePrivateProfileStringW(L"Initial", L"Font", fontName.c_str(), configPath.c_str())) {
        return false;
    }
    g_FontName = fontName;
    return true;
}

// --- Background watchdog thread (previously missing vs. FUN_10018770) ---
// The original spins up a low-priority polling thread during init that sleeps
// 10ms at a time waiting on an internal ready-flag before proceeding, apparently
// to give the inline-hook patches time to settle before anything downstream
// depends on them. The exact consumer of that flag inside the 100k+ line
// decompiled binary wasn't conclusively traced, so this is a best-effort,
// self-contained reconstruction: it just confirms all hook trampolines were
// captured and flips g_HooksReady, rather than gating unknown external state.
volatile bool g_HooksReady = false;

// FIX (2026-07-16): replaces the three removed per-call caption-forcing spots
// (CreateWindowExA, SetWindowTextA, DefWindowProcA - see their comments for
// the full investigation). Waits for g_MainWindowHwnd to exist, sets the
// caption exactly ONCE, then exits. Deliberately does NOT re-assert
// afterward, unlike CaptionEnforcerThread - the engine legitimately keeps
// mutating this same window's title as an internal state/navigation
// mechanism (confirmed via debug log - "... Main menu" appended on entering
// the main menu), and fighting that repeatedly is what broke Dangopedia/
// Achievements in the first place.
DWORD WINAPI SetInitialCaptionThread(LPVOID) {
    if (g_WindowCaptionOverride.empty()) return 0;
    for (int attempt = 0; attempt < 100 && g_MainWindowHwnd == nullptr; attempt++) {
        Sleep(50);
    }
    if (g_MainWindowHwnd != nullptr) {
        SetWindowTextW(g_MainWindowHwnd, g_WindowCaptionOverride.c_str());
        if (g_VerboseFileLog) {
            Log(L"SetInitialCaptionThread: applied caption once to hwnd=0x" +
                std::to_wstring((uintptr_t)g_MainWindowHwnd));
        }
    }
    return 0;
}

DWORD WINAPI HookWatchdogThread(LPVOID) {
    for (;;) {
        bool ready = (OriginalCreateFileA != nullptr) && (OriginalFindFirstFileA != nullptr) &&
                     (g_ApiOnly || OriginalCreateFontA != nullptr);
        if (ready) {
            g_HooksReady = true;
            break;
        }
        Sleep(10);
    }
    return 0;
}

// --- DllMain Entry Point ---
BOOL APIENTRY DllMain(HMODULE hModule, DWORD ul_reason_for_call, LPVOID lpReserved) {
    switch (ul_reason_for_call) {
    case DLL_PROCESS_ATTACH:
        DisableThreadLibraryCalls(hModule);
        if (LoadProxyDLL(hModule)) {
            SetupHooks();
            CreateThread(nullptr, 0, HookWatchdogThread, nullptr, 0, nullptr);
            CreateThread(nullptr, 0, SetInitialCaptionThread, nullptr, 0, nullptr);
            if (g_EnableCaptionEnforcer) {
                CreateThread(nullptr, 0, CaptionEnforcerThread, nullptr, 0, nullptr);
            }
        } else {
            MessageBoxW(nullptr, L"Failed to load the system proxy DLL!", L"Error", MB_ICONERROR);
            return FALSE;
        }
        break;
    case DLL_PROCESS_DETACH:
        if (g_RealDll) {
            FreeLibrary(g_RealDll);
        }
        break;
    }
    return TRUE;
}

// --- Proxy Exports ---
extern "C" BOOL WINAPI ProxyVerQueryValueA(LPCVOID pBlock, LPCSTR lpSubBlock, LPVOID* lplpBuffer, PUINT puLen) {
    if (!OriginalVerQueryValueA) return FALSE;
    return OriginalVerQueryValueA(pBlock, lpSubBlock, lplpBuffer, puLen);
}

extern "C" BOOL WINAPI ProxyVerQueryValueW(LPCVOID pBlock, LPCWSTR lpSubBlock, LPVOID* lplpBuffer, PUINT puLen) {
    if (!OriginalVerQueryValueW) return FALSE;
    return OriginalVerQueryValueW(pBlock, lpSubBlock, lplpBuffer, puLen);
}

extern "C" BOOL WINAPI ProxyGetFileVersionInfoA(LPCSTR lptstrFilename, DWORD dwHandle, DWORD dwLen, LPVOID lpData) {
    if (!OriginalGetFileVersionInfoA) return FALSE;
    return OriginalGetFileVersionInfoA(lptstrFilename, dwHandle, dwLen, lpData);
}

extern "C" BOOL WINAPI ProxyGetFileVersionInfoW(LPCWSTR lptstrFilename, DWORD dwHandle, DWORD dwLen, LPVOID lpData) {
    if (!OriginalGetFileVersionInfoW) return FALSE;
    return OriginalGetFileVersionInfoW(lptstrFilename, dwHandle, dwLen, lpData);
}

extern "C" DWORD WINAPI ProxyGetFileVersionInfoSizeA(LPCSTR lptstrFilename, LPDWORD lpdwHandle) {
    if (!OriginalGetFileVersionInfoSizeA) return 0;
    return OriginalGetFileVersionInfoSizeA(lptstrFilename, lpdwHandle);
}

extern "C" DWORD WINAPI ProxyGetFileVersionInfoSizeW(LPCWSTR lptstrFilename, LPDWORD lpdwHandle) {
    if (!OriginalGetFileVersionInfoSizeW) return 0;
    return OriginalGetFileVersionInfoSizeW(lptstrFilename, lpdwHandle);
}

extern "C" HRESULT WINAPI ProxyDirectSoundCreate(LPCGUID pcGuidDevice, LPVOID* ppDS, LPUNKNOWN pUnkOuter) {
    if (!OriginalDirectSoundCreate) return 0x88780078; // DSERR_NODRIVER
    return OriginalDirectSoundCreate(pcGuidDevice, ppDS, pUnkOuter);
}