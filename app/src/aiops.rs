//! NexOS AI's model in the app: the NexOS AI page (hardware, models,
//! download, use, remove) and writing answers into the conversation.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};

use nexb_ui::ChatMsg;

use crate::Ui;
use crate::llm::{self, Job, Kind, MODELS, Out, Progress};

#[derive(Default)]
pub struct AiState {
    /// The writer thread (started the first time it's needed).
    jobs: Option<Sender<Job>>,
    out: Option<Receiver<Out>>,
    /// Downloads: progress in, bytes so far per model.
    dl_tx: Option<Sender<Progress>>,
    dl_rx: Option<Receiver<Progress>>,
    pub downloading: HashMap<usize, u64>,
    /// The conversation message being written, and by which model.
    writing: Option<(usize, usize)>,
}

fn mb(b: u64) -> String {
    format!("{} MB", b / 1_000_000)
}

impl Ui {
    /// The model in use, if one is chosen and on this computer.
    pub(crate) fn ai_model(&self) -> Option<usize> {
        self.prefs
            .get("ai.model")
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|i| llm::installed(*i))
    }

    pub(crate) fn fill_ai(&self, d: &mut nexb_ui::PageData) {
        let (cpus, ram, avx2) = llm::hardware();
        let rec = llm::recommended();
        d.ai_facts = vec![
            (
                String::from("This computer"),
                format!(
                    "{cpus} processor threads, {} memory{}",
                    if ram > 0 {
                        format!("{ram} GB")
                    } else {
                        String::from("unknown")
                    },
                    if avx2 { ", AVX2" } else { "" }
                ),
            ),
            (
                String::from("Suggested for it"),
                String::from(MODELS[rec].name),
            ),
            (
                String::from("In use"),
                self.ai_model().map_or_else(
                    || String::from("Quotes only (no model)"),
                    |i| String::from(MODELS[i].name),
                ),
            ),
        ];
        let active = self.ai_model();
        d.ai_models = MODELS
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let mut about = format!("{} Needs about {} GB of memory.", m.about, m.ram_gb);
                if i == 0 {
                    about.push_str(" Often wrong.");
                }
                if i == rec {
                    about.push_str(" Suggested.");
                }
                let (state, button) = if let Some(got) = self.ai.downloading.get(&i) {
                    (1, format!("Downloading {}%", got * 100 / m.bytes.max(1)))
                } else if active == Some(i) {
                    (3, String::from("In use: stop"))
                } else if llm::installed(i) {
                    (2, String::from("Use"))
                } else {
                    (0, format!("Download ({})", mb(m.bytes)))
                };
                (String::from(m.name), about, state, button)
            })
            .collect();
    }

    pub(crate) fn ai_get(&mut self, i: usize) {
        if self.ai.downloading.contains_key(&i) || i >= MODELS.len() {
            return;
        }
        if self.ai.dl_tx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            self.ai.dl_tx = Some(tx);
            self.ai.dl_rx = Some(rx);
        }
        if let Some(tx) = self.ai.dl_tx.clone() {
            self.ai.downloading.insert(i, 0);
            llm::download(i, tx);
            self.message(format!(
                "Downloading {} ({})…",
                MODELS[i].name,
                mb(MODELS[i].bytes)
            ));
        }
    }

    pub(crate) fn ai_use(&mut self, i: usize) {
        if i == usize::MAX {
            self.prefs.remove("ai.model");
            self.message("NexOS AI: quotes only");
        } else if llm::installed(i) {
            self.prefs.set("ai.model", &i.to_string());
            self.message(format!("NexOS AI now writes with {}", MODELS[i].name));
        }
    }

    pub(crate) fn ai_remove(&mut self, i: usize) {
        if self.ai_model() == Some(i) {
            self.prefs.remove("ai.model");
        }
        llm::delete(i);
        self.message(format!("Removed {}", MODELS.get(i).map_or("", |m| m.name)));
    }

    /// With a model in use: writes a short answer from the page's quotes,
    /// as a new message under them.
    pub(crate) fn ai_write(
        &mut self,
        kind: Kind,
        title: &str,
        excerpts: &[String],
        question: &str,
    ) {
        let Some(model) = self.ai_model() else { return };
        if excerpts.is_empty() {
            return;
        }
        if self.ai.jobs.is_none() {
            let (jobs, out) = llm::writer();
            self.ai.jobs = Some(jobs);
            self.ai.out = Some(out);
        }
        let (system, user) = llm::prompt(kind, title, excerpts, question);
        let job = Job {
            model,
            system,
            user,
            max_tokens: 120,
        };
        if self.ai.jobs.as_ref().is_some_and(|j| j.send(job).is_ok()) {
            self.chrome.chat.push(ChatMsg {
                title: String::from(match kind {
                    Kind::Summary => "In short",
                    Kind::Explain => "In simple words",
                    Kind::Answer => "Answer",
                }),
                points: vec![String::new()],
                note: format!("Writing on this computer with {}…", MODELS[model].name),
                ..Default::default()
            });
            self.chrome.chat_scroll = 0;
            self.chrome.chat_new = true;
            self.chrome.thinking = true;
            self.ai.writing = Some((self.chrome.chat.len() - 1, model));
            self.dirty = true;
        }
    }

    /// Downloads' progress and the model's words, into the page and the
    /// conversation.
    pub(crate) fn ai_tick(&mut self) {
        while let Some(p) = self.ai.dl_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            match p {
                Progress::Bytes(i, b) => {
                    self.ai.downloading.insert(i, b);
                }
                Progress::Done(i, r) => {
                    self.ai.downloading.remove(&i);
                    let name = MODELS[i].name;
                    eprintln!("nexos-browser: model {name}: {r:?}");
                    match r {
                        Ok(()) => {
                            if self.ai_model().is_none() {
                                self.prefs.set("ai.model", &i.to_string());
                            }
                            self.message(format!("{name} is ready; NexOS AI writes with it now"));
                        }
                        Err(e) => self.message(format!("{name} wasn't installed: {e}")),
                    }
                }
            }
            self.dirty = true;
        }
        while let Some(o) = self.ai.out.as_ref().and_then(|r| r.try_recv().ok()) {
            let Some((idx, model)) = self.ai.writing else {
                continue;
            };
            let name = MODELS[model].name;
            let Some(m) = self.chrome.chat.get_mut(idx) else {
                continue;
            };
            match o {
                Out::Loading => {
                    m.note = format!("Loading {name} (the first time takes a few seconds)…")
                }
                Out::Text(t) => {
                    if let Some(p) = m.points.first_mut() {
                        p.push_str(&t);
                    }
                }
                Out::Done { tokens, secs } => {
                    if let Some(p) = m.points.first_mut() {
                        *p = llm::whole_sentences(p);
                    }
                    m.note = format!(
                        "Written on this computer by {name} from the quotes above ({tokens} tokens in {secs:.0} s). Small models can be wrong; the quotes are the page's own words."
                    );
                    self.ai.writing = None;
                    self.chrome.thinking = false;
                }
                Out::Failed(e) => {
                    m.note = format!(
                        "{name} couldn't write an answer ({e}). The quotes above are still the page's own words."
                    );
                    self.ai.writing = None;
                    self.chrome.thinking = false;
                }
            }
            self.dirty = true;
        }
    }
}
