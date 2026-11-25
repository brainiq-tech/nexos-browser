//! NexOS AI's local model: the models offered, the computer's hardware,
//! downloads checked against their published SHA-256, and a thread that
//! runs NexOS's own inference engine (nexos-infer) on this computer.
//!
//! The model never sees the whole page: NexOS AI first picks the page's
//! own sentences (quoted, as before) and the model writes only from those,
//! so its answer can be checked against them.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;

use nexos_gguf::Gguf;
use nexos_infer::quant::Kernels;
use nexos_infer::{GenOptions, InferenceProvider, Local, Message, Model, Role};
use sha2::{Digest, Sha256};

/// A model offered: (name, file, address, bytes, SHA-256, what it's like).
pub struct Offer {
    pub name: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub about: &'static str,
    /// Memory it needs to run comfortably (GB).
    pub ram_gb: u64,
}

/// SmolLM2 (Hugging Face; Apache-2.0), Llama-family models the engine runs.
pub const MODELS: [Offer; 3] = [
    Offer {
        name: "SmolLM2 135M",
        file: "SmolLM2-135M-Instruct-Q8_0.gguf",
        url: "https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF/resolve/main/SmolLM2-135M-Instruct-Q8_0.gguf",
        bytes: 144_811_360,
        sha256: "5a1395716f7913741cc51d98581b9b1228d80987a9f7d3664106742eb06bba83",
        about: "Smallest and fastest; short, simple answers.",
        ram_gb: 2,
    },
    Offer {
        name: "SmolLM2 360M",
        file: "smollm2-360m-instruct-q8_0.gguf",
        url: "https://huggingface.co/HuggingFaceTB/SmolLM2-360M-Instruct-GGUF/resolve/main/smollm2-360m-instruct-q8_0.gguf",
        bytes: 386_404_992,
        sha256: "48ab3034d0dd401fbc721eb1df3217902fee7dab9078992d66431f09b7750201",
        about: "A good balance of speed and quality on most computers.",
        ram_gb: 4,
    },
    Offer {
        name: "SmolLM2 1.7B",
        file: "SmolLM2-1.7B-Instruct-Q8_0.gguf",
        url: "https://huggingface.co/bartowski/SmolLM2-1.7B-Instruct-GGUF/resolve/main/SmolLM2-1.7B-Instruct-Q8_0.gguf",
        bytes: 1_820_414_944,
        sha256: "0c6e8955788b1253f418c354a4bdc4cf507b8cfe49c48bb10c7c58ae713cfa2a",
        about: "Most detailed, but slow: a minute or two per answer on most computers.",
        ram_gb: 8,
    },
];

/// Where models are kept (shared by the profiles); NEXB_MODELS for tests.
pub fn models_dir() -> PathBuf {
    std::env::var_os("NEXB_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::default_profile_dir().join("models"))
}

/// Installed (downloaded and verified: the file and its ".ok" note).
pub fn installed(i: usize) -> bool {
    let Some(m) = MODELS.get(i) else { return false };
    let p = models_dir().join(m.file);
    p.with_extension("ok").exists() && std::fs::metadata(&p).is_ok_and(|x| x.len() == m.bytes)
}

/// (logical CPUs, memory in GB, AVX2).
pub fn hardware() -> (usize, u64, bool) {
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
    let ram = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("MemTotal:"))
                .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
        })
        .map_or(0, |kb| (kb + 512 * 1024) / (1024 * 1024));
    #[cfg(target_arch = "x86_64")]
    let avx2 = std::arch::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    let avx2 = false;
    (cpus, ram, avx2)
}

/// The model to suggest for this computer: 360M where it fits (quick and
/// mostly right); 1.7B is better but too slow to suggest by default.
pub fn recommended() -> usize {
    let (_, ram, _) = hardware();
    if ram >= 4 || ram == 0 { 1 } else { 0 }
}

/// An answer cut off by the length limit ends at its last full sentence.
pub fn whole_sentences(text: &str) -> String {
    let t = text.trim();
    if t.ends_with(['.', '!', '?']) {
        return t.to_string();
    }
    match t.rfind(['.', '!', '?']) {
        Some(i) if i > t.len() / 3 => t[..=i].to_string(),
        _ => format!("{t}…"),
    }
}

/// Download progress: (model, bytes so far), or the end (Ok, or why not).
pub enum Progress {
    Bytes(usize, u64),
    Done(usize, Result<(), String>),
}

/// Downloads model `i` on a thread: through the proxy if one is set,
/// checked against its SHA-256, kept only if it matches.
pub fn download(i: usize, tx: Sender<Progress>) {
    std::thread::spawn(move || {
        let r = (|| -> Result<(), String> {
            let m = MODELS.get(i).ok_or("no such model")?;
            let dir = models_dir();
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let part = dir.join(format!("{}.part", m.file));
            let resp = crate::netlog::get(m.url).call();
            crate::netlog::own(m.url, "AI model download", resp.is_ok());
            let mut resp = resp.map_err(|e| e.to_string())?;
            let mut body = resp.body_mut().with_config().limit(m.bytes + 1024).reader();
            let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
            let mut hash = Sha256::new();
            let mut buf = vec![0u8; 1 << 16];
            let mut got = 0u64;
            let mut told = Instant::now();
            loop {
                let n = body.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
                f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                got += n as u64;
                if told.elapsed().as_millis() > 300 {
                    told = Instant::now();
                    let _ = tx.send(Progress::Bytes(i, got));
                }
            }
            drop(f);
            let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if got != m.bytes || hex != m.sha256 {
                let _ = std::fs::remove_file(&part);
                return Err(String::from(
                    "the file didn't match its published checksum; nothing was kept",
                ));
            }
            let path = dir.join(m.file);
            std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
            std::fs::write(path.with_extension("ok"), m.sha256).map_err(|e| e.to_string())?;
            Ok(())
        })();
        let _ = tx.send(Progress::Done(i, r));
    });
}

/// Removes model `i` from this computer.
pub fn delete(i: usize) {
    if let Some(m) = MODELS.get(i) {
        let p = models_dir().join(m.file);
        let _ = std::fs::remove_file(p.with_extension("ok"));
        let _ = std::fs::remove_file(p);
    }
}

/// A writing job: the model, the instruction, and the user's message.
pub struct Job {
    pub model: usize,
    pub system: String,
    pub user: String,
    pub max_tokens: usize,
}

/// What the writer says back.
pub enum Out {
    /// Loading the model (the first time).
    Loading,
    Text(String),
    Done {
        tokens: usize,
        secs: f64,
    },
    Failed(String),
}

/// A loaded model and the bytes it reads from.
struct Loaded {
    // Dropped first: it borrows `_bytes`.
    local: Local<'static>,
    _bytes: Box<[u8]>,
    index: usize,
}

fn load(i: usize) -> Result<Loaded, String> {
    let m = MODELS.get(i).ok_or("no such model")?;
    let bytes = std::fs::read(models_dir().join(m.file))
        .map_err(|e| e.to_string())?
        .into_boxed_slice();
    // SAFETY: the slice points into `bytes`, which `Loaded` keeps alive for
    // as long as `local` (declared first, so dropped first).
    let data: &'static [u8] = unsafe { &*(bytes.as_ref() as *const [u8]) };
    let g = Gguf::parse(data).map_err(|e| format!("{e:?}"))?;
    let model = Model::load(&g, Kernels::detect()).map_err(|e| format!("{e:?}"))?;
    Ok(Loaded {
        local: Local::new(model, 2048),
        _bytes: bytes,
        index: i,
    })
}

/// Starts the writer thread: jobs in, text out.
pub fn writer() -> (Sender<Job>, Receiver<Out>) {
    let (jobs_tx, jobs) = std::sync::mpsc::channel::<Job>();
    let (out, out_rx) = std::sync::mpsc::channel::<Out>();
    std::thread::spawn(move || {
        let mut loaded: Option<Loaded> = None;
        for job in jobs {
            if loaded.as_ref().is_none_or(|l| l.index != job.model) {
                loaded = None;
                let _ = out.send(Out::Loading);
                match load(job.model) {
                    Ok(l) => loaded = Some(l),
                    Err(e) => {
                        let _ = out.send(Out::Failed(e));
                        continue;
                    }
                }
            }
            let Some(l) = loaded.as_mut() else { continue };
            let chat = [
                Message::new(Role::System, &job.system),
                Message::new(Role::User, &job.user),
            ];
            let t = Instant::now();
            let r = l.local.generate(
                &chat,
                &GenOptions {
                    max_tokens: job.max_tokens,
                    ..GenOptions::default()
                },
                &mut |s| out.send(Out::Text(s.to_string())).is_ok(),
            );
            let _ = out.send(match r {
                Ok(st) => Out::Done {
                    tokens: st.tokens,
                    secs: t.elapsed().as_secs_f64(),
                },
                Err(e) => Out::Failed(format!("{e:?}")),
            });
        }
    });
    (jobs_tx, out_rx)
}

/// What NexOS AI asks the model to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Summary,
    Explain,
    Answer,
}

/// The instruction and the message for a job: the page's own sentences,
/// numbered, and the task.
pub fn prompt(kind: Kind, title: &str, excerpts: &[String], question: &str) -> (String, String) {
    let system = String::from(
        "You are NexOS AI, an assistant inside a web browser. Use only the page excerpts \
         you are given; do not add facts. Write plainly and briefly. If the excerpts don't \
         answer the question, say that the page doesn't say.",
    );
    let mut user = format!("Page: {title}\n\nExcerpts:\n");
    for (i, e) in excerpts.iter().enumerate() {
        user.push_str(&format!("{}. {}\n", i + 1, e.trim()));
    }
    user.push('\n');
    user.push_str(&match kind {
        Kind::Summary => String::from("Summarize the page in two or three sentences."),
        Kind::Explain => {
            String::from("Explain simply what this page is about, in two or three sentences.")
        }
        Kind::Answer => format!("Answer in one or two sentences: {question}"),
    });
    (system, user)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_answers_end_at_a_sentence() {
        assert_eq!(
            whole_sentences("The first sentence is whole. Then it was cu"),
            "The first sentence is whole."
        );
        assert_eq!(
            whole_sentences("Hi. A long cut-off answer that goes on"),
            "Hi. A long cut-off answer that goes on…"
        );
        assert_eq!(whole_sentences("Done."), "Done.");
        assert_eq!(whole_sentences("No stop at all"), "No stop at all…");
    }

    /// The real models, when they're in NEXB_MODELS (skipped otherwise).
    #[test]
    fn models_write_from_the_excerpts() {
        if std::env::var_os("NEXB_MODELS").is_none() {
            eprintln!("skipped: set NEXB_MODELS to a folder with the models");
            return;
        }
        let excerpts: Vec<String> = [
            "Shivaji Bhonsle I (1630–1680) was an Indian ruler and a member of the Bhonsle dynasty.",
            "Shivaji carved out his own independent kingdom from the Sultanate of Bijapur that formed the genesis of the Maratha Empire.",
            "In 1674, he was formally crowned the Chhatrapati of his realm at Raigad Fort.",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        for (i, offer) in MODELS.iter().enumerate() {
            if !installed(i) {
                eprintln!("{}: not installed", offer.name);
                continue;
            }
            let (tx, rx) = writer();
            for (kind, q) in [
                (Kind::Summary, ""),
                (Kind::Answer, "When was Shivaji crowned?"),
            ] {
                let (system, user) = prompt(kind, "Shivaji - Wikipedia", &excerpts, q);
                tx.send(Job {
                    model: i,
                    system,
                    user,
                    max_tokens: 90,
                })
                .unwrap();
                let mut text = String::new();
                loop {
                    match rx.recv().unwrap() {
                        Out::Loading => {}
                        Out::Text(t) => text.push_str(&t),
                        Out::Done { tokens, secs } => {
                            eprintln!(
                                "{} {kind:?}: {text}\n   [{tokens} tokens in {secs:.1}s]",
                                offer.name
                            );
                            break;
                        }
                        Out::Failed(e) => panic!("{e}"),
                    }
                }
                // The smallest model is too weak to rely on; the others must
                // find the date in the excerpts.
                if kind == Kind::Answer && i > 0 {
                    assert!(text.contains("1674"), "{}: {text}", offer.name);
                }
            }
        }
    }
}
