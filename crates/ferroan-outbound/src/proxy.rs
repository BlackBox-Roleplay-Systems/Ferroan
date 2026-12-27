// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The operator's `[Startup] HttpProxy` route, which the pin's HTTP request
//! module builds in its own constructor and hands to both of its clients.
//!
//! Nothing here is copied: the reading below is re-implemented from
//! `HttpRequestModule.cs` 100-114 and from `System.Net.WebProxy`'s bypass rule,
//! and the .NET answers this module reproduces were measured by running the
//! pinned runtime rather than read out of its source. The pin is
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` and the runtime is .NET 10.0.114.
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
//! `bypassOnLocal`, the absence of any match deadline, and the scheme the pin's
//! `Uri` reads out of a value that carries none.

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

    /// Whether a request to `host` is carried by the route at all.
    ///
    /// `false` is the pin's `IsBypassed`: the request goes to its own target and
    /// the connect-time address walk runs over it as it would with no route.
    #[must_use]
    pub fn carried(&self, host: &str) -> bool {
        !self.bypassed(host)
    }

    /// Whether the pin's `WebProxy.IsBypassed` answers true for `host`.
    ///
    /// Two arms, in the order the BCL reads them. `bypassOnLocal` is true for
    /// every route this region builds, and it bypasses the loopback addresses and
    /// the name `localhost`. Then each exception entry is matched as a regex,
    /// unanchored and case-insensitive, against the request's **host and nothing
    /// else**: the port is never in the text an entry is matched against, an entry
    /// is not anchored at either end, and a metacharacter in an entry is a regex
    /// metacharacter rather than a literal.
    ///
    /// One deadline covers the whole list rather than one per entry, which is what
    /// [`MatchClock`] is for and what a single `IsBypassed` call is.
    #[must_use]
    pub fn bypassed(&self, host: &str) -> bool {
        if bypasses_on_local(host) {
            return true;
        }
        let mut clock = MatchClock::new(MatchBound::DEFAULT);
        self.entries
            .iter()
            .any(|entry| match clock.is_match(&entry.prepared, host) {
                Ok(matched) => matched,
                // A pattern this module compiled at the region's start cannot be
                // invalid now, and a host past the bound cannot be a host: the
                // authority is bounded by `script-http.host-bytes` before a request
                // reaches here. What is left is a deadline, and a deadline is a
                // Ferroan bound the pin does not have. The answer is the one the pin
                // gives a host no entry matches, which sends the request to the route
                // the operator configured rather than dropping it and rather than
                // connecting past it. [D-Q843] records the bound.
                Err(error) => {
                    log_boundary(
                        crate::ROUTE,
                        &format!(
                            "the proxy exception {:?} was not matched against {host}: {error}",
                            entry.text
                        ),
                    );
                    false
                }
            })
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
/// Measured at the pin with `new WebProxy(url, true)`: `127.0.0.1`, `127.0.0.2`,
/// `[::1]`, `[::ffff:127.0.0.1]`, `localhost` and `LOCALHOST` bypass, and
/// `10.0.0.5`, `0.0.0.0` and `example.com` do not. `0.0.0.0` is the answer's
/// detail — `IPAddress.Any` is not loopback and is not bypassed.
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
/// A value with no scheme is read as `http`, which is what the pin does: measured,
/// `new WebProxy("notaurl", true)` constructs and carries `Address =
/// http://notaurl/`, while `new WebProxy("   ", true)` throws `UriFormatException`,
/// "The hostname could not be parsed.". The empty value never reaches here —
/// `IsNullOrEmpty` refuses it first — and the spaces do, which is what the `None`
/// is for.
///
/// A value that already carries `://` keeps its own scheme. A value that carries
/// none is prefixed, so `proxy:3128` is read as `http://proxy:3128` where the pin
/// would read `proxy` as a scheme. That reading is not measured and [D-Q843]
/// records it as unmeasured rather than as a difference.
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

    /// The route the pin builds for a value and a list, or the refusal it throws.
    fn route(value: &str, exceptions: Option<&str>) -> Result<Option<ProxyRoute>, ProxyError> {
        ProxyRoute::read(Some(value), exceptions)
    }

    /// Every entry the .NET probe put through `WebProxy.IsBypassed`, with the
    /// answer the pin gave. The probe is `.scratch/proxy/bypass-dotnet.txt`'s
    /// source and its output, run under .NET 10.0.114; the entries are sections 1
    /// and 2 of it and the answers are the ones it printed.
    #[test]
    fn the_bypass_entries_answer_what_dotnet_answered() {
        let cases: &[(&str, &str, bool)] = &[
            // What string an entry is matched against. `80`, `example.com:80` and
            // `com:80` do not match, so the port is never in the text. `x`, `1.0.0`,
            // `example` and `a.c` do, so the match is unanchored at both ends. The
            // case pairs do, so it is case-insensitive.
            ("80", "http://example.com:80/x", false),
            ("example.com:80", "http://example.com:80/x", false),
            ("com:80", "http://example.com:80/x", false),
            ("x", "http://example.com/x", true),
            ("EXAMPLE.COM", "http://example.com/x", true),
            ("example.COM", "http://EXAMPLE.COM/x", true),
            ("ExAmPlE.cOm", "http://www.Example.COM/x", true),
            ("1.0.0", "http://1.0.0.7/x", true),
            ("www.example.com", "http://WWW.Example.com/x", true),
            ("example", "http://notexample.org/x", true),
            ("a.c", "http://xyzabc/x", true),
            // Metacharacters are metacharacters. `?` and `|` are regex and match,
            // `$` anchors and does not, and the bracket forms the probe constructed
            // answer as their class or as their literal read.
            ("exa$mple.com", "http://example.com/x", false),
            ("exa[mp]le.com", "http://example.com/x", false),
            ("exa?mple.com", "http://example.com/x", true),
            ("exa+ple.com", "http://example.com/x", false),
            ("exa{ple.com", "http://example.com/x", false),
            ("exa|ple.com", "http://example.com/x", true),
            ("exa^ple.com", "http://example.com/x", false),
            ("exa$ple", "http://example.com/x", false),
            ("example.com$", "http://example.com/x", true),
            ("(?i)example.com", "http://example.com/x", true),
        ];
        for (entry, url, want) in cases {
            let host = host_of(url);
            let built = route("http://proxy.invalid:3128", Some(entry))
                .unwrap_or_else(|error| panic!("the entry {entry:?} builds at the pin: {error}"))
                .expect("a route with a value");
            assert_eq!(
                built.bypassed(&host),
                *want,
                "the entry {entry:?} against {url} answers {} at the pin",
                if *want { "bypass" } else { "the route" }
            );
        }
    }

    /// The entries whose construction throws at the pin throw here, with the
    /// parser's own text and the element that caused it.
    #[test]
    fn an_entry_that_is_not_a_regex_refuses_the_route() {
        for (entry, text) in [
            ("exa(mple.com", "Not enough )'s."),
            ("exa\\mple.com", "Unrecognized escape sequence \\m."),
            ("*.example.com", "Quantifier '*' following nothing."),
            ("*example.com", "Quantifier '*' following nothing."),
        ] {
            let error =
                route("http://proxy.invalid:3128", Some(entry)).expect_err("the entry is not one");
            match error {
                ProxyError::BadPattern {
                    entry: named,
                    message,
                } => {
                    assert_eq!(named, entry, "the element the error names");
                    assert!(
                        message.contains(text),
                        "the entry {entry:?} refuses with {message:?}, which does not carry \
                         the pin's {text:?}"
                    );
                }
                other => panic!("the entry {entry:?} answered {other:?}, not a parse refusal"),
            }
        }
    }

    /// An empty element bypasses everything and an empty key is no list at all.
    /// The two readings differ at the pin and both are reproduced.
    #[test]
    fn an_empty_element_bypasses_every_host_and_an_empty_key_builds_no_list() {
        for list in [";", ";;", "example.com;"] {
            let built = route("http://proxy.invalid:3128", Some(list))
                .unwrap_or_else(|error| panic!("{list:?} builds at the pin: {error}"))
                .expect("a route with a value");
            assert!(
                built.bypassed("example.com") && built.bypassed("anything.test"),
                "the list {list:?} carries an empty element, and an empty .NET regex matches \
                 every host, so nothing goes to the route"
            );
        }
        // A list with no empty element does not.
        let built = route("http://proxy.invalid:3128", Some("example.com"))
            .expect("the list builds")
            .expect("a route with a value");
        assert!(
            !built.bypassed("other.test"),
            "a list that carries no empty element carries the request"
        );
        assert!(
            built.bypassed("example.com"),
            "a list that names the host carries nothing to the route"
        );

        // An empty exceptions key builds the two-argument constructor: no bypass
        // list, so only `bypassOnLocal` bypasses.
        for exceptions in [None, Some("")] {
            let built = route("http://proxy.invalid:3128", exceptions)
                .expect("an empty key builds")
                .expect("a route with a value");
            assert!(
                !built.bypassed("example.com"),
                "an empty exceptions key builds no list, so a named host goes to the route"
            );
            assert!(
                built.bypassed("127.0.0.1"),
                "an empty exceptions key still bypasses loopback, because both constructor \
                 arms pass bypassOnLocal"
            );
        }
    }

    /// An element the operator left untrimmed matches nothing, because the pin
    /// splits on `;` and trims no element (`HttpRequestModule.cs` 108).
    #[test]
    fn an_untrimmed_element_matches_nothing() {
        let built = route("http://proxy.invalid:3128", Some(" example.com "))
            .expect("the list builds")
            .expect("a route with a value");
        assert!(
            !built.bypassed("example.com"),
            "an element with spaces around it is a regex that needs those spaces in the host"
        );
    }

    /// `bypassOnLocal`, measured at the pin with both constructor flags.
    #[test]
    fn bypass_on_local_covers_loopback_and_not_the_machine() {
        let on = route("http://proxy.invalid:3128", None)
            .expect("the route builds")
            .expect("a route with a value");
        for host in [
            "127.0.0.1",
            "127.0.0.2",
            "LOCALHOST",
            "localhost",
            "::1",
            "[::1]",
            "[::ffff:127.0.0.1]",
        ] {
            assert!(
                on.bypassed(host),
                "{host} is loopback and the pin bypasses it under bypassOnLocal"
            );
        }
        for host in ["10.0.0.5", "0.0.0.0", "example.com", "192.168.100.117"] {
            assert!(
                !on.bypassed(host),
                "{host} is not loopback: the pin's own LAN address bypasses too, and that arm \
                 is the one [D-Q843] records as not reproduced here"
            );
        }
    }

    /// The value the pin's parser refuses, refused here as the install's failure.
    #[test]
    fn a_value_with_no_hostname_refuses_the_route() {
        for value in ["   ", "\t", " ", "://", "http://"] {
            let error = route(value, None).expect_err("the value throws at the pin");
            assert_eq!(
                error,
                ProxyError::BadUrl {
                    value: value.to_owned()
                },
                "{value:?} carries no hostname"
            );
        }
        // A value with no scheme reads as `http`, which is what `new Uri` does.
        let built = route("notaurl", None)
            .expect("the pin constructs it")
            .expect("a route with a value");
        assert_eq!(
            built.url(),
            "http://notaurl/",
            "the address the pin carries"
        );
        assert_eq!(built.host(), "notaurl");
        assert_eq!(built.port(), 80);
    }

    /// A route keeps the address and the authority it was given.
    #[test]
    fn a_route_carries_its_address_and_authority() {
        let built = route("http://proxy.invalid:3128", None)
            .expect("the route builds")
            .expect("a route with a value");
        assert_eq!(built.url(), "http://proxy.invalid:3128/");
        assert_eq!(built.host(), "proxy.invalid");
        assert_eq!(built.port(), 3128);
        assert!(
            built.carried("example.com"),
            "a request the bypass list does not name goes to the route"
        );
        assert!(
            !built.carried("127.0.0.1"),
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

    fn host_of(url: &str) -> String {
        parse_http_url(url)
            .unwrap_or_else(|| panic!("{url} parses"))
            .host
    }

    fn refusals(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }
}
