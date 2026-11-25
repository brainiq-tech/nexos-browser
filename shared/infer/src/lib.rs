//! Local LLM inference for NexOS (ADR-0015 §1): Llama-family GGUF models
//! (F32/F16/BF16/Q8_0/Q4_0), GPT-2 byte-level BPE, ChatML prompts, greedy or
//! sampled decoding, and the [`InferenceProvider`] interface the assistant
//! talks to.
//!
//! `no_std` + `alloc`; the same code runs in host tests and in NexOS. The only
//! `unsafe` is the AVX2 kernels in [`quant`] (and SSE `sqrt`).

#![no_std]

extern crate alloc;

pub mod model;
pub mod quant;
pub mod tokenizer;

use alloc::string::String;
use alloc::vec::Vec;

pub use model::{Config, LoadError, Model, Session};

/// Who said a chat message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Instructions to the model.
    System,
    /// The person.
    User,
    /// The model.
    Assistant,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

/// One chat message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Who said it.
    pub role: Role,
    /// What was said.
    pub text: String,
}

impl Message {
    /// A message.
    #[must_use]
    pub fn new(role: Role, text: &str) -> Message {
        Message {
            role,
            text: text.into(),
        }
    }
}

/// How to pick tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GenOptions {
    /// Most tokens to produce.
    pub max_tokens: usize,
    /// 0 for greedy (always the most likely token).
    pub temperature: f32,
    /// Nucleus sampling cut-off (1.0 = off).
    pub top_p: f32,
    /// Penalty for tokens already produced (1.0 = off).
    pub repeat_penalty: f32,
    /// Random seed (sampling only).
    pub seed: u64,
}

impl Default for GenOptions {
    fn default() -> GenOptions {
        GenOptions {
            max_tokens: 256,
            temperature: 0.0,
            top_p: 1.0,
            repeat_penalty: 1.1,
            seed: 1,
        }
    }
}

/// What a generation did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GenStats {
    /// Prompt tokens.
    pub prompt_tokens: usize,
    /// Tokens produced.
    pub tokens: usize,
    /// Why it stopped.
    pub stop: Stop,
}

/// Why generation stopped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stop {
    /// The model ended its answer.
    #[default]
    End,
    /// `max_tokens` reached.
    Length,
    /// The context is full.
    Context,
    /// The caller asked to stop.
    Cancelled,
}

/// Why a generation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InferError {
    /// The prompt doesn't fit in the context.
    PromptTooLong {
        /// Prompt tokens.
        tokens: usize,
        /// Context size.
        ctx: usize,
    },
    /// The provider isn't available (no model loaded, service gone).
    Unavailable(String),
}

/// Anything that can answer a chat: the local engine, the `ai` service seen
/// from an app, or a scripted stand-in in tests.
pub trait InferenceProvider {
    /// A name to show (model and quantisation).
    fn name(&self) -> String;
    /// Answers `chat`, calling `on_text` with each piece of text as it is
    /// produced; `on_text` returns false to stop.
    fn generate(
        &mut self,
        chat: &[Message],
        opts: &GenOptions,
        on_text: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenStats, InferError>;
}

/// Builds a ChatML prompt (`<|im_start|>role\n…<|im_end|>\n`) ending with an
/// open assistant turn. Special tokens are inserted by id; message text never
/// becomes one.
#[must_use]
pub fn chatml(tok: &tokenizer::Tokenizer, chat: &[Message]) -> Option<Vec<u32>> {
    let start = tok.special("<|im_start|>")?;
    let end = tok.special("<|im_end|>")?;
    let mut out = Vec::new();
    for m in chat {
        out.push(start);
        out.extend(tok.encode(m.role.name()));
        out.extend(tok.encode("\n"));
        out.extend(tok.encode(&m.text));
        out.push(end);
        out.extend(tok.encode("\n"));
    }
    out.push(start);
    out.extend(tok.encode("assistant\n"));
    Some(out)
}

/// A small, fast random generator for sampling (xorshift64*).
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    /// A generator from `seed` (0 is replaced).
    #[must_use]
    pub fn new(seed: u64) -> Rng {
        Rng(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }
    /// A float in [0, 1).
    pub fn next_f32(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let v = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d);
        (v >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Picks the next token from `logits` (modified in place by the penalty).
pub fn sample(logits: &mut [f32], recent: &[u32], o: &GenOptions, rng: &mut Rng) -> u32 {
    if o.repeat_penalty != 1.0 {
        for &t in recent {
            if let Some(l) = logits.get_mut(t as usize) {
                *l = if *l > 0.0 {
                    *l / o.repeat_penalty
                } else {
                    *l * o.repeat_penalty
                };
            }
        }
    }
    let argmax = || {
        logits
            .iter()
            .enumerate()
            .fold((0usize, f32::NEG_INFINITY), |b, (i, &v)| {
                if v > b.1 { (i, v) } else { b }
            })
            .0 as u32
    };
    if o.temperature <= 0.0 {
        return argmax();
    }
    let max = logits.iter().fold(f32::NEG_INFINITY, |a, &b| a.max(b));
    let mut probs: Vec<(u32, f32)> = logits
        .iter()
        .enumerate()
        .map(|(i, &l)| (i as u32, model::exp((l - max) / o.temperature)))
        .filter(|p| p.1 > 1e-8)
        .collect();
    probs.sort_unstable_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(core::cmp::Ordering::Equal));
    let total: f32 = probs.iter().map(|p| p.1).sum();
    let mut keep = probs.len();
    let mut acc = 0.0;
    for (i, p) in probs.iter().enumerate() {
        acc += p.1 / total;
        if acc >= o.top_p {
            keep = i + 1;
            break;
        }
    }
    let probs = &probs[..keep];
    let total: f32 = probs.iter().map(|p| p.1).sum();
    let mut r = rng.next_f32() * total;
    for p in probs {
        r -= p.1;
        if r <= 0.0 {
            return p.0;
        }
    }
    probs.last().map_or_else(argmax, |p| p.0)
}

/// The engine as an [`InferenceProvider`]: a model plus one session.
#[derive(Debug)]
pub struct Local<'a> {
    /// The model.
    pub model: Model<'a>,
    /// The session (its cache is reused across calls when the prompt extends
    /// the previous one).
    pub session: Session,
    history: Vec<u32>,
}

impl<'a> Local<'a> {
    /// Wraps a model with a session of `ctx` tokens.
    #[must_use]
    pub fn new(model: Model<'a>, ctx: usize) -> Local<'a> {
        let session = Session::new(&model, ctx);
        Local {
            model,
            session,
            history: Vec::new(),
        }
    }

    /// Runs `prompt` through the model (reusing the cached prefix) and
    /// generates, streaming text to `on_text`.
    pub fn generate_tokens(
        &mut self,
        prompt: &[u32],
        opts: &GenOptions,
        on_text: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenStats, InferError> {
        let ctx = self.session.ctx;
        if prompt.len() + 1 > ctx {
            return Err(InferError::PromptTooLong {
                tokens: prompt.len(),
                ctx,
            });
        }
        // Reuse the cache for the shared prefix (but always recompute the last
        // prompt token, for its logits).
        let shared = self
            .history
            .iter()
            .zip(prompt)
            .take_while(|(a, b)| a == b)
            .count()
            .min(prompt.len() - 1)
            .min(self.session.pos);
        self.session.pos = shared;
        self.history.truncate(shared);
        let m = &self.model;
        for (i, &t) in prompt.iter().enumerate().skip(shared) {
            let last = i + 1 == prompt.len();
            self.session.step(m, t, last);
            self.history.push(t);
        }
        let mut stats = GenStats {
            prompt_tokens: prompt.len(),
            ..GenStats::default()
        };
        let mut rng = Rng::new(opts.seed);
        let mut text = tokenizer::Utf8Stream::default();
        let end_turn = m.tok.special("<|im_end|>");
        let mut logits: Vec<f32> = self.session.last_logits().to_vec();
        loop {
            let recent_from = self.history.len().saturating_sub(64);
            let next = sample(&mut logits, &self.history[recent_from..], opts, &mut rng);
            if Some(next) == m.tok.eos || Some(next) == end_turn || m.tok.is_special(next) {
                stats.stop = Stop::End;
                break;
            }
            stats.tokens += 1;
            let piece = text.push(&m.tok, next);
            if !piece.is_empty() && !on_text(&piece) {
                stats.stop = Stop::Cancelled;
                break;
            }
            if stats.tokens >= opts.max_tokens {
                stats.stop = Stop::Length;
                break;
            }
            match self.session.step(m, next, true) {
                Some(l) => {
                    logits.clear();
                    logits.extend_from_slice(l);
                    self.history.push(next);
                }
                None => {
                    stats.stop = Stop::Context;
                    break;
                }
            }
        }
        Ok(stats)
    }

    /// Average negative log-likelihood (nats per token) of `tokens` given the
    /// tokens before each, from a fresh session. For perplexity checks.
    pub fn nll(&mut self, tokens: &[u32]) -> f64 {
        self.session.reset();
        self.history.clear();
        let mut total = 0.0f64;
        let mut n = 0;
        for w in tokens.windows(2) {
            let Some(l) = self.session.step(&self.model, w[0], true) else {
                break;
            };
            let max = l.iter().fold(f32::NEG_INFINITY, |a, &b| a.max(b));
            let z: f64 = l.iter().map(|&v| f64::from(model::exp(v - max))).sum();
            let p = f64::from(model::exp(l[w[1] as usize] - max)) / z;
            total -= ln(p);
            n += 1;
        }
        self.session.reset();
        if n == 0 { 0.0 } else { total / n as f64 }
    }
}

/// Natural log for p in (0, 1], without std.
fn ln(x: f64) -> f64 {
    if x <= 0.0 {
        return 1e9;
    }
    let bits = x.to_bits();
    let e = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let m = f64::from_bits((bits & !(0x7ff << 52)) | (1023 << 52));
    let z = (m - 1.0) / (m + 1.0);
    let z2 = z * z;
    let (mut term, mut s) = (z, 0.0);
    for i in 0..40 {
        s += term / (2 * i + 1) as f64;
        term *= z2;
    }
    2.0 * s + e as f64 * core::f64::consts::LN_2
}

impl InferenceProvider for Local<'_> {
    fn name(&self) -> String {
        alloc::format!(
            "{} ({})",
            self.model.name,
            self.model.weight_format().name()
        )
    }

    fn generate(
        &mut self,
        chat: &[Message],
        opts: &GenOptions,
        on_text: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenStats, InferError> {
        let prompt = chatml(&self.model.tok, chat)
            .ok_or_else(|| InferError::Unavailable("the model has no chat tokens".into()))?;
        self.generate_tokens(&prompt, opts, on_text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greedy_and_penalty() {
        let o = GenOptions {
            repeat_penalty: 1.0,
            ..GenOptions::default()
        };
        let mut l = [0.1, 2.0, 1.5];
        assert_eq!(sample(&mut l, &[], &o, &mut Rng::new(1)), 1);
        let o = GenOptions {
            repeat_penalty: 2.0,
            ..o
        };
        let mut l = [0.1, 2.0, 1.5];
        assert_eq!(sample(&mut l, &[1], &o, &mut Rng::new(1)), 2);
    }

    #[test]
    fn sampling_follows_probabilities() {
        let o = GenOptions {
            temperature: 1.0,
            repeat_penalty: 1.0,
            ..GenOptions::default()
        };
        let mut rng = Rng::new(42);
        let mut counts = [0u32; 2];
        for _ in 0..4000 {
            let mut l = [0.0f32, 1.0986123]; // p = 0.25, 0.75
            counts[sample(&mut l, &[], &o, &mut rng) as usize] += 1;
        }
        assert!((800..1200).contains(&counts[0]), "{counts:?}");
        // top_p small keeps only the best.
        let o = GenOptions { top_p: 0.1, ..o };
        for _ in 0..100 {
            let mut l = [0.0f32, 1.0986123];
            assert_eq!(sample(&mut l, &[], &o, &mut rng), 1);
        }
    }

    #[test]
    fn ln_is_accurate() {
        for x in [1.0f64, 0.5, 1e-3, 0.9999, 1e-12] {
            assert!((ln(x) - x.ln()).abs() < 1e-10, "{x}");
        }
    }
}
