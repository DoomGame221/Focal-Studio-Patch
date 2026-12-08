//! RealLive G00 LZSS compression and decompression routines.
//!
//! Ported from `rldev-source-code/vaconv/pkg/g00/g00.go` (`g00-bt.cpp`):
//! - Format 0 uses 3-byte BGR pixel stride (`length = (nibble + 1) * 3`, `offset = dist * 3`).
//! - Format 1 and Format 2 use 1-byte stride (`length = nibble + 2`, `offset = dist`).

const LZSS_WINDOW: usize = 4095;
const MAX_CHAIN_LEN: usize = 64;

/// Decompresses G00 Format 0 data (3-byte BGR pixel stride).
pub fn decompress_g00_0(src: &[u8], max_out: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(max_out);
    if src.is_empty() || max_out == 0 {
        return out;
    }

    let mut si = 0usize;
    let mut flag = src[si];
    si += 1;
    let mut bit: u16 = 1;

    while si < src.len() && out.len() < max_out {
        if bit == 256 {
            if si >= src.len() {
                break;
            }
            flag = src[si];
            si += 1;
            bit = 1;
        }

        if (flag as u16 & bit) != 0 {
            if si + 3 > src.len() || out.len() + 3 > max_out {
                break;
            }
            out.push(src[si]);
            out.push(src[si + 1]);
            out.push(src[si + 2]);
            si += 3;
        } else {
            if si + 2 > src.len() {
                break;
            }
            let count = (src[si] as usize) | ((src[si + 1] as usize) << 8);
            si += 2;
            let offset = (count >> 4) * 3;
            let length = ((count & 0x0F) + 1) * 3;
            if offset == 0 || offset > out.len() {
                break;
            }
            for _ in 0..length {
                if out.len() >= max_out {
                    break;
                }
                let b = out[out.len() - offset];
                out.push(b);
            }
        }

        bit <<= 1;
    }

    out
}

/// Decompresses G00 Format 1 / Format 2 data (1-byte stride).
pub fn decompress_g00_1(src: &[u8], max_out: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(max_out);
    if src.is_empty() || max_out == 0 {
        return out;
    }

    let mut si = 0usize;
    let mut flag = src[si];
    si += 1;
    let mut bit: u16 = 1;

    while si < src.len() && out.len() < max_out {
        if bit == 256 {
            if si >= src.len() {
                break;
            }
            flag = src[si];
            si += 1;
            bit = 1;
        }

        if (flag as u16 & bit) != 0 {
            if si >= src.len() || out.len() >= max_out {
                break;
            }
            out.push(src[si]);
            si += 1;
        } else {
            if si + 2 > src.len() {
                break;
            }
            let count = (src[si] as usize) | ((src[si + 1] as usize) << 8);
            si += 2;
            let offset = count >> 4;
            let length = (count & 0x0F) + 2;
            if offset == 0 || offset > out.len() {
                break;
            }
            for _ in 0..length {
                if out.len() >= max_out {
                    break;
                }
                let b = out[out.len() - offset];
                out.push(b);
            }
        }

        bit <<= 1;
    }

    out
}

#[inline]
fn hash_pixel(src: &[u8], byte_pos: usize) -> usize {
    let b0 = src[byte_pos] as usize;
    let b1 = src[byte_pos + 1] as usize;
    let b2 = src[byte_pos + 2] as usize;
    ((b0 << 10) ^ (b1 << 5) ^ b2) & 0xFFFF
}

/// Compresses 24-bit BGR pixel buffer for G00 Format 0 using hash-chain LZSS.
pub fn compress_g00_0(src: &[u8]) -> Vec<u8> {
    let num_pixels = src.len() / 3;
    let mut dst = Vec::with_capacity(src.len() + src.len() / 8 + 16);
    if num_pixels == 0 {
        return dst;
    }

    let mut head = vec![-1i32; 65536];
    let mut prev = vec![-1i32; num_pixels];

    let mut pixel_idx = 0usize;
    let mut bitcount = 8u8;
    let mut control_idx = 0usize;

    while pixel_idx < num_pixels {
        if bitcount > 7 {
            control_idx = dst.len();
            dst.push(0);
            bitcount = 0;
        }

        let pos_bytes = pixel_idx * 3;
        let h = hash_pixel(src, pos_bytes);

        let mut best_len = 0usize;
        let mut best_off = 0usize;
        let max_len = (num_pixels - pixel_idx).min(16);

        let mut cand = head[h];
        let mut steps = 0usize;
        while cand >= 0 && steps < MAX_CHAIN_LEN {
            let cand_idx = cand as usize;
            let dist = pixel_idx - cand_idx;
            if dist > LZSS_WINDOW {
                break;
            }
            let cand_bytes = cand_idx * 3;
            let mut m = 0usize;
            while m < max_len {
                let p1 = pos_bytes + m * 3;
                let p2 = cand_bytes + m * 3;
                if src[p1] == src[p2] && src[p1 + 1] == src[p2 + 1] && src[p1 + 2] == src[p2 + 2] {
                    m += 1;
                } else {
                    break;
                }
            }
            if m > best_len {
                best_len = m;
                best_off = dist;
                if best_len == max_len {
                    break;
                }
            }
            cand = prev[cand_idx];
            steps += 1;
        }

        if best_len > 0 {
            let code = ((best_off & 0x0F) << 4) | (best_len - 1);
            dst.push(code as u8);
            dst.push((best_off >> 4) as u8);

            for step in 0..best_len {
                let idx = pixel_idx + step;
                let hh = hash_pixel(src, idx * 3);
                prev[idx] = head[hh];
                head[hh] = idx as i32;
            }
            pixel_idx += best_len;
        } else {
            dst[control_idx] |= 1 << bitcount;
            dst.push(src[pos_bytes]);
            dst.push(src[pos_bytes + 1]);
            dst.push(src[pos_bytes + 2]);

            prev[pixel_idx] = head[h];
            head[h] = pixel_idx as i32;
            pixel_idx += 1;
        }

        bitcount += 1;
    }

    dst
}

#[inline]
fn hash_pair(src: &[u8], pos: usize) -> usize {
    ((src[pos] as usize) << 8) | (src[pos + 1] as usize)
}

/// Compresses arbitrary byte stream for G00 Format 1 / Format 2 using hash-chain LZSS.
pub fn compress_g00_1(src: &[u8]) -> Vec<u8> {
    let mut dst = Vec::with_capacity(src.len() + src.len() / 8 + 16);
    if src.is_empty() {
        return dst;
    }

    let mut head = vec![-1i32; 65536];
    let mut prev = vec![-1i32; src.len()];

    let mut si = 0usize;
    let mut bitcount = 8u8;
    let mut control_idx = 0usize;

    while si < src.len() {
        if bitcount > 7 {
            control_idx = dst.len();
            dst.push(0);
            bitcount = 0;
        }

        let mut best_len = 0usize;
        let mut best_off = 0usize;

        if si + 1 < src.len() {
            let h = hash_pair(src, si);
            let max_len = (src.len() - si).min(17);
            let mut cand = head[h];
            let mut steps = 0usize;
            while cand >= 0 && steps < MAX_CHAIN_LEN {
                let cand_idx = cand as usize;
                let dist = si - cand_idx;
                if dist > LZSS_WINDOW {
                    break;
                }
                let mut m = 0usize;
                while m < max_len && src[cand_idx + m] == src[si + m] {
                    m += 1;
                }
                if m >= 2 && m > best_len {
                    best_len = m;
                    best_off = dist;
                    if best_len == max_len {
                        break;
                    }
                }
                cand = prev[cand_idx];
                steps += 1;
            }
        }

        if best_len >= 2 {
            let code = ((best_off & 0x0F) << 4) | (best_len - 2);
            dst.push(code as u8);
            dst.push((best_off >> 4) as u8);

            for step in 0..best_len {
                let idx = si + step;
                if idx + 1 < src.len() {
                    let hh = hash_pair(src, idx);
                    prev[idx] = head[hh];
                    head[hh] = idx as i32;
                }
            }
            si += best_len;
        } else {
            dst[control_idx] |= 1 << bitcount;
            dst.push(src[si]);
            if si + 1 < src.len() {
                let hh = hash_pair(src, si);
                prev[si] = head[hh];
                head[hh] = si as i32;
            }
            si += 1;
        }

        bitcount += 1;
    }

    dst
}

/// Emits uncompressed flag-framed G00 Format 1 / Format 2 bytes (literal-only, fast Mode).
pub fn compress_g00_1_raw(src: &[u8]) -> Vec<u8> {
    let mut dst = Vec::with_capacity(src.len() + src.len() / 8 + 8);
    let mut i = 0usize;
    while i < src.len() {
        let control_idx = dst.len();
        dst.push(0);
        for bit in 0..8 {
            if i >= src.len() {
                break;
            }
            dst[control_idx] |= 1 << bit;
            dst.push(src[i]);
            i += 1;
        }
    }
    dst
}
