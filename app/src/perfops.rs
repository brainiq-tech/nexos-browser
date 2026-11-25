//! Performance and media: the task manager (memory per tab, the whole
//! browser's memory), the memory and battery saver, media controls
//! (play/pause, speed, picture-in-picture), screenshots, and load timing
//! for benchmarks.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::Local;
use nexb_core::engine::{Engine, ViewId};

use crate::Ui;

#[derive(Default)]
pub struct PerfState {
    /// Script memory per tab (bytes), from the pages.
    pub mem: HashMap<ViewId, u64>,
    pub asked: Option<Instant>,
    /// When each view's page started loading (for timing).
    pub load_start: HashMap<ViewId, Instant>,
}

/// Every NexOS Browser process (this one and its children): (resident
/// memory in KB, how many). Linux only; elsewhere None.
pub fn browser_memory() -> Option<(u64, usize)> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let me = std::process::id();
    let mut parent: HashMap<u32, u32> = HashMap::new();
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(e.path().join("stat")) else {
            continue;
        };
        // "pid (name) state ppid …": the name may hold spaces.
        let Some(after) = stat.rsplit_once(')').map(|x| x.1) else {
            continue;
        };
        if let Some(ppid) = after.split_whitespace().nth(1).and_then(|v| v.parse().ok()) {
            parent.insert(pid, ppid);
        }
    }
    let ours = |mut p: u32| -> bool {
        for _ in 0..16 {
            if p == me {
                return true;
            }
            match parent.get(&p) {
                Some(&q) if q != 0 && q != p => p = q,
                _ => return false,
            }
        }
        false
    };
    let (mut kb, mut n) = (0u64, 0usize);
    for &pid in parent.keys() {
        if !ours(pid) {
            continue;
        }
        n += 1;
        if let Ok(s) = std::fs::read_to_string(format!("/proc/{pid}/status"))
            && let Some(v) = s.lines().find_map(|l| l.strip_prefix("VmRSS:"))
        {
            kb += v
                .trim()
                .trim_end_matches(" kB")
                .trim()
                .parse::<u64>()
                .unwrap_or(0);
        }
    }
    Some((kb, n))
}

fn mb(bytes: u64) -> String {
    format!("{:.0} MB", bytes as f64 / 1_048_576.0)
}

impl Ui {
    /// While the task manager shows: ask the pages for their memory now
    /// and then.
    pub(crate) fn perf_tick(&mut self) {
        let on = self
            .tabs
            .active()
            .is_some_and(|t| t.url == nexb_core::TASKS);
        if !on
            || self
                .perf
                .asked
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        self.perf.asked = Some(Instant::now());
        let views: Vec<ViewId> = self
            .tabs
            .all()
            .iter()
            .filter(|t| !t.asleep && !nexb_core::internal(&t.url))
            .map(|t| t.view)
            .collect();
        for v in views {
            self.engine.request_memory(v);
        }
        self.dirty = true;
    }

    pub(crate) fn fill_tasks(&self, d: &mut nexb_ui::PageData) {
        let awake = self.tabs.all().iter().filter(|t| !t.asleep).count();
        let asleep = self.tabs.len() - awake;
        d.task_facts = vec![
            (
                String::from("NexOS Browser in all (every process)"),
                browser_memory().map_or_else(
                    || String::from("not available on this system"),
                    |(kb, n)| format!("{} in {n} processes", mb(kb * 1024)),
                ),
            ),
            (
                String::from("Tabs"),
                format!("{awake} awake, {asleep} asleep"),
            ),
            (
                String::from("Memory and battery saver"),
                String::from(if self.saver() {
                    "On (Settings)"
                } else {
                    "Off (Settings)"
                }),
            ),
        ];
        d.tasks = self
            .tabs
            .all()
            .iter()
            .map(|t| {
                let state = if t.asleep {
                    String::from("asleep")
                } else if nexb_core::internal(&t.url) {
                    String::from("browser page")
                } else {
                    let m = self.perf.mem.get(&t.view).copied().unwrap_or(0);
                    let mut s = if m > 0 {
                        format!("{} scripts", mb(m))
                    } else {
                        String::from("…")
                    };
                    if t.audible {
                        s.push_str(" · playing sound");
                    }
                    if t.private {
                        s.push_str(" · private");
                    }
                    s
                };
                let can_sleep = !t.asleep && !t.private && !nexb_core::internal(&t.url);
                (t.title.clone(), state, can_sleep)
            })
            .collect();
    }

    // The saver.

    pub(crate) fn saver(&self) -> bool {
        self.prefs.get("perf.saver") == Some("1")
    }

    /// Applies the saver: pages draw at 30 frames a second (else 60), and
    /// tabs sleep after 5 minutes (else 30).
    pub(crate) fn apply_saver(&mut self) {
        let on = self.saver();
        self.engine.set_frame_rate(if on { 30 } else { 60 });
    }

    // Media.

    pub(crate) fn media_toggle(&mut self, i: usize) {
        let Some(t) = self.tabs.all().get(i) else {
            return;
        };
        let v = t.view;
        self.engine.run_script(
            v,
            "(() => { const m = [...document.querySelectorAll('video, audio')]; \
             const playing = m.filter(x => !x.paused); \
             if (playing.length) playing.forEach(x => x.pause()); \
             else m.slice(0, 1).forEach(x => x.play().catch(() => {})); })();",
        );
    }

    pub(crate) fn media_speed(&mut self, view: ViewId, k: usize) {
        let rate = [0.5, 1.0, 1.5, 2.0].get(k).copied().unwrap_or(1.0);
        self.engine.run_script(
            view,
            &format!(
                "document.querySelectorAll('video, audio').forEach(x => {{ x.playbackRate = {rate}; }});"
            ),
        );
        self.message(format!("Playback speed {rate}×"));
    }

    pub(crate) fn picture_in_picture(&mut self, view: ViewId) {
        self.engine.run_script(
            view,
            "(() => { const v = document.querySelector('video'); \
             if (v && document.pictureInPictureEnabled) v.requestPictureInPicture().catch(() => {}); })();",
        );
    }

    /// The page as a PNG in Downloads (what's on screen).
    pub(crate) fn screenshot(&mut self, view: ViewId) {
        let Some(f) = self.engine.frame(view).cloned() else {
            self.message("Nothing to capture yet");
            return;
        };
        if f.width == 0 || f.pixels.is_empty() {
            self.message("Nothing to capture yet");
            return;
        }
        let png = nexb_core::png::encode(f.width, f.height, &f.pixels);
        let dir = crate::internal::downloads_dir();
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!(
            "Screenshot {}.png",
            Local::now().format("%Y-%m-%d %H%M%S")
        ));
        let ok = std::fs::write(&path, png).is_ok();
        eprintln!("nexos-browser: screenshot {} {ok}", path.display());
        self.message(if ok {
            format!(
                "Saved {} to Downloads",
                path.file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default()
            )
        } else {
            String::from("Couldn't save the screenshot")
        });
    }

    // Timing (NEXB_BENCH): how long each page took to load.

    pub(crate) fn load_timing(&mut self, view: ViewId, loading: bool, url: &str) {
        if std::env::var_os("NEXB_BENCH").is_none() {
            return;
        }
        // From the first request to each finish (redirects and HTTPS
        // upgrades included): the last line printed is the whole load.
        if loading {
            self.perf
                .load_start
                .entry(view)
                .or_insert_with(Instant::now);
        } else if let Some(t) = self.perf.load_start.get(&view) {
            eprintln!("nexos-browser: bench {} ms {url}", t.elapsed().as_millis());
        }
    }
}
