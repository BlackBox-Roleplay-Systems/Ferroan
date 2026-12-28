// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The operator's `[Startup] HttpProxy` route, which the pin's HTTP request
//! module builds in its own constructor and hands to both of its clients.
//!
//! Nothing here is copied: the reading below is re-implemented from
//! `HttpRequestModule.cs` 100-114 and from `System.Net.WebProxy`'s bypass rule,
//! and the .NET answers this module reproduces were measured by running the
//! pinned runtime rather than read out of its source. The pin is
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. The measurements are a recording
//! and not a claim: `tools/proxy-bypass-oracle` is the probe,
//! `fixtures/proxy-bypass/bypass.txt` is what it wrote on .NET 10.0.15 — the
//! SDK that builds it is 10.0.114 and the CLR that answered is 10.0.15, which
//! is why the file's own `RUNTIME` line and not the SDK's is the one named here
//! — and `cargo xtask proxy-bypass-oracle verify` rebuilds it and compares it
//! byte for byte. The tests below read that file, so no answer in them is a
//! table typed by hand.
//!
//! # What the pin builds
//!
//! `HttpRequestModule.Initialise` reads two keys and builds one route: an absent
//! or empty `HttpProxy` leaves its `proxy` null (100 and 102), and a value that is
//! neither builds `new WebProxy(proxyurl, true)` with the exceptions split on `;`
//! when `HttpProxyExceptions` carries any (105-114). 158-164 and 199-205 then
//! select it — no route leaves `UseProxy` false and the handler connects to the
//! request's own target, and a route sets `Proxy` and `UseProxy` and the handler
//! connects to the route. Both constructor arms pass `bypassOnLocal: true`.
//!
//! What the route then does to the address filter is the part this module has to
//! carry. `OutboundUrlFilter.ApplyTo`'s own contract (526-531) is that "a
//! connection to a proxy is left alone", and `ConnectToAllowedAddress` keeps that
//! promise at 579-580 by handing an endpoint that is not the target straight to
//! the proxy connector without judging it (`GoesToTarget`, 499-509). So a request
//! the proxy carries is judged by the early `CheckAllowed` and nothing else: the
//! connect-time walk over the target's answers never runs, because the socket
//! never goes to the target.
//!
//! # The reading is the pin's, and not `url_image::proxy`
//!
//! `crates/ferroan-modules/src/url_image.rs` 232-282 reads the same two keys for
//! the image proxy and trims both, carries a malformed value unvalidated and
//! answers `None` for an empty exceptions key.
//! [D-Q605](../../../docs/decisions/D-Q605-the-url-image-proxy-reading-diverges.md)
//! records all three as divergences of *that* reader and says a follow-up that
//! applies the configured proxy has to settle them first. This is that follow-up,
//! and it settles them the pin's way for the installed path:
//!
//! * **No trim.** `string.IsNullOrEmpty` (102, 106) tests the whole value, so a
//!   value of spaces is not empty and reaches `WebProxy`, which then throws.
//!   [`parse_http_url`] trims inside the value, which is
//!   what `new Uri` does too.
//! * **Validated here.** The pin's constructor throws `UriFormatException` for a
//!   value whose hostname cannot be parsed and `RegexParseException` for an
//!   exception entry that is not a regex, and both leave the module
//!   uninitialised. [`ProxyError`] carries each of those out as the install's own
//!   failure.
//! * **An empty exceptions key is no list, and an empty entry is a list that
//!   bypasses everything.** `""` is `IsNullOrEmpty` and so builds the
//!   two-argument constructor with no bypass list, while `";"` splits to two
//!   empty elements and an empty .NET regex matches every host. The two readings
//!   differ and both are reproduced.
//!
//! [D-Q843](../../../docs/decisions/D-Q843-the-installed-proxy-route.md) records
//! what this module does *not* reproduce: the machine's own addresses under
//! `bypassOnLocal`, and the absence of any match deadline.

use ferroan_diag::Kind;
use ferroan_diag::SCRIPT_HTTP_PROXY_BYTES;
use ferroan_diag::SCRIPT_HTTP_PROXY_EXCEPTIONS;
use ferroan_diag::log_boundary;
use ferroan_diag::refuse;
use ferroan_regex::CaseMapping;
use ferroan_regex::MatchBound;
use ferroan_regex::MatchClock;
use ferroan_regex::MatchError;
use ferroan_regex::PreparedMatch;
use ferroan_regex::prepare_match_with;

use crate::UrlParts;
use crate::parse_http_url;

/// How many bytes either `[Startup]` proxy key may carry, reported under
/// `script-http.proxy-bytes`.
///
/// The figure is the one the module's own URL key already carries
/// (`script-http.url-bytes`): the route's address is one authority, and a value
/// that runs past what a URL can hold is a value pasted by mistake rather than
/// one meant to be read.
pub const PROXY_KEY_CAP: usize = 8192;

/// How many entries `[Startup] HttpProxyExceptions` may carry, reported under
/// `script-http.proxy-exceptions`.
///
/// The same figure the outbound filter's own blacklist and exception lists carry
/// (`script-http.filter-entries`), so a region's two operator lists are bounded
/// alike.
pub const PROXY_EXCEPTION_CAP: usize = 256;

/// The route `[Startup] HttpProxy` names, or `None` when the key carries nothing.
///
/// `bypassOnLocal` is not a field: both constructor arms at `HttpRequestModule.cs`
/// 112 and 114 pass `true`, so a route this region builds always bypasses the
/// local addresses [`ProxyRoute::bypassed`] names.
#[derive(Clone, Debug)]
pub struct ProxyRoute {
    /// The route's address as an absolute URL, normalised the way `System.Uri`
    /// normalises one: a value with no scheme reads as `http`.
    url: String,
    /// The host the route connects to, which is the host `GoesToTarget` compares
    /// against a request's own target.
    host: String,
    /// The port the route connects to.
    port: u16,
    /// One compiled entry per element of the exceptions key, in the key's order.
    entries: Vec<Bypass>,
}

/// One `[Startup] HttpProxyExceptions` element, compiled the way the `WebProxy`
/// constructor compiles it.
#[derive(Clone, Debug)]
struct Bypass {
    /// The element as the operator wrote it, for a readout to name.
    text: String,
    /// The element under `(?i)`, which is the folding `RegexOptions.IgnoreCase`
    /// gives it. .NET passes the option to the `Regex` constructor; Ferroan folds
    /// it into the pattern, because [`ferroan_regex`] takes its case mapping from
    /// the pattern's own inline groups. The two agree on every ASCII host, which
    /// is every host a URL authority can carry.
    prepared: PreparedMatch,
}

/// Why the pin's route could not be built.
///
/// The pin throws all four out of `HttpRequestModule.Initialise`, and the module
/// base class turns a throwing `Initialise` into a module that is never added:
/// one of the region's two script doors is uninstalled and the region still
/// starts. Ferroan's install returns this instead and
/// `crates/ferroan-region/src/startup.rs` answers it with a warning, so the
/// region starts and *both* doors are absent. [D-Q843] records that difference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyError {
    /// A key past [`PROXY_KEY_CAP`], reported under `script-http.proxy-bytes`.
    KeyTooLong {
        /// Which of the two keys, as `section.key`.
        key: &'static str,
        /// How many bytes it carried.
        bytes: usize,
    },
    /// More elements than [`PROXY_EXCEPTION_CAP`], reported under
    /// `script-http.proxy-exceptions`.
    TooManyExceptions {
        /// How many elements the key carried.
        entries: usize,
    },
    /// The pin's `UriFormatException`, "The hostname could not be parsed.", for a
    /// value `new Uri` cannot read a hostname out of.
    BadUrl {
        /// The value as the operator wrote it.
        value: String,
    },
    /// The pin's `RegexParseException`, carrying its own text, for an exception
    /// entry that is not a regex.
    BadPattern {
        /// The element as the operator wrote it.
        entry: String,
        /// The parser's message, which at the pin is `RegexParseException.Message`.
        message: String,
    },
}

impl std::fmt::Display for ProxyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::KeyTooLong { key, bytes } => write!(
                f,
                "{key} carries {bytes} bytes, past the {PROXY_KEY_CAP} this region reads"
            ),
            Self::TooManyExceptions { entries } => write!(
                f,
                "Startup.HttpProxyExceptions carries {entries} entries, past the \
                 {PROXY_EXCEPTION_CAP} this region reads"
            ),
            Self::BadUrl { value } => write!(
                f,
                "Startup.HttpProxy {value:?} is not a URI: the hostname could not be parsed"
            ),
            Self::BadPattern { entry, message } => {
                write!(f, "Startup.HttpProxyExceptions entry {entry:?}: {message}")
            }
        }
    }
}

impl std::error::Error for ProxyError {}

impl ProxyRoute {
    /// Read the two `[Startup]` keys the way `HttpRequestModule.cs` 100-114 reads
    /// them, and build the route or refuse to.
    ///
    /// `http_proxy` and `http_proxy_exceptions` are the raw stored texts, untrimmed
    /// and `None` for an absent key, exactly as the configuration reader answers
    /// them.
    ///
    /// # Errors
    ///
    /// A [`ProxyError`] for each of the four ways the pin's constructor or parser
    /// refuses a value. The first three report under their own limit id before
    /// returning; the fourth is the parser's own text and reports nothing, because
    /// the pin reports nothing either.
    pub fn read(
        http_proxy: Option<&str>,
        http_proxy_exceptions: Option<&str>,
    ) -> Result<Option<ProxyRoute>, ProxyError> {
        // `string.IsNullOrEmpty(proxyurl)` (102). An absent key and an empty one
        // are the same reading and both leave the pin's `proxy` null, so neither
        // builds a route and neither is bounded: there is no text to bound.
        let value = match http_proxy {
            Some(text) if !text.is_empty() => text,
            _ => return Ok(None),
        };
        bounded_key("Startup.HttpProxy", value)?;
        let parts = route_address(value).ok_or_else(|| ProxyError::BadUrl {
            value: value.to_owned(),
        })?;
        let entries = match http_proxy_exceptions {
            // `string.IsNullOrEmpty(proxyexcepts)` (106): no exceptions key, or an
            // empty one, builds the two-argument constructor and so no bypass list.
            Some(text) if !text.is_empty() => {
                bounded_key("Startup.HttpProxyExceptions", text)?;
                // `proxyexcepts.Split(';')` (110). The `Length == 0` arm at 111 is
                // unreachable in .NET as well as here: a non-empty string split on
                // any separator yields at least one element, which is why an empty
                // *element* reaches the constructor and an empty *key* does not.
                let split: Vec<&str> = text.split(';').collect();
                if split.len() > PROXY_EXCEPTION_CAP {
                    let entries = split.len();
                    report(SCRIPT_HTTP_PROXY_EXCEPTIONS, entries, PROXY_EXCEPTION_CAP);
                    return Err(ProxyError::TooManyExceptions { entries });
                }
                split
            }
            _ => Vec::new(),
        };
        let mut compiled = Vec::with_capacity(entries.len());
        for entry in entries {
            // The constructor compiles each element, so an element that is not a
            // regex throws there, at region start, rather than at the request that
            // would have matched it.
            let prepared = prepare_match_with(&format!("(?i){entry}"), CaseMapping::CurrentCulture)
                .map_err(|error| ProxyError::BadPattern {
                    entry: (*entry).to_owned(),
                    message: match error {
                        MatchError::Invalid { message } => message,
                        other => other.to_string(),
                    },
                })?;
            compiled.push(Bypass {
                text: (*entry).to_owned(),
                prepared,
            });
        }
        Ok(Some(ProxyRoute {
            url: parts.absolute,
            host: parts.host,
            port: parts.port,
            entries: compiled,
        }))
    }

    /// The route's absolute address, ready for a client's proxy setting.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The host the route connects to. `GoesToTarget` (`OutboundUrlFilter.cs`
    /// 499-509) compares this against a request's own target: an endpoint that is
    /// the route is not the target, and the address filter is left alone.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The port the route connects to, which a request's own port does not
    /// replace: `ConnectToAllowedAddress` 578-580 hands the proxy connector the
    /// whole `endPoint` — the route's — and `ConnectProxy` connects to its host
    /// and port both (478-491). The request's own port is what `GoesToTarget`
    /// judges at 506 and what the address connector is given at 596.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Whether a request to `url` is carried by the route at all.
    ///
    /// `false` is the pin's `IsBypassed`: the request goes to its own target and
    /// the connect-time address walk runs over it as it would with no route.
    #[must_use]
    pub fn carried(&self, url: &UrlParts) -> bool {
        !self.bypassed(url)
    }

    /// Whether the pin's `WebProxy.IsBypassed` answers true for `url`.
    ///
    /// Two arms, in the order the BCL reads them. `bypassOnLocal` is true for
    /// every route this region builds, and it bypasses the loopback addresses and
    /// the name `localhost`. Then each exception entry is matched as a regex,
    /// unanchored and case-insensitive, against the request's own text — the
    /// scheme, `://`, the host, bracketed for an IPv6 literal, and a port only
    /// when it is not the scheme's default, with no userinfo (see
    /// [`bypass_text`]). An entry is not anchored at either end, and a
    /// metacharacter in an entry is a regex metacharacter rather than a literal.
    ///
    /// The text is the pin's: the recording's `BYPASS` rows carry the readings
    /// that tell it apart from a host-only match — `^http://example\.com$`
    /// bypasses `http://example.com/x` where `^example\.com$` does not, and
    /// `^http://example\.com:8080$` bypasses a non-default port where
    /// `^http://example\.com:80$` does not bypass the default one.
    ///
    /// One deadline covers the whole list rather than one per entry, which is what
    /// [`MatchClock`] is for and what a single `IsBypassed` call is.
    #[must_use]
    pub fn bypassed(&self, url: &UrlParts) -> bool {
        if bypasses_on_local(&url.host) {
            return true;
        }
        let text = bypass_text(url);
        let mut clock = MatchClock::new(MatchBound::DEFAULT);
        self.entries
            .iter()
            .any(|entry| match clock.is_match(&entry.prepared, &text) {
                Ok(matched) => matched,
                // A pattern this module compiled at the region's start cannot be
                // invalid now, and text past the bound cannot be a request's text:
                // the authority is bounded by `script-http.host-bytes` and the URL
                // key by `script-http.url-bytes` before a request reaches here.
                // What is left is a deadline, and a deadline is a Ferroan bound the
                // pin does not have. The answer is the one the pin gives a host no
                // entry matches, which sends the request to the route the operator
                // configured rather than dropping it and rather than connecting past
                // it. [D-Q843] records the bound.
                Err(error) => {
                    log_boundary(
                        crate::ROUTE,
                        &format!(
                            "the proxy exception {:?} was not matched against {text}: {error}",
                            entry.text
                        ),
                    );
                    false
                }
            })
    }
}

/// The text the pin matches an exception entry against: the scheme, `://`, the
/// host — bracketed for an IPv6 literal, which is the form [`UrlParts::host`]
/// keeps — and a port only when it is not the scheme's default, with no
/// userinfo. The recording's `BYPASS` rows measure it at the pin, including the
/// default-port omission (`^http://example\.com:80$` does not bypass
/// `http://example.com/x`) and the userinfo exclusion.
fn bypass_text(url: &UrlParts) -> String {
    let default = if url.scheme == "https" { 443 } else { 80 };
    if url.port == default {
        format!("{}://{}", url.scheme, url.host)
    } else {
        format!("{}://{}:{}", url.scheme, url.host, url.port)
    }
}

/// Report a key past [`PROXY_KEY_CAP`] under its own id, and refuse it.
fn bounded_key(key: &'static str, value: &str) -> Result<(), ProxyError> {
    if value.len() <= PROXY_KEY_CAP {
        return Ok(());
    }
    let bytes = value.len();
    report(SCRIPT_HTTP_PROXY_BYTES, bytes, PROXY_KEY_CAP);
    Err(ProxyError::KeyTooLong { key, bytes })
}

/// Whether `bypassOnLocal` bypasses `host`: the loopback addresses and the name
/// `localhost`, in any case, and nothing else.
///
/// The recording's `LOCAL` rows measure it at the pin with both constructor flags:
/// `127.0.0.1`, `127.0.0.2`, `[::1]`, `[::ffff:127.0.0.1]`, `localhost` and
/// `LOCALHOST` bypass under the flag and none of them without it, and `10.0.0.5`,
/// `0.0.0.0` and `example.com` bypass under neither. `0.0.0.0` is the answer's
/// detail — `IPAddress.Any` is not loopback and is not bypassed. The flag also
/// bypasses the machine's own addresses, which is divergence (1) in [D-Q843] and
/// which no row can carry, because the answer belongs to the machine that measures
/// it.
fn bypasses_on_local(host: &str) -> bool {
    let lowered = host.to_ascii_lowercase();
    if lowered == "localhost" {
        return true;
    }
    // `Uri.Host` answers an IPv6 literal inside brackets, and `IsLoopback` runs on
    // the address the brackets name.
    let text = lowered
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(&lowered);
    if let Ok(address) = text.parse::<std::net::Ipv4Addr>() {
        return address.is_loopback();
    }
    if let Ok(address) = text.parse::<std::net::Ipv6Addr>() {
        if address.is_loopback() {
            return true;
        }
        // `[::ffff:127.0.0.1]` is a v4-mapped literal, and the pin bypasses it.
        if let Some(mapped) = address.to_ipv4_mapped() {
            return mapped.is_loopback();
        }
    }
    false
}

/// The authority `new Uri` reads out of the operator's value, or `None` when it
/// reads no hostname out of it.
///
/// A value with no scheme is read as `http`, which is what the pin does: the
/// recording's `URL` rows measure `new WebProxy("notaurl", true)` constructing and
/// carrying `Address = http://notaurl/`, while `new WebProxy("   ", true)` throws
/// `UriFormatException`, "The hostname could not be parsed.". The empty value never
/// reaches here — `IsNullOrEmpty` refuses it first — and the spaces do, which is
/// what the `None` is for.
///
/// A value that already carries `://` keeps its own scheme. A value that carries
/// none is prefixed, so `proxy:3128` is read as `http://proxy:3128`, and the
/// recording measures the pin reading it that way: host `proxy` on port `3128`, and
/// not a scheme called `proxy`. Both scheme-less rows are in it, so the prefixing
/// is the pin's reading and not this crate's guess.
fn route_address(value: &str) -> Option<UrlParts> {
    if value.contains("://") {
        return parse_http_url(value);
    }
    parse_http_url(&format!("http://{value}"))
}

/// Report a bound this crate put on an operator's text, under its own id.
fn report(id: &'static str, observed: usize, configured: usize) {
    let observed = u64::try_from(observed).unwrap_or(u64::MAX);
    let configured = u64::try_from(configured).unwrap_or(u64::MAX);
    refuse(id, Kind::Hard, configured, observed, "outbound");
    log_boundary(
        crate::ROUTE,
        &format!("the operator's proxy configuration crossed {id} at {observed}"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The route the pin builds for a value and a list, or the refusal it throws.
    fn route(value: &str, exceptions: Option<&str>) -> Result<Option<ProxyRoute>, ProxyError> {
        ProxyRoute::read(Some(value), exceptions)
    }

    /// The committed recording, one row per line, TAB-separated and with every
    /// free-text field escaped.
    ///
    /// Every measured answer the tests below assert is a row of this file and not
    /// a table typed here, so each one traces to an oracle in the tree:
    /// `tools/proxy-bypass-oracle/Program.cs` is the probe that wrote it and
    /// `cargo xtask proxy-bypass-oracle verify` rebuilds it in memory and compares
    /// it byte for byte against the runtime its first line names. A scratch path
    /// and a remembered reading are not oracles, and neither is a literal in a
    /// test that nothing can re-run.
    fn recording() -> Vec<Vec<String>> {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/proxy-bypass/bypass.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("the proxy bypass recording at {path:?}: {error}"));
        text.lines()
            .map(|line| line.split('\t').map(unescape).collect())
            .collect()
    }

    /// Undo what the probe's escaper did. A backslash is escaped first, so the two
    /// cannot be confused, and a field carries no raw tab because tab is the
    /// separator.
    fn unescape(field: &str) -> String {
        let mut out = String::with_capacity(field.len());
        let mut rest = field.chars();
        while let Some(character) = rest.next() {
            if character != '\\' {
                out.push(character);
                continue;
            }
            match rest.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        }
        out
    }

    /// The rows of one section, in the order the probe wrote them.
    fn rows_of<'a>(recording: &'a [Vec<String>], kind: &str) -> Vec<&'a Vec<String>> {
        recording
            .iter()
            .filter(|row| row.first().is_some_and(|first| first == kind))
            .collect()
    }

    /// The route every `BYPASS`, `LIST` and `PATTERN` row builds, which the
    /// recording's own `PROXY` line names.
    fn proxy_url(recording: &[Vec<String>]) -> String {
        rows_of(recording, "PROXY")
            .first()
            .and_then(|row| row.get(1).cloned())
            .expect("the recording names the route it measured")
    }

    /// The parser's reason: what a recorded `PATTERN` line says after
    /// `at offset <n>. `.
    ///
    /// The line's own prefix is .NET's formatting of the pattern it compiled and
    /// the offset into that pattern, and neither is reproducible: this crate folds
    /// `(?i)` into the element, so the pin compiles a four-character longer pattern
    /// and the failure lands four characters further in. The reason is the part a
    /// re-implementation carries, so the reason is the part compared.
    fn parser_reason(line: &str) -> String {
        let marker = " at offset ";
        let offset = line
            .find(marker)
            .unwrap_or_else(|| panic!("{line:?} is not the parser's own line"));
        let rest = &line[offset + marker.len()..];
        let end = rest
            .find(". ")
            .unwrap_or_else(|| panic!("{line:?} carries no reason after its offset"));
        rest[end + ". ".len()..].to_owned()
    }

    /// The recording is whole and says which runtime answered.
    ///
    /// A recording whose rows were truncated still parses and still passes every
    /// test below, so this is what says it carries the cases they read; and the
    /// answers belong to the runtime on the first line, which is why that line and
    /// not the SDK's is the one [the module docs](self) name.
    #[test]
    fn the_recording_names_its_runtime_and_carries_every_section() {
        let recording = recording();
        assert_eq!(recording[0][0], "RUNTIME");
        assert_eq!(
            recording[0][1].split('.').count(),
            3,
            "the recording names {:?} as the runtime that answered, which is not a version",
            recording[0][1]
        );
        assert!(!proxy_url(&recording).is_empty());
        for (kind, floor) in [
            ("BYPASS", 40usize),
            ("LIST", 5),
            ("LOCAL", 18),
            ("URL", 10),
            ("PATTERN", 8),
            ("CONNECT", 3),
        ] {
            let rows = rows_of(&recording, kind);
            assert!(
                rows.len() >= floor,
                "the recording carries {} {kind} rows and the tests below read {floor} of them",
                rows.len()
            );
        }
        let last = recording.last().expect("a recording");
        assert_eq!(
            last[0], "ROWS",
            "the recording does not close with the count of rows it carries"
        );
        let counted = recording
            .iter()
            .filter(|row| {
                matches!(
                    row[0].as_str(),
                    "BYPASS" | "LIST" | "LOCAL" | "URL" | "PATTERN" | "CONNECT"
                )
            })
            .count();
        assert_eq!(
            last[1].parse::<usize>(),
            Ok(counted),
            "the recording counts {} rows and carries {counted}",
            last[1]
        );
    }

    /// Every entry the .NET probe put through `WebProxy.IsBypassed`, with the
    /// answer it gave: the `BYPASS` rows, each of which builds the route the
    /// `PROXY` line names and asks about the URL its own row carries. The rows run
    /// in the probe's case-list order, so the groups are the groups its comments
    /// state — the port question, the unanchored and case-insensitive match, the
    /// metacharacters, the empty and untrimmed elements, and the scheme-and-port
    /// text an entry is matched against.
    #[test]
    fn the_bypass_entries_answer_what_dotnet_answered() {
        let recording = recording();
        let proxy = proxy_url(&recording);
        let rows = rows_of(&recording, "BYPASS");
        // The rows this test's readings rest on. Without them the loop below
        // would still pass on a recording that had lost the question. The last
        // three are the scheme-and-port text: an anchored scheme matches, a
        // host-only anchor does not, and a non-default port is in the text.
        for (key, url) in [
            ("80", "http://example.com:80/x"),
            ("x", "http://example.com/x"),
            ("EXAMPLE.COM", "http://example.com/x"),
            ("exa?mple.com", "http://example.com/x"),
            ("example.com$", "http://example.com/x"),
            ("^http://example\\.com$", "http://example.com/x"),
            ("^example\\.com$", "http://example.com/x"),
            ("^http://example\\.com:8080$", "http://example.com:8080/x"),
        ] {
            assert!(
                rows.iter().any(|row| row[2] == key && row[3] == url),
                "the recording carries no {key:?} row for {url}"
            );
        }
        for row in rows {
            let (answer, key, url) = (&row[1], &row[2], &row[3]);
            let parts = parts_of(url);
            let built = route(&proxy, Some(key))
                .unwrap_or_else(|error| panic!("the entry {key:?} builds at the pin: {error}"))
                .expect("a route with a value");
            assert_eq!(
                built.bypassed(&parts),
                *answer == "bypass",
                "the entry {key:?} against {url} answers {answer} at the pin"
            );
        }
    }

    /// The same list with `bypassOnLocal` off, so an answer here is the element's
    /// and not the loopback arm's: the `LIST` rows. Ferroan builds both of the
    /// pin's constructor arms with the flag true and the pin's two arms differ
    /// only in that flag, so an element's answer is the same under either — which
    /// is what makes these rows a reading of the list rather than of the arm. No
    /// row here names a host the arm bypasses on its own, because such a row would
    /// be answered true whichever way the list read.
    #[test]
    fn the_bypass_list_answers_alone_when_bypass_on_local_is_off() {
        let recording = recording();
        let proxy = proxy_url(&recording);
        for row in rows_of(&recording, "LIST") {
            let built = route(&proxy, Some(&row[2]))
                .unwrap_or_else(|error| panic!("the entry {:?} builds at the pin: {error}", row[2]))
                .expect("a route with a value");
            let parts = parts_of(&row[3]);
            assert_eq!(
                built.bypassed(&parts),
                row[1] == "bypass",
                "the entry {:?} against {} answers {} at the pin with the flag off",
                row[2],
                row[3],
                row[1]
            );
        }
    }

    /// Which elements the pin's constructor compiles and which throw, with the
    /// parser's own first line: the `PATTERN` rows. The ones that throw are the
    /// ones `ProxyError::BadPattern` carries out, and the ones that construct must
    /// build here rather than refuse.
    #[test]
    fn an_entry_that_is_not_a_regex_refuses_the_route() {
        let recording = recording();
        let proxy = proxy_url(&recording);
        let mut refused = 0;
        for row in rows_of(&recording, "PATTERN") {
            let entry = &row[2];
            if row[1] == "constructed" {
                assert!(
                    route(&proxy, Some(entry))
                        .unwrap_or_else(|error| {
                            panic!("the element {entry:?} constructs at the pin: {error}")
                        })
                        .is_some(),
                    "the element {entry:?} constructs at the pin and must not refuse here"
                );
                continue;
            }
            refused += 1;
            assert_eq!(
                row[1], "threw:RegexParseException",
                "the pin's parser threw {} for {entry:?}",
                row[1]
            );
            let error = route(&proxy, Some(entry)).expect_err("the entry is not one");
            match error {
                ProxyError::BadPattern {
                    entry: named,
                    message,
                } => {
                    assert_eq!(named, *entry, "the element the error names");
                    let reason = parser_reason(&row[3]);
                    assert!(
                        message.contains(&reason),
                        "the entry {entry:?} refuses with {message:?}, which does not carry the \
                         pin's reason {reason:?}"
                    );
                }
                other => panic!("the entry {entry:?} answered {other:?}, not a parse refusal"),
            }
        }
        assert!(
            refused >= 4,
            "the recording carries {refused} elements the pin's parser refuses"
        );
    }

    /// An empty element bypasses everything and an empty key is no list at all.
    /// The two readings differ at the pin and both are reproduced: the empty
    /// element rows are the `BYPASS` rows whose key splits to an empty element,
    /// and each of them carries a URL the list does not name, which is what says
    /// the answer is the empty element's and not the host's.
    #[test]
    fn an_empty_element_bypasses_every_host_and_an_empty_key_builds_no_list() {
        let recording = recording();
        let proxy = proxy_url(&recording);
        let empty = rows_of(&recording, "BYPASS")
            .into_iter()
            .filter(|row| row[2].split(';').any(|element| element.is_empty()))
            .collect::<Vec<_>>();
        assert!(
            empty.len() >= 5,
            "the recording carries {} rows whose key splits to an empty element",
            empty.len()
        );
        for row in empty {
            let built = route(&proxy, Some(&row[2]))
                .unwrap_or_else(|error| panic!("{:?} builds at the pin: {error}", row[2]))
                .expect("a route with a value");
            let parts = parts_of(&row[3]);
            assert_eq!(
                built.bypassed(&parts),
                row[1] == "bypass",
                "the list {:?} carries an empty element, an empty .NET regex matches every host, \
                 and the pin answers {} for {}",
                row[2],
                row[1],
                row[3]
            );
        }
        // A list with no empty element does not, which the same section carries as
        // the row this builds.
        let row = rows_of(&recording, "BYPASS")
            .into_iter()
            .find(|row| row[2] == "example.com" && row[1] == "proxy")
            .expect("the recording carries a list that names one host and carries the other");
        let built = route(&proxy, Some(&row[2]))
            .expect("the list builds")
            .expect("a route with a value");
        assert!(
            !built.bypassed(&parts_of(&row[3])),
            "a list that carries no empty element carries the request"
        );

        // An empty exceptions key builds the two-argument constructor: no bypass
        // list, so only `bypassOnLocal` bypasses. The `LOCAL` rows measure that
        // same arm; this is the reading of the key that reaches it.
        for exceptions in [None, Some("")] {
            let built = route(&proxy_url(&recording), exceptions)
                .expect("an empty key builds")
                .expect("a route with a value");
            assert!(
                !built.bypassed(&host_parts("example.com")),
                "an empty exceptions key builds no list, so a named host goes to the route"
            );
            assert!(
                built.bypassed(&host_parts("127.0.0.1")),
                "an empty exceptions key still bypasses loopback, because both constructor \
                 arms pass bypassOnLocal"
            );
        }
    }

    /// An element the operator left untrimmed matches nothing, because the pin
    /// splits on `;` and trims no element (`HttpRequestModule.cs` 108): the
    /// recording's untrimmed row.
    #[test]
    fn an_untrimmed_element_matches_nothing() {
        let recording = recording();
        let row = rows_of(&recording, "BYPASS")
            .into_iter()
            .find(|row| row[2] == " example.com ")
            .expect("the recording carries the untrimmed element");
        assert_eq!(
            row[1], "proxy",
            "the pin carries the request for the untrimmed element"
        );
        let built = route(&proxy_url(&recording), Some(&row[2]))
            .expect("the list builds")
            .expect("a route with a value");
        assert!(
            !built.bypassed(&parts_of(&row[3])),
            "an element with spaces around it is a regex that needs those spaces in the host"
        );
    }

    /// `bypassOnLocal`, measured at the pin with both constructor flags: the
    /// `LOCAL` rows. Ferroan builds both of the pin's arms with the flag true, so
    /// only the true rows are compared against it, and the false ones are the
    /// control that says an answer above is the flag's and not the address's.
    #[test]
    fn bypass_on_local_covers_loopback_and_not_the_machine() {
        let recording = recording();
        let proxy = proxy_url(&recording);
        let on = route(&proxy, None)
            .expect("the route builds")
            .expect("a route with a value");
        let rows = rows_of(&recording, "LOCAL");
        let mut bypassed = 0;
        for row in &rows {
            if row[2] != "true" {
                continue;
            }
            let parts = parts_of(&row[3]);
            assert_eq!(
                on.bypassed(&parts),
                row[1] == "bypass",
                "{} answers {} under bypassOnLocal at the pin",
                row[3],
                row[1]
            );
            bypassed += usize::from(on.bypassed(&parts));
            assert!(
                rows.iter()
                    .any(|control| control[2] == "false" && control[3] == row[3]),
                "no bypassOnLocal=false control row for {}",
                row[3]
            );
        }
        assert!(
            bypassed >= 6,
            "the recording's bypassOnLocal rows bypass {bypassed} hosts, and the six loopback \
             forms are among them"
        );
        // `Uri.Host` answers an IPv6 literal inside its brackets and this crate's
        // parser keeps them, so both forms have to read the same. The recording
        // carries the bracketed one and these are the other.
        assert!(
            on.bypassed(&host_parts("::1")),
            "::1 is loopback without its brackets too"
        );
        assert!(
            on.bypassed(&host_parts("[::1]")),
            "[::1] is loopback inside its brackets"
        );
        // Divergence (1) in [D-Q843]: the flag also bypasses the machine's own
        // addresses, and no row can name one, because the answer belongs to the
        // machine that measures it. Ferroan bypasses the loopback ranges and the
        // name `localhost` only, and a documentation address stands for the
        // machine's own: AGENTS.md §4 keeps a real grid's addressing out of the
        // tree, and the assertion is that a non-loopback address is not bypassed.
        assert!(
            !on.bypassed(&host_parts("192.0.2.1")),
            "a non-loopback address is the divergence [D-Q843] records, and not a row"
        );
    }

    /// The value the pin's parser refuses, refused here as the install's failure:
    /// the `URL` rows whose result is a throw, each against the value its own row
    /// carries.
    #[test]
    fn a_value_with_no_hostname_refuses_the_route() {
        let recording = recording();
        let mut refused = 0;
        for row in rows_of(&recording, "URL") {
            if !row[1].starts_with("threw:") {
                continue;
            }
            refused += 1;
            assert_eq!(
                row[1], "threw:UriFormatException",
                "the pin's parser threw {} for {:?}",
                row[1], row[6]
            );
            let value = &row[6];
            let error = route(value, None).expect_err("the value throws at the pin");
            assert_eq!(
                error,
                ProxyError::BadUrl {
                    value: value.clone()
                },
                "{value:?} carries no hostname"
            );
        }
        assert!(
            refused >= 5,
            "the recording carries {refused} values the pin's parser refuses"
        );
    }

    /// A route keeps the address and the authority the pin's `Uri` reads out of
    /// the value: the `URL` rows that construct. Among them are the two scheme-less
    /// forms `route_address` has to prefix with `http` rather than read as a scheme
    /// of their own, and `proxy:3128` is the one that says so — the pin reads it as
    /// host `proxy` on port 3128 and not as a scheme called `proxy`.
    #[test]
    fn a_route_carries_its_address_and_authority() {
        let recording = recording();
        let mut constructed = 0;
        for row in rows_of(&recording, "URL") {
            if row[1] != "ok" {
                continue;
            }
            constructed += 1;
            let value = &row[6];
            let built = route(value, None)
                .unwrap_or_else(|error| panic!("the pin constructs {value:?}: {error}"))
                .expect("a route with a value");
            assert_eq!(
                built.url(),
                row[2],
                "the address the pin carries for {value:?}"
            );
            assert_eq!(
                built.host(),
                row[3],
                "the host the pin carries for {value:?}"
            );
            assert_eq!(
                built.port(),
                row[4].parse().expect("the pin's port is a number"),
                "the port the pin carries for {value:?}"
            );
        }
        assert!(
            constructed >= 5,
            "the recording carries {constructed} values the pin's constructor reads"
        );

        let built = route(&proxy_url(&recording), None)
            .expect("the route builds")
            .expect("a route with a value");
        assert!(
            built.carried(&host_parts("example.com")),
            "a request the bypass list does not name goes to the route"
        );
        assert!(
            !built.carried(&host_parts("127.0.0.1")),
            "a request to loopback goes to its own target"
        );
    }

    /// Both keys are bounded, and a bound reports under its own id.
    #[test]
    fn a_key_past_its_bound_refuses_and_reports() {
        let before = refusals(SCRIPT_HTTP_PROXY_BYTES);
        let long = "x".repeat(PROXY_KEY_CAP + 1);
        let error = route(&long, None).expect_err("a key past the bound refuses");
        assert_eq!(
            error,
            ProxyError::KeyTooLong {
                key: "Startup.HttpProxy",
                bytes: PROXY_KEY_CAP + 1,
            }
        );
        assert!(
            refusals(SCRIPT_HTTP_PROXY_BYTES) > before,
            "a key past the bound reported nothing under its own id"
        );

        let before = refusals(SCRIPT_HTTP_PROXY_EXCEPTIONS);
        let many = vec!["example.test"; PROXY_EXCEPTION_CAP + 1].join(";");
        let error = route("http://proxy.invalid:3128", Some(&many))
            .expect_err("a list past the bound refuses");
        assert_eq!(
            error,
            ProxyError::TooManyExceptions {
                entries: PROXY_EXCEPTION_CAP + 1
            }
        );
        assert!(
            refusals(SCRIPT_HTTP_PROXY_EXCEPTIONS) > before,
            "a list past the bound reported nothing under its own id"
        );

        // The bound itself builds, so the refusal is the bound's and not the read's.
        let at = vec!["example.test"; PROXY_EXCEPTION_CAP].join(";");
        assert!(
            route("http://proxy.invalid:3128", Some(&at))
                .expect("a list at the bound builds")
                .is_some(),
            "a list of exactly the bound builds"
        );
    }

    /// An absent key and an empty key are the pin's null route.
    #[test]
    fn an_absent_or_empty_key_builds_no_route() {
        assert!(
            ProxyRoute::read(None, None)
                .expect("no key reads")
                .is_none(),
            "an absent route key builds no route"
        );
        assert!(
            ProxyRoute::read(Some(""), None)
                .expect("an empty key reads")
                .is_none(),
            "an empty route key is `IsNullOrEmpty` and builds no route"
        );
        assert!(
            ProxyRoute::read(None, Some("example.com"))
                .expect("no route reads")
                .is_none(),
            "an exceptions key with no route names nothing"
        );
    }

    fn parts_of(url: &str) -> UrlParts {
        parse_http_url(url).unwrap_or_else(|| panic!("{url} parses"))
    }

    /// A bare host with no request around it: the shape [`UrlParts`] takes for an
    /// authority on the default port, which is all the local arm reads.
    fn host_parts(host: &str) -> UrlParts {
        UrlParts {
            scheme: "http".to_owned(),
            userinfo: String::new(),
            host: host.to_owned(),
            port: 80,
            path: "/".to_owned(),
            absolute: String::new(),
        }
    }

    fn refusals(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }
}
