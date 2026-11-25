//! The engine on the real default model (skipped, with a note, when it isn't
//! cached: `cargo xtask fetch-models`).

use nexos_gguf::Gguf;
use nexos_infer::quant::Kernels;
use nexos_infer::{GenOptions, InferenceProvider, Local, Message, Model, Role};

fn cached(file: &str) -> Option<Vec<u8>> {
    let p = format!("{}/.cache/nexos/models/{file}", std::env::var("HOME").ok()?);
    match std::fs::read(&p) {
        Ok(b) => Some(b),
        Err(_) => {
            eprintln!("skipped: {p} not cached (cargo xtask fetch-models)");
            None
        }
    }
}

const Q8: &str = "SmolLM2-135M-Instruct-Q8_0.gguf";

fn ask(p: &mut Local<'_>, q: &str, max: usize) -> String {
    let chat = [
        Message::new(Role::System, "You are a helpful assistant."),
        Message::new(Role::User, q),
    ];
    let mut out = String::new();
    let t = std::time::Instant::now();
    let st = p
        .generate(
            &chat,
            &GenOptions {
                max_tokens: max,
                ..GenOptions::default()
            },
            &mut |s| {
                out.push_str(s);
                true
            },
        )
        .unwrap();
    let secs = t.elapsed().as_secs_f64();
    eprintln!(
        "Q: {q}\nA: {out}\n   [{} prompt + {} tokens, {:?}, {:.1} tok/s]",
        st.prompt_tokens,
        st.tokens,
        st.stop,
        (st.prompt_tokens + st.tokens) as f64 / secs
    );
    out
}

#[test]
fn answers_simple_questions() {
    let Some(b) = cached(Q8) else { return };
    let g = Gguf::parse(&b).unwrap();
    let m = Model::load(&g, Kernels::detect()).unwrap();
    eprintln!("{} avx2={}", m.name, m.kernels.is_avx2());
    let mut p = Local::new(m, 1024);
    let a = ask(&mut p, "What is the capital of France?", 40);
    assert!(a.contains("Paris"), "{a}");
    let a = ask(&mut p, "Write one short sentence about the sun.", 60);
    assert!(a.to_lowercase().contains("sun"), "{a}");
}

#[test]
fn tokenizer_round_trips() {
    let Some(b) = cached(Q8) else { return };
    let g = Gguf::parse(&b).unwrap();
    let m = Model::load(&g, Kernels::SCALAR).unwrap();
    assert_eq!(m.tok.decode(&m.tok.encode("a\u{4}b")), "ab");
    for s in [
        "Hello world",
        "Find large files in Documents",
        "naïve café — 2026!\n\n  x",
        "<|im_start|>user",
        "日本語",
    ] {
        let ids = m.tok.encode(s);
        assert_eq!(m.tok.decode(&ids), s);
        eprintln!("{s:?} -> {ids:?}");
    }
    // Words are single tokens; special-token text is not special.
    assert_eq!(m.tok.encode("Hello").len(), 1);
    let ids = m.tok.encode("<|im_start|>");
    assert!(ids.iter().all(|&i| !m.tok.is_special(i)));
}

const F16: &str = "SmolLM2-135M-Instruct-f16.gguf";

const TEXT: &str = "The library opens at nine in the morning and closes at six in the evening. \
Visitors can borrow up to five books at a time, and most books may be kept for three weeks. \
If you need a book for longer, you can renew it at the front desk or online. \
Children's books are on the ground floor, next to the reading room.";

/// Next-token scores at every position of `ids`, teacher-forced.
fn all_logits(m: &Model<'_>, ids: &[u32]) -> Vec<Vec<f32>> {
    let mut s = nexos_infer::Session::new(m, ids.len() + 1);
    ids.iter()
        .map(|&t| s.step(m, t, true).unwrap().to_vec())
        .collect()
}

fn argmax(v: &[f32]) -> usize {
    v.iter()
        .enumerate()
        .fold((0, f32::MIN), |b, (i, &x)| if x > b.1 { (i, x) } else { b })
        .0
}

/// Two independent exports of the same weights (F16 and Q8_0), and the
/// scalar and AVX2 kernels, must predict the same next tokens.
#[test]
fn exports_and_kernels_agree() {
    let (Some(q8), Some(f16)) = (cached(Q8), cached(F16)) else {
        return;
    };
    let (gq, gf) = (Gguf::parse(&q8).unwrap(), Gguf::parse(&f16).unwrap());
    let mq = Model::load(&gq, Kernels::detect()).unwrap();
    let mf = Model::load(&gf, Kernels::detect()).unwrap();
    let ms = Model::load(&gq, Kernels::SCALAR).unwrap();
    let ids = mq.tok.encode(TEXT);
    let (lq, lf, ls) = (
        all_logits(&mq, &ids),
        all_logits(&mf, &ids),
        all_logits(&ms, &ids),
    );
    let n = ids.len();
    let top_qf = (0..n).filter(|&i| argmax(&lq[i]) == argmax(&lf[i])).count();
    let top_qs = (0..n).filter(|&i| argmax(&lq[i]) == argmax(&ls[i])).count();
    eprintln!("{n} positions: next-token agreement Q8_0 vs F16 {top_qf}, AVX2 vs scalar {top_qs}");
    assert!(
        top_qf * 100 >= n * 90,
        "Q8_0 and F16 disagree too often: {top_qf}/{n}"
    );
    // Through 30 layers, last-bit float differences can flip an activation's
    // 8-bit rounding and grow; the kernels themselves are compared exactly below.
    assert!(
        top_qs * 100 >= n * 95,
        "AVX2 and scalar disagree: {top_qs}/{n}"
    );
    for name in [
        "blk.0.attn_q.weight",
        "blk.7.ffn_down.weight",
        "token_embd.weight",
    ] {
        let t = gq.tensor(name).unwrap();
        let m = nexos_infer::quant::Mat {
            ty: t.ty,
            cols: t.dims[0] as usize,
            rows: t.dims[1] as usize,
            data: gq.data(t),
        };
        let mut s = 5u64;
        let x: Vec<f32> = (0..m.cols)
            .map(|_| {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
                ((s >> 40) as f32 / 16_777_216.0) - 0.5
            })
            .collect();
        let mut q = nexos_infer::quant::QVec::default();
        q.quantize(&x);
        let (mut a, mut b) = (vec![0.0; m.rows], vec![0.0; m.rows]);
        m.matvec(&x, &q, &mut a, Kernels::SCALAR);
        m.matvec(&x, &q, &mut b, Kernels::detect());
        let gap = a
            .iter()
            .zip(&b)
            .map(|(x, y)| (x - y).abs() / (1.0 + x.abs()))
            .fold(0.0f32, f32::max);
        assert!(gap < 1e-5, "{name}: kernels differ by {gap}");
    }
}

/// Real text must be far more predictable than the same words shuffled: a
/// broken model scores both alike.
#[test]
fn perplexity_is_sane() {
    let Some(b) = cached(Q8) else { return };
    let g = Gguf::parse(&b).unwrap();
    let m = Model::load(&g, Kernels::detect()).unwrap();
    let ids = m.tok.encode(TEXT);
    let mut words: Vec<&str> = TEXT.split(' ').collect();
    // A fixed shuffle (reverse pairs and interleave).
    let half = words.len() / 2;
    let (a, b2) = words.split_at_mut(half);
    let mut mixed: Vec<&str> = Vec::new();
    for (x, y) in a.iter().rev().zip(b2.iter()) {
        mixed.push(y);
        mixed.push(x);
    }
    let shuffled = mixed.join(" ");
    let mut p = Local::new(m, 512);
    let real = p.nll(&ids).exp();
    let ids2 = p.model.tok.encode(&shuffled);
    let mixed = p.nll(&ids2).exp();
    eprintln!("perplexity: text {real:.1}, shuffled {mixed:.1}");
    assert!(real < 20.0, "perplexity {real}");
    assert!(mixed > real * 4.0, "shuffled {mixed} vs {real}");
}
