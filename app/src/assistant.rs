//! NexOS AI in the browser: the panel's actions and questions, and reader
//! view. Answers come from the page's own text (nexb-assist), on this
//! computer; nothing is sent or stored. It never sees passwords or
//! cookies, and reads a private tab only when asked to in that tab.

use nexb_core::engine::{Engine, ViewId};
use nexb_core::store;
use nexb_ui::{ChatMsg, Focus, Reader};

use crate::Ui;

/// What NexOS AI is waiting for page text to do.
#[derive(Debug, Clone)]
pub enum Task {
    Summarize,
    Explain,
    Ask(String),
    Compare {
        waiting: Vec<ViewId>,
        got: Vec<(String, String)>,
    },
    Reader,
}

const SOURCE: &str = "Quoted from the page, on this computer. NexOS AI doesn't make things up.";

impl Ui {
    fn reply(&mut self, m: ChatMsg) {
        self.chrome.thinking = false;
        self.chrome.chat_scroll = 0;
        self.chrome.chat_new = true;
        self.chrome.chat.push(m);
        if self.chrome.chat.len() > 40 {
            self.chrome.chat.remove(0);
        }
        self.dirty = true;
    }

    fn reply_text(&mut self, title: &str, note: &str) {
        self.reply(ChatMsg {
            title: title.to_string(),
            note: note.to_string(),
            ..Default::default()
        });
    }

    /// The active tab, if it's a web page NexOS AI may read.
    fn readable_tab(&mut self) -> Option<ViewId> {
        let t = self.tabs.active()?.clone();
        if !store::remembered(&t.url) {
            self.reply_text(
                "Open a web page first.",
                "NexOS AI reads the page you're on: open one, then ask.",
            );
            return None;
        }
        Some(t.view)
    }

    fn open_panel(&mut self) {
        if !self.chrome.panel {
            self.chrome.panel = true;
            self.resize_page();
        }
    }

    /// The panel's suggested actions.
    pub(crate) fn assistant_action(&mut self, i: usize) {
        self.open_panel();
        let label = nexb_ui::ASSISTANT_ACTIONS[i];
        self.chrome.chat_scroll = 0;
        self.chrome.chat_new = true;
        self.chrome.chat.push(ChatMsg {
            mine: true,
            title: label.to_string(),
            ..Default::default()
        });
        match i {
            0 => self.start(Task::Summarize),
            1 => self.start(Task::Explain),
            2 => {
                let tabs: Vec<ViewId> = self.tabs.all().iter().filter(|t| !t.private && store::remembered(&t.url)).map(|t| t.view).collect();
                if tabs.len() < 2 {
                    self.reply_text("Open two or more pages in tabs to compare them.", "Private tabs are left out.");
                } else {
                    for v in &tabs {
                        self.engine.request_text(*v);
                    }
                    self.chrome.thinking = true;
                    self.ai_task = Some(Task::Compare { waiting: tabs, got: Vec::new() });
                }
            }
            3 => self.reply_text(
                "Translation isn't available yet.",
                "It needs a translation model on this computer; NexOS Browser won't send your pages to an online translator.",
            ),
            4 | 5 => {
                let q = self.chrome.ask.text.trim().to_string();
                if q.is_empty() {
                    self.chrome.focus = Focus::Assistant;
                    self.reply_text(
                        if i == 4 { "What should I look for?" } else { "What would you like to know?" },
                        "Type it below and press Enter: I'll find the passages on this page that answer it.",
                    );
                } else {
                    self.ask(&q);
                }
            }
            _ => {}
        }
    }

    /// A question typed in the panel (or on the start page in AI mode).
    pub(crate) fn ask(&mut self, q: &str) {
        self.open_panel();
        let q = q.trim().to_string();
        if q.is_empty() {
            return;
        }
        if self
            .chrome
            .chat
            .last()
            .is_none_or(|m| !(m.mine && m.title == q))
        {
            self.chrome.chat_scroll = 0;
            self.chrome.chat_new = true;
            self.chrome.chat.push(ChatMsg {
                mine: true,
                title: q.clone(),
                ..Default::default()
            });
        }
        self.chrome.ask.set("");
        self.start(Task::Ask(q));
    }

    fn start(&mut self, task: Task) {
        let Some(v) = self.readable_tab() else { return };
        self.chrome.thinking = !matches!(task, Task::Reader);
        self.ai_task = Some(task);
        self.engine.request_text(v);
    }

    /// Reader view on or off for the active page.
    pub(crate) fn toggle_reader(&mut self) {
        if self.chrome.reader.take().is_some() {
            self.chrome.page_scroll = 0;
            return;
        }
        let Some(t) = self.tabs.active().cloned() else {
            return;
        };
        if !store::remembered(&t.url) {
            self.message("Reader view is for web pages.");
            return;
        }
        self.ai_task = Some(Task::Reader);
        self.engine.request_text(t.view);
    }

    /// The page's text arrived.
    pub(crate) fn page_text(&mut self, view: ViewId, title: String, text: String) {
        let Some(task) = self.ai_task.clone() else {
            return;
        };
        let url = self
            .tabs
            .all()
            .iter()
            .find(|t| t.view == view)
            .map(|t| t.url.clone())
            .unwrap_or_default();
        let site = store::host_of(&url);
        let empty = text.split_whitespace().count() < 30;
        match task {
            Task::Reader => {
                self.ai_task = None;
                if empty {
                    self.message("This page has no article to show in reader view.");
                    return;
                }
                let paras: Vec<String> = text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(String::from)
                    .collect();
                self.chrome.reader = Some(Reader {
                    title,
                    site,
                    minutes: nexb_assist::reading_minutes(&text),
                    paras,
                });
                self.chrome.page_scroll = 0;
                self.dirty = true;
            }
            Task::Compare {
                mut waiting,
                mut got,
            } => {
                if let Some(i) = waiting.iter().position(|w| *w == view) {
                    waiting.remove(i);
                    got.push((
                        if title.is_empty() {
                            site.clone()
                        } else {
                            title
                        },
                        text,
                    ));
                }
                if !waiting.is_empty() {
                    self.ai_task = Some(Task::Compare { waiting, got });
                    return;
                }
                self.ai_task = None;
                let c = nexb_assist::compare(&got);
                let mut points = Vec::new();
                if !c.shared.is_empty() {
                    points.push(format!("In common: {}", c.shared.join(", ")));
                }
                for (t, own, key) in &c.each {
                    let own = if own.is_empty() {
                        String::from("nothing it alone covers")
                    } else {
                        own.join(", ")
                    };
                    points.push(format!("{t}: {own}. \u{201c}{key}\u{201d}"));
                }
                self.reply(ChatMsg {
                    title: format!("Comparing {} pages", got.len()),
                    points,
                    note: String::from(SOURCE),
                    ..Default::default()
                });
            }
            _ if empty => {
                self.ai_task = None;
                self.reply_text(
                    "This page has hardly any text to read.",
                    "Pages made mostly of pictures or video can't be summarised from their text.",
                );
            }
            Task::Summarize => {
                self.ai_task = None;
                let points = nexb_assist::summary(&text, 4);
                let for_model = nexb_assist::summary(&text, 5);
                self.reply(ChatMsg {
                    title: format!(
                        "Summary of {}",
                        if title.is_empty() { &site } else { &title }
                    ),
                    points: points
                        .into_iter()
                        .map(|p| format!("\u{201c}{p}\u{201d}"))
                        .collect(),
                    note: format!(
                        "{SOURCE} About {} min to read in full.",
                        nexb_assist::reading_minutes(&text)
                    ),
                    ..Default::default()
                });
                let t = if title.is_empty() {
                    site.clone()
                } else {
                    title.clone()
                };
                self.ai_write(crate::llm::Kind::Summary, &t, &for_model, "");
            }
            Task::Explain => {
                self.ai_task = None;
                let topics = nexb_assist::topics(&text, 6);
                let mut points = vec![format!("It's mostly about: {}.", topics.join(", "))];
                points.extend(
                    nexb_assist::summary(&text, 3)
                        .into_iter()
                        .map(|p| format!("\u{201c}{p}\u{201d}")),
                );
                self.reply(ChatMsg {
                    title: format!(
                        "What {} is about",
                        if title.is_empty() { &site } else { &title }
                    ),
                    points,
                    note: format!(
                        "{SOURCE} About {} min to read.",
                        nexb_assist::reading_minutes(&text)
                    ),
                    ..Default::default()
                });
                let t = if title.is_empty() {
                    site.clone()
                } else {
                    title.clone()
                };
                let ex = nexb_assist::summary(&text, 5);
                self.ai_write(crate::llm::Kind::Explain, &t, &ex, "");
            }
            Task::Ask(q) => {
                self.ai_task = None;
                let found = nexb_assist::answer(&text, &q, 3);
                let for_model: Vec<String> = nexb_assist::answer(&text, &q, 5)
                    .into_iter()
                    .map(|(_, s)| s)
                    .collect();
                if found.is_empty() {
                    self.reply_text(
                        "I didn't find that on this page.",
                        "NexOS AI only answers from the page, so it won't guess.",
                    );
                } else {
                    self.reply(ChatMsg {
                        title: String::from("From the page:"),
                        points: found
                            .into_iter()
                            .map(|(_, s)| format!("\u{201c}{s}\u{201d}"))
                            .collect(),
                        note: String::from(SOURCE),
                        ..Default::default()
                    });
                    let t = if title.is_empty() {
                        site.clone()
                    } else {
                        title.clone()
                    };
                    self.ai_write(crate::llm::Kind::Answer, &t, &for_model, &q);
                }
            }
        }
    }
}
