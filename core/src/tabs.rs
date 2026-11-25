//! The tab strip: tabs, pinned tabs, groups, recently closed tabs, and
//! sleeping tabs.

use crate::engine::ViewId;

/// One tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub view: ViewId,
    pub title: String,
    pub url: String,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub pinned: bool,
    /// A private tab: nothing about it is saved.
    pub private: bool,
    /// The page is playing sound (media that isn't muted).
    pub audible: bool,
    /// The tab's sound is muted (by Chromium, for the whole page).
    pub muted: bool,
    /// The group it's in.
    pub group: Option<u32>,
    /// Asleep: its page is closed to free memory and reloads when shown.
    pub asleep: bool,
    /// When it was last shown (seconds, the caller's clock).
    pub last_used: i64,
}

impl Tab {
    pub fn new(view: ViewId, url: &str) -> Tab {
        Tab {
            view,
            title: String::from(if crate::internal(url) {
                crate::internal_title(url)
            } else {
                url
            }),
            url: String::from(url),
            loading: true,
            can_back: false,
            can_forward: false,
            pinned: false,
            private: false,
            audible: false,
            muted: false,
            group: None,
            asleep: false,
            last_used: 0,
        }
    }
}

/// A tab group: a name and a colour, shown or folded away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: u32,
    pub name: String,
    /// An index into the UI's group colours.
    pub color: u8,
    pub collapsed: bool,
}

/// How many group colours the UI has.
pub const GROUP_COLORS: u8 = 8;

/// A closed tab, to reopen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed {
    pub url: String,
    pub title: String,
    /// Where it was.
    pub index: usize,
    pub pinned: bool,
    pub group: Option<u32>,
}

/// How many closed tabs are remembered (in memory only).
pub const CLOSED_MAX: usize = 25;

/// A tab search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// An open tab, by index.
    Open(usize),
    /// A recently closed tab, by its index in [`Tabs::closed`].
    Closed(usize),
}

/// The tabs, pinned ones first, and which is active. A group's tabs are
/// always next to each other.
#[derive(Debug, Clone, Default)]
pub struct Tabs {
    tabs: Vec<Tab>,
    active: usize,
    groups: Vec<Group>,
    next_group: u32,
    /// Most recently closed last.
    closed: Vec<Closed>,
    /// Ids for tabs that have no page yet (asleep from the start).
    next_sleeper: u64,
}

impl Tabs {
    pub fn all(&self) -> &[Tab] {
        &self.tabs
    }
    pub fn len(&self) -> usize {
        self.tabs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }
    pub fn active_index(&self) -> usize {
        self.active
    }
    pub fn active(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }
    pub fn active_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }
    pub fn get_mut(&mut self, i: usize) -> Option<&mut Tab> {
        self.tabs.get_mut(i)
    }
    pub fn by_view(&mut self, v: ViewId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.view == v)
    }
    pub fn index_of(&self, v: ViewId) -> Option<usize> {
        self.tabs.iter().position(|t| t.view == v)
    }

    /// An id for a tab with no page (it gets a real one when it wakes).
    /// These never match an engine's ids, which count up from 1.
    pub fn sleeper_id(&mut self) -> ViewId {
        self.next_sleeper += 1;
        ViewId(u64::MAX - self.next_sleeper)
    }

    fn pinned_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.pinned).count()
    }

    /// Adds a tab after the active one (after the pinned tabs) and makes it
    /// active. Put between two tabs of one group, it joins that group.
    pub fn open(&mut self, tab: Tab) {
        let at = if self.tabs.is_empty() {
            0
        } else {
            (self.active + 1).max(self.pinned_count())
        };
        self.insert(at, tab);
        self.active = at;
    }

    /// Adds a tab at `at` (clamped; pinned tabs stay first). Returns where.
    pub fn insert(&mut self, at: usize, mut tab: Tab) -> usize {
        let pinned = self.pinned_count();
        let at = if tab.pinned {
            at.min(pinned)
        } else {
            at.clamp(pinned, self.tabs.len())
        };
        if tab.pinned {
            tab.group = None;
        }
        let active_view = self.active().map(|t| t.view);
        self.tabs.insert(at, tab);
        if let Some(v) = active_view {
            self.active = self.index_of(v).unwrap_or(at);
        }
        self.fix_group(at);
        at
    }

    /// Puts back saved tabs as they were (pinned first, groups together),
    /// after any open ones. Groups left without tabs are dropped.
    pub fn restore(&mut self, tabs: Vec<Tab>) {
        let mut tabs = tabs;
        tabs.sort_by_key(|t| !t.pinned);
        for mut t in tabs {
            if t.pinned || t.group.is_some_and(|g| self.group(g).is_none()) {
                t.group = None;
            }
            self.tabs.push(t);
        }
        self.prune_groups();
    }

    pub fn activate(&mut self, i: usize) {
        if i < self.tabs.len() {
            self.active = i;
            // A tab can't be shown inside a folded group.
            if let Some(g) = self.tabs[i].group
                && let Some(g) = self.groups.iter_mut().find(|x| x.id == g)
            {
                g.collapsed = false;
            }
        }
    }

    /// Closes tab `i`; the one to its right (or left) becomes active.
    /// Remembered for "reopen closed tab", unless it's private.
    pub fn close(&mut self, i: usize) -> Option<Tab> {
        if i >= self.tabs.len() {
            return None;
        }
        let t = self.tabs.remove(i);
        if !t.private && t.url != crate::HOME {
            self.closed.push(Closed {
                url: t.url.clone(),
                title: t.title.clone(),
                index: i,
                pinned: t.pinned,
                group: t.group,
            });
            if self.closed.len() > CLOSED_MAX {
                self.closed.remove(0);
            }
        }
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.prune_groups();
        Some(t)
    }

    /// Recently closed tabs, most recent last.
    pub fn closed(&self) -> &[Closed] {
        &self.closed
    }

    /// Takes a closed tab back (the most recent with `None`), to reopen it.
    pub fn take_closed(&mut self, which: Option<usize>) -> Option<Closed> {
        let i = which.unwrap_or(self.closed.len().checked_sub(1)?);
        (i < self.closed.len()).then(|| self.closed.remove(i))
    }

    /// Forgets every closed tab (when history is cleared).
    pub fn forget_closed(&mut self) {
        self.closed.clear();
    }

    /// Pins or unpins tab `i` (pinned tabs stay at the left, in no group).
    pub fn toggle_pin(&mut self, i: usize) {
        let Some(t) = self.tabs.get(i).cloned() else {
            return;
        };
        let active_view = self.active().map(|t| t.view);
        self.tabs.remove(i);
        let pinned = self.pinned_count();
        let mut t = t;
        t.pinned = !t.pinned;
        t.group = None;
        self.tabs.insert(pinned.min(self.tabs.len()), t);
        if let Some(v) = active_view {
            self.active = self.index_of(v).unwrap_or(0);
        }
        self.prune_groups();
    }

    /// Moves tab `from` to `to` (pinned tabs stay among the pinned). In a
    /// group's middle it joins the group; out of it, it leaves.
    pub fn move_tab(&mut self, from: usize, to: usize) -> usize {
        if from >= self.tabs.len() {
            return from;
        }
        let pinned = self.pinned_count();
        let to = if self.tabs[from].pinned {
            to.min(pinned - 1)
        } else {
            to.clamp(pinned, self.tabs.len() - 1)
        };
        if to == from {
            return from;
        }
        let active_view = self.active().map(|t| t.view);
        let t = self.tabs.remove(from);
        self.tabs.insert(to, t);
        if let Some(v) = active_view {
            self.active = self.index_of(v).unwrap_or(0);
        }
        self.fix_group(to);
        self.prune_groups();
        to
    }

    /// Moves a tab while it's dragged: groups are settled when it's
    /// dropped (`settle`), so passing over a group doesn't join it.
    pub fn drag_move(&mut self, from: usize, to: usize) -> usize {
        if from >= self.tabs.len() {
            return from;
        }
        let pinned = self.pinned_count();
        let to = if self.tabs[from].pinned {
            to.min(pinned - 1)
        } else {
            to.clamp(pinned, self.tabs.len() - 1)
        };
        let active_view = self.active().map(|t| t.view);
        let t = self.tabs.remove(from);
        self.tabs.insert(to, t);
        if let Some(v) = active_view {
            self.active = self.index_of(v).unwrap_or(0);
        }
        to
    }

    /// A dragged tab was dropped at `i`: it's in a group if dropped between
    /// two of its tabs, or next to the group it came from; otherwise in none.
    pub fn settle(&mut self, i: usize, was: Option<u32>) {
        let Some(t) = self.tabs.get(i) else { return };
        if t.pinned {
            return;
        }
        let left = i.checked_sub(1).and_then(|j| self.tabs[j].group);
        let right = self.tabs.get(i + 1).and_then(|t| t.group);
        self.tabs[i].group = if left.is_some() && left == right {
            left
        } else if was.is_some() && (was == left || was == right) {
            was
        } else {
            None
        };
        self.prune_groups();
    }

    /// Tab `i`'s group after it moved: it joins the group it's inside of,
    /// leaves a group it's no longer next to, and keeps it at a group's edge.
    fn fix_group(&mut self, i: usize) {
        if self.tabs[i].pinned {
            return;
        }
        let left = i.checked_sub(1).and_then(|j| self.tabs[j].group);
        let right = self.tabs.get(i + 1).and_then(|t| t.group);
        let mine = self.tabs[i].group;
        self.tabs[i].group = if left.is_some() && left == right {
            left
        } else if mine.is_some() && (mine == left || mine == right) {
            mine
        } else {
            None
        };
    }

    /// The next (or previous) tab, wrapping around and skipping tabs in
    /// folded groups.
    pub fn cycle(&mut self, back: bool) {
        let n = self.tabs.len();
        for k in 1..=n {
            let i = if back {
                (self.active + n * 2 - k) % n
            } else {
                (self.active + k) % n
            };
            if self.shown(i) || k == n {
                self.active = i;
                return;
            }
        }
    }

    // Groups.

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group(&self, id: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn group_mut(&mut self, id: u32) -> Option<&mut Group> {
        self.groups.iter_mut().find(|g| g.id == id)
    }

    /// Restores a group (from the saved session) with its own id.
    pub fn add_group(&mut self, g: Group) {
        self.next_group = self.next_group.max(g.id + 1);
        if self.group(g.id).is_none() {
            self.groups.push(g);
        }
    }

    /// Puts tab `i` in a new group; returns its id.
    pub fn new_group(&mut self, i: usize) -> Option<u32> {
        if self.tabs.get(i)?.pinned {
            return None;
        }
        let id = self.next_group;
        self.next_group += 1;
        let used: Vec<u8> = self.groups.iter().map(|g| g.color).collect();
        let color = (0..GROUP_COLORS)
            .find(|c| !used.contains(c))
            .unwrap_or((id % u32::from(GROUP_COLORS)) as u8);
        self.groups.push(Group {
            id,
            name: String::new(),
            color,
            collapsed: false,
        });
        self.join_group(i, id);
        Some(id)
    }

    /// Moves tab `i` into group `id` (after its last tab).
    pub fn join_group(&mut self, i: usize, id: u32) {
        if self.group(id).is_none() || self.tabs.get(i).is_none_or(|t| t.pinned) {
            return;
        }
        let active_view = self.active().map(|t| t.view);
        let mut t = self.tabs.remove(i);
        t.group = Some(id);
        let at = self
            .tabs
            .iter()
            .rposition(|x| x.group == Some(id))
            .map_or(i.min(self.tabs.len()), |j| j + 1);
        self.tabs.insert(at, t);
        if let Some(v) = active_view {
            self.active = self.index_of(v).unwrap_or(0);
        }
        self.prune_groups();
    }

    /// Takes tab `i` out of its group (it goes just after the group).
    pub fn leave_group(&mut self, i: usize) {
        let Some(g) = self.tabs.get(i).and_then(|t| t.group) else {
            return;
        };
        let last = self
            .tabs
            .iter()
            .rposition(|x| x.group == Some(g))
            .unwrap_or(i);
        let active_view = self.active().map(|t| t.view);
        let mut t = self.tabs.remove(i);
        t.group = None;
        self.tabs.insert(last.min(self.tabs.len()), t);
        if let Some(v) = active_view {
            self.active = self.index_of(v).unwrap_or(0);
        }
        self.prune_groups();
    }

    /// Ungroups every tab of group `id` (the tabs stay open).
    pub fn ungroup(&mut self, id: u32) {
        for t in &mut self.tabs {
            if t.group == Some(id) {
                t.group = None;
            }
        }
        self.prune_groups();
    }

    /// Folds or unfolds group `id`. Folding the active tab's group shows
    /// the nearest tab outside it; with none, the group stays open.
    pub fn toggle_collapsed(&mut self, id: u32) {
        let Some(g) = self.group(id).cloned() else {
            return;
        };
        if g.collapsed {
            if let Some(g) = self.group_mut(id) {
                g.collapsed = false;
            }
            return;
        }
        if self.active().and_then(|t| t.group) == Some(id) {
            let outside = (0..self.tabs.len())
                .filter(|&j| self.tabs[j].group != Some(id) && self.shown(j))
                .min_by_key(|&j| j.abs_diff(self.active));
            match outside {
                Some(j) => self.active = j,
                None => return,
            }
        }
        if let Some(g) = self.group_mut(id) {
            g.collapsed = true;
        }
    }

    /// Tab `i` is in the strip (not folded away in a group).
    pub fn shown(&self, i: usize) -> bool {
        self.tabs
            .get(i)
            .and_then(|t| t.group)
            .and_then(|g| self.group(g))
            .is_none_or(|g| !g.collapsed)
    }

    /// The views of the tabs in group `id`.
    pub fn group_views(&self, id: u32) -> Vec<ViewId> {
        self.tabs
            .iter()
            .filter(|t| t.group == Some(id))
            .map(|t| t.view)
            .collect()
    }

    /// Groups with no tabs left are removed.
    fn prune_groups(&mut self) {
        let tabs = &self.tabs;
        self.groups
            .retain(|g| tabs.iter().any(|t| t.group == Some(g.id)));
    }

    // Closing several.

    /// The views of every tab but `i` and the pinned ones.
    pub fn others(&self, i: usize) -> Vec<ViewId> {
        self.tabs
            .iter()
            .enumerate()
            .filter(|(j, t)| *j != i && !t.pinned)
            .map(|(_, t)| t.view)
            .collect()
    }

    /// The views of the tabs to the right of `i`.
    pub fn to_right(&self, i: usize) -> Vec<ViewId> {
        self.tabs.iter().skip(i + 1).map(|t| t.view).collect()
    }

    /// Open and recently closed tabs whose title or address has every word
    /// of `query` (any case); open tabs first, most recently closed next.
    pub fn search(&self, query: &str) -> Vec<Found> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let has = |title: &str, url: &str| {
            let hay = format!("{} {}", title.to_lowercase(), url.to_lowercase());
            words.iter().all(|w| hay.contains(w.as_str()))
        };
        let mut out: Vec<Found> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| has(&t.title, &t.url))
            .map(|(i, _)| Found::Open(i))
            .collect();
        out.extend(
            self.closed
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, c)| has(&c.title, &c.url))
                .map(|(i, _)| Found::Closed(i)),
        );
        out
    }

    /// Tabs to put to sleep at time `now`: shown more than `after` seconds
    /// ago, and not active, pinned, playing sound, private (its session
    /// would be lost), loading, or already asleep. `keep` stays awake too
    /// (split view's other page).
    pub fn drowsy(&self, now: i64, after: i64, keep: Option<ViewId>) -> Vec<usize> {
        self.tabs
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                *i != self.active
                    && !t.pinned
                    && !t.audible
                    && !t.private
                    && !t.loading
                    && !t.asleep
                    && Some(t.view) != keep
                    && t.url != crate::HOME
                    && now - t.last_used > after
            })
            .map(|(i, _)| i)
            .collect()
    }
}
