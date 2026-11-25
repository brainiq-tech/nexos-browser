//! A one-line text field (the address bar, search boxes, settings).

/// Text, a cursor (in chars) and the selection's other end, if any: the
/// selection runs between `anchor` and `cursor`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Field {
    pub text: String,
    pub cursor: usize,
    pub anchor: Option<usize>,
}

impl Field {
    fn len(&self) -> usize {
        self.text.chars().count()
    }
    pub fn set(&mut self, s: &str) {
        self.text = String::from(s);
        self.cursor = self.len();
        self.anchor = None;
    }
    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.len();
    }
    /// The selected chars, start..end (None if nothing is selected).
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?.min(self.len());
        let c = self.cursor.min(self.len());
        (a != c).then(|| (a.min(c), a.max(c)))
    }
    /// Everything (and something) is selected.
    pub fn all_selected(&self) -> bool {
        !self.text.is_empty() && self.selection() == Some((0, self.len()))
    }
    pub fn selected(&self) -> Option<&str> {
        let (a, b) = self.selection()?;
        Some(&self.text[self.byte(a)..self.byte(b)])
    }
    fn byte(&self, char_index: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_index)
            .map_or(self.text.len(), |(i, _)| i)
    }
    /// Removes the selection; true if there was one.
    fn take_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        let (x, y) = (self.byte(a), self.byte(b));
        self.text.replace_range(x..y, "");
        self.cursor = a;
        self.anchor = None;
        true
    }
    /// Types `s` (replacing the selection).
    pub fn insert(&mut self, s: &str) {
        self.take_selection();
        let s: String = s.chars().filter(|c| !c.is_control()).collect();
        let at = self.byte(self.cursor);
        self.text.insert_str(at, &s);
        self.cursor += s.chars().count();
    }
    pub fn backspace(&mut self) {
        if self.take_selection() {
            return;
        }
        if self.cursor > 0 {
            let (a, b) = (self.byte(self.cursor - 1), self.byte(self.cursor));
            self.text.replace_range(a..b, "");
            self.cursor -= 1;
        }
    }
    pub fn delete(&mut self) {
        if self.take_selection() {
            return;
        }
        if self.cursor < self.len() {
            let (a, b) = (self.byte(self.cursor), self.byte(self.cursor + 1));
            self.text.replace_range(a..b, "");
        }
    }
    /// Moves the cursor to `to`; with `extend` (Shift, or a drag) the
    /// selection grows from where it started.
    pub fn move_to(&mut self, to: usize, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = to.min(self.len());
    }
    pub fn left(&mut self, extend: bool) {
        match self.selection() {
            Some((a, _)) if !extend => self.move_to(a, false),
            _ => self.move_to(self.cursor.saturating_sub(1), extend),
        }
    }
    pub fn right(&mut self, extend: bool) {
        match self.selection() {
            Some((_, b)) if !extend => self.move_to(b, false),
            _ => self.move_to(self.cursor + 1, extend),
        }
    }
    pub fn home(&mut self, extend: bool) {
        self.move_to(0, extend);
    }
    pub fn end(&mut self, extend: bool) {
        self.move_to(self.len(), extend);
    }
    /// Selects the word at `at` (double-click): letters and digits, or a
    /// run of the same other character; a URL's `/`, `.` and `?` end words.
    pub fn select_word(&mut self, at: usize) {
        let chars: Vec<char> = self.text.chars().collect();
        if chars.is_empty() {
            return;
        }
        let at = at.min(chars.len() - 1);
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        let same = |c: char| {
            if word(chars[at]) {
                word(c)
            } else {
                c == chars[at]
            }
        };
        let mut a = at;
        while a > 0 && same(chars[a - 1]) {
            a -= 1;
        }
        let mut b = at;
        while b < chars.len() && same(chars[b]) {
            b += 1;
        }
        self.anchor = Some(a);
        self.cursor = b;
    }
}
