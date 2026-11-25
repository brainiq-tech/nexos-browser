//! GPT-2-style byte-level BPE, from the model's own vocabulary and merges
//! (`tokenizer.ggml.model = gpt2`).
//!
//! - **Pre-tokenisation:** digits are split one by one (the `smollm` and
//!   similar presets), then the GPT-2 pattern
//!   `'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+`,
//!   implemented by hand (no regex engine). `\p{L}` is approximated as
//!   "alphabetic and not numeric", which differs from Unicode's Letter
//!   category only for combining marks.
//! - **Bytes:** each byte of a piece becomes GPT-2's printable stand-in
//!   character; BPE then merges adjacent symbols by merge rank.
//! - **Special tokens:** (`<|im_start|>` and the like) are **never** produced
//!   from text. Only code inserts them ([`Tokenizer::special`]), so text in a
//!   document can't open a fake chat turn.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use nexos_gguf::Gguf;

/// Why the tokenizer couldn't be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokError {
    /// Not a byte-level BPE vocabulary (`tokenizer.ggml.model` isn't `gpt2`).
    UnsupportedModel,
    /// The vocabulary or merges are missing or malformed (what was wrong).
    BadVocab(&'static str),
}

/// Token kinds (`tokenizer.ggml.token_type`).
const CONTROL: i64 = 3;
const USER_DEFINED: i64 = 4;

/// A byte-level BPE tokenizer.
#[derive(Debug)]
pub struct Tokenizer {
    tokens: Vec<String>,
    ids: BTreeMap<String, u32>,
    /// (left, right) → (rank, merged id).
    merges: BTreeMap<(u32, u32), (u32, u32)>,
    /// Byte → the id of its stand-in character (`None`: not in the
    /// vocabulary; such bytes are dropped, as Hugging Face tokenizers do).
    byte_ids: [Option<u32>; 256],
    /// Stand-in character → byte.
    unbyte: BTreeMap<char, u8>,
    special: Vec<bool>,
    /// Beginning of sequence, end of sequence.
    pub bos: Option<u32>,
    /// End of sequence (or end of turn).
    pub eos: Option<u32>,
}

/// GPT-2's byte → printable character table.
fn byte_chars() -> [char; 256] {
    let mut out = ['\0'; 256];
    let mut n = 0u32;
    for b in 0..256u32 {
        let printable =
            (0x21..=0x7e).contains(&b) || (0xa1..=0xac).contains(&b) || (0xae..=0xff).contains(&b);
        let c = if printable {
            b
        } else {
            n += 1;
            255 + n
        };
        out[b as usize] = char::from_u32(c).unwrap_or('\0');
    }
    out
}

fn is_l(c: char) -> bool {
    c.is_alphabetic() && !c.is_numeric()
}
fn is_n(c: char) -> bool {
    c.is_numeric()
}

/// Splits `text` into pre-tokens (byte ranges).
#[must_use]
pub fn pre_tokenize(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    // Stage 1: every digit on its own.
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if is_n(c) {
            if start < i {
                gpt2_split(&text[start..i], &mut out);
            }
            out.push(&text[i..i + c.len_utf8()]);
            start = i + c.len_utf8();
        }
    }
    if start < text.len() {
        gpt2_split(&text[start..], &mut out);
    }
    out
}

/// The GPT-2 pattern over one segment.
fn gpt2_split<'a>(s: &'a str, out: &mut Vec<&'a str>) {
    let cs: Vec<(usize, char)> = s.char_indices().collect();
    let n = cs.len();
    let at = |i: usize| if i < n { cs[i].0 } else { s.len() };
    let mut i = 0;
    while i < n {
        let c = cs[i].1;
        // Contractions.
        if c == '\'' && i + 1 < n {
            let c1 = cs[i + 1].1;
            let c2 = cs.get(i + 2).map(|x| x.1);
            let len = match (c1, c2) {
                ('s' | 't' | 'm' | 'd', _) => 2,
                ('r', Some('e')) | ('v', Some('e')) | ('l', Some('l')) => 3,
                _ => 0,
            };
            if len > 0 {
                out.push(&s[at(i)..at(i + len)]);
                i += len;
                continue;
            }
        }
        let j = if c == ' ' && i + 1 < n { i + 1 } else { i };
        let cj = cs[j].1;
        let class = |x: char| -> u8 {
            if is_l(x) {
                0
            } else if is_n(x) {
                1
            } else if x.is_whitespace() {
                3
            } else {
                2
            }
        };
        let k = class(cj);
        if k != 3 && !(j == i && c == ' ') {
            let mut e = j + 1;
            while e < n && class(cs[e].1) == k {
                e += 1;
            }
            out.push(&s[at(i)..at(e)]);
            i = e;
            continue;
        }
        // Whitespace: a run; if a non-space follows, leave its last character
        // to join the next piece (`\s+(?!\S)`), unless the run is one character.
        let mut e = i;
        while e < n && cs[e].1.is_whitespace() {
            e += 1;
        }
        let end = if e < n && e - i > 1 { e - 1 } else { e };
        out.push(&s[at(i)..at(end)]);
        i = end;
    }
}

impl Tokenizer {
    /// The tokenizer stored in a GGUF file.
    pub fn from_gguf(g: &Gguf<'_>) -> Result<Tokenizer, TokError> {
        if g.str("tokenizer.ggml.model") != Some("gpt2") {
            return Err(TokError::UnsupportedModel);
        }
        let toks = g
            .array("tokenizer.ggml.tokens")
            .ok_or(TokError::BadVocab("no token list"))?;
        if !toks.is_strings() || toks.is_empty() || toks.len() > 1 << 20 {
            return Err(TokError::BadVocab("bad token list"));
        }
        let mut tokens = Vec::with_capacity(toks.len());
        for v in toks.iter() {
            tokens.push(String::from(
                v.as_str().ok_or(TokError::BadVocab("a token isn't text"))?,
            ));
        }
        let mut special = alloc::vec![false; tokens.len()];
        if let Some(types) = g.array("tokenizer.ggml.token_type") {
            for (i, v) in types.iter().enumerate().take(tokens.len()) {
                let t = match v {
                    nexos_gguf::Value::Int(t) => t,
                    nexos_gguf::Value::Uint(t) => t as i64,
                    _ => 1,
                };
                special[i] = t == CONTROL || t == USER_DEFINED;
            }
        }
        let mut ids = BTreeMap::new();
        for (i, t) in tokens.iter().enumerate() {
            ids.entry(t.clone()).or_insert(i as u32);
        }
        let chars = byte_chars();
        let mut byte_ids = [None; 256];
        let mut unbyte = BTreeMap::new();
        let mut buf = [0u8; 4];
        for (b, c) in chars.iter().enumerate() {
            byte_ids[b] = ids.get(c.encode_utf8(&mut buf) as &str).copied();
            unbyte.insert(*c, b as u8);
        }
        let mut merges = BTreeMap::new();
        if let Some(ms) = g.array("tokenizer.ggml.merges") {
            for (rank, v) in ms.iter().enumerate() {
                let m = v.as_str().ok_or(TokError::BadVocab("a merge isn't text"))?;
                let (a, b) = m
                    .split_once(' ')
                    .ok_or(TokError::BadVocab("a merge has no space"))?;
                let (Some(&ia), Some(&ib)) = (ids.get(a), ids.get(b)) else {
                    continue;
                };
                let mut joined = String::with_capacity(a.len() + b.len());
                joined.push_str(a);
                joined.push_str(b);
                if let Some(&im) = ids.get(&joined) {
                    merges.entry((ia, ib)).or_insert((rank as u32, im));
                }
            }
        }
        let id = |k: &str| {
            g.uint(k)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&v| (v as usize) < tokens.len())
        };
        Ok(Tokenizer {
            bos: id("tokenizer.ggml.bos_token_id"),
            eos: id("tokenizer.ggml.eos_token_id"),
            tokens,
            ids,
            merges,
            byte_ids,
            unbyte,
            special,
        })
    }

    /// Vocabulary size.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    /// Whether the vocabulary is empty (never, once built).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    /// The id of a special token by its text (such as `<|im_start|>`).
    #[must_use]
    pub fn special(&self, text: &str) -> Option<u32> {
        self.ids
            .get(text)
            .copied()
            .filter(|&i| self.special[i as usize])
    }

    /// Whether `id` is a special (control) token.
    #[must_use]
    pub fn is_special(&self, id: u32) -> bool {
        self.special.get(id as usize).copied().unwrap_or(false)
    }

    /// Text to token ids. Special-token text is treated as ordinary text.
    #[must_use]
    pub fn encode(&self, text: &str) -> Vec<u32> {
        let mut out = Vec::new();
        for piece in pre_tokenize(text) {
            self.bpe(piece, &mut out);
        }
        out
    }

    fn bpe(&self, piece: &str, out: &mut Vec<u32>) {
        let mut syms: Vec<u32> = piece
            .bytes()
            .filter_map(|b| self.byte_ids[b as usize])
            .collect();
        loop {
            let mut best: Option<(u32, usize, u32)> = None;
            for i in 0..syms.len().saturating_sub(1) {
                if let Some(&(rank, merged)) = self.merges.get(&(syms[i], syms[i + 1]))
                    && best.is_none_or(|(r, _, _)| rank < r)
                {
                    best = Some((rank, i, merged));
                }
            }
            let Some((_, pos, merged)) = best else { break };
            // Merge every non-overlapping occurrence of that pair, left to right
            // (pairs made from the new token always rank later, so this is
            // the same as merging one at a time).
            let pair = (syms[pos], syms[pos + 1]);
            let mut next = Vec::with_capacity(syms.len());
            let mut i = 0;
            while i < syms.len() {
                if i + 1 < syms.len() && (syms[i], syms[i + 1]) == pair {
                    next.push(merged);
                    i += 2;
                } else {
                    next.push(syms[i]);
                    i += 1;
                }
            }
            syms = next;
        }
        out.extend_from_slice(&syms);
    }

    /// The bytes a token stands for (special tokens: none).
    pub fn token_bytes(&self, id: u32, out: &mut Vec<u8>) {
        let Some(t) = self.tokens.get(id as usize) else {
            return;
        };
        if self.is_special(id) {
            return;
        }
        for c in t.chars() {
            match self.unbyte.get(&c) {
                Some(&b) => out.push(b),
                None => {
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                }
            }
        }
    }

    /// The vocabulary entry for `id` (as stored, in stand-in characters).
    #[must_use]
    pub fn token_text(&self, id: u32) -> Option<&str> {
        self.tokens.get(id as usize).map(String::as_str)
    }

    /// Token ids back to text (invalid UTF-8 replaced).
    #[must_use]
    pub fn decode(&self, ids: &[u32]) -> String {
        let mut b = Vec::new();
        for &i in ids {
            self.token_bytes(i, &mut b);
        }
        String::from_utf8_lossy(&b).into_owned()
    }
}

/// Turns a token stream into text, holding back incomplete UTF-8.
#[derive(Debug, Default)]
pub struct Utf8Stream {
    pending: Vec<u8>,
}

impl Utf8Stream {
    /// Adds a token's bytes; returns the text that is now complete.
    pub fn push(&mut self, tok: &Tokenizer, id: u32) -> String {
        tok.token_bytes(id, &mut self.pending);
        let valid = match core::str::from_utf8(&self.pending) {
            Ok(_) => self.pending.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(e) => e.valid_up_to() + e.error_len().unwrap_or(1),
        };
        let done: Vec<u8> = self.pending.drain(..valid).collect();
        String::from_utf8_lossy(&done).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pre_tokenizer_follows_gpt2() {
        assert_eq!(pre_tokenize("Hello world"), ["Hello", " world"]);
        assert_eq!(
            pre_tokenize("I'm here, it's 2026!"),
            [
                "I", "'m", " here", ",", " it", "'s", " ", "2", "0", "2", "6", "!"
            ]
        );
        assert_eq!(pre_tokenize("a  b"), ["a", " ", " b"]);
        assert_eq!(pre_tokenize("line\nNext"), ["line", "\n", "Next"]);
        assert_eq!(pre_tokenize("x\n\n  y"), ["x", "\n\n ", " y"]);
        assert_eq!(pre_tokenize("end  "), ["end", "  "]);
        assert_eq!(pre_tokenize("café ü"), ["café", " ü"]);
        assert_eq!(
            pre_tokenize("<|im_start|>"),
            ["<|", "im", "_", "start", "|>"]
        );
        assert_eq!(pre_tokenize(""), Vec::<&str>::new());
    }

    #[test]
    fn byte_table_is_a_bijection() {
        let c = byte_chars();
        let mut v: Vec<char> = c.to_vec();
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), 256);
        assert_eq!(c[b' ' as usize], 'Ġ');
        assert_eq!(c[b'\n' as usize], 'Ċ');
        assert_eq!(c[b'A' as usize], 'A');
    }

    proptest::proptest! {
        #[test]
        fn pre_tokens_cover_the_text(s in "\\PC{0,40}") {
            let parts = pre_tokenize(&s);
            proptest::prop_assert_eq!(parts.concat(), s.clone());
            proptest::prop_assert!(parts.iter().all(|p| !p.is_empty()));
        }
    }
}
