//! Browser settings kept in the profile (`settings.tsv`: key, tab, value).

use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Prefs {
    path: Option<PathBuf>,
    items: Vec<(String, String)>,
}

impl Prefs {
    pub fn open(dir: &Path) -> Prefs {
        let path = dir.join("settings.tsv");
        let items = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Prefs {
            path: Some(path),
            items,
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Every (key, value).
    pub fn items(&self) -> &[(String, String)] {
        &self.items
    }

    pub fn remove(&mut self, key: &str) {
        if self.get(key).is_some() {
            self.items.retain(|(k, _)| k != key);
            // Saved by setting what's left.
            if let Some((k, v)) = self.items.first().cloned() {
                self.set(&k, &v);
            } else if let Some(p) = &self.path {
                let _ = std::fs::write(p, "");
            }
        }
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let value: String = value.chars().filter(|c| *c != '\t' && *c != '\n').collect();
        match self.items.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = value,
            None => self.items.push((key.to_string(), value)),
        }
        if let Some(p) = &self.path {
            let text: String = self
                .items
                .iter()
                .map(|(k, v)| format!("{k}\t{v}\n"))
                .collect();
            let tmp = p.with_extension("tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(tmp, p);
            }
        }
    }
}
