//! Conservative recognizer for direct HTTPS conferencing destinations.
//! No networking, redirect resolution, or shell execution.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Teams,
    Meet,
    Zoom,
    Webex,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Teams => "Microsoft Teams",
            Self::Meet => "Google Meet",
            Self::Zoom => "Zoom",
            Self::Webex => "Webex",
        }
    }
    pub fn indicator(self) -> &'static str {
        match self {
            Self::Teams => "Teams",
            Self::Meet => "Meet",
            Self::Zoom => "Zoom",
            Self::Webex => "Webex",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Meeting {
    provider: Provider,
    url: String,
}

// Avoid accidentally exposing invitation credentials in debug diagnostics.
impl std::fmt::Debug for Meeting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Meeting").field("provider", &self.provider).finish_non_exhaustive()
    }
}

impl Meeting {
    pub fn provider(&self) -> Provider { self.provider }
    pub fn url(&self) -> &str { &self.url }

    /// Accept a deliberately narrow URL subset: ASCII HTTPS, DNS authority,
    /// no credentials, no nonstandard port, valid percent escapes. Do not
    /// decode or reconstruct the path/query: invitation tokens are opaque.
    pub fn parse(candidate: &str) -> Option<Self> {
        if candidate.len() > 8192 || !candidate.is_ascii() {
            return None;
        }
        let bytes = candidate.as_bytes();
        if bytes.iter().any(|b| !matches!(*b, 0x21..=0x7e) || b"\\<>\"`{}|^[]".contains(b)) {
            return None;
        }
        for (i, b) in bytes.iter().enumerate() {
            if *b == b'%' && !bytes.get(i + 1..i + 3).is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit)) {
                return None;
            }
        }
        let (scheme, rest) = candidate.split_once("://")?;
        if !scheme.eq_ignore_ascii_case("https") { return None; }
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(authority_end);
        let host = authority.strip_suffix(":443").unwrap_or(authority).to_ascii_lowercase();
        if !valid_host(&host) { return None; }
        let (path_query, _) = tail.split_once('#').unwrap_or((tail, ""));
        let (path, query) = path_query.split_once('?').unwrap_or((path_query, ""));
        let path = path.strip_prefix('/')?;
        let parts: Vec<_> = path.split('/').collect();
        // Reject dot segments. Encoded separators in opaque meeting
        // tokens remain untouched.
        if parts.iter().any(|part| matches!(part.to_ascii_lowercase().as_str(), "." | ".." | "%2e" | "%2e%2e" | ".%2e" | "%2e.")) {
            return None;
        }
        let at = |i: usize, value: &str| parts.get(i).is_some_and(|p| p.eq_ignore_ascii_case(value));
        let has = |i: usize| parts.get(i).is_some_and(|p| !p.is_empty());
        let provider = if matches!(host.as_str(), "teams.microsoft.com" | "teams.live.com" | "teams.cloud.microsoft")
            && ((at(0, "l") && at(1, "meetup-join") && has(2)) || (at(0, "meet") && has(1))) {
            Provider::Teams
        } else if host == "meet.google.com" && (parts.len() == 1 || (parts.len() == 2 && parts[1].is_empty()))
            && meet_code(parts[0]) {
            Provider::Meet
        } else if (domain(&host, "zoom.us") || domain(&host, "zoomgov.com"))
            && (((at(0, "j") || at(0, "my")) && has(1)) || (at(0, "wc") && at(1, "join") && has(2))) {
            Provider::Zoom
        } else if domain(&host, "webex.com")
            && ((at(0, "meet") && has(1)) || (parts.last().is_some_and(|p| p.eq_ignore_ascii_case("j.php"))
                && query.split('&').any(|pair| pair.split_once('=').is_some_and(|(key, value)| key.eq_ignore_ascii_case("mtid") && !value.is_empty())))) {
            Provider::Webex
        } else {
            return None;
        };
        Some(Self { provider, url: format!("https://{rest}") })
    }
}

fn valid_host(host: &str) -> bool {
    host.len() <= 253 && host.split('.').all(|label| {
        !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

fn domain(host: &str, suffix: &str) -> bool {
    host == suffix || host.strip_suffix(suffix).is_some_and(|prefix| prefix.ends_with('.'))
}

fn meet_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    bytes.len() == 12 && bytes.iter().enumerate().all(|(i, b)| {
        if i == 3 || i == 8 { *b == b'-' } else { b.is_ascii_alphabetic() }
    })
}

#[cfg(any(target_os = "macos", agenda_eds))]
pub(crate) fn deserialize_candidates<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Meeting>, D::Error> {
    use serde::Deserialize;
    let candidates = Vec::<String>::deserialize(deserializer)?;
    Ok(candidates.iter().find_map(|candidate| Meeting::parse(candidate)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognized_direct_meeting_formats_preserve_tokens() {
        for (url, provider) in [
            ("https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0?context=%7B%22Tid%22%3A%22abc%22%7D", Provider::Teams),
            ("https://teams.live.com/meet/123?p=abc", Provider::Teams),
            ("https://teams.cloud.microsoft/meet/123", Provider::Teams),
            ("https://meet.google.com/abc-defg-hij?authuser=1", Provider::Meet),
            ("https://example.zoom.us/j/123?pwd=a%2Bb%3D", Provider::Zoom),
            ("https://zoomgov.com/wc/join/123", Provider::Zoom),
            ("https://example.webex.com/meet/example", Provider::Webex),
            ("https://example.webex.com/example/j.php?MTID=abc", Provider::Webex),
        ] {
            let meeting = Meeting::parse(url).unwrap();
            assert_eq!(meeting.provider(), provider);
            assert_eq!(meeting.url(), url);
        }
        assert_eq!(Meeting::parse("HTTPS://TEAMS.MICROSOFT.COM:443/meet/123").unwrap().url(), "https://TEAMS.MICROSOFT.COM:443/meet/123");
    }

    #[test]
    fn rejects_non_meeting_and_ambiguous_destinations() {
        for url in [
            "http://teams.microsoft.com/meet/123", "https://teams.microsoft.com.evil.example/meet/123",
            "https://evilzoom.us/j/123", "https://zoom.us@evil.example/j/123",
            "https://evil.example@zoom.us/j/123", "https://zoom.us:444/j/123",
            "https://zoom.us./j/123", "https://%7aoom.us/j/123", "https://zoom.us\\@evil.example/j/123",
            "https://zoom.us/j/123\n", "https://zoom.us/j/%zz", "https://zoom.us/j/../profile",
            "https://zoom.us/j/%2e%2e/profile", "https://zoom.us/j/", "https://zoom.us/s/123",
            "https://teams.microsoft.com/", "https://meet.google.com/landing", "https://webex.com/j.php?x=abc",
            "https://nam01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fzoom.us%2Fj%2F123",
        ] {
            assert!(Meeting::parse(url).is_none(), "unexpected recognition: {url}");
        }
        assert!(Meeting::parse(&format!("https://zoom.us/j/{}", "a".repeat(8192))).is_none());
    }

    #[test]
    fn debug_output_omits_invitation_credentials() {
        let meeting = Meeting::parse("https://zoom.us/j/123?pwd=private-token").unwrap();
        assert!(!format!("{meeting:?}").contains("private-token"));
    }
}
