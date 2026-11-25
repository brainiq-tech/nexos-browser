//! Weight formats and the dot products the model spends its time in.
//!
//! Q8_0 and Q4_0 rows are multiplied with activations quantised to Q8_0 blocks
//! (32 values, one f32 scale), in integers, as llama.cpp does. Each kernel has
//! a scalar version and an AVX2 version picked at run time; tests check that
//! they agree.

use alloc::vec::Vec;

use nexos_gguf::TensorType;

/// Values per quantisation block.
pub const QK: usize = 32;

/// IEEE half to f32.
#[must_use]
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0f32 } else { 1.0 };
    let e = (h >> 10) & 0x1f;
    let m = u32::from(h & 0x3ff);
    match e {
        0 => sign * (m as f32) * (1.0 / 16_777_216.0), // 2^-24
        31 => {
            if m == 0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => {
            f32::from_bits((u32::from(h & 0x8000) << 16) | ((u32::from(e) + 112) << 23) | (m << 13))
        }
    }
}

/// f32 to IEEE half (round to nearest even), for tests and tools.
#[must_use]
pub fn f32_to_f16(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 0xff) as i32;
    let m = b & 0x7f_ffff;
    if e == 0xff {
        return sign | 0x7c00 | if m != 0 { 0x200 } else { 0 };
    }
    let e2 = e - 127 + 15;
    if e2 >= 31 {
        return sign | 0x7c00;
    }
    if e2 <= 0 {
        if e2 < -10 {
            return sign;
        }
        let m = m | 0x80_0000;
        let shift = (14 - e2) as u32;
        let half = 1u32 << (shift - 1);
        let mut r = m >> shift;
        let rem = m & ((1 << shift) - 1);
        if rem > half || (rem == half && r & 1 == 1) {
            r += 1;
        }
        return sign | r as u16;
    }
    let mut r = ((e2 as u32) << 10) | (m >> 13);
    let rem = m & 0x1fff;
    if rem > 0x1000 || (rem == 0x1000 && r & 1 == 1) {
        r += 1;
    }
    sign | r as u16
}

/// Activations quantised to Q8_0 blocks.
#[derive(Debug, Default, Clone)]
pub struct QVec {
    /// One scale per block.
    pub d: Vec<f32>,
    /// The values, `QK` per block.
    pub q: Vec<i8>,
}

impl QVec {
    /// Quantises `x` (its length must be a multiple of [`QK`]).
    pub fn quantize(&mut self, x: &[f32]) {
        let n = x.len() / QK;
        self.d.clear();
        self.q.clear();
        self.d.reserve(n);
        self.q.reserve(n * QK);
        for b in x.as_chunks::<QK>().0.iter() {
            let amax = b.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            let d = amax / 127.0;
            let id = if d > 0.0 { 1.0 / d } else { 0.0 };
            self.d.push(d);
            for v in b {
                // round half away from zero, as llama.cpp's roundf
                let s = v * id;
                let r = if s >= 0.0 { s + 0.5 } else { s - 0.5 };
                self.q.push(r as i32 as i8);
            }
        }
    }
}

/// A weight matrix: `rows` rows of `cols` values each, in one format.
#[derive(Debug, Clone, Copy)]
pub struct Mat<'a> {
    /// Format.
    pub ty: TensorType,
    /// Values per row (ggml ne0).
    pub cols: usize,
    /// Row count (ggml ne1).
    pub rows: usize,
    /// The raw data (checked by the GGUF parser to be `rows * row_bytes`).
    pub data: &'a [u8],
}

impl<'a> Mat<'a> {
    /// Bytes per row.
    #[must_use]
    pub fn row_bytes(&self) -> usize {
        match self.ty {
            TensorType::F32 => self.cols * 4,
            TensorType::F16 | TensorType::Bf16 => self.cols * 2,
            TensorType::Q8_0 => self.cols / QK * 34,
            TensorType::Q4_0 => self.cols / QK * 18,
            TensorType::Other(_) => 0,
        }
    }

    /// Whether the engine can compute with this format.
    #[must_use]
    pub fn supported(ty: TensorType) -> bool {
        matches!(
            ty,
            TensorType::F32
                | TensorType::F16
                | TensorType::Bf16
                | TensorType::Q8_0
                | TensorType::Q4_0
        )
    }

    /// Row `r`'s bytes.
    #[must_use]
    pub fn row(&self, r: usize) -> &'a [u8] {
        let n = self.row_bytes();
        &self.data[r * n..(r + 1) * n]
    }

    /// Row `r` as f32 values (for embeddings).
    pub fn dequant_row(&self, r: usize, out: &mut [f32]) {
        let row = self.row(r);
        match self.ty {
            TensorType::F32 => {
                for (o, c) in out.iter_mut().zip(row.as_chunks::<4>().0.iter()) {
                    *o = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                }
            }
            TensorType::F16 => {
                for (o, c) in out.iter_mut().zip(row.as_chunks::<2>().0.iter()) {
                    *o = f16_to_f32(u16::from_le_bytes([c[0], c[1]]));
                }
            }
            TensorType::Bf16 => {
                for (o, c) in out.iter_mut().zip(row.as_chunks::<2>().0.iter()) {
                    *o = f32::from_bits(u32::from(u16::from_le_bytes([c[0], c[1]])) << 16);
                }
            }
            TensorType::Q8_0 => {
                for (o, b) in out
                    .as_chunks_mut::<QK>()
                    .0
                    .iter_mut()
                    .zip(row.as_chunks::<34>().0.iter())
                {
                    let d = f16_to_f32(u16::from_le_bytes([b[0], b[1]]));
                    for (v, &q) in o.iter_mut().zip(&b[2..]) {
                        *v = d * f32::from(q as i8);
                    }
                }
            }
            TensorType::Q4_0 => {
                for (o, b) in out
                    .as_chunks_mut::<QK>()
                    .0
                    .iter_mut()
                    .zip(row.as_chunks::<18>().0.iter())
                {
                    let d = f16_to_f32(u16::from_le_bytes([b[0], b[1]]));
                    for j in 0..16 {
                        o[j] = d * (f32::from(b[2 + j] & 0xf) - 8.0);
                        o[j + 16] = d * (f32::from(b[2 + j] >> 4) - 8.0);
                    }
                }
            }
            TensorType::Other(_) => out.fill(0.0),
        }
    }

    /// Whether this format multiplies with quantised activations.
    #[must_use]
    pub fn wants_q8(&self) -> bool {
        matches!(self.ty, TensorType::Q8_0 | TensorType::Q4_0)
    }

    /// `out[r] = row_r · x` for every row. `qx` is `x` quantised (used by the
    /// quantised formats); `x` by the float ones.
    pub fn matvec(&self, x: &[f32], qx: &QVec, out: &mut [f32], k: Kernels) {
        for (r, o) in out.iter_mut().enumerate().take(self.rows) {
            let row = self.row(r);
            *o = match self.ty {
                TensorType::Q8_0 => k.dot_q8(row, qx),
                TensorType::Q4_0 => k.dot_q4(row, qx),
                TensorType::F16 => k.dot_f16(row, x),
                TensorType::F32 => dot_f32_bytes(row, x),
                TensorType::Bf16 => row
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .zip(x)
                    .map(|(c, v)| {
                        f32::from_bits(u32::from(u16::from_le_bytes([c[0], c[1]])) << 16) * v
                    })
                    .sum(),
                TensorType::Other(_) => 0.0,
            };
        }
    }
}

fn dot_f32_bytes(row: &[u8], x: &[f32]) -> f32 {
    row.as_chunks::<4>()
        .0
        .iter()
        .zip(x)
        .map(|(c, v)| f32::from_le_bytes([c[0], c[1], c[2], c[3]]) * v)
        .sum()
}

/// Scalar Q8_0 row · Q8_0 activations.
#[must_use]
pub fn dot_q8_scalar(row: &[u8], qx: &QVec) -> f32 {
    let mut acc = 0.0f32;
    for (i, b) in row.as_chunks::<34>().0.iter().enumerate() {
        let d = f16_to_f32(u16::from_le_bytes([b[0], b[1]])) * qx.d[i];
        let xs = &qx.q[i * QK..(i + 1) * QK];
        let s: i32 = b[2..]
            .iter()
            .zip(xs)
            .map(|(&w, &x)| i32::from(w as i8) * i32::from(x))
            .sum();
        acc += d * s as f32;
    }
    acc
}

/// Scalar Q4_0 row · Q8_0 activations.
#[must_use]
pub fn dot_q4_scalar(row: &[u8], qx: &QVec) -> f32 {
    let mut acc = 0.0f32;
    for (i, b) in row.as_chunks::<18>().0.iter().enumerate() {
        let d = f16_to_f32(u16::from_le_bytes([b[0], b[1]])) * qx.d[i];
        let xs = &qx.q[i * QK..(i + 1) * QK];
        let mut s = 0i32;
        for j in 0..16 {
            s += (i32::from(b[2 + j] & 0xf) - 8) * i32::from(xs[j]);
            s += (i32::from(b[2 + j] >> 4) - 8) * i32::from(xs[j + 16]);
        }
        acc += d * s as f32;
    }
    acc
}

/// Scalar F16 row · f32 activations.
#[must_use]
pub fn dot_f16_scalar(row: &[u8], x: &[f32]) -> f32 {
    row.as_chunks::<2>()
        .0
        .iter()
        .zip(x)
        .map(|(c, v)| f16_to_f32(u16::from_le_bytes([c[0], c[1]])) * v)
        .sum()
}

/// Which kernels to use (picked once, from the CPU).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kernels {
    avx2: bool,
}

impl Kernels {
    /// The scalar kernels only.
    pub const SCALAR: Kernels = Kernels { avx2: false };

    /// The fastest kernels this CPU (and OS) supports.
    #[must_use]
    pub fn detect() -> Kernels {
        Kernels {
            avx2: avx2::available(),
        }
    }

    /// Whether the AVX2 kernels are in use.
    #[must_use]
    pub fn is_avx2(&self) -> bool {
        self.avx2
    }

    fn dot_q8(self, row: &[u8], qx: &QVec) -> f32 {
        #[cfg(target_arch = "x86_64")]
        if self.avx2 {
            // SAFETY: `avx2` is only true when CPUID and XCR0 report AVX2, FMA
            // and F16C usable (avx2::available).
            return unsafe { avx2::dot_q8(row, qx) };
        }
        dot_q8_scalar(row, qx)
    }

    fn dot_q4(self, row: &[u8], qx: &QVec) -> f32 {
        #[cfg(target_arch = "x86_64")]
        if self.avx2 {
            // SAFETY: as in dot_q8.
            return unsafe { avx2::dot_q4(row, qx) };
        }
        dot_q4_scalar(row, qx)
    }

    fn dot_f16(self, row: &[u8], x: &[f32]) -> f32 {
        #[cfg(target_arch = "x86_64")]
        if self.avx2 {
            // SAFETY: as in dot_q8.
            return unsafe { avx2::dot_f16(row, x) };
        }
        dot_f16_scalar(row, x)
    }
}

#[cfg(not(target_arch = "x86_64"))]
mod avx2 {
    pub fn available() -> bool {
        false
    }
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use super::{QK, QVec};
    use core::arch::x86_64::*;

    /// AVX2 + FMA + F16C reported by CPUID, and AVX state enabled by the OS (XCR0).
    pub fn available() -> bool {
        let l1 = __cpuid(1);
        let osxsave = l1.ecx & (1 << 27) != 0;
        let avx = l1.ecx & (1 << 28) != 0;
        let fma = l1.ecx & (1 << 12) != 0;
        let f16c = l1.ecx & (1 << 29) != 0;
        if !(osxsave && avx && fma && f16c) {
            return false;
        }
        // SAFETY: OSXSAVE is set, so XGETBV is allowed.
        let xcr0 = unsafe { _xgetbv(0) };
        if xcr0 & 0b110 != 0b110 {
            return false;
        }
        let max = __cpuid(0).eax;
        max >= 7 && __cpuid_count(7, 0).ebx & (1 << 5) != 0
    }

    #[inline]
    #[target_feature(enable = "avx2,fma")]
    fn hsum(v: __m256) -> f32 {
        let lo = _mm256_castps256_ps128(v);
        let hi = _mm256_extractf128_ps(v, 1);
        let s = _mm_add_ps(lo, hi);
        let s = _mm_add_ps(s, _mm_movehl_ps(s, s));
        let s = _mm_add_ss(s, _mm_shuffle_ps(s, s, 1));
        _mm_cvtss_f32(s)
    }

    /// Sum of products of 32 signed bytes, as 8 i32 lanes in f32.
    #[inline]
    #[target_feature(enable = "avx2,fma")]
    fn dot_i8x32(w: __m256i, x: __m256i) -> __m256 {
        let aw = _mm256_sign_epi8(w, w);
        let sx = _mm256_sign_epi8(x, w);
        let p16 = _mm256_maddubs_epi16(aw, sx);
        let p32 = _mm256_madd_epi16(p16, _mm256_set1_epi16(1));
        _mm256_cvtepi32_ps(p32)
    }

    #[inline]
    fn half(b: &[u8]) -> f32 {
        super::f16_to_f32(u16::from_le_bytes([b[0], b[1]]))
    }

    /// # Safety
    /// The CPU must support AVX2 and FMA. `row` holds whole Q8_0 blocks and `qx`
    /// at least as many.
    #[target_feature(enable = "avx2,fma")]
    pub unsafe fn dot_q8(row: &[u8], qx: &QVec) -> f32 {
        let mut acc = _mm256_setzero_ps();
        let n = (row.len() / 34).min(qx.d.len());
        for i in 0..n {
            let b = &row[i * 34..i * 34 + 34];
            let xs = &qx.q[i * QK..i * QK + QK];
            // SAFETY: b[2..34] and xs are 32 bytes each; loadu has no alignment need.
            let (w, x) = unsafe {
                (
                    _mm256_loadu_si256(b[2..].as_ptr().cast()),
                    _mm256_loadu_si256(xs.as_ptr().cast()),
                )
            };
            let d = _mm256_set1_ps(half(b) * qx.d[i]);
            acc = _mm256_fmadd_ps(d, dot_i8x32(w, x), acc);
        }
        hsum(acc)
    }

    /// # Safety
    /// As [`dot_q8`], for Q4_0 blocks.
    #[target_feature(enable = "avx2,fma")]
    pub unsafe fn dot_q4(row: &[u8], qx: &QVec) -> f32 {
        let mut acc = _mm256_setzero_ps();
        let n = (row.len() / 18).min(qx.d.len());
        let mask = _mm_set1_epi8(0x0f);
        let eight = _mm256_set1_epi8(8);
        for i in 0..n {
            let b = &row[i * 18..i * 18 + 18];
            let xs = &qx.q[i * QK..i * QK + QK];
            // SAFETY: b[2..18] is 16 bytes, xs is 32; loadu has no alignment need.
            let (packed, x) = unsafe {
                (
                    _mm_loadu_si128(b[2..].as_ptr().cast()),
                    _mm256_loadu_si256(xs.as_ptr().cast()),
                )
            };
            let lo = _mm_and_si128(packed, mask);
            let hi = _mm_and_si128(_mm_srli_epi16(packed, 4), mask);
            let w = _mm256_sub_epi8(_mm256_set_m128i(hi, lo), eight);
            let d = _mm256_set1_ps(half(b) * qx.d[i]);
            acc = _mm256_fmadd_ps(d, dot_i8x32(w, x), acc);
        }
        hsum(acc)
    }

    /// # Safety
    /// The CPU must support AVX2, FMA and F16C.
    #[target_feature(enable = "avx2,fma,f16c")]
    pub unsafe fn dot_f16(row: &[u8], x: &[f32]) -> f32 {
        let n = (row.len() / 2).min(x.len());
        let mut acc = _mm256_setzero_ps();
        let mut i = 0;
        while i + 8 <= n {
            // SAFETY: 8 halves (16 bytes) and 8 floats are in bounds.
            let (h, v) = unsafe {
                (
                    _mm_loadu_si128(row[i * 2..].as_ptr().cast()),
                    _mm256_loadu_ps(x[i..].as_ptr()),
                )
            };
            acc = _mm256_fmadd_ps(_mm256_cvtph_ps(h), v, acc);
            i += 8;
        }
        let mut s = hsum(acc);
        while i < n {
            s += half(&row[i * 2..]) * x[i];
            i += 1;
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn lcg(seed: &mut u64) -> f32 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((*seed >> 33) as f32 / (1u64 << 31) as f32) * 2.0 - 1.0
    }

    fn q8_row(vals: &[f32]) -> Vec<u8> {
        let mut out = Vec::new();
        for b in vals.as_chunks::<QK>().0.iter() {
            let amax = b.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            let d = amax / 127.0;
            out.extend_from_slice(&f32_to_f16(d).to_le_bytes());
            for v in b {
                out.push((v / d).round() as i8 as u8);
            }
        }
        out
    }

    fn q4_row(vals: &[f32]) -> Vec<u8> {
        let mut out = Vec::new();
        for b in vals.as_chunks::<QK>().0.iter() {
            let max = b
                .iter()
                .fold(0.0f32, |a, &v| if v.abs() > a.abs() { v } else { a });
            let d = max / -8.0;
            out.extend_from_slice(&f32_to_f16(d).to_le_bytes());
            let q = |v: f32| ((v / d + 8.5) as i32).clamp(0, 15) as u8;
            for j in 0..16 {
                out.push(q(b[j]) | (q(b[j + 16]) << 4));
            }
        }
        out
    }

    #[test]
    fn half_conversions() {
        for (h, f) in [
            (0x3c00u16, 1.0f32),
            (0xc000, -2.0),
            (0x0000, 0.0),
            (0x7bff, 65504.0),
            (0x0001, 5.9604645e-8),
            (0x3555, 0.33325195),
        ] {
            assert_eq!(f16_to_f32(h), f, "{h:#x}");
            assert_eq!(f32_to_f16(f), h, "{f}");
        }
        assert!(f16_to_f32(0x7e00).is_nan());
        assert_eq!(f16_to_f32(0x7c00), f32::INFINITY);
        // Every finite half survives a round trip.
        for h in 0..=0xffffu16 {
            let f = f16_to_f32(h);
            if f.is_finite() {
                assert_eq!(f32_to_f16(f), h, "{h:#x}");
            }
        }
    }

    #[test]
    fn dequant_matches_layout() {
        let mut s = 7;
        let vals: Vec<f32> = (0..64).map(|_| lcg(&mut s)).collect();
        let q8 = q8_row(&vals);
        let m = Mat {
            ty: TensorType::Q8_0,
            cols: 64,
            rows: 1,
            data: &q8,
        };
        let mut out = vec![0.0; 64];
        m.dequant_row(0, &mut out);
        for (a, b) in out.iter().zip(&vals) {
            assert!((a - b).abs() < 0.01, "{a} {b}");
        }
        let q4 = q4_row(&vals);
        let m = Mat {
            ty: TensorType::Q4_0,
            cols: 64,
            rows: 1,
            data: &q4,
        };
        m.dequant_row(0, &mut out);
        for (a, b) in out.iter().zip(&vals) {
            assert!((a - b).abs() < 0.15, "{a} {b}");
        }
    }

    #[test]
    fn kernels_agree_with_float_maths() {
        let mut s = 11;
        for n in [32usize, 64, 576, 1536] {
            let w: Vec<f32> = (0..n).map(|_| lcg(&mut s)).collect();
            let x: Vec<f32> = (0..n).map(|_| lcg(&mut s) * 3.0).collect();
            let exact: f32 = w.iter().zip(&x).map(|(a, b)| a * b).sum();
            let mut qx = QVec::default();
            qx.quantize(&x);
            let q8 = q8_row(&w);
            let q4 = q4_row(&w);
            let f16: Vec<u8> = w
                .iter()
                .flat_map(|v| f32_to_f16(*v).to_le_bytes())
                .collect();
            let scale = (n as f32).sqrt();
            for k in [Kernels::SCALAR, Kernels::detect()] {
                assert!(
                    (k.dot_q8(&q8, &qx) - exact).abs() < 0.05 * scale,
                    "q8 n={n}"
                );
                assert!((k.dot_q4(&q4, &qx) - exact).abs() < 0.5 * scale, "q4 n={n}");
                assert!(
                    (k.dot_f16(&f16, &x) - exact).abs() < 0.01 * scale,
                    "f16 n={n}"
                );
            }
            // SIMD and scalar agree closely (same integer sums, different float order).
            let (a, b) = (Kernels::SCALAR, Kernels::detect());
            assert!((a.dot_q8(&q8, &qx) - b.dot_q8(&q8, &qx)).abs() < 1e-3 * scale);
            assert!((a.dot_q4(&q4, &qx) - b.dot_q4(&q4, &qx)).abs() < 1e-3 * scale);
            assert!((a.dot_f16(&f16, &x) - b.dot_f16(&f16, &x)).abs() < 1e-3 * scale);
        }
    }

    #[test]
    fn extreme_values_agree() {
        // -128 and 127 everywhere: the sign trick must not overflow.
        let mut row = vec![0u8; 34];
        row[..2].copy_from_slice(&f32_to_f16(1.0).to_le_bytes());
        for b in &mut row[2..] {
            *b = 0x80; // -128
        }
        let qx = QVec {
            d: vec![1.0],
            q: vec![-127; 32],
        };
        let want = 128.0 * 127.0 * 32.0;
        assert_eq!(dot_q8_scalar(&row, &qx), want);
        assert_eq!(Kernels::detect().dot_q8(&row, &qx), want);
    }

    proptest::proptest! {
        #[test]
        fn simd_matches_scalar(seed in 0u64..10_000, blocks in 1usize..20) {
            let mut s = seed;
            let n = blocks * QK;
            let x: Vec<f32> = (0..n).map(|_| lcg(&mut s) * 10.0).collect();
            let mut qx = QVec::default();
            qx.quantize(&x);
            let q8: Vec<u8> = (0..blocks * 34).map(|_| (lcg(&mut s) * 127.0) as i8 as u8).collect();
            let q4: Vec<u8> = (0..blocks * 18).map(|_| (lcg(&mut s) * 255.0) as u8).collect();
            let fix = |mut r: Vec<u8>, step: usize| { for b in r.chunks_exact_mut(step) { b[..2].copy_from_slice(&f32_to_f16(0.01).to_le_bytes()); } r };
            let (q8, q4) = (fix(q8, 34), fix(q4, 18));
            let k = Kernels::detect();
            let tol = 1e-3 * (1.0 + dot_q8_scalar(&q8, &qx).abs());
            proptest::prop_assert!((k.dot_q8(&q8, &qx) - dot_q8_scalar(&q8, &qx)).abs() <= tol);
            let tol = 1e-3 * (1.0 + dot_q4_scalar(&q4, &qx).abs());
            proptest::prop_assert!((k.dot_q4(&q4, &qx) - dot_q4_scalar(&q4, &qx)).abs() <= tol);
        }
    }
}
