//! Dangerous sites, from open lists checked on this computer: no address
//! is sent anywhere to be checked.

/// Why a site is listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Threat {
    /// Serves malware (URLhaus, via the malware-filter project; CC0).
    Malware,
    /// A phishing site (the Phishing.Database project; MIT).
    Phishing,
    /// An adult (18+) site (the Block List Project; public domain). Only a
    /// question, in normal tabs: open it privately?
    Adult,
}

/// Listed hosts, sorted, for one kind of threat.
#[derive(Debug, Clone, Default)]
pub struct List {
    hosts: Vec<Box<str>>,
}

impl List {
    /// Reads a hosts file (`0.0.0.0 host`) or a list of domains, one per
    /// line; `#` starts a comment.
    pub fn parse(text: &str) -> List {
        let mut hosts: Vec<Box<str>> = text
            .lines()
            .filter_map(|l| {
                let l = l.split('#').next()?.trim();
                let h = l.split_whitespace().last()?;
                let h = h.trim_end_matches('.').to_ascii_lowercase();
                let ok = h.contains('.')
                    && h.len() < 254
                    && h.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
                    && !matches!(h.as_str(), "0.0.0.0" | "127.0.0.1" | "localhost");
                ok.then(|| h.into_boxed_str())
            })
            .collect();
        hosts.sort_unstable();
        hosts.dedup();
        List { hosts }
    }

    pub fn len(&self) -> usize {
        self.hosts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty()
    }

    fn has(&self, h: &str) -> bool {
        self.hosts.binary_search_by(|x| (**x).cmp(h)).is_ok()
    }

    /// The host, or a domain it's under, is listed.
    pub fn matches(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let mut h = host.as_str();
        loop {
            if self.has(h) {
                return true;
            }
            match h.split_once('.') {
                // Never a bare top-level domain (`com`).
                Some((_, rest)) if rest.contains('.') => h = rest,
                _ => return false,
            }
        }
    }
}

/// Both lists.
#[derive(Debug, Clone, Default)]
pub struct Lists {
    pub malware: List,
    pub phishing: List,
}

impl Lists {
    /// What `host` is listed for, malware first.
    pub fn check(&self, host: &str) -> Option<Threat> {
        if host.is_empty() {
            return None;
        }
        if self.malware.matches(host) {
            Some(Threat::Malware)
        } else if self.phishing.matches(host) {
            Some(Threat::Phishing)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_hosts_and_their_subdomains_match_but_not_their_parents() {
        let l = Lists {
            malware: List::parse("# comment\n0.0.0.0 bad.example\n0.0.0.0 0.0.0.0\n"),
            phishing: List::parse("login-bank.test\nsub.shared-host.org\n"),
        };
        assert_eq!(l.malware.len(), 1);
        assert_eq!(l.check("bad.example"), Some(Threat::Malware));
        assert_eq!(l.check("x.y.BAD.example."), Some(Threat::Malware));
        assert_eq!(l.check("login-bank.test"), Some(Threat::Phishing));
        assert_eq!(l.check("sub.shared-host.org"), Some(Threat::Phishing));
        assert_eq!(
            l.check("shared-host.org"),
            None,
            "a listed subdomain isn't its parent"
        );
        assert_eq!(l.check("example"), None);
        assert_eq!(l.check("good.example"), None);
        assert_eq!(l.check(""), None);
    }
}
