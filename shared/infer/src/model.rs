//! The Llama-family transformer: RMSNorm, RoPE (adjacent pairs, as GGUF
//! stores Llama weights), grouped-query attention, SwiGLU, tied or separate
//! output head. One token at a time, with a KV cache.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use nexos_gguf::{Gguf, TensorType};

use crate::quant::{Kernels, Mat, QVec};

/// Why a model can't be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// The file isn't GGUF, or is damaged.
    File(nexos_gguf::Error),
    /// An architecture other than `llama`.
    Architecture(String),
    /// A required setting is missing or out of range.
    Config(&'static str),
    /// A required tensor is missing.
    Missing(String),
    /// A tensor has the wrong shape.
    Shape(String),
    /// A tensor format the engine can't compute with.
    Format(String, &'static str),
    /// The tokenizer can't be used.
    Tokenizer(crate::tokenizer::TokError),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::File(e) => write!(f, "model file: {e}"),
            LoadError::Architecture(a) => {
                write!(f, "the {a} architecture isn't supported (llama is)")
            }
            LoadError::Config(k) => write!(f, "model setting {k} is missing or out of range"),
            LoadError::Missing(t) => write!(f, "tensor {t} is missing"),
            LoadError::Shape(t) => write!(f, "tensor {t} has the wrong shape"),
            LoadError::Format(t, ty) => write!(f, "tensor {t} is {ty}, which isn't supported yet"),
            LoadError::Tokenizer(e) => write!(f, "tokenizer: {e:?}"),
        }
    }
}

/// Model dimensions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// Embedding width.
    pub dim: usize,
    /// Feed-forward width.
    pub hidden: usize,
    /// Transformer blocks.
    pub layers: usize,
    /// Query heads.
    pub heads: usize,
    /// Key/value heads.
    pub kv_heads: usize,
    /// Vocabulary size.
    pub vocab: usize,
    /// Longest context the model was trained for.
    pub train_ctx: usize,
    /// RMSNorm epsilon.
    pub eps: f32,
    /// RoPE base frequency.
    pub rope_base: f32,
    /// Dimensions per head that RoPE rotates.
    pub rope_dims: usize,
}

impl Config {
    /// Dimensions per head.
    #[must_use]
    pub fn head_dim(&self) -> usize {
        self.dim / self.heads
    }
    /// Key/value width.
    #[must_use]
    pub fn kv_dim(&self) -> usize {
        self.kv_heads * self.head_dim()
    }
}

#[derive(Debug)]
struct Layer<'a> {
    attn_norm: Vec<f32>,
    q: Mat<'a>,
    k: Mat<'a>,
    v: Mat<'a>,
    o: Mat<'a>,
    ffn_norm: Vec<f32>,
    gate: Mat<'a>,
    up: Mat<'a>,
    down: Mat<'a>,
}

/// A loaded model: tensors borrowed from the file's bytes.
#[derive(Debug)]
pub struct Model<'a> {
    /// Dimensions.
    pub cfg: Config,
    /// The tokenizer.
    pub tok: crate::tokenizer::Tokenizer,
    embed: Mat<'a>,
    layers: Vec<Layer<'a>>,
    out_norm: Vec<f32>,
    output: Mat<'a>,
    /// The kernels in use.
    pub kernels: Kernels,
    /// The model's name from its metadata.
    pub name: String,
}

fn mat<'a>(g: &Gguf<'a>, name: &str, cols: usize, rows: usize) -> Result<Mat<'a>, LoadError> {
    let t = g
        .tensor(name)
        .ok_or_else(|| LoadError::Missing(name.into()))?;
    if t.n_dims > 2 || t.dims[0] != cols as u64 || t.dims[1] != rows as u64 {
        return Err(LoadError::Shape(name.into()));
    }
    if !Mat::supported(t.ty) {
        return Err(LoadError::Format(name.into(), t.ty.name()));
    }
    Ok(Mat {
        ty: t.ty,
        cols,
        rows,
        data: g.data(t),
    })
}

fn vector(g: &Gguf<'_>, name: &str, n: usize) -> Result<Vec<f32>, LoadError> {
    let m = mat(g, name, n, 1)?;
    let mut v = vec![0.0; n];
    m.dequant_row(0, &mut v);
    Ok(v)
}

impl<'a> Model<'a> {
    /// Loads a model from a parsed GGUF file, checking every shape.
    pub fn load(g: &Gguf<'a>, kernels: Kernels) -> Result<Model<'a>, LoadError> {
        let arch = g.str("general.architecture").unwrap_or("");
        if arch != "llama" {
            return Err(LoadError::Architecture(arch.into()));
        }
        let get = |k: &'static str, max: u64| -> Result<usize, LoadError> {
            match g.uint(k) {
                Some(v) if v > 0 && v <= max => Ok(v as usize),
                _ => Err(LoadError::Config(k)),
            }
        };
        let dim = get("llama.embedding_length", 16_384)?;
        let heads = get("llama.attention.head_count", 256)?;
        let kv_heads = get("llama.attention.head_count_kv", 256).unwrap_or(heads);
        if !dim.is_multiple_of(heads) || !heads.is_multiple_of(kv_heads) || !dim.is_multiple_of(32)
        {
            return Err(LoadError::Config("llama.attention.head_count"));
        }
        let head_dim = dim / heads;
        let cfg = Config {
            dim,
            hidden: get("llama.feed_forward_length", 65_536)?,
            layers: get("llama.block_count", 512)?,
            heads,
            kv_heads,
            vocab: 0,
            train_ctx: get("llama.context_length", 1 << 20).unwrap_or(2048),
            eps: g
                .float("llama.attention.layer_norm_rms_epsilon")
                .unwrap_or(1e-5) as f32,
            rope_base: g.float("llama.rope.freq_base").unwrap_or(10_000.0) as f32,
            rope_dims: g
                .uint("llama.rope.dimension_count")
                .map_or(head_dim, |v| v as usize),
        };
        if cfg.rope_dims > head_dim
            || !cfg.rope_dims.is_multiple_of(2)
            || !cfg.hidden.is_multiple_of(32)
        {
            return Err(LoadError::Config("llama.rope.dimension_count"));
        }
        let tok = crate::tokenizer::Tokenizer::from_gguf(g).map_err(LoadError::Tokenizer)?;
        let vocab = tok.len();
        let cfg = Config { vocab, ..cfg };
        let embed = mat(g, "token_embd.weight", dim, vocab)?;
        let output = if g.tensor("output.weight").is_some() {
            mat(g, "output.weight", dim, vocab)?
        } else {
            embed
        };
        let kv_dim = cfg.kv_dim();
        let mut layers = Vec::with_capacity(cfg.layers);
        for i in 0..cfg.layers {
            let n = |s: &str| alloc::format!("blk.{i}.{s}.weight");
            layers.push(Layer {
                attn_norm: vector(g, &n("attn_norm"), dim)?,
                q: mat(g, &n("attn_q"), dim, dim)?,
                k: mat(g, &n("attn_k"), dim, kv_dim)?,
                v: mat(g, &n("attn_v"), dim, kv_dim)?,
                o: mat(g, &n("attn_output"), dim, dim)?,
                ffn_norm: vector(g, &n("ffn_norm"), dim)?,
                gate: mat(g, &n("ffn_gate"), dim, cfg.hidden)?,
                up: mat(g, &n("ffn_up"), dim, cfg.hidden)?,
                down: mat(g, &n("ffn_down"), cfg.hidden, dim)?,
            });
        }
        let name = g
            .str("general.name")
            .or(g.str("general.basename"))
            .unwrap_or("unnamed model")
            .into();
        Ok(Model {
            cfg,
            tok,
            embed,
            layers,
            out_norm: vector(g, "output_norm.weight", dim)?,
            output,
            kernels,
            name,
        })
    }

    /// The weight format of the big matrices (for display).
    #[must_use]
    pub fn weight_format(&self) -> TensorType {
        self.layers.first().map_or(self.embed.ty, |l| l.q.ty)
    }

    /// Bytes of KV cache per token of context.
    #[must_use]
    pub fn kv_bytes_per_token(&self) -> usize {
        self.cfg.layers * self.cfg.kv_dim() * 2 * 4
    }
}

/// One conversation's state: the KV cache and scratch buffers.
#[derive(Debug)]
pub struct Session {
    /// Tokens processed so far.
    pub pos: usize,
    /// Context capacity.
    pub ctx: usize,
    k_cache: Vec<f32>,
    v_cache: Vec<f32>,
    x: Vec<f32>,
    h: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    att: Vec<f32>,
    attn_out: Vec<f32>,
    g: Vec<f32>,
    u: Vec<f32>,
    logits: Vec<f32>,
    qv: QVec,
    rope: Vec<f32>,
}

fn rmsnorm(out: &mut [f32], x: &[f32], w: &[f32], eps: f32) {
    let ss = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
    let s = 1.0 / libm_sqrt(ss + eps);
    for ((o, v), w) in out.iter_mut().zip(x).zip(w) {
        *o = v * s * w;
    }
}

/// `sqrt` without std (the user target has no libm).
#[must_use]
pub fn libm_sqrt(x: f32) -> f32 {
    #[cfg(target_arch = "x86_64")]
    {
        use core::arch::x86_64::{_mm_cvtss_f32, _mm_set_ss, _mm_sqrt_ss};
        // SAFETY: SSE is part of x86-64.
        unsafe { _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x))) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let mut g = if x > 1.0 { x / 2.0 } else { 1.0 };
        for _ in 0..30 {
            g = 0.5 * (g + x / g);
        }
        g
    }
}

/// e^x for the range softmax and SiLU need (|x| up to ~88), without std.
#[must_use]
pub fn exp(x: f32) -> f32 {
    if x < -87.0 {
        return 0.0;
    }
    if x > 88.0 {
        return f32::INFINITY;
    }
    // e^x = 2^(x·log2 e) = 2^n · 2^f, f in [-0.5, 0.5].
    let t = x * core::f32::consts::LOG2_E;
    let n = if t >= 0.0 {
        (t + 0.5) as i32
    } else {
        (t - 0.5) as i32
    };
    let f = (t - n as f32) * core::f32::consts::LN_2;
    // Taylor series to degree 7 on |f| <= 0.347: relative error < 2e-8.
    let p = 1.0
        + f * (1.0
            + f * (0.5
                + f * (1.0 / 6.0
                    + f * (1.0 / 24.0 + f * (1.0 / 120.0 + f * (1.0 / 720.0 + f / 5040.0))))));
    p * f32::from_bits(((n + 127) as u32) << 23)
}

/// sin and cos of `x` (any range), without std.
#[must_use]
pub fn sin_cos(x: f64) -> (f32, f32) {
    use core::f64::consts::{FRAC_PI_2, PI};
    // Reduce to [-pi, pi], then to [-pi/2, pi/2] with symmetry.
    let tau = 2.0 * PI;
    let k = (x / tau + if x >= 0.0 { 0.5 } else { -0.5 }) as i64;
    let mut r = x - k as f64 * tau;
    let mut cos_sign = 1.0;
    if r > FRAC_PI_2 {
        r = PI - r;
        cos_sign = -1.0;
    } else if r < -FRAC_PI_2 {
        r = -PI - r;
        cos_sign = -1.0;
    }
    let r2 = r * r;
    let mut s = r;
    let mut c = 1.0;
    let (mut ts, mut tc) = (r, 1.0);
    for i in 1..12 {
        let i = i as f64;
        ts *= -r2 / ((2.0 * i) * (2.0 * i + 1.0));
        tc *= -r2 / ((2.0 * i - 1.0) * (2.0 * i));
        s += ts;
        c += tc;
    }
    (s as f32, (c * cos_sign) as f32)
}

/// x^y for x > 0, without std.
fn powf64(x: f64, y: f64) -> f64 {
    // x^y = e^(y ln x), ln via the series of atanh around 1, after scaling by 2^k.
    let bits = x.to_bits();
    let e = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let m = f64::from_bits((bits & !(0x7ff << 52)) | (1023 << 52)); // [1, 2)
    let z = (m - 1.0) / (m + 1.0);
    let z2 = z * z;
    let mut term = z;
    let mut ln_m = 0.0;
    for i in 0..30 {
        ln_m += term / (2 * i + 1) as f64;
        term *= z2;
    }
    let ln_x = 2.0 * ln_m + e as f64 * core::f64::consts::LN_2;
    let t = y * ln_x;
    // e^t in f64: range-reduce by ln 2, then the series.
    let n = (t / core::f64::consts::LN_2).round_ties_even_nostd();
    let f = t - n * core::f64::consts::LN_2;
    let mut sum = 1.0;
    let mut term = 1.0;
    for i in 1..25 {
        term *= f / i as f64;
        sum += term;
    }
    sum * f64::from_bits(((n as i64 + 1023) as u64) << 52)
}

trait RoundNoStd {
    fn round_ties_even_nostd(self) -> f64;
}
impl RoundNoStd for f64 {
    fn round_ties_even_nostd(self) -> f64 {
        (if self >= 0.0 { self + 0.5 } else { self - 0.5 }) as i64 as f64
    }
}

impl Session {
    /// A fresh session for `model`, holding up to `ctx` tokens.
    #[must_use]
    pub fn new(model: &Model<'_>, ctx: usize) -> Session {
        let c = &model.cfg;
        let ctx = ctx.max(1);
        // RoPE inverse frequencies: base^(-2i/rope_dims).
        let rope = (0..c.rope_dims / 2)
            .map(|i| {
                powf64(
                    f64::from(c.rope_base),
                    -(2.0 * i as f64) / c.rope_dims as f64,
                ) as f32
            })
            .collect();
        Session {
            pos: 0,
            ctx,
            k_cache: vec![0.0; ctx * c.layers * c.kv_dim()],
            v_cache: vec![0.0; ctx * c.layers * c.kv_dim()],
            x: vec![0.0; c.dim],
            h: vec![0.0; c.dim],
            q: vec![0.0; c.dim],
            k: vec![0.0; c.kv_dim()],
            v: vec![0.0; c.kv_dim()],
            att: vec![0.0; ctx],
            attn_out: vec![0.0; c.dim],
            g: vec![0.0; c.hidden],
            u: vec![0.0; c.hidden],
            logits: vec![0.0; c.vocab],
            qv: QVec::default(),
            rope,
        }
    }

    /// Forgets everything (the cache is overwritten as it is refilled).
    pub fn reset(&mut self) {
        self.pos = 0;
    }

    /// The next-token scores from the last step that computed them.
    #[must_use]
    pub fn last_logits(&self) -> &[f32] {
        &self.logits
    }

    /// Whether the context is full.
    #[must_use]
    pub fn full(&self) -> bool {
        self.pos >= self.ctx
    }

    fn rope(&self, v: &mut [f32], heads: usize, head_dim: usize, rope_dims: usize) {
        let pos = self.pos as f64;
        for h in 0..heads {
            let base = h * head_dim;
            for (i, &f) in self.rope.iter().enumerate().take(rope_dims / 2) {
                let (s, c) = sin_cos(pos * f64::from(f));
                let (a, b) = (v[base + 2 * i], v[base + 2 * i + 1]);
                v[base + 2 * i] = a * c - b * s;
                v[base + 2 * i + 1] = a * s + b * c;
            }
        }
    }

    /// Runs one token. With `want_logits`, returns the next-token scores;
    /// otherwise (prompt tokens before the last) skips the output head.
    /// Returns `None` when the context is full.
    pub fn step(&mut self, m: &Model<'_>, token: u32, want_logits: bool) -> Option<&[f32]> {
        if self.full() {
            return None;
        }
        let c = m.cfg;
        let (kv_dim, hd) = (c.kv_dim(), c.head_dim());
        let token = (token as usize).min(c.vocab - 1);
        m.embed.dequant_row(token, &mut self.x);
        let group = c.heads / c.kv_heads;
        let scale = 1.0 / libm_sqrt(hd as f32);
        let k = m.kernels;
        for (l, layer) in m.layers.iter().enumerate() {
            rmsnorm(&mut self.h, &self.x, &layer.attn_norm, c.eps);
            self.qv.quantize(&self.h);
            layer.q.matvec(&self.h, &self.qv, &mut self.q, k);
            layer.k.matvec(&self.h, &self.qv, &mut self.k, k);
            layer.v.matvec(&self.h, &self.qv, &mut self.v, k);
            let mut q = core::mem::take(&mut self.q);
            let mut kk = core::mem::take(&mut self.k);
            self.rope(&mut q, c.heads, hd, c.rope_dims);
            self.rope(&mut kk, c.kv_heads, hd, c.rope_dims);
            self.q = q;
            self.k = kk;
            let layer_base = l * self.ctx * kv_dim;
            let at = layer_base + self.pos * kv_dim;
            self.k_cache[at..at + kv_dim].copy_from_slice(&self.k);
            self.v_cache[at..at + kv_dim].copy_from_slice(&self.v);
            let n = self.pos + 1;
            for h in 0..c.heads {
                let kvh = h / group;
                let qh = &self.q[h * hd..(h + 1) * hd];
                let att = &mut self.att[..n];
                for (t, a) in att.iter_mut().enumerate() {
                    let kt = &self.k_cache[layer_base + t * kv_dim + kvh * hd..][..hd];
                    *a = qh.iter().zip(kt).map(|(x, y)| x * y).sum::<f32>() * scale;
                }
                let max = att.iter().fold(f32::NEG_INFINITY, |a, &b| a.max(b));
                let mut sum = 0.0;
                for a in att.iter_mut() {
                    *a = exp(*a - max);
                    sum += *a;
                }
                let out = &mut self.attn_out[h * hd..(h + 1) * hd];
                out.fill(0.0);
                for (t, a) in att.iter().enumerate() {
                    let w = a / sum;
                    let vt = &self.v_cache[layer_base + t * kv_dim + kvh * hd..][..hd];
                    for (o, v) in out.iter_mut().zip(vt) {
                        *o += w * v;
                    }
                }
            }
            self.qv.quantize(&self.attn_out);
            layer.o.matvec(&self.attn_out, &self.qv, &mut self.h, k);
            for (x, h) in self.x.iter_mut().zip(&self.h) {
                *x += h;
            }
            rmsnorm(&mut self.h, &self.x, &layer.ffn_norm, c.eps);
            self.qv.quantize(&self.h);
            layer.gate.matvec(&self.h, &self.qv, &mut self.g, k);
            layer.up.matvec(&self.h, &self.qv, &mut self.u, k);
            for (g, u) in self.g.iter_mut().zip(&self.u) {
                *g = *g / (1.0 + exp(-*g)) * u;
            }
            self.qv.quantize(&self.g);
            layer.down.matvec(&self.g, &self.qv, &mut self.h, k);
            for (x, h) in self.x.iter_mut().zip(&self.h) {
                *x += h;
            }
        }
        self.pos += 1;
        if !want_logits {
            return Some(&[]);
        }
        rmsnorm(&mut self.h, &self.x, &m.out_norm, c.eps);
        self.qv.quantize(&self.h);
        m.output.matvec(&self.h, &self.qv, &mut self.logits, k);
        Some(&self.logits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maths_without_std() {
        for x in [-20.0f32, -1.0, 0.0, 0.5, 1.0, 10.0, 40.0] {
            let want = (x as f64).exp();
            let got = f64::from(exp(x));
            assert!(((got - want) / want).abs() < 1e-6, "exp {x}: {got} {want}");
        }
        for x in [0.0f64, 0.3, 1.0, 3.0, -2.0, 100.0, 1234.5, 8191.0 * 0.5] {
            let (s, c) = sin_cos(x);
            assert!((f64::from(s) - x.sin()).abs() < 1e-6, "sin {x}");
            assert!((f64::from(c) - x.cos()).abs() < 1e-6, "cos {x}");
        }
        for (x, y) in [
            (100_000.0f64, -0.03125f64),
            (10_000.0, -1.0),
            (2.0, 0.5),
            (100_000.0, -0.96875),
        ] {
            let want = x.powf(y);
            assert!(((powf64(x, y) - want) / want).abs() < 1e-12, "pow {x} {y}");
        }
        assert!((libm_sqrt(2.0) - core::f32::consts::SQRT_2).abs() < 1e-7);
    }
}
