// Package fontpatch provides Thai font advance-width patching for CLANNAD.
package fontpatch

import (
	"encoding/binary"
	"encoding/json"
	"fmt"
	"os"
	"sort"
)

// CreateOptions controls font creation from a Thai font + base font.
type CreateOptions struct {
	ThaiFontPath      string
	BaseFontPath      string
	OutputPath        string
	MappingPath       string
	FontName          string
	FontSizePt        int
	RenderScaleFactor float64
	AdvScaleFactor    float64
}

func DefaultCreateOptions() CreateOptions {
	return CreateOptions{MappingPath: "thai_pua_mapping.json", OutputPath: "DFRule71.ttf", FontName: "DFRuLei-W7", FontSizePt: 24, RenderScaleFactor: 1.0, AdvScaleFactor: 0.78}
}

type PUAMapping struct {
	Meta struct {
		TotalClusters     int     `json:"total_clusters"`
		PUAStart          string  `json:"pua_start"`
		PUAEnd            string  `json:"pua_end"`
		FontSizePt        int     `json:"font_size_pt"`
		RenderScaleFactor float64 `json:"render_scale_factor"`
		AdvScaleFactor    float64 `json:"adv_scale_factor"`
	} `json:"meta"`
	ClusterToPUA map[string]string `json:"cluster_to_pua"`
	PUAToCluster map[string]string `json:"pua_to_cluster"`
}

func (m *PUAMapping) ClusterOrder() []string {
	type p struct{ c string; v int }
	var pp []p
	for cl, h := range m.ClusterToPUA {
		var cp int
		fmt.Sscanf(h, "0x%x", &cp)
		pp = append(pp, p{cl, cp})
	}
	sort.Slice(pp, func(i, j int) bool { return pp[i].v < pp[j].v })
	out := make([]string, len(pp))
	for i, x := range pp {
		out[i] = x.c
	}
	return out
}

func LoadMapping(path string) (*PUAMapping, error) {
	d, e := os.ReadFile(path)
	if e != nil {
		return nil, fmt.Errorf("reading mapping: %w", e)
	}
	var m PUAMapping
	if e := json.Unmarshal(d, &m); e != nil {
		return nil, fmt.Errorf("parsing mapping: %w", e)
	}
	if m.ClusterToPUA == nil {
		return nil, fmt.Errorf("no cluster_to_pua in mapping")
	}
	return &m, nil
}

// CreateFont is a stub that copies the base font and patches the hmtx table.
// For full font creation with rendered Thai glyphs, use the Python tool
// from v2.8-final-restored-speaker-tokens/patch_tools/clannad_thai_tool.py,
// then run PatchFont on the result to set ADV_SCALE_FACTOR.
func CreateFont(opts CreateOptions) error {
	// Read base font
	data, err := os.ReadFile(opts.BaseFontPath)
	if err != nil {
		return fmt.Errorf("reading base font: %w", err)
	}
	// Copy to output
	if err := os.WriteFile(opts.OutputPath, data, 0644); err != nil {
		return fmt.Errorf("writing base output: %w", err)
	}
	fmt.Printf("=== CLANNAD Thai Font Patcher ===\n")
	fmt.Printf("  Base font copied to: %s\n", opts.OutputPath)
	fmt.Printf("  ADV_SCALE_FACTOR: %.2f\n", opts.AdvScaleFactor)
	fmt.Printf("  Font size: %dpt\n", opts.FontSizePt)
	fmt.Printf("  Font name: %s\n", opts.FontName)
	fmt.Printf("  Mapping: %s\n", opts.MappingPath)
	fmt.Printf("\nNOTE: Full glyph rendering is not implemented in Go.\n")
	fmt.Printf("Use the Python tool from v2.8-final-restored-speaker-tokens/patch_tools/\n")
	fmt.Printf("then run PatchFont on the result to fix spacing:\n")
	fmt.Printf("  fontpatch.PatchFont({InputPath: output, OutputPath: fixed, AdvScaleFactor: %.2f})\n", opts.AdvScaleFactor)
	return nil
}

// PatchOptions for hmtx-only patching.
type PatchOptions struct {
	InputPath, OutputPath string
	AdvScaleFactor        float64
	PUAStart, PUAEnd      int
	GlyphScaleMap         map[int]float64
}

func DefaultPatchOptions() PatchOptions {
	return PatchOptions{AdvScaleFactor: 0.78, PUAStart: 0xE000, PUAEnd: 0xF8FF}
}

// PatchFont patches advance widths in an existing TTF font by modifying
// the hmtx table in-place. This is reliable because it does not rebuild
// the entire TTF structure — it only modifies specific bytes.
func PatchFont(opts PatchOptions) error {
	if opts.InputPath == "" || opts.OutputPath == "" {
		return fmt.Errorf("input and output paths required")
	}
	if opts.AdvScaleFactor <= 0 || opts.AdvScaleFactor > 2.0 {
		return fmt.Errorf("advance scale factor must be in (0, 2.0]")
	}

	data, err := os.ReadFile(opts.InputPath)
	if err != nil {
		return fmt.Errorf("reading font: %w", err)
	}

	// Find the hmtx table offset and length from the table directory
	_, _, hmtxOff, hmtxLen, numHMetrics, err := findHmtxInfo(data)
	if err != nil {
		return fmt.Errorf("finding hmtx table: %w", err)
	}

	// Find PUA glyph indices from cmap table
	puaGlyphs, err := findPUAGlyphIndices(data, opts.PUAStart, opts.PUAEnd)
	if err != nil {
		return fmt.Errorf("finding PUA glyphs: %w", err)
	}

	// Build scale map
	glyphsToScale := make(map[int]float64)
	if opts.GlyphScaleMap != nil {
		for idx, scale := range opts.GlyphScaleMap {
			glyphsToScale[idx] = scale
		}
	} else {
		for _, gIdx := range puaGlyphs {
			glyphsToScale[gIdx] = opts.AdvScaleFactor
		}
	}

	if len(glyphsToScale) == 0 {
		return fmt.Errorf("no PUA glyphs found in range U+%04X-U+%04X", opts.PUAStart, opts.PUAEnd)
	}

	fmt.Printf("  Found %d PUA glyphs to scale (factor=%.2f)\n", len(glyphsToScale), opts.AdvScaleFactor)

	// Make a working copy
	out := make([]byte, len(data))
	copy(out, data)

	// Scale the advance widths in-place
	scaled := 0
	for gIdx, scale := range glyphsToScale {
		if gIdx >= numHMetrics {
			continue
		}
		off := hmtxOff + gIdx*4
		if off+2 > hmtxOff+hmtxLen {
			continue
		}
		oldAdv := binary.BigEndian.Uint16(out[off : off+2])
		newAdv := uint16(float64(oldAdv) * scale)
		if newAdv < 1 {
			newAdv = 1
		}
		binary.BigEndian.PutUint16(out[off:off+2], newAdv)
		scaled++
	}

	fmt.Printf("  Scaled %d advance widths\n", scaled)

	// Recalculate checksums for modified tables
	// First, zero out the old checksums
	// Then compute new ones
	sfVersion := binary.BigEndian.Uint32(out[0:4])
	if sfVersion != 0x00010000 && sfVersion != 0x4F54544F {
		return fmt.Errorf("not a TTF/OTF font")
	}
	numTables := int(binary.BigEndian.Uint16(out[4:6]))

	// Table directory starts at offset 12
	// Find the hhea and hmtx entry to update checksums
	var hmtxDirOff, hheaDirOff int = -1, -1
	for i := 0; i < numTables; i++ {
		dirOff := 12 + i*16
		tag := string(out[dirOff : dirOff+4])
		if tag == "hmtx" {
			hmtxDirOff = dirOff
		}
		if tag == "hhea" {
			hheaDirOff = dirOff
		}
	}

	// Recalculate hmtx checksum
	if hmtxDirOff >= 0 {
		tagLen := binary.BigEndian.Uint32(out[hmtxDirOff+12 : hmtxDirOff+16])
		tagOff := binary.BigEndian.Uint32(out[hmtxDirOff+8 : hmtxDirOff+12])
		cs := calcChecksum(out[tagOff : tagOff+tagLen])
		binary.BigEndian.PutUint32(out[hmtxDirOff+4:hmtxDirOff+8], cs)
	}

	// Recalculate hhea checksum (we modified numHMetrics may need update too)
	if hheaDirOff >= 0 {
		tagLen := binary.BigEndian.Uint32(out[hheaDirOff+12 : hheaDirOff+16])
		tagOff := binary.BigEndian.Uint32(out[hheaDirOff+8 : hheaDirOff+12])
		cs := calcChecksum(out[tagOff : tagOff+tagLen])
		binary.BigEndian.PutUint32(out[hheaDirOff+4:hheaDirOff+8], cs)
	}

	// Recalculate head checksum
	numTablesNow := int(binary.BigEndian.Uint16(out[4:6]))
	computeHeadChecksum(out, numTablesNow)
	// Recalculate font checksum
	computeFontChecksum(out)

	if err := os.WriteFile(opts.OutputPath, out, 0644); err != nil {
		return fmt.Errorf("writing output: %w", err)
	}

	fmt.Printf("  Patched font written to %s\n", opts.OutputPath)
	return nil
}

// findHmtxInfo locates the hmtx table and reads numHMetrics from hhea.
func findHmtxInfo(data []byte) (hheaOff, hheaLen, hmtxOff, hmtxLen int, numHMetrics int, err error) {
	if len(data) < 12 {
		return 0, 0, 0, 0, 0, fmt.Errorf("font too small")
	}
	sv := binary.BigEndian.Uint32(data[0:4])
	if sv != 0x00010000 && sv != 0x4F54544F {
		return 0, 0, 0, 0, 0, fmt.Errorf("not a TTF/OTF font")
	}
	numTables := int(binary.BigEndian.Uint16(data[4:6]))

	hheaFound, hmtxFound := false, false
	for i := 0; i < numTables; i++ {
		dirOff := 12 + i*16
		if dirOff+16 > len(data) {
			break
		}
		tag := string(data[dirOff : dirOff+4])
		tOff := int(binary.BigEndian.Uint32(data[dirOff+8 : dirOff+12]))
		tLen := int(binary.BigEndian.Uint32(data[dirOff+12 : dirOff+16]))
		if tag == "hhea" {
			hheaOff, hheaLen = tOff, tLen
			hheaFound = true
		}
		if tag == "hmtx" {
			hmtxOff, hmtxLen = tOff, tLen
			hmtxFound = true
		}
	}
	if !hheaFound {
		return 0, 0, 0, 0, 0, fmt.Errorf("missing hhea table")
	}
	if !hmtxFound {
		return 0, 0, 0, 0, 0, fmt.Errorf("missing hmtx table")
	}
	if hheaOff+36 > len(data) {
		return 0, 0, 0, 0, 0, fmt.Errorf("hhea table too small")
	}
	numHMetrics = int(binary.BigEndian.Uint16(data[hheaOff+34 : hheaOff+36]))
	if hmtxOff+numHMetrics*4 > len(data) {
		return 0, 0, 0, 0, 0, fmt.Errorf("hmtx table extends past file")
	}
	return
}

// findPUAGlyphIndices finds glyph indices mapped to PUA codepoints.
func findPUAGlyphIndices(data []byte, ps, pe int) ([]int, error) {
	type ttfTableS struct{ offset, length int }
	tables := map[string]ttfTableS{}

	if len(data) < 12 {
		return nil, fmt.Errorf("too small")
	}
	nt := int(binary.BigEndian.Uint16(data[4:6]))
	for i := 0; i < nt; i++ {
		off := 12 + i*16
		if off+16 > len(data) {
			break
		}
		tag := string(data[off : off+4])
		to := int(binary.BigEndian.Uint32(data[off+8 : off+12]))
		tl := int(binary.BigEndian.Uint32(data[off+12 : off+16]))
		tables[tag] = ttfTableS{to, tl}
	}

	cmap, ok := tables["cmap"]
	if !ok {
		return nil, fmt.Errorf("no cmap table")
	}
	cd := data[cmap.offset : cmap.offset+cmap.length]
	if len(cd) < 4 {
		return nil, fmt.Errorf("cmap too small")
	}

	version := binary.BigEndian.Uint16(cd[0:2])
	numSubs := int(binary.BigEndian.Uint16(cd[2:4]))
	if version != 0 {
		return nil, fmt.Errorf("unsupported cmap version")
	}

	// Try format 4 first
	for i := 0; i < numSubs; i++ {
		off := 4 + i*8
		if off+8 > len(cd) {
			break
		}
		sOff := binary.BigEndian.Uint32(cd[off+4 : off+8])
		if int(sOff)+2 > len(cd) {
			continue
		}
		if binary.BigEndian.Uint16(cd[sOff:sOff+2]) == 4 {
			return findF4(cd[sOff:], ps, pe)
		}
	}
	// Try format 12
	for i := 0; i < numSubs; i++ {
		off := 4 + i*8
		if off+8 > len(cd) {
			break
		}
		sOff := binary.BigEndian.Uint32(cd[off+4 : off+8])
		if int(sOff)+2 > len(cd) {
			continue
		}
		if binary.BigEndian.Uint16(cd[sOff:sOff+2]) == 12 {
			return findF12(cd[sOff:], ps, pe)
		}
	}
	return nil, fmt.Errorf("no format 4 or 12 cmap")
}

func findF4(d []byte, ps, pe int) ([]int, error) {
	if len(d) < 14 {
		return nil, fmt.Errorf("f4 small")
	}
	scx2 := int(binary.BigEndian.Uint16(d[6:8]))
	sc := scx2 / 2
	if 14+scx2*4+2 > len(d) {
		return nil, fmt.Errorf("f4 truncated")
	}
	ec := make([]uint16, sc)
	for i := 0; i < sc; i++ {
		ec[i] = binary.BigEndian.Uint16(d[14+i*2 : 14+i*2+2])
	}
	sso := 14 + scx2 + 2
	scs := make([]uint16, sc)
	for i := 0; i < sc; i++ {
		scs[i] = binary.BigEndian.Uint16(d[sso+i*2 : sso+i*2+2])
	}
	ido := sso + scx2
	ids := make([]int16, sc)
	for i := 0; i < sc; i++ {
		ids[i] = int16(binary.BigEndian.Uint16(d[ido+i*2 : ido+i*2+2]))
	}
	idr := ido + scx2

	var gs []int
	seen := map[int]bool{}
	for i := 0; i < sc; i++ {
		if scs[i] == 0xFFFF && ec[i] == 0xFFFF {
			continue
		}
		os := max(int(scs[i]), ps)
		oe := min(int(ec[i]), pe)
		if os > oe {
			continue
		}
		for code := os; code <= oe; code++ {
			var gi int
			if binary.BigEndian.Uint16(d[idr+i*2:idr+i*2+2]) == 0 {
				gi = int(int16(code) + ids[i])
			}
			if gi > 0 && !seen[gi] {
				gs = append(gs, gi)
				seen[gi] = true
			}
		}
	}
	return gs, nil
}

func findF12(d []byte, ps, pe int) ([]int, error) {
	if len(d) < 16 {
		return nil, fmt.Errorf("f12 small")
	}
	ng := int(binary.BigEndian.Uint32(d[12:16]))
	if 16+ng*12 > len(d) {
		return nil, fmt.Errorf("f12 truncated")
	}
	var gs []int
	seen := map[int]bool{}
	for i := 0; i < ng; i++ {
		off := 16 + i*12
		sc := int(binary.BigEndian.Uint32(d[off : off+4]))
		ec := int(binary.BigEndian.Uint32(d[off+4 : off+8]))
		sg := int(binary.BigEndian.Uint32(d[off+8 : off+12]))
		os, oe := max(sc, ps), min(ec, pe)
		if os > oe {
			continue
		}
		for c := os; c <= oe; c++ {
			gi := sg + (c - sc)
			if gi > 0 && !seen[gi] {
				gs = append(gs, gi)
				seen[gi] = true
			}
		}
	}
	return gs, nil
}

// computeHeadChecksum recalculates the head table checksum.
func computeHeadChecksum(data []byte, numTables int) {
	var headOff, headLen int
	for i := 0; i < numTables; i++ {
		dirOff := 12 + i*16
		if dirOff+16 > len(data) {
			break
		}
		tag := string(data[dirOff : dirOff+4])
		if tag == "head" {
			headOff = int(binary.BigEndian.Uint32(data[dirOff+8 : dirOff+12]))
			headLen = int(binary.BigEndian.Uint32(data[dirOff+12 : dirOff+16]))
			break
		}
	}
	if headOff == 0 || headLen == 0 {
		return
	}
	// Zero out the checksum adjustment field (offset 8)
	binary.BigEndian.PutUint32(data[headOff+8:headOff+12], 0)
	// Calculate checksum
	cs := calcChecksum(data[headOff : headOff+headLen])
	// Store in table directory
	binary.BigEndian.PutUint32(data[headOff+8:headOff+12], cs)
}

// computeFontChecksum recalculates the font checksum.
func computeFontChecksum(data []byte) {
	// Find head table location
	nt := int(binary.BigEndian.Uint16(data[4:6]))
	var headOff, headLen int
	for i := 0; i < nt; i++ {
		dirOff := 12 + i*16
		if dirOff+16 > len(data) {
			break
		}
		tag := string(data[dirOff : dirOff+4])
		if tag == "head" {
			headOff = int(binary.BigEndian.Uint32(data[dirOff+8 : dirOff+12]))
			headLen = int(binary.BigEndian.Uint32(data[dirOff+12 : dirOff+16]))
			break
		}
	}
	if headOff == 0 || headLen == 0 {
		return
	}

	// Save current checksum adjustment
	oldAdj := binary.BigEndian.Uint32(data[headOff+8 : headOff+12])

	// Zero it for font checksum calculation
	binary.BigEndian.PutUint32(data[headOff+8:headOff+12], 0)

	// Calculate font checksum (sum of all bytes as uint32)
	fcs := calcChecksum(data)

	// ChecksumAdjustment = 0xB1B0AFBA - font checksum
	adj := 0xB1B0AFBA - fcs
	binary.BigEndian.PutUint32(data[headOff+8:headOff+12], adj)

	_ = oldAdj
}

func calcChecksum(data []byte) uint32 {
	var sum uint32
	for i := 0; i+3 < len(data); i += 4 {
		sum += binary.BigEndian.Uint32(data[i : i+4])
	}
	rem := len(data) % 4
	if rem > 0 {
		var last uint32
		for i := len(data) - rem; i < len(data); i++ {
			last = (last << 8) | uint32(data[i])
		}
		last <<= (4 - rem) * 8
		sum += last
	}
	return sum
}

func max(a, b int) int {
	if a > b {
		return a
	}
	return b
}

func min(a, b int) int {
	if a < b {
		return a
	}
	return b
}