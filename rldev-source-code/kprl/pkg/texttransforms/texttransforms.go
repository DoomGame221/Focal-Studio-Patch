// Package texttransforms converts Unicode text to RealLive bytecode encoding.
//
// Transposed from OCaml's common/textTransforms.ml (538 lines, ~250 active).
//
// RealLive internally uses Shift-JIS (CP932) as its bytecode encoding.
// For non-Japanese games, text must be mapped into the CP932 codespace
// using one of three transformations:
//
//   - None:    standard Shift-JIS (Japanese games)
//   - Chinese: GBK (CP936) → remapped into CP932 codespace
//   - Western: CP1252 (Latin-1) → packed into CP932 single/double byte
//   - Korean:  CP949 (KS X 1001) → remapped into CP932 codespace
//
// The encode functions take Unicode codepoints and produce byte strings
// that fit within CP932's byte ranges, using custom remapping tables
// so RealLive's renderer can display the characters correctly with
// patched font files.
//
// Main entry points:
//   - SetEncoding(name) — configure the active transformation
//   - ToBytecode(text)  — convert Unicode text to RealLive bytecode
//   - ReadBytecode(data) — convert bytecode back to Unicode text
package texttransforms

import (
	"encoding/json"
	"fmt"
	"os"
	"regexp"
	"strings"
	"sync"

	"github.com/yoremi/rldev-go/pkg/encoding"
	"github.com/yoremi/rldev-go/pkg/text"
)

// ============================================================
// Output encoding mode
// ============================================================

// EncMode identifies the active output transformation.
type EncMode int

const (
	EncNone    EncMode = iota // Standard Shift-JIS (Japanese)
	EncChinese                // GBK → CP932 codespace
	EncWestern                // CP1252 → CP932 codespace
	EncKorean                 // CP949 → CP932 codespace
	EncThai                   // CP874 (Thai) directly
)

// ForceEncode controls whether unmappable characters are replaced with
// space (true) or cause an error (false).
var ForceEncode bool

// outenc is the current active encoding mode.
var outenc = EncNone
var outencMu sync.Mutex

// SetMode sets the active output encoding mode.
func SetMode(mode EncMode) {
	outencMu.Lock()
	outenc = mode
	outencMu.Unlock()
}

// GetMode returns the active output encoding mode.
func GetMode() EncMode {
	outencMu.Lock()
	defer outencMu.Unlock()
	return outenc
}

// Describe returns a human-readable description of the current transformation.
func Describe() string {
	switch outenc {
	case EncNone:
		return "no output transformation"
	case EncChinese:
		return "the `Chinese' transformation of GB2312"
	case EncWestern:
		return "the `Western' transformation of CP1252"
	case EncKorean:
		return "the `Korean' transformation of KS X 1001"
	case EncThai:
		return "the direct Thai encoding (CP874)"
	}
	return "unknown"
}

// ============================================================
// Encoding name parsing (from textTransforms.ml enc_of_string)
// ============================================================

// ParseMode converts an encoding name string to an EncMode.
func ParseMode(name string) (EncMode, error) {
	switch strings.ToUpper(name) {
	case "", "NONE", "JAPANESE", "JP", "CP932", "SHIFT_JIS", "SJIS", "SHIFT-JIS", "SHIFTJIS":
		return EncNone, nil
	case "CHINESE", "ZH", "CN", "CP936", "GB2312", "GBK":
		return EncChinese, nil
	case "WESTERN", "ENGLISH", "EN", "CP1252":
		return EncWestern, nil
	case "KOREAN", "KO", "KR", "CP949", "KSC", "KSC5601", "KSX1001", "HANGUL":
		return EncKorean, nil
	case "THAI", "TH", "CP874", "WINDOWS-874", "WINDOWS874", "ISO-8859-11", "ISO8859-11":
		return EncThai, nil
	}
	return EncNone, fmt.Errorf("unknown output transformation '%s'", name)
}

// SetEncoding configures the output encoding from a name string.
func SetEncoding(name string) error {
	mode, err := ParseMode(name)
	if err != nil {
		return err
	}
	SetMode(mode)
	return nil
}

// ============================================================
// Bad character tracking
// ============================================================

// ============================================================
// Bad-character tracking
//
// Every rune that cannot be represented in the active output
// encoding is recorded here. The compiler driver reads the list
// after each ToBytecode() call and emits one diag.Warning per
// distinct rune with the proper source Loc. This is the Go
// counterpart of OCaml function.ml `cannot represent U+%04x in
// RealLive bytecode` — the original Go port silently substituted
// spaces, producing a SEEN.TXT that compiled but missed every
// out-of-charset character.
// ============================================================

var (
	badMu      sync.Mutex
	badSet     = map[rune]bool{} // dedupe across the same compile unit
	badOrder   []rune            // insertion-ordered list returned by BadRunes
	complained bool
)

// noteBadRune records r as unmappable. Safe to call from any
// encode* path. Deduplicates so a long string of the same offender
// produces a single warning at the caller.
func noteBadRune(r rune) {
	badMu.Lock()
	defer badMu.Unlock()
	if badSet[r] {
		return
	}
	badSet[r] = true
	badOrder = append(badOrder, r)
}

// Complain is kept for backward compatibility with callers that
// expected a textual message. New code should rely on BadRunes()
// + diag.Warning instead.
func Complain(ch rune, kind string) string {
	noteBadRune(ch)
	badMu.Lock()
	first := !complained
	complained = true
	badMu.Unlock()
	if !first {
		return fmt.Sprintf("%s: U+%04X", kind, ch)
	}
	return fmt.Sprintf("cannot represent U+%04X in RealLive bytecode [%s] with %s",
		ch, kind, Describe())
}

// BadRunes returns the distinct unmappable runes recorded since
// the last ResetBadChars(), in the order they were first seen.
// The compiler driver iterates this slice to emit one diagnostic
// per offender at the call site's source position.
func BadRunes() []rune {
	badMu.Lock()
	defer badMu.Unlock()
	out := make([]rune, len(badOrder))
	copy(out, badOrder)
	return out
}

// BadCharCount returns the number of distinct bad characters
// encountered since the last ResetBadChars().
func BadCharCount() int {
	badMu.Lock()
	defer badMu.Unlock()
	return len(badOrder)
}

// ResetBadChars clears the bad-character tracking state. Call
// once per ToBytecode() invocation in the compiler driver so
// each diagnostic is attributed to the right source range.
func ResetBadChars() {
	badMu.Lock()
	defer badMu.Unlock()
	badSet = map[rune]bool{}
	badOrder = nil
	complained = false
}

// ============================================================
// Main entry points
// ============================================================

// ToBytecode converts Unicode text to RealLive bytecode bytes.
// Uses the currently active encoding transformation.
//
// This is the primary entry point for text compilation — called by
// textout and rlbabel compilation when emitting text strings.
func ToBytecode(t text.Text) ([]byte, error) {
	mode := GetMode()
	switch mode {
	case EncNone:
		return toSJSBytecode(t)
	case EncChinese:
		return encodeChinese(t)
	case EncWestern:
		return encodeWestern(t)
	case EncKorean:
		return encodeKorean(t)
	case EncThai:
		return encodeThai(t)
	}
	return nil, fmt.Errorf("unknown encoding mode %d", mode)
}

// ReadBytecode converts RealLive bytecode bytes back to Unicode text.
// Uses the currently active encoding transformation.
func ReadBytecode(data []byte) (text.Text, error) {
	mode := GetMode()
	switch mode {
	case EncNone:
		return text.OfSJS(data), nil
	case EncChinese:
		return decodeChinese(data)
	case EncWestern:
		return decodeWestern(data)
	case EncKorean:
		return decodeKorean(data)
	case EncThai:
		return decodeThai(data)
	}
	return nil, fmt.Errorf("unknown encoding mode %d", mode)
}

// ============================================================
// Standard SJIS encoding (from textTransforms.ml to_sjs_bytecode)
// ============================================================

// toSJSBytecode converts Unicode text to Shift-JIS bytecode.
// Uses the encoding package for the conversion; raises BadChar
// for unmappable codepoints unless ForceEncode is set.
func toSJSBytecode(t text.Text) ([]byte, error) {
	utf8 := text.ToUTF8(t)
	b, err := encoding.UTF8ToSJS(utf8)
	if err != nil {
		// Batch encode failed. Walk rune-by-rune to (a) attribute
		// the failure to specific code points so the caller can
		// emit one diag.Warning per offender, and (b) honour
		// ForceEncode by substituting spaces. Without this scan
		// the first port returned an opaque error that hid the
		// actual problematic character from the translator.
		var result []byte
		for _, r := range t {
			if r <= 0x7f {
				result = append(result, byte(r))
				continue
			}
			s := string([]rune{r})
			sb, e := encoding.UTF8ToSJS(s)
			if e != nil {
				noteBadRune(r)
				if ForceEncode {
					result = append(result, ' ')
					continue
				}
				// Best-effort even without ForceEncode: we keep
				// going so that BadRunes() captures EVERY
				// offending rune in one pass, not just the first.
				result = append(result, ' ')
				continue
			}
			result = append(result, sb...)
		}
		if ForceEncode {
			return result, nil
		}
		// Caller will see the error AND the populated BadRunes().
		return result, err
	}
	return b, nil
}

// ============================================================
// Western (CP1252) encoding (from textTransforms.ml encode_cp1252)
// ============================================================

// cp1252ToUnicode maps CP1252 special bytes (0x80-0x9F) to Unicode.
var cp1252ToUnicode = map[byte]rune{
	0x80: 0x20AC, 0x82: 0x201A, 0x83: 0x0192, 0x84: 0x201E,
	0x85: 0x2026, 0x86: 0x2020, 0x87: 0x2021, 0x88: 0x02C6,
	0x89: 0x2030, 0x8A: 0x0160, 0x8B: 0x2039, 0x8C: 0x0152,
	0x8E: 0x017D, 0x91: 0x2018, 0x92: 0x2019, 0x93: 0x201C,
	0x94: 0x201D, 0x95: 0x2022, 0x96: 0x2013, 0x97: 0x2014,
	0x98: 0x02DC, 0x99: 0x2122, 0x9A: 0x0161, 0x9B: 0x203A,
	0x9C: 0x0153, 0x9E: 0x017E, 0x9F: 0x0178,
}

// unicodeToCP1252 is the reverse mapping.
var unicodeToCP1252 map[rune]byte

func init() {
	unicodeToCP1252 = make(map[rune]byte, len(cp1252ToUnicode))
	for b, r := range cp1252ToUnicode {
		unicodeToCP1252[r] = b
	}
	unicodeToCP1252[0xFF5E] = 0x7E // fullwidth tilde → ~
}

// encodeWestern encodes Unicode text using the CP1252 transformation.
// Characters are packed into the CP932 codespace as follows:
//   - 0x00-0x7F: single byte (direct)
//   - 0x80-0xBF: double byte 0x89 + char
//   - 0xC0-0xFE: single byte (char - 0x1F)
//   - 0xFF:       double byte 0x89 0xC0
func encodeWesternRune(ch rune) ([]byte, error) {
	var b []byte
	if ch >= 0x1FF00 && ch < 0x20000 {
		remapped := ch - 0x10000
		sjsBytes, err := encoding.UTF8ToSJS(string([]rune{rune(remapped)}))
		if err == nil {
			return sjsBytes, nil
		}
	}

	wc := ch
	if mapped, ok := unicodeToCP1252[ch]; ok {
		wc = rune(mapped)
	}

	if wc < 0 || wc > 0xFF {
		sjsBytes, err := encoding.UTF8ToSJS(string([]rune{ch}))
		if err == nil && len(sjsBytes) > 0 && sjsBytes[0] != 0x89 {
			return sjsBytes, nil
		}
		noteBadRune(ch)
		if ForceEncode {
			wc = 0x20
		} else {
			return nil, fmt.Errorf("cannot encode U+%04X in CP1252 Western mode", ch)
		}
	}

	c := byte(wc)
	switch {
	case c <= 0x7F:
		b = append(b, c)
	case c >= 0x80 && c <= 0xBF:
		b = append(b, 0x89, c)
	case c >= 0xC0 && c <= 0xFE:
		b = append(b, c-0x1F)
	case c == 0xFF:
		b = append(b, 0x89, 0xC0)
	}
	return b, nil
}

func encodeWestern(t text.Text) ([]byte, error) {
	TryLoadThaiPUAMapping()

	var b []byte
	if thaiPUALoaded {
		chunks := segmentThai(string(t))
		for _, chunk := range chunks {
			if pua, ok := clusterToPUA[chunk]; ok {
				gBytes := puaToGaijiBytes(pua)
				if gBytes != nil {
					b = append(b, gBytes...)
					continue
				}
			}
			for _, r := range chunk {
				eb, err := encodeWesternRune(r)
				if err != nil {
					return nil, err
				}
				b = append(b, eb...)
			}
		}
		return b, nil
	}

	for _, ch := range t {
		eb, err := encodeWesternRune(ch)
		if err != nil {
			return nil, err
		}
		b = append(b, eb...)
	}
	return b, nil
}

// decodeWestern decodes CP1252-in-CP932 bytecode back to Unicode text.
func decodeWestern(data []byte) (text.Text, error) {
	TryLoadThaiPUAMapping()
	buf := text.NewBuf(len(data))
	i := 0
	for i < len(data) {
		c := data[i]
		switch {
		case thaiPUALoaded && c >= 0xF0 && c <= 0xFC:
			if i+1 >= len(data) {
				buf.AddRune(0xFFFD)
				i++
				continue
			}
			trail := data[i+1]
			pua := gaijiBytesToPUA(c, trail)
			if pua != 0 {
				if cl, ok := puaToCluster[pua]; ok {
					for _, r := range cl {
						buf.AddRune(r)
					}
				} else {
					buf.AddRune(pua)
				}
				i += 2
			} else {
				if (trail >= 0x40 && trail <= 0x7E) || (trail >= 0x80 && trail <= 0xFC) {
					sjsData := data[i : i+2]
					t := text.OfSJS(sjsData)
					buf.AddText(t)
					i += 2
				} else {
					buf.AddRune(0xFFFD)
					i++
				}
			}
		case c <= 0x7F:
			buf.AddRune(rune(c))
			i++
		case c != 0x89 && isShiftJISLeadByte(c):
			if i+1 >= len(data) {
				return nil, fmt.Errorf("decode_cp1252: truncated SJIS at %d", i)
			}
			if !isShiftJISTrailByte(data[i+1]) {
				return nil, fmt.Errorf("decode_cp1252: invalid SJIS trail 0x%02X at %d", data[i+1], i+1)
			}
			sjsData := data[i : i+2]
			t := text.OfSJS(sjsData)
			buf.AddText(t)
			i += 2
		case c == 0x89:
			i++
			if i >= len(data) {
				return nil, fmt.Errorf("decode_cp1252: truncated at %d", i)
			}
			ec := data[i]
			if ec == 0xC0 {
				buf.AddRune(0xFF)
			} else if r, ok := cp1252ToUnicode[ec]; ok {
				buf.AddRune(r)
			} else {
				buf.AddRune(rune(ec))
			}
			i++
		case c >= 0xA1 && c <= 0xDF:
			buf.AddRune(rune(c) + 0x1F)
			i++
		default:
			return nil, fmt.Errorf("decode_cp1252: unexpected byte 0x%02X at %d", c, i)
		}
	}
	return buf.Contents(), nil
}

func isShiftJISLeadByte(b byte) bool {
	return (b >= 0x81 && b <= 0x9f) || (b >= 0xe0 && b <= 0xef) || (b >= 0xf0 && b <= 0xfc)
}

func isShiftJISTrailByte(b byte) bool {
	return (b >= 0x40 && b <= 0x7e) || (b >= 0x80 && b <= 0xfc)
}

// ============================================================
// Chinese (GBK/CP936) encoding (from textTransforms.ml encode_kfc)
// ============================================================

// encodeChinese encodes Unicode text using the GBK transformation.
// GBK double-byte characters are remapped into the CP932 codespace.
func encodeChinese(t text.Text) ([]byte, error) {
	var b []byte
	for _, ch := range t {
		if ch <= 0x7F {
			b = append(b, byte(ch))
			continue
		}

		// Convert to GBK via encoding package
		gbk, err := encoding.FromUTF8(string([]rune{ch}), encoding.GBK)
		if err != nil || len(gbk) < 2 {
			noteBadRune(ch)
			if ForceEncode {
				b = append(b, ' ')
				continue
			}
			return nil, fmt.Errorf("cannot encode U+%04X in Chinese/GBK mode", ch)
		}

		gbCode := int(gbk[0])<<8 | int(gbk[1])

		// Special cases: CP932 equivalents (OCaml L55-57)
		switch gbCode {
		case 0xA1B8:
			b = append(b, 0x81, 0x75)
		case 0xA1BA:
			b = append(b, 0x81, 0x77)
		case 0xA3A8:
			b = append(b, 0x81, 0x69)
		default:
			// General remapping: GBK → CP932 codespace
			c1 := (gbCode>>8)&0xFF - 0xA1
			c2 := gbCode&0xFF - 0xA1
			if c1 < 0 || c2 < 0 {
				noteBadRune(ch)
				if ForceEncode {
					b = append(b, ' ')
					continue
				}
				return nil, fmt.Errorf("cannot remap GBK %04X", gbCode)
			}
			nc1 := c1*2 + (c2 % 2) + 0x40
			nc2 := c2/2 + 0x81
			if nc1 >= 0x7F {
				nc1++
			}
			if nc2 > 0x9F {
				nc2 += 0x40
			}
			b = append(b, byte(nc2), byte(nc1))
		}
	}
	return b, nil
}

// decodeChinese decodes GBK-in-CP932 bytecode back to Unicode text.
func decodeChinese(data []byte) (text.Text, error) {
	buf := text.NewBuf(len(data))
	i := 0
	for i < len(data) {
		c := data[i]
		if c <= 0x7F {
			buf.AddRune(rune(c))
			i++
			continue
		}
		if i+1 >= len(data) {
			return nil, fmt.Errorf("decode_kfc: truncated at %d", i)
		}
		a1, a2 := int(c), int(data[i+1])
		combined := (a1 << 8) | a2

		// Reverse special cases
		var gc1, gc2 int
		switch combined {
		case 0x8175:
			gc1, gc2 = 0xA1-0xA1, 0xB8-0xA1
		case 0x8177:
			gc1, gc2 = 0xA1-0xA1, 0xBA-0xA1
		case 0x8169:
			gc1, gc2 = 0xA3-0xA1, 0xA8-0xA1
		default:
			// General reverse mapping
			nc2 := a1
			nc1 := a2
			if nc2 > 0xDF {
				nc2 -= 0x40
			}
			c2r := (nc2 - 0x81) * 2
			if nc1 >= 0x80 {
				nc1--
			}
			c1r := nc1 - 0x40
			gc1 = c1r / 2
			gc2 = c2r + (c1r % 2)
		}

		// Convert back through GBK
		gbCode := ((gc1 + 0xA1) << 8) | (gc2 + 0xA1)
		gbBytes := []byte{byte(gbCode >> 8), byte(gbCode & 0xFF)}
		utf8Str, err := encoding.ToUTF8(gbBytes, encoding.GBK)
		if err != nil {
			return nil, fmt.Errorf("decode_kfc: cannot decode %04X", combined)
		}
		for _, r := range utf8Str {
			buf.AddRune(r)
		}
		i += 2
	}
	return buf.Contents(), nil
}

// ============================================================
// Korean (CP949) encoding (from textTransforms.ml encode_hangul)
// ============================================================

// encodeKorean encodes Unicode text using the CP949/KS X 1001 transformation.
// Korean characters are remapped into the CP932 codespace using a complex
// multi-range scheme (see textTransforms.ml lines 178-240).
func encodeKorean(t text.Text) ([]byte, error) {
	var b []byte
	for _, ch := range t {
		if ch <= 0x7F {
			b = append(b, byte(ch))
			continue
		}

		// Convert to CP949 via encoding package
		kr, err := encoding.FromUTF8(string([]rune{ch}), encoding.EUC_KR)
		if err != nil || len(kr) < 2 {
			noteBadRune(ch)
			if ForceEncode {
				b = append(b, ' ')
				continue
			}
			return nil, fmt.Errorf("cannot encode U+%04X in Korean mode", ch)
		}

		haCode := int(kr[0])<<8 | int(kr[1])

		// Special cases (OCaml L212-214)
		switch haCode {
		case 0xA1B8:
			b = append(b, 0x81, 0x75)
		case 0xA1BA:
			b = append(b, 0x81, 0x77)
		case 0xA3A8:
			b = append(b, 0x81, 0x69)
		default:
			// General remapping into CP932 codespace
			c1 := haCode >> 8 & 0xFF
			c2 := haCode & 0xFF

			var nc1, nc2 int
			if c1 <= 0x9F {
				// 8141-9FFE range → remap onto 8101-9685
				cc1 := c1 - 0x81
				cc2 := c2
				if cc2 < 0x5B {
					cc2 -= 0x41
				} else if cc2 < 0x7B {
					cc2 -= 0x47
				} else {
					cc2 -= 0x4D
				}
				idx := cc1*177 + cc2
				nc1 = 0x81 + idx/255
				nc2 = 0x01 + idx%255
			} else if c1 >= 0xA1 && c2 >= 0xA1 {
				// A1A1-C8FE range → remap onto 9701-E6BE
				idx := (c1-0xA1)*94 + (c2 - 0xA1)
				nc1 = 0x97 + idx/255
				if nc1 > 0x9F {
					nc1 += 0x41
				}
				nc2 = 0x01 + idx%255
			} else {
				// Remainder → simplified fallback
				noteBadRune(ch)
				if ForceEncode {
					b = append(b, ' ')
					continue
				}
				return nil, fmt.Errorf("cannot remap Korean %04X", haCode)
			}
			b = append(b, byte(nc1), byte(nc2))
		}
	}
	return b, nil
}

// decodeKorean decodes Korean-in-CP932 bytecode back to Unicode text.
func decodeKorean(data []byte) (text.Text, error) {
	buf := text.NewBuf(len(data))
	i := 0
	for i < len(data) {
		c := data[i]
		if c <= 0x7F {
			buf.AddRune(rune(c))
			i++
			continue
		}
		if i+1 >= len(data) {
			return nil, fmt.Errorf("decode_hangul: truncated at %d", i)
		}
		a1, a2 := int(c), int(data[i+1])
		combined := (a1 << 8) | a2

		// Reverse special cases
		var kc1, kc2 int
		switch combined {
		case 0x8175:
			kc1, kc2 = 0xA1, 0xB8
		case 0x8177:
			kc1, kc2 = 0xA1, 0xBA
		case 0x8169:
			kc1, kc2 = 0xA3, 0xA8
		case 0xEA40:
			kc1, kc2 = 0x81, 0xC1
		case 0xEA41:
			kc1, kc2 = 0x81, 0xC3
		case 0xEA42:
			kc1, kc2 = 0x81, 0xB5
		default:
			if a1 <= 0x96 {
				idx := (a1-0x81)*255 + a2 - 1
				cc2 := idx % 177
				kc1 = 0x81 + idx/177
				if cc2 < 0x1A {
					kc2 = cc2 + 0x41
				} else if cc2 < 0x34 {
					kc2 = cc2 + 0x47
				} else {
					kc2 = cc2 + 0x4D
				}
			} else if a1 <= 0xE6 {
				base := a1
				if base <= 0x9F {
					base -= 0x97
				} else {
					base -= 0xD8
				}
				idx := base*255 + a2 - 1
				kc1 = 0xA1 + idx/94
				kc2 = 0xA1 + idx%94
			} else {
				return nil, fmt.Errorf("decode_hangul: cannot decode %02X%02X", a1, a2)
			}
		}

		// Convert back through CP949
		krBytes := []byte{byte(kc1), byte(kc2)}
		utf8Str, err := encoding.ToUTF8(krBytes, encoding.EUC_KR)
		if err != nil {
			return nil, fmt.Errorf("decode_hangul: cannot decode %02X%02X → %02X%02X", a1, a2, kc1, kc2)
		}
		for _, r := range utf8Str {
			buf.AddRune(r)
		}
		i += 2
	}
	return buf.Contents(), nil
}

// encodeThai encodes Unicode text directly to CP874, falling back to CP1252/CP932 for Japanese/Western, and using Thai PUA Gaiji tunnel if loaded.
func encodeThai(t text.Text) ([]byte, error) {
	TryLoadThaiPUAMapping()

	if ForceEncode {
		var clean []rune
		for _, r := range t {
			if r != 0xFFFD {
				clean = append(clean, r)
			}
		}
		t = text.OfArr(clean)
	}

	var result []byte

	if thaiPUALoaded {
		textStr := text.ToUTF8(t)
		chunks := segmentThai(textStr)
		for _, cl := range chunks {
			runes := []rune(cl)
			if len(runes) == 1 && runes[0] <= 0x7f {
				result = append(result, byte(runes[0]))
				continue
			}

			// 1. Try PUA mapping
			if pua, ok := clusterToPUA[cl]; ok {
				gBytes := puaToGaijiBytes(pua)
				if gBytes != nil {
					result = append(result, gBytes...)
					continue
				}
			}

			// 2. Try CP874
			sb, err := encoding.FromUTF8(cl, encoding.CP874)
			if err == nil {
				result = append(result, sb...)
				continue
			}

			// 3. Try CP1252 (Western) remapping
			if len(runes) == 1 {
				ch := runes[0]
				if ch == 0xFF {
					result = append(result, 0x89, 0xC0)
					continue
				} else if b, ok := unicodeToCP1252[ch]; ok {
					result = append(result, 0x89, b)
					continue
				} else if ch >= 0xC0 && ch <= 0xFE {
					result = append(result, byte(ch-0x1F))
					continue
				}
			}

			// 4. Try CP932 Shift-JIS (Japanese)
			sb, err = encoding.UTF8ToSJS(cl)
			if err == nil {
				result = append(result, sb...)
				continue
			}

			// Fallback
			if ForceEncode {
				result = append(result, ' ')
			} else {
				noteBadRune(runes[0])
				return nil, fmt.Errorf("cannot encode character %q in Thai PUA/CP1252/CP932 mode", cl)
			}
		}
		return result, nil
	}

	for _, r := range t {
		if r <= 0x7f {
			result = append(result, byte(r))
			continue
		}

		// 1. Try CP874 first
		s := string([]rune{r})
		sb, err := encoding.FromUTF8(s, encoding.CP874)
		if err == nil {
			result = append(result, sb...)
			continue
		}

		// 2. Try CP1252 (Western) remapping
		if r == 0xFF {
			result = append(result, 0x89, 0xC0)
			continue
		} else if b, ok := unicodeToCP1252[r]; ok {
			result = append(result, 0x89, b)
			continue
		} else if r >= 0xC0 && r <= 0xFE {
			result = append(result, byte(r-0x1F))
			continue
		}

		// 3. Try CP932 (Shift-JIS) next for Japanese characters
		sb, err = encoding.UTF8ToSJS(s)
		if err == nil {
			result = append(result, sb...)
			continue
		}

		// Fallback
		if ForceEncode {
			result = append(result, ' ')
		} else {
			noteBadRune(r)
			return nil, fmt.Errorf("cannot encode character U+%04X in Thai/CP1252/CP932 mode", r)
		}
	}
	return result, nil
}

// decodeThai decodes CP874 bytes directly back to Unicode text, keeping Japanese Shift-JIS, mapping Gaiji to PUA Thai if present, and decoding CP1252.
func decodeThai(data []byte) (text.Text, error) {
	TryLoadThaiPUAMapping()

	buf := text.NewBuf(len(data))
	i := 0
	for i < len(data) {
		c := data[i]
		switch {
		case c <= 0x7F:
			buf.AddRune(rune(c))
			i++
		case c == 0x89:
			// CP1252 escape prefix
			i++
			if i >= len(data) {
				buf.AddRune(0xFFFD)
				continue
			}
			ec := data[i]
			if ec == 0xC0 {
				buf.AddRune(0xFF)
			} else if r, ok := cp1252ToUnicode[ec]; ok {
				buf.AddRune(r)
			} else {
				buf.AddRune(rune(ec))
			}
			i++
		case thaiPUALoaded && c >= 0xF0 && c <= 0xFC:
			// Gaiji range mapping back to Thai PUA
			if i+1 >= len(data) {
				utf8Str, err := encoding.ToUTF8([]byte{c}, encoding.CP874)
				if err != nil {
					buf.AddRune(0xFFFD)
				} else {
					for _, r := range utf8Str {
						buf.AddRune(r)
					}
				}
				i++
				continue
			}
			trail := data[i+1]
			pua := gaijiBytesToPUA(c, trail)
			if pua != 0 {
				if cl, ok := puaToCluster[pua]; ok {
					for _, r := range cl {
						buf.AddRune(r)
					}
				} else {
					buf.AddRune(pua)
				}
				i += 2
			} else {
				// Treat as native Shift-JIS double-byte passthrough if valid trail byte
				if (trail >= 0x40 && trail <= 0x7E) || (trail >= 0x80 && trail <= 0xFC) {
					sjsData := data[i : i+2]
					t := text.OfSJS(sjsData)
					buf.AddText(t)
					i += 2
				} else {
					buf.AddRune(0xFFFD)
					i++
				}
			}
		case (c >= 0x81 && c <= 0x9F) || (thaiPUALoaded && c >= 0xE0 && c <= 0xEF):
			// Shift-JIS double-byte passthrough for native Japanese (including 0xE0-0xEF range)
			if i+1 >= len(data) {
				utf8Str, err := encoding.ToUTF8([]byte{c}, encoding.CP874)
				if err != nil {
					buf.AddRune(0xFFFD)
				} else {
					for _, r := range utf8Str {
						buf.AddRune(r)
					}
				}
				i++
				continue
			}
			trail := data[i+1]
			if (trail >= 0x40 && trail <= 0x7e) || (trail >= 0x80 && trail <= 0xfc) {
				sjsData := data[i : i+2]
				t := text.OfSJS(sjsData)
				buf.AddText(t)
				i += 2
			} else {
				utf8Str, err := encoding.ToUTF8([]byte{c}, encoding.CP874)
				if err != nil {
					buf.AddRune(0xFFFD)
				} else {
					for _, r := range utf8Str {
						buf.AddRune(r)
					}
				}
				i++
			}
		default:
			utf8Str, err := encoding.ToUTF8([]byte{c}, encoding.CP874)
			if err != nil {
				buf.AddRune(0xFFFD)
			} else {
				for _, r := range utf8Str {
					buf.AddRune(r)
				}
			}
			i++
		}
	}
	return buf.Contents(), nil
}

var (
	thaiPUALoaded bool
	clusterToPUA  = make(map[string]rune)
	puaToCluster  = make(map[rune]string)
	thaiPUAMu     sync.Mutex

	thaiRange = regexp.MustCompile("[\u0e00-\u0e7f]")
	grapheme  = regexp.MustCompile("[\u0e01-\u0e2e](?:[\u0e31\u0e34-\u0e37\u0e47\u0e4c-\u0e4e](?:[\u0e48-\u0e4b])?)?(?:[\u0e38-\u0e3a])?(?:[\u0e48-\u0e4b])?(?:\u0e33)?|[\u0e40-\u0e44\u0e32\u0e30\u0e33\u0e45\u0e46\u0e4f\u0e50-\u0e5b]|[\u0e31\u0e34-\u0e4e]")
)

func TryLoadThaiPUAMapping() {
	thaiPUAMu.Lock()
	defer thaiPUAMu.Unlock()
	if thaiPUALoaded {
		return
	}

	searchPaths := []string{
		"thai_pua_mapping.json",
		"../thai_pua_mapping.json",
		"../../thai_pua_mapping.json",
		"../Clannad-TH-Patch/thai_pua_mapping.json",
		"../../Clannad-TH-Patch/thai_pua_mapping.json",
		"/home/doomgame221/Downloads/My-Coding-Project/Clannad-TH-Patch/thai_pua_mapping.json",
	}

	var data []byte
	var err error
	for _, p := range searchPaths {
		data, err = os.ReadFile(p)
		if err == nil {
			break
		}
	}
	if err != nil {
		return
	}

	var mapping struct {
		ClusterToPUA map[string]string `json:"cluster_to_pua"`
		PUAToCluster map[string]string `json:"pua_to_cluster"`
	}
	if err := json.Unmarshal(data, &mapping); err != nil {
		return
	}

	for cl, puaHex := range mapping.ClusterToPUA {
		var cp int
		fmt.Sscanf(puaHex, "0x%x", &cp)
		clusterToPUA[cl] = rune(cp)
	}
	for puaHex, cl := range mapping.PUAToCluster {
		var cp int
		fmt.Sscanf(puaHex, "0x%x", &cp)
		puaToCluster[rune(cp)] = cl
	}

	thaiPUALoaded = true
}

// LoadThaiPUAMappingFrom loads the Thai cluster<->PUA mapping from an
// explicit path and returns an error if it can't be read or parsed.
//
// Prefer this over TryLoadThaiPUAMapping when the caller actually knows
// where thai_pua_mapping.json lives. TryLoadThaiPUAMapping only guesses
// from a hardcoded list of relative paths -- including one absolute
// path baked in for a specific developer machine -- and silently gives
// up if none match the current working directory, after which every
// subsequent Thai character quietly falls through to a different,
// wrong encoding path with no error at all.
func LoadThaiPUAMappingFrom(path string) error {
	thaiPUAMu.Lock()
	defer thaiPUAMu.Unlock()

	data, err := os.ReadFile(path)
	if err != nil {
		return fmt.Errorf("reading Thai PUA mapping %q: %w", path, err)
	}

	var mapping struct {
		ClusterToPUA map[string]string `json:"cluster_to_pua"`
		PUAToCluster map[string]string `json:"pua_to_cluster"`
	}
	if err := json.Unmarshal(data, &mapping); err != nil {
		return fmt.Errorf("parsing Thai PUA mapping %q: %w", path, err)
	}
	if len(mapping.ClusterToPUA) == 0 {
		return fmt.Errorf("Thai PUA mapping %q has no cluster_to_pua entries", path)
	}

	for cl, puaHex := range mapping.ClusterToPUA {
		var cp int
		if _, err := fmt.Sscanf(puaHex, "0x%x", &cp); err != nil {
			return fmt.Errorf("Thai PUA mapping %q: bad PUA hex %q for cluster %q", path, puaHex, cl)
		}
		clusterToPUA[cl] = rune(cp)
	}
	for puaHex, cl := range mapping.PUAToCluster {
		var cp int
		if _, err := fmt.Sscanf(puaHex, "0x%x", &cp); err != nil {
			return fmt.Errorf("Thai PUA mapping %q: bad PUA hex %q for pua_to_cluster entry", path, puaHex)
		}
		puaToCluster[rune(cp)] = cl
	}

	thaiPUALoaded = true
	return nil
}

// ThaiPUALoaded reports whether a Thai cluster<->PUA mapping is
// currently loaded (via TryLoadThaiPUAMapping or LoadThaiPUAMappingFrom).
func ThaiPUALoaded() bool {
	thaiPUAMu.Lock()
	defer thaiPUAMu.Unlock()
	return thaiPUALoaded
}

func segmentThai(text string) []string {
	var result []string
	runes := []rune(text)
	i := 0
	for i < len(runes) {
		r := runes[i]
		if r >= 0x0E00 && r <= 0x0E7F {
			sub := string(runes[i:])
			loc := grapheme.FindStringIndex(sub)
			if loc != nil && loc[0] == 0 {
				match := sub[loc[0]:loc[1]]
				result = append(result, match)
				i += len([]rune(match))
			} else {
				result = append(result, string(r))
				i++
			}
		} else {
			result = append(result, string(r))
			i++
		}
	}
	return result
}

func gaijiBytesToPUA(lead, trail byte) rune {
	if lead >= 0xF0 && lead <= 0xFC {
		var trailIdx int
		if trail >= 0x40 && trail <= 0x7E {
			trailIdx = int(trail - 0x40)
		} else if trail >= 0x80 && trail <= 0xFC {
			trailIdx = int(trail - 0x80 + 63)
		} else {
			return 0
		}
		i := (int(lead - 0xF0) * 188) + trailIdx
		return rune(0xE000 + i)
	}
	return 0
}

func puaToGaijiBytes(pua rune) []byte {
	if pua >= 0xE000 && pua <= 0xF8FF {
		i := int(pua - 0xE000)
		lead := 0xF0 + (i / 188)
		trailIdx := i % 188
		var trail int
		if trailIdx < 63 {
			trail = 0x40 + trailIdx
		} else {
			trail = 0x80 + (trailIdx - 63)
		}
		return []byte{byte(lead), byte(trail)}
	}
	return nil
}
