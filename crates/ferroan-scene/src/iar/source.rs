// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveHelpers.cs
//     (GetStream 69-100, URIFetch 102-105)
//   Source/OpenSim.Framework/WebUtil.cs
//     (OpenHttpStream 402-421, GetLegacyHttpClient 333-349,
//      CreateHttpHandler 304-327, CreateLegacyHttpHandler 351-359)
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/
//     InventoryArchiveReadRequest.cs (the loadPath constructor 137-151,
//     the GetStream call 147)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `ArchiveHelpers.GetStream`: the load path of an IAR load resolved to its
//! bytes (Q683, row P5.67a).
//!
//! The pin's order is the port's order. `File.Exists(path)` on the raw text
//! wins: an existing file loads as itself, even when the text would also
//! parse as a URI. Otherwise `new Uri(path)` parses the text, and the
//! `UriFormatException` becomes `Cannot find file {path}` — the pin's own
//! substitution, on the raw argument, because most plain filenames that are
//! not files are exactly that. A `file` scheme opens `uri.AbsolutePath`,
//! which stays percent-escaped and drops any host, so `file:///a%20b` reads
//! the file literally named `a%20b`. An `http` or `https` scheme runs
//! `URIFetch`, whose client sends one GET of the normalized URI: a non-success
//! status is the `HttpRequestException` text, a declared `Content-Length` of
//! zero is the `IOException` `{uri} returned an empty file` before any body
//! is read, and the body streams to the caller. Any other scheme is
//! `Unsupported URI scheme ({path})`.
//!
//! Two bounds are Ferroan's, where the pin has none. The fetched body is
//! charged against [`MAX_FETCH_BYTES`] (`iar.fetch-bytes` in
//! `docs/LIMITS.md`): the pin's legacy client caps a buffered response at
//! 250 MiB but streams this one unbounded, and a fetched archive is kept
//! whole before the walk reads it. The fetch itself arrives as an
//! [`IarFetch`] the caller supplies, so the scene crate keeps no HTTP client;
//! the region's implementation streams under the ceiling, and `open_load_path`
//! charges the body it keeps once more at the consumption point, so an
//! implementation that materialises an over-ceiling body cannot hand it to
//! the walk. Either refusal reports here, once, from the mapped error.
//!
//! The fetcher's transport failures carry Ferroan's text: the pin's ride on
//! its socket layer's exception, which no port reproduces. Everything with
//! fixed pin text — the two format strings above, the `file` target's
//! `FileNotFoundException`, the status and empty-file messages — is the
//! pin's word for word, as the oracle fixture records it.

use ferroan_diag::{IAR_FETCH_BYTES, Kind, refuse};

/// `WebUtil.GetLegacyHttpClient`'s `MaxResponseContentBufferSize = 250 * 1024
/// * 1024`: the bytes one fetched archive may keep. One row in
/// `docs/LIMITS.md` (`iar.fetch-bytes`).
pub const MAX_FETCH_BYTES: u64 = 250 * 1024 * 1024;

/// The raw GET behind `ArchiveHelpers.URIFetch` → `WebUtil.OpenHttpStream`.
///
/// One call is one `HttpClient.Send` of `WebUtil.OpenHttpStream`: the
/// request line carries the normalized `uri` the parse answered, the reply
/// carries what the status and header checks read, and the body is kept only
/// up to `max_bytes`. The production implementation streams the response and
/// stops at the ceiling; it reports nothing itself — [`open_load_path`]
/// reports the refusal from the mapped error, once per load, as the walk's
/// other refusals report.
///
/// The pin's client follows redirects inside that one `Send`: its handler
/// carries `AllowAutoRedirect = true` and `MaxAutomaticRedirections = 10`
/// (WebUtil.cs 212-214, copied by `CreateHttpHandler` 304-310), so a 302
/// chain never reaches `GetStream`'s checks and the wire carries every hop.
/// An implementation answers the chain's final reply from the one call; the
/// fixture's `http-redirect` case records the two requests the pin's client
/// made for one, and the replay scripts its double to answer the 302 and
/// follow it.
pub trait IarFetch {
    /// One GET of the normalized `uri`. `Ok` answers the status, the reason
    /// phrase, the declared `Content-Length` when the response carries one,
    /// and the body. `Err(Transport)` is a failure before a status arrived;
    /// `Err(TooLarge)` is a body past `max_bytes`, carrying the byte count
    /// the enforcement point read.
    fn get(&mut self, uri: &str, max_bytes: u64) -> Result<FetchReply, FetchError>;
}

/// One fetch reply: the headers the pin's checks read, and the body it would
/// stream. A non-success status answers with an empty body, as
/// `EnsureSuccessStatusCode` leaves the pin before any read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchReply {
    pub status: u16,
    pub reason: String,
    /// `response.Content.Headers.ContentLength`: null when the response
    /// declares none (chunked), and the pin's empty-file test only fires on
    /// a declared zero.
    pub content_length: Option<u64>,
    pub body: Vec<u8>,
}

/// A fetch failure before a status arrived, or past the byte ceiling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchError {
    /// The transport failed: Ferroan's text, where the pin's exception rides
    /// on its socket layer.
    Transport(String),
    /// The body passed the ceiling. The count is what the enforcement point
    /// read, which the refusal reports.
    TooLarge(u64),
}

/// A load path [`open_load_path`] refused. The `message` is the pin's text
/// where the pin has one, and Ferroan's where it does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceError {
    /// `new Uri` threw `UriFormatException`: `Cannot find file {0}` on the
    /// raw argument (ArchiveHelpers 84-89).
    CannotFindFile { path: String },
    /// `Unsupported URI scheme ({0})` on the raw argument (ArchiveHelpers 80).
    UnsupportedScheme { path: String },
    /// The `file` target does not exist and its parent directory does: the
    /// pin's `FileStream` throws `FileNotFoundException`, whose text names
    /// the target.
    FileNotFound { path: String },
    /// A `file` target whose parent directory is missing: the pin's
    /// `FileStream` throws `DirectoryNotFoundException`. The pin's text
    /// joins the target onto its working directory for the readout; the
    /// port names the target as it resolved it, and the divergence is the
    /// one the fixture's `windows-path` case records.
    DirectoryNotFound { path: String },
    /// The local file could not be read: Ferroan's text, where the pin's
    /// rides on its filesystem layer.
    Read(String),
    /// The fetch failed before a status arrived: Ferroan's text, where the
    /// pin's rides on its socket layer's exception.
    Transport(String),
    /// `EnsureSuccessStatusCode` threw `HttpRequestException` (WebUtil 412).
    HttpStatus {
        uri: String,
        status: u16,
        reason: String,
    },
    /// `ContentLength == 0` threw `IOException` (WebUtil 413-414). The pin's
    /// text interpolates `Uri.ToString()`, the raw form; this variant carries
    /// the normalized absolute form. The two are the same text for every
    /// path without an escapable character — every path the fixture records —
    /// and `docs/found/Q683.md` names the divergence for a path that has one.
    EmptyFile { uri: String },
    /// The fetched body passed [`MAX_FETCH_BYTES`]: Ferroan's refusal, which
    /// the pin has no counterpart to. Reported through ferroan-diag under
    /// `iar.fetch-bytes` before the load sees it.
    FetchTooLarge,
}

impl SourceError {
    /// The text the pin's exception would carry, or Ferroan's own where the
    /// pin has none.
    pub fn message(&self) -> String {
        match self {
            SourceError::CannotFindFile { path } => format!("Cannot find file {path}"),
            SourceError::UnsupportedScheme { path } => {
                format!("Unsupported URI scheme ({path})")
            }
            SourceError::FileNotFound { path } => {
                format!("Could not find file '{path}'.")
            }
            SourceError::DirectoryNotFound { path } => {
                format!("Could not find a part of the path '{path}'.")
            }
            SourceError::Read(text) => text.clone(),
            SourceError::Transport(text) => text.clone(),
            SourceError::HttpStatus { status, reason, .. } => {
                format!("Response status code does not indicate success: {status} ({reason}).")
            }
            SourceError::EmptyFile { uri } => format!("{uri} returned an empty file"),
            SourceError::FetchTooLarge => {
                format!("archive fetch refused past {MAX_FETCH_BYTES} bytes")
            }
        }
    }
}

/// `ArchiveHelpers.GetStream`: the load path resolved to its bytes. The
/// caller wraps them the way the read request's `loadPath` constructor does —
/// `new GZipStream(GetStream(loadPath), CompressionMode.Decompress)` — which
/// the walk's gzip decode already is.
///
/// `fetch` answers the `http` and `https` schemes; every other resolution is
/// the filesystem's. The bytes the fetch keeps are charged against
/// [`MAX_FETCH_BYTES`], and a refusal reports through ferroan-diag under
/// `iar.fetch-bytes` before the error surfaces.
pub fn open_load_path(path: &str, fetch: &mut impl IarFetch) -> Result<Vec<u8>, SourceError> {
    // `File.Exists(path)` on the raw text: an existing file wins over any
    // URI reading of the same text (ArchiveHelpers 71-74).
    if std::path::Path::new(path).is_file() {
        return std::fs::read(path).map_err(|error| SourceError::Read(error.to_string()));
    }
    // `new Uri(path)`, whose `UriFormatException` becomes the pin's
    // "Cannot find file" on the raw argument (84-89). The constructor
    // trims leading and trailing whitespace before it parses, so a padded
    // path to an existing file resolves through the `file` scheme as the
    // trimmed text — the recorded `padded-path` case opens the trimmed
    // file — while both error messages above and below carry the raw
    // argument.
    let Some(uri) = parse_uri(path.trim()) else {
        return Err(SourceError::CannotFindFile {
            path: path.to_owned(),
        });
    };
    match uri.scheme.as_str() {
        "file" => {
            // `new FileStream(uri.AbsolutePath, ...)`: the escaped path, any
            // host dropped (87). The pin's stream tells the absent file from
            // the absent directory: with the target's parent in place it
            // throws `FileNotFoundException` naming the target, and with a
            // parent missing it throws `DirectoryNotFoundException`.
            let target = uri.file_path.clone().unwrap_or_default();
            if !std::path::Path::new(&target).is_file() {
                let parent = std::path::Path::new(&target)
                    .parent()
                    .map_or_else(std::path::PathBuf::new, std::path::Path::to_path_buf);
                if parent.is_dir() {
                    return Err(SourceError::FileNotFound { path: target });
                }
                return Err(SourceError::DirectoryNotFound { path: target });
            }
            std::fs::read(&target).map_err(|error| SourceError::Read(error.to_string()))
        }
        "http" | "https" => {
            // `URIFetch` → `WebUtil.OpenHttpStream(uri)`: the request line
            // the pin's HTTP layer writes carries the escaped path (probed on
            // this host through a real listener — a space rides `%20`, C0
            // controls `%NN`, non-ASCII rides UTF-8 `%NN`), while the
            // messages interpolate the raw `Uri.ToString()`. `absolute()`
            // reconstructs the escaped form the request carries.
            let normalized = uri.absolute();
            match fetch.get(&normalized, MAX_FETCH_BYTES) {
                Err(FetchError::Transport(text)) => Err(SourceError::Transport(text)),
                Err(FetchError::TooLarge(observed)) => {
                    refuse(
                        IAR_FETCH_BYTES,
                        Kind::Hard,
                        MAX_FETCH_BYTES,
                        observed,
                        "iar",
                    );
                    Err(SourceError::FetchTooLarge)
                }
                Ok(reply) => {
                    // `EnsureSuccessStatusCode` (412), then the declared
                    // zero-length test (413-414), before any body is kept.
                    if !(200..300).contains(&reply.status) {
                        return Err(SourceError::HttpStatus {
                            uri: normalized,
                            status: reply.status,
                            reason: reply.reason,
                        });
                    }
                    if reply.content_length == Some(0) {
                        return Err(SourceError::EmptyFile { uri: normalized });
                    }
                    // The ceiling's consumption point: the implementation's
                    // contract is to stop at the ceiling and answer
                    // `TooLarge`, but a body that arrives whole in `Ok` is
                    // charged here too, so an implementation that materialises
                    // before it checks cannot hand the walk an over-ceiling
                    // archive. The refusal reports under the same id.
                    let kept = reply.body.len() as u64;
                    if kept > MAX_FETCH_BYTES {
                        refuse(IAR_FETCH_BYTES, Kind::Hard, MAX_FETCH_BYTES, kept, "iar");
                        return Err(SourceError::FetchTooLarge);
                    }
                    Ok(reply.body)
                }
            }
        }
        _ => Err(SourceError::UnsupportedScheme {
            path: path.to_owned(),
        }),
    }
}

/// One `new Uri(path)` result, in the parts `GetStream` reads: the
/// lowercased scheme, the `AbsolutePath` a `file` scheme opens, and the
/// normalized `ToString()` an `http` or `https` scheme fetches.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedUri {
    scheme: String,
    /// `uri.AbsolutePath` for the `file` scheme: the escaped path with any
    /// host, query and fragment dropped.
    file_path: Option<String>,
    host: String,
    /// The explicit port when it is not the scheme's default.
    port: Option<u16>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

impl ParsedUri {
    /// The normalized `Uri.ToString()`: the lowercased scheme and host, the
    /// default port dropped, and the path, query and fragment as the parse
    /// kept them.
    fn absolute(&self) -> String {
        let mut out = format!("{}://{}", self.scheme, self.host);
        if let Some(port) = self.port {
            out.push_str(&format!(":{port}"));
        }
        out.push_str(&self.path);
        if let Some(query) = &self.query {
            out.push('?');
            out.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }
}

/// `new Uri(input)` over the schemes `GetStream` can meet, on the Linux host
/// the pin runs on: `None` is the `UriFormatException` this parse answers.
///
/// The grammar is .NET's as the oracle fixture records it: the text is
/// trimmed; the scheme runs to the first `:` and is RFC 3986's (an alpha,
/// then alphanumerics and `+`, `-` and `.`), lowercased for the comparison
/// `GetStream` makes; nothing may precede the scheme's `:`. A `file` scheme
/// takes an authority of any shape and keeps the escaped path; `http` and
/// `https` take an authority whose host is non-empty and whose port is the
/// explicit one or none, and their `ToString()` drops the default port. A
/// scheme outside the three is accepted with its own name — `GetStream`
/// refuses it — and carries no path analysis.
fn parse_uri(input: &str) -> Option<ParsedUri> {
    // `new Uri` trims the text (WebUtil's callers and the outbound filter's
    // probe both read it; the fixture's `padded-path` case pins it).
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    // A rooted reference with no scheme parses as a `file` URI on this
    // runtime: `new Uri("/x")` answers scheme `file` and the text itself
    // as the `AbsolutePath` (the probe of the pin's runtime measured it,
    // and the fixture's `rooted-missing` case opens it and reports the
    // file's absence). The query and fragment split off as they do for
    // `file://…`.
    if text.starts_with('/') {
        let (path, _query, _fragment) = split_tail(text);
        return Some(file_parsed(&path));
    }
    // A single letter and a colon under a separator is a Windows drive
    // reference: this runtime answers it as a `file` URI whose
    // `AbsolutePath` is the text with its backslashes turned into slashes
    // and no leading slash added, so the file branch opens it relative to
    // the working directory (the fixture's `windows-path` case).
    let mut characters = text.chars();
    if let (Some(first), Some(second), Some(third)) =
        (characters.next(), characters.next(), characters.next())
        && first.is_ascii_alphabetic()
        && second == ':'
        && matches!(third, '\\' | '/')
    {
        return Some(file_parsed(&text.replace('\\', "/")));
    }
    // The scheme runs to the first `:`; a `/`, `?` or `#` before it means
    // the text carries no scheme at all.
    let colon = text.find(':')?;
    let head = &text[..colon];
    if head.contains(['/', '?', '#', '\\']) || !is_scheme(head) {
        return None;
    }
    let scheme = head.to_ascii_lowercase();
    let rest = &text[colon + 1..];
    match scheme.as_str() {
        "file" => parse_file(&scheme, rest),
        "http" | "https" => parse_http(&scheme, rest),
        // Another scheme: accepted as itself for `GetStream` to refuse. The
        // pin's `Uri` keeps its authority and path rules for the schemes it
        // knows; the ones it does not still parse their authority, and a
        // malformed one still throws. The fixture's `ftp-scheme` case pins
        // the accept; the malformed-scheme cases pin the throw.
        other => parse_other_scheme(other, rest),
    }
}

/// RFC 3986's scheme: an alpha first character, then alphanumerics and `+`,
/// `-` and `.`.
fn is_scheme(text: &str) -> bool {
    let mut characters = text.chars();
    matches!(characters.next(), Some(first) if first.is_ascii_alphabetic())
        && characters.all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
        })
}

/// `file:` — `uri.AbsolutePath` is the escaped path with the host, query and
/// fragment dropped. A `file:` without the authority slashes is an opaque
/// reference this runtime refuses: `new Uri` throws on it and the catch
/// turns the throw into the format message, which the fixture's
/// `file-uri-opaque` case records, so only `file://…` parses.
fn parse_file(scheme: &str, rest: &str) -> Option<ParsedUri> {
    let after = rest.strip_prefix("//")?;
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let (authority, tail) = (&after[..end], &after[end..]);
    let (path, query, fragment) = split_tail(tail);
    // The host is dropped from `AbsolutePath`; a Windows-style drive in the
    // path stays as the text carries it.
    let file_path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    Some(ParsedUri {
        scheme: scheme.to_owned(),
        file_path: Some(file_path.clone()),
        host: authority.to_owned(),
        port: None,
        path: file_path,
        query,
        fragment,
    })
}

/// The host-less `file` parse both scheme-less readings produce: the text
/// is the path, and the normalized form carries no authority.
fn file_parsed(path: &str) -> ParsedUri {
    ParsedUri {
        scheme: "file".to_owned(),
        file_path: Some(path.to_owned()),
        host: String::new(),
        port: None,
        path: path.to_owned(),
        query: None,
        fragment: None,
    }
}

/// `http:` and `https:` — the authority is `userinfo@host:port`, the host
/// non-empty and lowercased, the port explicit or the scheme's default (which
/// `absolute()` drops), and the path, query and fragment kept as escaped.
fn parse_http(scheme: &str, rest: &str) -> Option<ParsedUri> {
    let (authority, tail) = split_authority(rest);
    if authority.is_empty() {
        // `http:///path` and `http://` carry no host, and .NET throws on
        // both (the fixture's `http-empty-host` case pins it).
        return None;
    }
    // The userinfo, if any, is not part of the request the fixture's server
    // sees; `GetStream` never reads it.
    let host_port = match authority.rfind('@') {
        Some(index) => &authority[index + 1..],
        None => authority,
    };
    if host_port.contains('\\') {
        // A `\` in the authority is not a URI on any host (the outbound
        // filter's probe measured the same rule at the pin).
        return None;
    }
    let (host, port) = split_host_port(host_port, scheme)?;
    if host.is_empty() {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let (path, query, fragment) = split_tail(tail);
    let path = if path.is_empty() {
        // `http://h` answers the root path.
        "/".to_owned()
    } else {
        escape_path(&path)
    };
    Some(ParsedUri {
        scheme: scheme.to_owned(),
        file_path: None,
        host,
        port,
        path,
        query,
        fragment,
    })
}

/// A scheme outside the three: accepted when its authority and port parse,
/// refused when they do not, exactly as `new Uri` refuses a malformed one.
/// `GetStream` answers `Unsupported URI scheme` for every one of them, so
/// only the accept/reject set is observable here.
fn parse_other_scheme(scheme: &str, rest: &str) -> Option<ParsedUri> {
    let (authority, _) = split_authority(rest);
    if !authority.is_empty() {
        let host_port = match authority.rfind('@') {
            Some(index) => &authority[index + 1..],
            None => authority,
        };
        if host_port.contains('\\') {
            return None;
        }
        let (host, _) = split_host_port(host_port, scheme)?;
        if host.is_empty() {
            return None;
        }
    }
    Some(ParsedUri {
        scheme: scheme.to_owned(),
        file_path: None,
        host: String::new(),
        port: None,
        path: String::new(),
        query: None,
        fragment: None,
    })
}

/// The text after the scheme's `:`: the authority when `//` follows, else the
/// whole reference as the tail.
fn split_authority(rest: &str) -> (&str, &str) {
    match rest.strip_prefix("//") {
        Some(after) => {
            let end = after.find(['/', '?', '#']).unwrap_or(after.len());
            (&after[..end], &after[end..])
        }
        None => ("", rest),
    }
}

/// The host and its explicit port, the port checked as .NET checks it: digits
/// only, and at most 65535. A bracketed host is an IPv6 literal, and its port
/// follows the closing bracket. The scheme's default port answers `None`,
/// which [`ParsedUri::absolute`] drops.
fn split_host_port(host_port: &str, scheme: &str) -> Option<(String, Option<u16>)> {
    let (host, port) = if host_port.starts_with('[') {
        let close = host_port.find(']')?;
        let inner = &host_port[1..close];
        if inner.is_empty() {
            return None;
        }
        let remainder = &host_port[close + 1..];
        match remainder.strip_prefix(':') {
            Some(digits) => (format!("[{inner}]"), Some(parse_port(digits)?)),
            None if remainder.is_empty() => (format!("[{inner}]"), None),
            None => return None,
        }
    } else {
        match host_port.rsplit_once(':') {
            Some((host, digits)) => (host.to_owned(), Some(parse_port(digits)?)),
            None => (host_port.to_owned(), None),
        }
    };
    let default = match scheme {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    };
    Some((host, if port == default { None } else { port }))
}

/// A port's digits: only digits, and only up to 65535.
fn parse_port(digits: &str) -> Option<u16> {
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The tail after the authority: the path, then `?query`, then `#fragment`.
fn split_tail(tail: &str) -> (String, Option<String>, Option<String>) {
    let (path, query) = match tail.find('?') {
        Some(index) => (&tail[..index], Some(tail[index + 1..].to_owned())),
        None => (tail, None),
    };
    let (path, fragment) = match path.find('#') {
        Some(index) => (&path[..index], Some(path[index + 1..].to_owned())),
        None => (path, None),
    };
    (path.to_owned(), query, fragment)
}

/// The path's escaping, in the form the request line carries it. `Uri.ToString()`
/// keeps the raw characters and the pin's HTTP layer escapes the request
/// target when it writes it — probed on this host through a real listener: a
/// space rides `%20`, C0 controls `%NN`, non-ASCII rides UTF-8 `%NN`, and a
/// pre-escaped `%20` stays `%20`. The port escapes the space and the C0
/// controls here, so the uri handed to the fetcher is already the wire form
/// for them; non-ASCII rides to the transport, whose URL parser UTF-8-encodes
/// it the same way. No fixture case puts an escapable character in an http
/// path — the recorded http sources' server rows carry the targets the pin's
/// listener saw for the recorded paths — so the unit tests pin this rule, and
/// a space-path oracle case is the follow-up row's candidate.
fn escape_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for character in path.chars() {
        if character == ' ' || character <= '\u{1f}' {
            out.push('%');
            out.push_str(&format!("{:02X}", character as u32));
        } else {
            out.push(character);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fetch double answering from recorded replies: the fixture's
    /// `sources` section drives these, and the unit tests below.
    struct ScriptedFetch(Vec<Result<FetchReply, FetchError>>);

    impl IarFetch for ScriptedFetch {
        fn get(&mut self, _uri: &str, _max_bytes: u64) -> Result<FetchReply, FetchError> {
            if self.0.is_empty() {
                panic!("the fetch answered more calls than the script holds");
            }
            self.0.remove(0).clone()
        }
    }

    fn reply(status: u16, reason: &str, content_length: Option<u64>, body: &[u8]) -> FetchReply {
        FetchReply {
            status,
            reason: reason.to_owned(),
            content_length,
            body: body.to_owned(),
        }
    }

    fn ok_fetch() -> ScriptedFetch {
        ScriptedFetch(Vec::new())
    }

    #[test]
    fn an_existing_file_wins_over_a_uri_reading_of_the_same_text() {
        // The scratch file is named like a URI authority; `File.Exists` on
        // the raw text answers first (the fixture's `colon-named-file` case).
        let dir = std::env::temp_dir().join("ferroan-iar-source-unit");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("http:probe.iar");
        std::fs::write(&path, b"probe").unwrap();
        let text = path.to_str().unwrap().to_owned();
        let bytes = open_load_path(&text, &mut ok_fetch()).unwrap();
        assert_eq!(bytes, b"probe");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_plain_missing_path_is_cannot_find_file() {
        let error = open_load_path("no-such-archive-9f3a.iar", &mut ok_fetch()).unwrap_err();
        assert_eq!(
            error,
            SourceError::CannotFindFile {
                path: "no-such-archive-9f3a.iar".to_owned()
            }
        );
        assert_eq!(error.message(), "Cannot find file no-such-archive-9f3a.iar");
    }

    /// A rooted reference with no scheme is a `file` URI on this runtime:
    /// the probe of the pin's runtime measured `new Uri("/x")` answering
    /// scheme `file` with the text as its `AbsolutePath`, and the
    /// fixture's `rooted-missing` case records the `FileNotFoundException`
    /// the opened target raises.
    #[test]
    fn a_rooted_path_without_a_scheme_is_a_file_uri() {
        let error = open_load_path("/tmp/no-such-archive-9f3a.iar", &mut ok_fetch()).unwrap_err();
        assert_eq!(
            error,
            SourceError::FileNotFound {
                path: "/tmp/no-such-archive-9f3a.iar".to_owned()
            }
        );
        assert_eq!(
            error.message(),
            "Could not find file '/tmp/no-such-archive-9f3a.iar'."
        );
    }

    /// The constructor trims before it parses, so padding around a rooted
    /// path changes nothing the target carries (the fixture's `padded-path`
    /// case opens the trimmed file).
    #[test]
    fn a_padded_rooted_path_resolves_to_the_trimmed_target() {
        let error =
            open_load_path("  /tmp/no-such-archive-9f3a.iar\t ", &mut ok_fetch()).unwrap_err();
        assert_eq!(
            error,
            SourceError::FileNotFound {
                path: "/tmp/no-such-archive-9f3a.iar".to_owned()
            }
        );
    }

    /// A Windows drive reference resolves to a `file` URI whose path is the
    /// text with its backslashes turned into slashes and no leading slash
    /// added, so the target stays relative (the fixture's `windows-path`
    /// case records the `DirectoryNotFoundException` it raises).
    #[test]
    fn a_windows_drive_path_is_a_relative_file_target() {
        let error = open_load_path("C:\\Users\\x.iar", &mut ok_fetch()).unwrap_err();
        assert_eq!(
            error,
            SourceError::DirectoryNotFound {
                path: "C:/Users/x.iar".to_owned()
            }
        );
    }

    /// A `file:` reference without the authority slashes is opaque, and
    /// this runtime refuses it: the throw becomes the format message on the
    /// raw argument (the fixture's `file-uri-opaque` case).
    #[test]
    fn an_opaque_file_reference_is_cannot_find_file() {
        let error = open_load_path("file:source-existing.iar", &mut ok_fetch()).unwrap_err();
        assert_eq!(
            error,
            SourceError::CannotFindFile {
                path: "file:source-existing.iar".to_owned()
            }
        );
    }

    #[test]
    fn an_unsupported_scheme_names_the_raw_argument() {
        let error = open_load_path("ftp://example.invalid/x.iar", &mut ok_fetch()).unwrap_err();
        assert_eq!(
            error.message(),
            "Unsupported URI scheme (ftp://example.invalid/x.iar)"
        );
    }

    #[test]
    fn a_missing_file_uri_target_is_file_not_found() {
        let error =
            open_load_path("file:///tmp/no-such-archive-9f3a.iar", &mut ok_fetch()).unwrap_err();
        assert_eq!(
            error,
            SourceError::FileNotFound {
                path: "/tmp/no-such-archive-9f3a.iar".to_owned()
            }
        );
        assert_eq!(
            error.message(),
            "Could not find file '/tmp/no-such-archive-9f3a.iar'."
        );
    }

    #[test]
    fn a_non_success_status_is_the_http_request_exception_text() {
        let mut fetch = ScriptedFetch(vec![Ok(reply(404, "Not Found", Some(0), b""))]);
        let error = open_load_path("http://127.0.0.1:1/x.iar", &mut fetch).unwrap_err();
        assert_eq!(
            error.message(),
            "Response status code does not indicate success: 404 (Not Found)."
        );
    }

    #[test]
    fn a_declared_zero_length_is_the_empty_file_text() {
        let mut fetch = ScriptedFetch(vec![Ok(reply(200, "OK", Some(0), b""))]);
        let error = open_load_path("http://127.0.0.1:1/x.iar", &mut fetch).unwrap_err();
        assert_eq!(
            error.message(),
            "http://127.0.0.1:1/x.iar returned an empty file"
        );
    }

    #[test]
    fn an_unknown_length_empty_body_is_not_the_empty_file_refusal() {
        // Chunked: the pin's test reads a null `ContentLength` as not zero,
        // so the empty body reaches the walk as zero members.
        let mut fetch = ScriptedFetch(vec![Ok(reply(200, "OK", None, b""))]);
        let bytes = open_load_path("http://127.0.0.1:1/x.iar", &mut fetch).unwrap();
        assert!(bytes.is_empty());
    }

    #[test]
    fn a_fetch_past_the_ceiling_reports_the_limit_and_refuses() {
        let mut fetch = ScriptedFetch(vec![Err(FetchError::TooLarge(MAX_FETCH_BYTES + 1))]);
        let error = open_load_path("http://127.0.0.1:1/x.iar", &mut fetch).unwrap_err();
        assert_eq!(error, SourceError::FetchTooLarge);
    }

    #[test]
    fn a_success_fetch_keeps_its_body() {
        let mut fetch = ScriptedFetch(vec![Ok(reply(200, "OK", Some(5), b"hello"))]);
        let bytes = open_load_path("http://127.0.0.1:1/x.iar", &mut fetch).unwrap();
        assert_eq!(bytes, b"hello");
    }

    #[test]
    fn a_kept_body_past_the_ceiling_is_refused_at_the_consumption_point() {
        // An implementation whose contract is to stop at the ceiling and
        // answer `TooLarge` never answers `Ok` with an over-ceiling body —
        // but one that materialises before it checks would, and the walk
        // must not see it whole.
        let oversized = vec![0u8; MAX_FETCH_BYTES.saturating_add(1) as usize];
        let mut fetch = ScriptedFetch(vec![Ok(FetchReply {
            status: 200,
            reason: "OK".to_owned(),
            content_length: None,
            body: oversized,
        })]);
        let error = open_load_path("http://127.0.0.1:1/x.iar", &mut fetch).unwrap_err();
        assert_eq!(error, SourceError::FetchTooLarge);
    }

    /// A fetch double that records the request target it was asked for.
    struct CapturingFetch {
        seen: Vec<String>,
    }

    impl IarFetch for CapturingFetch {
        fn get(&mut self, uri: &str, _max_bytes: u64) -> Result<FetchReply, FetchError> {
            self.seen.push(uri.to_owned());
            Ok(reply(200, "OK", Some(5), b"hello"))
        }
    }

    #[test]
    fn an_http_path_rides_the_request_with_its_escapes() {
        // The probe of this host's .NET HTTP layer through a real listener:
        // the request target carries the escaped path — the space `%20`, the
        // C0 controls `%NN` — while `Uri.ToString()` keeps the raw characters.
        let mut fetch = CapturingFetch { seen: Vec::new() };
        let bytes = open_load_path("http://127.0.0.1:1/a b\tc\u{1}.iar", &mut fetch).unwrap();
        assert_eq!(bytes, b"hello");
        assert_eq!(
            fetch.seen,
            vec!["http://127.0.0.1:1/a%20b%09c%01.iar".to_owned()],
            "the request target carries the escaped path"
        );
    }
}
