// Package thaiplaceholder implements "placeholder byte-patching": the
// same technique the v2.8 Python pipeline (clannad_thai_compiler.py)
// used to get Thai dialogue through the RealLive compiler safely.
//
// Why this exists
// ----------------
// The Go compiler (rlc) can already encode Thai text directly at
// compile time (texttransforms.EncThai / segmentThai / encodeThai).
// That path works, but it means every Thai line is run through
// brand-new lexer/encoder code that has to reproduce, byte-for-byte,
// all the quote/tag/opcode-wrapping behaviour of the original compiler
// -- and we've already found one real bug in it (a regex transcription
// slip that silently mis-segmented every "...ำ" syllable). New code
// means new bugs, and text-layout bugs are exactly the kind that don't
// show up as a compile error -- they show up as wrong spacing or wrong
// glyphs three screens into the game.
//
// Placeholder byte-patching sidesteps all of that by never asking the
// compiler to understand Thai at all:
//
//  1. Every maximal run of Thai-script characters in the .org source is
//     replaced with a same-final-byte-length placeholder built from
//     rare CP932 kanji. Everything else in the file -- RealLive syntax,
//     quotes, \n / \{...} tags, ASCII -- is left completely untouched.
//  2. The doctored source is compiled by the existing, battle-tested
//     rlc pipeline exactly as if it were ordinary Japanese text -- no
//     EncThai, no Thai-aware lexing anywhere in the compiler.
//  3. After compilation, each placeholder's bytes are swapped for the
//     real Gaiji (PUA) bytes it stands for, directly in the compiled
//     scene file. Because every placeholder is byte-length-identical to
//     what it's replaced with, no other offset in the file moves.
//
// Two safety fixes over the Python version
// -----------------------------------------
//  1. Python padded odd byte lengths with a literal ASCII "~" mixed
//     into an otherwise all-kanji placeholder. Some lexers treat "~"
//     specially; mixing single- and double-byte runs in one placeholder
//     is exactly the kind of thing that can make a compiler emit a
//     different byte count than it was fed. That mismatch is the
//     leading suspect for the "tofu" glyphs the Python tool sometimes
//     produced. This package pads odd lengths with a single-byte
//     half-width katakana byte instead (still CP932, never treated as
//     syntax by the RealLive lexer, and it never mixes with the kanji
//     filler mid-run the way "~" did).
//  2. Python logged a warning and continued when a placeholder couldn't
//     be found in the compiled output, or a character couldn't be
//     encoded -- silently shipping a half-patched file. Every failure
//     path in this package returns an error instead and aborts before
//     anything is written.
package thaiplaceholder

import (
	"bytes"
	"fmt"
	"regexp"
	"strings"

	"github.com/yoremi/rldev-go/pkg/encoding"
	"github.com/yoremi/rldev-go/pkg/text"
	"github.com/yoremi/rldev-go/pkg/texttransforms"
)

// thaiRun matches a maximal run of Thai-block codepoints (U+0E00-U+0E7F).
// Only these runs are ever substituted.
var thaiRun = regexp.MustCompile(`[\x{0E00}-\x{0E7F}]+`)

// HasThai reports whether s contains any Thai-block character at all.
// Callers can use this to skip the whole placeholder path for files
// that don't need it.
func HasThai(s string) bool {
	return thaiRun.MatchString(s)
}

// Placeholder is one substitution made in the .org source: Text is the
// placeholder string spliced into the UTF-8 source in place of a Thai
// run, and GaijiBytes is what must be swapped back in, byte-for-byte,
// after compilation.
type Placeholder struct {
	// Text is the placeholder as it appears in the doctored .org
	// source (UTF-8 Go string, decoded from the CP932 bytes below).
	Text string
	// GaijiBytes is the real PUA/Gaiji encoding of the Thai run this
	// placeholder stands for -- what gets written back into the
	// compiled binary in place of Text's CP932 encoding.
	GaijiBytes []byte
	// Original is the Thai source text this placeholder replaced,
	// kept only for diagnostics.
	Original string
	// Line is the 1-based line number of Original in the source that
	// was passed to PatchOrgSource, kept only for diagnostics.
	Line int
}

// Rare CP932 Level-2 kanji, lead bytes 0x99-0x9F (7 leads x 188 trails =
// 1316 unique two-byte identifiers), matching the range the v2.8 Python
// tool used. One identifier is spent per Thai run in the file, so this
// comfortably covers even a very long scene.
const (
	identifierLeadBase = 0x99
	identifierLeads     = 7
	identifierTrailsPer = 188

	// Filler kanji repeated to pad a placeholder out to the required
	// even byte count.
	fillerLead  = 0x9A
	fillerTrail = 0xFC

	// oddPadByte pads a single leftover byte when the target length is
	// odd. Half-width katakana (single-byte CP932, 0xA1-0xDF) rather
	// than an ASCII character -- see the package doc comment for why.
	oddPadByte = 0xA1
)

// maxPlaceholders is the number of unique identifier kanji available;
// PatchOrgSource errors out rather than reusing (and colliding) an
// identifier once this is exceeded.
const maxPlaceholders = identifierLeads * identifierTrailsPer

func identifierKanjiBytes(counter int) ([2]byte, error) {
	if counter < 0 || counter >= maxPlaceholders {
		return [2]byte{}, fmt.Errorf(
			"thaiplaceholder: %d Thai runs in one file exceeds the %d-placeholder limit; split the scene or widen the identifier range",
			counter+1, maxPlaceholders)
	}
	leadIdx := counter / identifierTrailsPer
	trailIdx := counter % identifierTrailsPer
	lead := byte(identifierLeadBase + leadIdx)
	var trail byte
	if trailIdx < 63 {
		trail = byte(0x40 + trailIdx)
	} else {
		trail = byte(0x80 + (trailIdx - 63))
	}
	return [2]byte{lead, trail}, nil
}

// makePlaceholderBytes returns the raw CP932 bytes for a placeholder
// that is exactly byteLen bytes long: one unique two-byte identifier
// kanji, then as many filler kanji pairs as needed, then (only if
// byteLen is odd) a single half-width-katakana pad byte.
func makePlaceholderBytes(counter, byteLen int) ([]byte, error) {
	if byteLen < 2 {
		return nil, fmt.Errorf("thaiplaceholder: Thai run encoded to only %d byte(s); a Gaiji run should always be >= 2", byteLen)
	}
	ident, err := identifierKanjiBytes(counter)
	if err != nil {
		return nil, err
	}
	buf := make([]byte, 0, byteLen)
	buf = append(buf, ident[0], ident[1])
	remaining := byteLen - 2
	odd := remaining%2 != 0
	fillerPairs := remaining / 2
	for i := 0; i < fillerPairs; i++ {
		buf = append(buf, fillerLead, fillerTrail)
	}
	if odd {
		buf = append(buf, oddPadByte)
	}
	if len(buf) != byteLen {
		// Should be unreachable, but a length mismatch here is exactly
		// the class of bug this whole package exists to catch, so
		// treat it as a hard error rather than trusting the arithmetic
		// above blindly.
		return nil, fmt.Errorf("thaiplaceholder: internal error, built %d-byte placeholder but wanted %d bytes", len(buf), byteLen)
	}
	return buf, nil
}

// PrepareForCompile is the single entry point callers outside this
// package should use. It loads the Thai PUA mapping from mappingPath,
// switches texttransforms to Thai mode, and runs PatchOrgSource -- all
// the state-setup PatchOrgSource itself assumes has already happened.
//
// This is the only function in this package that touches the
// texttransforms package's global mode/mapping state, so callers (e.g.
// the GUI app) never need to import texttransforms themselves just to
// use placeholder byte-patching.
func PrepareForCompile(orgSource, mappingPath string) (patched string, placeholders []Placeholder, err error) {
	if err := texttransforms.LoadThaiPUAMappingFrom(mappingPath); err != nil {
		return "", nil, fmt.Errorf("loading Thai PUA mapping: %w", err)
	}
	texttransforms.SetMode(texttransforms.EncThai)
	return PatchOrgSource(orgSource)
}

// PatchOrgSource scans orgSource for Thai-script runs, encodes each one
// through the existing texttransforms.ToBytecode path (so this always
// matches whatever the normal EncThai path would have produced --
// including full PUA-coverage checking, since ToBytecode already
// returns a hard error for any grapheme cluster with no mapping), and
// returns a copy of orgSource with each run replaced by a
// same-byte-length placeholder.
//
// texttransforms.SetMode(texttransforms.EncThai) must have already been
// called, and a mapping must already be loaded (LoadThaiPUAMappingFrom),
// before calling this -- PatchOrgSource does not do either itself, so
// that callers control exactly which mapping file is used instead of
// relying on TryLoadThaiPUAMapping's guesswork search path.
//
// On success, every Thai run in orgSource has a corresponding
// Placeholder; nothing else in orgSource is modified. On error, no
// partial substitution is returned -- the caller should not compile
// anything.
func PatchOrgSource(orgSource string) (patched string, placeholders []Placeholder, err error) {
	if !texttransforms.ThaiPUALoaded() {
		return "", nil, fmt.Errorf("thaiplaceholder: no Thai PUA mapping loaded (call texttransforms.LoadThaiPUAMappingFrom first)")
	}

	matches := thaiRun.FindAllStringIndex(orgSource, -1)
	if len(matches) == 0 {
		return orgSource, nil, nil
	}

	var out strings.Builder
	out.Grow(len(orgSource))
	placeholders = make([]Placeholder, 0, len(matches))

	prevEnd := 0
	for i, m := range matches {
		start, end := m[0], m[1]
		out.WriteString(orgSource[prevEnd:start])

		original := orgSource[start:end]
		line := 1 + strings.Count(orgSource[:start], "\n")

		gaijiBytes, encErr := texttransforms.ToBytecode(text.OfUTF8(original))
		if encErr != nil {
			return "", nil, fmt.Errorf("thaiplaceholder: line %d: %q: %w", line, original, encErr)
		}

		phBytes, phErr := makePlaceholderBytes(i, len(gaijiBytes))
		if phErr != nil {
			return "", nil, fmt.Errorf("thaiplaceholder: line %d: %q: %w", line, original, phErr)
		}
		phText, decErr := encoding.SJSToUTF8(phBytes)
		if decErr != nil {
			return "", nil, fmt.Errorf("thaiplaceholder: line %d: %q: internal error decoding generated placeholder: %w", line, original, decErr)
		}

		// Belt-and-suspenders: confirm the placeholder really does
		// round-trip to the exact byte length we asked for once
		// re-encoded the same way the compiler will encode it. If this
		// ever fails it means CP932 encode/decode isn't a clean
		// round-trip for our chosen kanji range, which would silently
		// break the whole technique -- so it must be a hard error, not
		// a warning.
		reEncoded, reErr := encoding.UTF8ToSJS(phText)
		if reErr != nil || len(reEncoded) != len(gaijiBytes) {
			return "", nil, fmt.Errorf(
				"thaiplaceholder: line %d: %q: placeholder round-trip mismatch (wanted %d bytes, got %d, err=%v) -- refusing to compile",
				line, original, len(gaijiBytes), len(reEncoded), reErr)
		}

		out.WriteString(phText)
		placeholders = append(placeholders, Placeholder{
			Text:       phText,
			GaijiBytes: gaijiBytes,
			Original:   original,
			Line:       line,
		})
		prevEnd = end
	}
	out.WriteString(orgSource[prevEnd:])

	return out.String(), placeholders, nil
}

// PatchCompiledBytes swaps every placeholder's CP932 encoding for its
// real Gaiji bytes in compiled, and returns the patched copy. compiled
// is not modified in place.
//
// Every placeholder must be found exactly once. Zero occurrences is an
// error (the compiler transformed or dropped the placeholder somewhere,
// e.g. via string deduplication or an escaping pass -- exactly the
// failure mode the Python tool only warned about) and more than one
// occurrence is also an error (the identifier collided with something
// else in the file, which should be impossible given the rare kanji
// range chosen, but is treated as a hard error rather than silently
// patching the wrong occurrence).
func PatchCompiledBytes(compiled []byte, placeholders []Placeholder) ([]byte, error) {
	out := append([]byte(nil), compiled...)

	for _, ph := range placeholders {
		phBytes, err := encoding.UTF8ToSJS(ph.Text)
		if err != nil {
			return nil, fmt.Errorf("thaiplaceholder: line %d: re-encoding placeholder for %q: %w", ph.Line, ph.Original, err)
		}

		first := bytes.Index(out, phBytes)
		if first < 0 {
			return nil, fmt.Errorf(
				"thaiplaceholder: line %d: placeholder for %q not found in compiled output -- "+
					"the compiler changed it during compilation, this Thai run was NOT patched in, "+
					"refusing to write a half-patched file",
				ph.Line, ph.Original)
		}
		if bytes.Index(out[first+len(phBytes):], phBytes) >= 0 {
			return nil, fmt.Errorf(
				"thaiplaceholder: line %d: placeholder for %q appears more than once in compiled output -- "+
					"refusing to guess which occurrence is the real one",
				ph.Line, ph.Original)
		}

		if len(phBytes) != len(ph.GaijiBytes) {
			// Guaranteed equal by construction in PatchOrgSource, but
			// checked again here because this function silently
			// corrupts file offsets if it's ever wrong.
			return nil, fmt.Errorf(
				"thaiplaceholder: line %d: placeholder/Gaiji length mismatch (%d vs %d bytes) -- refusing to patch",
				ph.Line, len(phBytes), len(ph.GaijiBytes))
		}

		copy(out[first:first+len(phBytes)], ph.GaijiBytes)
	}

	return out, nil
}
