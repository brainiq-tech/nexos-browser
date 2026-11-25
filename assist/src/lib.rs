//! NexOS AI for web pages, on this computer.
//!
//! Every answer is drawn from the page itself: sentences are scored and the
//! best are quoted as they are, so nothing is invented. (A small language
//! model would sound fluent but make facts up; quoting can't.)
//!
//! - [`summary`]: the page's key sentences, in their order.
//! - [`answer`]: the passages that best answer a question (BM25).
//! - [`topics`]: the words a page is mostly about.
//! - [`compare`]: what several pages share and what sets each apart.
//! - [`reading_minutes`].

use std::collections::HashMap;

/// Words too common to tell pages apart.
const STOP: &[&str] = &[
    "a", "about", "above", "after", "again", "all", "also", "am", "an", "and", "any", "are", "as",
    "at", "be", "because", "been", "before", "being", "below", "between", "both", "but", "by",
    "can", "could", "did", "do", "does", "doing", "down", "during", "each", "few", "for", "from",
    "further", "had", "has", "have", "having", "he", "her", "here", "hers", "him", "his", "how",
    "i", "if", "in", "into", "is", "it", "its", "itself", "just", "me", "more", "most", "my", "no",
    "nor", "not", "now", "of", "off", "on", "once", "only", "or", "other", "our", "out", "over",
    "own", "same", "she", "should", "so", "some", "such", "than", "that", "the", "their", "them",
    "then", "there", "these", "they", "this", "those", "through", "to", "too", "under", "until",
    "up", "very", "was", "we", "were", "what", "when", "where", "which", "while", "who", "whom",
    "why", "will", "with", "would", "you", "your", "yours", "one", "two", "new", "may", "said",
    "like", "get", "use", "used", "using", "many", "much", "even", "make", "made", "way", "well",
    "first", "people", "time", "year", "years", "says", "also",
];

/// A page's words, lower case, without stop words.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\'').to_lowercase())
        .filter(|w| {
            w.chars().count() > 2
                && !STOP.contains(&w.as_str())
                && !w.chars().all(|c| c.is_ascii_digit())
        })
        .collect()
}

/// The page's sentences (paragraph breaks end one too), tidied.
pub fn sentences(text: &str) -> Vec<String> {
    let text = strip_marks(text);
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        let chars: Vec<char> = para.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            cur.push(c);
            let end = matches!(c, '.' | '!' | '?')
                && chars.get(i + 1).is_none_or(|n| n.is_whitespace())
                && !ends_with_abbrev(&cur);
            if end {
                push_sentence(&mut out, &cur);
                cur.clear();
            }
        }
        push_sentence(&mut out, &cur);
    }
    out
}

fn ends_with_abbrev(s: &str) -> bool {
    let last = s.trim_end_matches('.').rsplit(' ').next().unwrap_or("");
    matches!(
        last,
        "Mr" | "Mrs" | "Ms" | "Dr" | "St" | "vs" | "e.g" | "i.e" | "etc" | "Inc" | "No" | "U.S"
    ) || (last.len() == 1 && last.chars().all(char::is_uppercase))
}

fn push_sentence(out: &mut Vec<String>, s: &str) {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_start_matches("# ").to_string();
    // Skip fragments (menus, buttons, captions) and citations.
    if t.split(' ').count() >= 6 && t.chars().count() <= 600 && !citation(&t) {
        out.push(t);
    }
}

/// A reference or citation rather than prose: mostly Title Case words, or
/// the marks references carry.
fn citation(t: &str) -> bool {
    // Code, not prose.
    let code = t
        .chars()
        .filter(|c| matches!(c, '{' | '}' | ';' | '=' | '(' | ')'))
        .count();
    if code * 25 > t.chars().count() {
        return true;
    }
    const MARKS: [&str; 9] = [
        "Jump up",
        "Retrieved ",
        "ISBN",
        "Archived from",
        "doi:",
        "pp.",
        "Accessed ",
        "(ed.)",
        "et al.",
    ];
    if MARKS.iter().any(|m| t.contains(m)) {
        return true;
    }
    let ws: Vec<&str> = t
        .split(' ')
        .filter(|w| w.chars().next().is_some_and(char::is_alphabetic))
        .collect();
    if ws.len() < 6 {
        return false;
    }
    let caps = ws
        .iter()
        .filter(|w| w.chars().next().is_some_and(char::is_uppercase))
        .count();
    // Prose has a capital now and then; titles have them on most words.
    caps * 10 > ws.len() * 6
}

/// Removes citation marks: `[31]`, `[note 6]`, `[22]: 5:41`.
fn strip_marks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        match after.find(']') {
            Some(j) if j <= 14 && after[1..j].chars().all(|c| c.is_alphanumeric() || c == ' ') => {
                rest = &after[j + 1..];
                // A page number after a citation: ": 5:41".
                if let Some(r) = rest.strip_prefix(": ") {
                    let k = r
                        .find(|c: char| !(c.is_ascii_digit() || c == ':' || c == '-' || c == '–'))
                        .unwrap_or(r.len());
                    if k > 0 {
                        rest = &r[k..];
                    }
                }
            }
            _ => {
                out.push('[');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn freqs(text: &str) -> HashMap<String, f64> {
    let mut f = HashMap::new();
    for w in words(text) {
        *f.entry(w).or_insert(0.0) += 1.0;
    }
    f
}

/// The `n` key sentences, in the page's order.
pub fn summary(text: &str, n: usize) -> Vec<String> {
    let s = sentences(text);
    if s.len() <= n {
        return s;
    }
    let f = freqs(text);
    let max = f.values().cloned().fold(1.0, f64::max);
    let mut scored: Vec<(f64, usize)> = s
        .iter()
        .enumerate()
        .map(|(i, sent)| {
            let w = words(sent);
            let base: f64 = w
                .iter()
                .map(|x| f.get(x).copied().unwrap_or(0.0) / max)
                .sum::<f64>()
                / (w.len() as f64).sqrt().max(1.0);
            // The opening of an article usually says what it's about.
            let lead = if i < 3 { 0.15 * (3 - i) as f64 } else { 0.0 };
            (base + lead, i)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut pick: Vec<usize> = scored.iter().take(n).map(|x| x.1).collect();
    pick.sort_unstable();
    pick.into_iter().map(|i| s[i].clone()).collect()
}

/// The words a page is mostly about (most frequent first).
pub fn topics(text: &str, n: usize) -> Vec<String> {
    let mut v: Vec<(String, f64)> = freqs(text).into_iter().collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    v.into_iter().take(n).map(|x| x.0).collect()
}

/// The passages that best answer `question` (BM25 over sentences), best
/// first, with their scores; empty when nothing on the page matches.
pub fn answer(text: &str, question: &str, n: usize) -> Vec<(f64, String)> {
    let mut q: Vec<String> = words(question);
    let asked = q.len();
    // "When did it first appear?": a beginning, in any of its words.
    const ORIGIN: [&str; 12] = [
        "appear",
        "appeared",
        "begin",
        "began",
        "start",
        "started",
        "created",
        "founded",
        "launched",
        "released",
        "invented",
        "introduced",
    ];
    if q.iter()
        .any(|w| ORIGIN.contains(&w.as_str()) || w == "first" || w == "origin")
    {
        // One term for all of them, so a sentence counts once.
        q.push(String::from("@origin"));
    }
    if q.is_empty() {
        return Vec::new();
    }
    let s = sentences(text);
    let docs: Vec<Vec<String>> = s.iter().map(|x| words(x)).collect();
    let n_docs = docs.len().max(1) as f64;
    let avg = docs.iter().map(Vec::len).sum::<usize>() as f64 / n_docs;
    let (k1, b) = (1.4, 0.75);
    let is = |w: &str, t: &str| {
        if t == "@origin" {
            ORIGIN.iter().any(|o| w == *o || stem_eq(w, o))
        } else {
            w == t || stem_eq(w, t)
        }
    };
    let df = |t: &str| docs.iter().filter(|d| d.iter().any(|w| is(w, t))).count() as f64;
    // Words added for the question count half as much as its own.
    let idf: Vec<f64> = q
        .iter()
        .enumerate()
        .map(|(k, t)| {
            ((n_docs - df(t) + 0.5) / (df(t) + 0.5) + 1.0).ln() * if k < asked { 1.0 } else { 0.5 }
        })
        .collect();
    let origin = q.len() > asked;
    let mut scored: Vec<(f64, usize)> = docs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let len = d.len() as f64;
            let score: f64 = q
                .iter()
                .zip(&idf)
                .map(|(t, idf)| {
                    let tf = d.iter().filter(|w| is(w, t)).count().min(1) as f64;
                    if tf == 0.0 {
                        0.0
                    } else {
                        idf * tf * (k1 + 1.0) / (tf + k1 * (1.0 - b + b * len / avg.max(1.0)))
                    }
                })
                .sum();
            (score, i)
        })
        .filter(|x| x.0 > 0.0)
        .collect();
    // What kind of answer the question wants.
    let ql = question.to_lowercase();
    let wants_year = ql.starts_with("when") || ql.contains("what year");
    let wants_number = ql.starts_with("how many") || ql.starts_with("how much");
    let wants_name = ql.starts_with("who");
    let total = s.len().max(1) as f64;
    for (score, i) in scored.iter_mut() {
        let sent = &s[*i];
        // Beginnings are told early in an article.
        if origin {
            *score *= 1.0 + 0.6 * (1.0 - *i as f64 / total);
        }
        let has_year = sent
            .split(|c: char| !c.is_ascii_digit())
            .any(|d| d.len() == 4 && (d.starts_with("19") || d.starts_with("20")));
        let has_number = sent.chars().any(|c| c.is_ascii_digit());
        let names = sent
            .split(' ')
            .skip(1)
            .filter(|w| w.chars().next().is_some_and(char::is_uppercase))
            .count();
        if wants_year && has_year {
            *score *= 1.8;
        }
        if wants_number && has_number {
            *score *= 1.5;
        }
        if wants_name && names >= 2 {
            *score *= 1.6;
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(n)
        .map(|(sc, i)| (sc, s[i].clone()))
        .collect()
}

/// `running` and `run`, `pages` and `page`: the same word.
fn stem_eq(a: &str, b: &str) -> bool {
    let stem = |w: &str| -> String {
        let w = w.trim_end_matches('s');
        for suf in ["ing", "ed", "ly", "er"] {
            if let Some(s) = w.strip_suffix(suf)
                && s.len() >= 3
            {
                return s.to_string();
            }
        }
        w.to_string()
    };
    a.len() > 3 && b.len() > 3 && stem(a) == stem(b)
}

/// About how long the page takes to read (230 words a minute).
pub fn reading_minutes(text: &str) -> usize {
    (text.split_whitespace().count() / 230).max(1)
}

/// What several pages have in common, and what sets each apart.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// Topics most of them share.
    pub shared: Vec<String>,
    /// Per page: (title, its own topics, its key sentence).
    pub each: Vec<(String, Vec<String>, String)>,
}

pub fn compare(pages: &[(String, String)]) -> Comparison {
    let tops: Vec<Vec<String>> = pages.iter().map(|(_, t)| topics(t, 25)).collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    for t in &tops {
        for w in t {
            *count.entry(w.as_str()).or_insert(0) += 1;
        }
    }
    let need = (pages.len() / 2 + 1).max(2).min(pages.len());
    let mut shared: Vec<String> = count
        .iter()
        .filter(|(_, c)| **c >= need)
        .map(|(w, _)| w.to_string())
        .collect();
    shared.sort();
    shared.truncate(10);
    let each = pages
        .iter()
        .zip(&tops)
        .map(|((title, text), t)| {
            let own: Vec<String> = t
                .iter()
                .filter(|w| count.get(w.as_str()) == Some(&1))
                .take(6)
                .cloned()
                .collect();
            (
                title.clone(),
                own,
                summary(text, 1).into_iter().next().unwrap_or_default(),
            )
        })
        .collect();
    Comparison { shared, each }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARTICLE: &str = "The Rust programming language helps developers write fast and reliable software. \
It was started at Mozilla and is now maintained by the Rust Foundation and its community.\n\
Rust guarantees memory safety without a garbage collector by using ownership and borrowing rules. \
The compiler checks these ownership rules before the program ever runs.\n\
Click here to subscribe.\n\
Many companies now use Rust for systems programming, web services and embedded devices. \
The language has a friendly compiler that explains its errors in detail.";

    #[test]
    fn sentences_skip_fragments_and_abbreviations() {
        let s = sentences(
            "Dr. Smith went to the U.S. office on Monday morning today. Menu\nOK. This sentence has enough words in it.",
        );
        assert_eq!(s.len(), 2, "{s:?}");
        assert!(s[0].starts_with("Dr. Smith"));
    }

    #[test]
    fn summaries_quote_key_sentences_in_order() {
        let sum = summary(ARTICLE, 2);
        assert_eq!(sum.len(), 2);
        assert!(
            sum.iter().all(|x| ARTICLE.contains(x.as_str())),
            "quoted as they are"
        );
        assert!(sum[0].contains("Rust programming language"));
        let pos: Vec<usize> = sum
            .iter()
            .map(|x| ARTICLE.find(x.as_str()).unwrap())
            .collect();
        assert!(pos[0] < pos[1], "in the page's order");
    }

    #[test]
    fn answers_find_the_right_passage() {
        let a = answer(ARTICLE, "How does it guarantee memory safety?", 2);
        assert!(a[0].1.contains("memory safety"), "{a:?}");
        let b = answer(ARTICLE, "Who maintains it?", 1);
        assert!(b[0].1.contains("maintained"), "{b:?}");
        assert!(
            answer(ARTICLE, "quantum chromodynamics", 3).is_empty(),
            "nothing made up"
        );
    }

    #[test]
    fn citations_are_not_answers_and_years_answer_when() {
        let t = "Rust began as a personal project by Graydon Hoare in 2006 while he worked at Mozilla.[12] \
The Rust Programming Language (Covers Rust 2018) Second Edition Book Title Here.\n\
Jump up to: Rust Foundation Welcomes Members Announces Donation To The Project.\n\
Mozilla officially sponsored the Rust project starting in the year 2009 with a small team.[22]: 5:41 It grew from there into a big project.";
        let s = sentences(t);
        assert!(
            s.iter().all(|x| !x.contains("Jump up")
                && !x.contains("Second Edition")
                && !x.contains("[12]")),
            "{s:?}"
        );
        assert!(
            s.iter()
                .any(|x| x == "It grew from there into a big project."),
            "split after a citation: {s:?}"
        );
        let a = answer(t, "When did Rust first appear?", 1);
        assert!(a[0].1.contains("2006"), "{a:?}");
    }

    #[test]
    fn topics_and_comparisons() {
        assert_eq!(topics(ARTICLE, 1), vec!["rust"]);
        let c = compare(&[
            (String::from("Rust"), ARTICLE.to_string()),
            (String::from("Go"), "The Go programming language was designed at Google for building simple and reliable software. Go uses a garbage collector and goroutines for concurrency in software.".to_string()),
        ]);
        assert!(c.shared.contains(&String::from("programming")), "{c:?}");
        assert!(c.each[0].1.contains(&String::from("rust")));
        assert!(c.each[1].1.contains(&String::from("goroutines")));
        assert_eq!(reading_minutes(ARTICLE), 1);
    }
}
