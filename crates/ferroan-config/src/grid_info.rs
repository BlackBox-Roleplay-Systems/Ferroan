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
//   Source/OpenSim.Framework/GridInfo.cs (the GridInfo constructor's
//     GatekeeperURI, HomeURI, GridName and GridNick resolution, the
//     OSHHTPHost normalization behind HomeURLNoEndSlash and
//     GateKeeperURLNoEndSlash, and with Q37a2a the constructor's
//     GatekeeperURIAlias read, the HasHGConfig flag and
//     IsLocalGrid(string) with OSHHTPHost.Equals behind it)
//   Source/OpenSim.Framework/Util.cs (GetConfigVarFromSections)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The gatekeeper and the home are not resolved through DNS: C# refuses to
// start the region when it cannot resolve the configured host (GridInfo.cs
// 401-405 and 446-450), and Ferroan answers the parsed URI or the empty
// string instead, the divergence `crates/ferroan-region/src/names.rs`
// records for the same constructor's gatekeeper read. The scheme-aware
// `HostUri` parse here is the URI-formatting twin of that file's
// comparison-only `HttpHost`, keeping the scheme so `URI` formats the way
// the pin's does. The two share the `OSHHTPHost` shape but not the port
// rule: this file follows the pin's `int.TryParse` grammar as measured
// (`fixtures/grid-port/measurements.txt`, written by
// `tools/grid-port-oracle`), while `names.rs`'s full-Unicode `trim()`
// over-accepts an NBSP-prefixed port and under-accepts a NUL-tailed one
// against it — the divergence `docs/found/Q544.md` records. The lower-casing
// at `GridInfo.cs` 202 is the runtime's `ToLowerInvariant` and not Rust's
// `str::to_lowercase`, which carries a contextual final-sigma rule the
// invariant mapping does not and twenty-one case pairs .NET 10.0.15's table
// does not; `to_lower_invariant` below is the port's mapping, and
// `fixtures/grid/host-uri.txt` records the pinned constructor's own answers on
// that runtime (`docs/found/Q861.md`).
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's grid identity (Q544, P4.G22.1), and from Q37a2a the grid's as
//! well: the four values the six `osGet*` grid getters read off the pin's
//! `Scene.SceneGridInfo`, resolved from the region config the way `GridInfo`'s
//! constructor resolves them.
//!
//! The pin builds `SceneGridInfo` once in the `Scene` constructor
//! (`Scene.cs` 948, `SceneGridInfo = new GridInfo(config,
//! RegionInfo.ServerURI)`) and the six getters read it — `GridName` and
//! `GridNick` (`LSLSystemAPI.cs` 11753 and 11756), `HomeURLNoEndSlash` and
//! `GateKeeperURLNoEndSlash` (11759-11763 and 11773-11777). The region crate
//! resolves this from the region's own config and its server URI and installs
//! it on the frame at startup (`crates/ferroan-region/src/main.rs`); the
//! frame's scene-call handlers answer the getters from it, and the two
//! `[GridInfoService]` reads (`login` and an arbitrary key, 11766-11770 and
//! 11780-11785) are the frame's own section snapshot, not part of this
//! resolution.
//!
//! What the constructor resolves beyond these four — the search,
//! destination-guide and economy URLs, the stun servers, the home's aliases —
//! belongs to the rows that read them (the economy URL is Q709's
//! `RegionConfig.grid_economy_url`) and is not ported here.
//!
//! Q37a2a adds the three the grid's own hypergrid linker reads: `HasHGConfig`,
//! the gatekeeper's aliases and `IsLocalGrid`, which answer whether a region
//! URI names this grid or another one. They live here rather than beside the
//! linker because `ferroan-services`, where the linker is, sits below
//! `ferroan-scene` and both read the config parser.

use std::borrow::Cow;

use crate::Config;

/// The four grid answers `osGetGridName`, `osGetGridNick`,
/// `osGetGridHomeURI` and `osGetGridGatekeeperURI` read (`GridInfo.cs`
/// 467-475, 539-547 and 570-577 at Pin10), plus the three the grid's
/// hypergrid linker reads with Q37a2a. The two URIs are the
/// `OSHHTPHost.URI` normalization — the lower-cased host, the explicit or
/// defaulted port, no trailing slash — or the empty string where the
/// constructor's input was empty or invalid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridInfo {
    /// `GridInfo.GridName`: `GridName`, then `gridname`, from
    /// `[Const]`, `[GridInfo]` and `[SimulatorFeatures]` in that order — the
    /// later section overwriting (`Util.cs` 2135-2173) — and the pin's
    /// `"Another bad configured grid"` default when all are empty
    /// (`GridInfo.cs` 467-475).
    pub grid_name: String,
    /// `GridInfo.GridNick`: `GridNick` from the same three sections, no
    /// fallback and no default (`GridInfo.cs` 472).
    pub grid_nick: String,
    /// `GridInfo.HomeURLNoEndSlash`: `HomeURI` from `[Const]`, `[Startup]`
    /// and `[Hypergrid]`, else the gatekeeper's own URI when a gatekeeper was
    /// configured, else the region's server URI, normalized
    /// (`GridInfo.cs` 434-444).
    pub home_uri: String,
    /// `GridInfo.GateKeeperURLNoEndSlash`: `GatekeeperURI` from the same
    /// three sections, then `[GatekeeperService] ExternalName`, then
    /// `[GridService] Gatekeeper`, then the region's server URI, normalized
    /// (`GridInfo.cs` 372-399).
    pub gatekeeper_uri: String,
    /// `m_gateKeeperURL` as the constructor leaves it, before the DNS step
    /// (`GridInfo.cs` 397 and 401-405): [`Parsed::Empty`] where no gatekeeper
    /// and no server URI was configured, [`Parsed::Invalid`] where the value
    /// the ladder answered does not parse, and the host itself otherwise.
    /// [`GridInfo::is_local_grid`] compares against this, so it keeps the
    /// scheme-independent host and port and not the formatted text.
    gatekeeper: Parsed,
    /// `m_gateKeeperAlias` (`GridInfo.cs` 411-423): every valid host
    /// `GatekeeperURIAlias` names, comma-separated, each trimmed and parsed
    /// without DNS. The pin holds it in a `HashSet<OSHHTPHost>` keyed on
    /// `Host.GetHashCode() + Port`; membership is what [`GridInfo::is_local_grid`]
    /// reads, so the list keeps the parse's own duplicates rather than
    /// collapsing them.
    gatekeeper_aliases: Vec<HostUri>,
    /// `m_hasHGConfig` (`GridInfo.cs` 396-400 and 534-537): true only where the
    /// ladder found a configured gatekeeper, false where it fell through to the
    /// region's own server URI. The pin's `HypergridLinker` constructor throws
    /// on false (`HypergridLinker.cs` 93-95), "missing HyperGrid configuration".
    pub has_hg_config: bool,
}

/// The three sections `GridInfo`'s constructor reads the two URIs from
/// (`GridInfo.cs` 370).
const URI_SECTIONS: [&str; 3] = ["Const", "Startup", "Hypergrid"];

/// The three sections the constructor reads the grid name and nick from
/// (`GridInfo.cs` 467).
const NAME_SECTIONS: [&str; 3] = ["Const", "GridInfo", "SimulatorFeatures"];

/// `m_gateKeeperAlias`'s cap: the aliases one `GatekeeperURIAlias` value may
/// name before the rest are dropped and reported under
/// `grid.gatekeeper-aliases`. The pin splits the value and keeps every valid
/// host with no cap (`GridInfo.cs` 411-423 at Pin10); the ini file's own byte
/// bound is what caps the text being split, so this is the only bound the list
/// needs.
const GATEKEEPER_ALIAS_LIMIT: usize = 64;

/// `Util.GetConfigVarFromSections` over `sections` in order: the last
/// section that sets `key` wins, an explicitly empty value overwriting an
/// earlier one exactly as the pin's loop does (`Util.cs` 2155-2173: each
/// section that holds the key calls `GetString(varname, val)`, empty
/// included), and `None` when no section holds it.
fn from_sections<'a>(config: &'a Config, key: &str, sections: &[&str; 3]) -> Option<&'a str> {
    sections
        .iter()
        .filter_map(|section| config.get(section, key))
        .next_back()
}

/// `m_gateKeeperAlias` (`GridInfo.cs` 409-423): `GatekeeperURIAlias` from the
/// same three sections, split on `,`, each piece trimmed and parsed without
/// DNS, and every piece whose host is valid kept. A whitespace-only or absent
/// value keeps nothing (`IsNullOrWhiteSpace`), an unparseable piece is skipped
/// exactly as the pin's `if (tmp.IsValidHost)` skips it, and the list keeps the
/// pin's `HashSet` shape rather than its order — Ferroan holds a `Vec`, so
/// duplicate aliases stay duplicates, and [`GridInfo::is_local_grid`] reads
/// membership only, which the two agree on.
///
/// The pin caps nothing; Ferroan keeps the first
/// [`GATEKEEPER_ALIAS_LIMIT`] valid hosts and reports the rest under
/// `grid.gatekeeper-aliases`, counting every valid host it saw rather than
/// every piece it read, so the report names the count the pin would have held.
fn gatekeeper_aliases(config: &Config) -> Vec<HostUri> {
    let Some(text) = from_sections(config, "GatekeeperURIAlias", &URI_SECTIONS) else {
        return Vec::new();
    };
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut aliases = Vec::new();
    let mut valid = 0usize;
    for piece in text.split(',') {
        // The pin's `alias[i].Trim()` is .NET's full-Unicode trim, which
        // Rust's `str::trim` matches: both read the `White_Space` property,
        // NBSP and the Unicode spaces included.
        let trimmed = piece.trim();
        if let Parsed::Valid(host) = HostUri::parse(trimmed) {
            valid += 1;
            if aliases.len() < GATEKEEPER_ALIAS_LIMIT {
                aliases.push(host);
            }
        }
    }
    if valid > GATEKEEPER_ALIAS_LIMIT {
        ferroan_diag::drop_bound(
            ferroan_diag::GRID_GATEKEEPER_ALIASES,
            ferroan_diag::Kind::Soft,
            GATEKEEPER_ALIAS_LIMIT as u64,
            valid as u64,
            "grid_info::gatekeeper_aliases",
        );
    }
    aliases
}

/// `OSHHTPHost`: the host and port a grid URI normalizes to, with the scheme
/// the `URI` property formats (`GridInfo.cs` 179-279 at Pin10). The parse is
/// the pin's own: the whole string lower-cased, one trailing slash cut, an
/// optional `http`/`https` scheme, then `host:port` or `host` alone with the
/// scheme's default port. A host `Uri.CheckHostName` refuses, a port that
/// does not answer the pin's `int.TryParse` grammar ([`try_parse_port`]) or
/// lies outside [0, 65535], a path and anything else the constructor
/// catches make it invalid, and an empty string leaves it empty — the three
/// states `Parsed` names.
///
/// The pin then resolves the host through DNS and refuses to start the region
/// when it does not resolve (`GridInfo.cs` 401-405); Ferroan skips that step,
/// as `names.rs` records for the same constructor, and the parse decides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostUri {
    /// Whether the `https` scheme was written (`secureHTTP`).
    secure: bool,
    /// `Host`: the lower-cased host text.
    host: String,
    /// `Port`: the written port, or 80 and 443 for the two schemes' defaults.
    port: u16,
}

/// What `new OSHHTPHost(url)` makes of a string: `Empty` for the empty input
/// (`URI` stays the empty string), `Invalid` for everything the constructor
/// returns from without setting `ValidHost`, and `Valid` for the parsed host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Parsed {
    #[default]
    Empty,
    Invalid,
    Valid(HostUri),
}

impl HostUri {
    /// The `OSHHTPHost` constructor without the DNS resolution, following
    /// the pin's `OSHHTPHost` grammar — the `int.TryParse` port rule of
    /// [`try_parse_port`], measured in `fixtures/grid-port/measurements.txt`
    /// — and keeping the scheme. `names.rs`'s `HttpHost::parse` diverges
    /// from this parse's port rule (its full-Unicode `trim()`), as
    /// `docs/found/Q544.md` records.
    ///
    /// Its host gate is [`host_name`], the narrowing this crate has always
    /// applied. A caller that has to agree with the pin on the two host forms
    /// that narrowing refuses calls [`HostUri::parse_with_host_gate`] and
    /// supplies the pin's own verdict.
    pub fn parse(url: &str) -> Parsed {
        Self::parse_with_host_gate(url, host_name)
    }

    /// [`HostUri::parse`] with the host gate a caller supplies.
    ///
    /// Nothing but the gate changes: the lower-casing ([`to_lower_invariant`],
    /// `GridInfo.cs` 202's `ToLowerInvariant` and not Rust's), the one trailing
    /// slash, the scheme and its default port, the `int.TryParse` port rule and
    /// the three states are this parse's. The gate answers whether the host text
    /// the cut left is one the pin's constructor keeps, and stands where
    /// `GridInfo.cs` 228 and 245 at Pin10 `7dbaf74dd6` put
    /// `Uri.CheckHostName`, refusing what it answers `Unknown` or `Basic`.
    ///
    /// [`host_name`] is narrower than that verdict in two forms, and a caller
    /// that has to agree with the pin on them supplies the pin's own port
    /// instead: an absolute DNS name's empty final label — `osgrid.org.`,
    /// recorded `Dns` as `name-osgrid-dot` in `fixtures/grid/host-names.txt` —
    /// and a label outside ASCII — `é.example`, `iri-e9-domain` in the same
    /// recording. That port lives in `ferroan-services`, which depends on this
    /// crate and so cannot be called from here, and the one caller that needs
    /// it is the foreign profile-write endpoint in
    /// `crates/ferroan-region/src/profile_writes.rs`, whose text is
    /// `OSHHTPHost`'s own input at `UserManagementModule.cs` 915-917 and
    /// 952-954. Every other caller keeps [`HostUri::parse`] and the narrowing
    /// `names.rs` applies to the same rule for the same reason; the divergence
    /// is recorded in `docs/found/Q861.md`.
    pub fn parse_with_host_gate(url: &str, host_gate: impl Fn(&str) -> bool) -> Parsed {
        if url.is_empty() {
            return Parsed::Empty;
        }
        // `GridInfo.cs` 202's `url.ToLowerInvariant()`: the runtime's invariant
        // mapping, which is not Rust's `str::to_lowercase` and answers a
        // different destination for an internationalised label.
        let url = to_lower_invariant(url);
        let mut end = url.len();
        if url.ends_with('/') {
            end -= 1;
        }
        let (start, secure) = if url.starts_with("http") {
            match url.as_bytes().get(4) {
                Some(b's') => (8, true),
                Some(_) => (7, false),
                // The pin's `url[4]` on a four-letter "http" throws and the
                // constructor catches it: invalid, as here.
                None => return Parsed::Invalid,
            }
        } else {
            (0, false)
        };
        // `url.Substring(start, urllen - start)`: a range past the end is the
        // pin's caught exception.
        let Some(text) = url.get(start..end) else {
            return Parsed::Invalid;
        };
        let (host, port) = match text.find(':') {
            Some(colon) => {
                let host = &text[..colon];
                let port_text = &text[colon + 1..];
                // `int.TryParse` then `tmp < 0 || tmp > 65535`; the
                // TryParse's own grammar is [`try_parse_port`].
                let Some(port) = try_parse_port(port_text) else {
                    return Parsed::Invalid;
                };
                if !(0..=65535).contains(&port) {
                    return Parsed::Invalid;
                }
                let Ok(port) = u16::try_from(port) else {
                    return Parsed::Invalid;
                };
                (host, port)
            }
            None => (text, if secure { 443 } else { 80 }),
        };
        if !host_gate(host) {
            return Parsed::Invalid;
        }
        Parsed::Valid(HostUri {
            secure,
            host: host.to_owned(),
            port,
        })
    }

    /// `Host`: the lower-cased host text the constructor kept, without the
    /// scheme or the port. This is the text `Util.GetHostFromDNS` is called
    /// with (`GridInfo.cs` 265), so a caller that resolves the host itself —
    /// the region's `[SMTP]` `SMTP_SERVER_HOSTNAME` gate at Q370b — reads it
    /// from here rather than cutting the parse's output apart.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// `URI`: the scheme, the host and the port, always with the port.
    pub fn uri(&self) -> String {
        format!(
            "{}://{}:{}",
            if self.secure { "https" } else { "http" },
            self.host,
            self.port
        )
    }
}

/// The ASCII white space the pin's port parse trims, measured on the
/// recording runtime (.NET 10.0.15, en-US) and committed as
/// `fixtures/grid-port/measurements.txt`'s `sweep` section, written by
/// `tools/grid-port-oracle`: `NumberStyles.Integer`'s white space is this
/// ASCII set, and not the wider one `Char.IsWhiteSpace` answers — NBSP,
/// U+0085 and the Unicode spaces are white space to it and the parse still
/// refuses them.
fn port_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r' | ' ')
}

/// The pin's `int.TryParse(sport, out tmp)` at `GridInfo.cs` 234, measured
/// on the recording runtime and committed as
/// `fixtures/grid-port/measurements.txt`, written by
/// `tools/grid-port-oracle`: leading ASCII white space, the optional sign
/// and the digits, then trailing ASCII white space and NULs — in that
/// order and nothing else. The NULs ride only behind the white space: the
/// measurement's `"8080 \0"` answers and its `"8080\0 "` does not, so the
/// two trims cannot be one. A leading NUL is not white space and refuses,
/// and an i64 overflow refuses as the pin's i32 one does; the caller's
/// `0..=65535` check is the pin's `tmp < 0 || tmp > 65535`.
fn try_parse_port(text: &str) -> Option<i64> {
    let trimmed = text
        .trim_start_matches(port_space)
        .trim_end_matches('\0')
        .trim_end_matches(port_space);
    trimmed.parse::<i64>().ok()
}

/// `Uri.CheckHostName` is `Dns`, `IPv4` or `IPv6` for the hosts a grid URI
/// carries, and the constructor refuses `Unknown` and `Basic`: a dotted name
/// of letters, digits, hyphens and underscores, or an address. The same rule
/// `names.rs`'s `host_name` applies, for the same reason.
///
/// This is the narrowing [`HostUri::parse`] gates on by default, and it is
/// narrower than the runtime's answer in two forms: the empty final label of an
/// absolute DNS name and a label outside ASCII, both of which
/// `Uri.CheckHostName` answers `Dns` and `fixtures/grid/host-names.txt`
/// records. [`HostUri::parse_with_host_gate`] is where a caller that has to
/// agree with the pin on them supplies the pin's own port instead.
fn host_name(host: &str) -> bool {
    if host.is_empty() || host.len() > 255 {
        return false;
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    })
}

/// The code points .NET 10.0.15's invariant table carries no lowercase mapping
/// for: `ToLowerInvariant` answers each of them unchanged, where rustc 1.100.0's
/// `char::to_lowercase` has a mapping. Twenty of the twenty-one are code points
/// Python's `unicodedata` 16.0.0 calls unassigned, so the two case tables are
/// simply of different vintages and neither is wrong about the other's runtime;
/// the list is the measurement, not a rule read off a chart.
///
/// The measurement is a sweep of every code point from U+0000 to U+10FFFF through
/// both mappings, on the runtime `fixtures/grid/host-names.txt` names, and it
/// found these twenty-one and no others — in particular no code point where .NET
/// changes the character and Rust leaves it alone. `tools/host-uri-oracle/README.md`
/// carries the sweep and the twenty-one rows it left in
/// `fixtures/grid/host-uri.txt`, where `the_invariant_mapping_is_the_pins` compares
/// [`to_lower_invariant`] against them row by row.
///
/// The list carries the same caveat `crate::win32_case` puts on the crate's
/// recorded uppercase table: .NET's case mappings come from ICU on the host
/// running it, so a grid whose runtime is newer than 10.0.15 can differ in a code
/// point added to Unicode since, and the sweep is what has to be re-run then. The
/// two tables are not shared — one is the uppercase direction per UTF-16 unit over
/// the BMP and omits the identity mappings, this is the lowercase direction per
/// character over all of Unicode.
const INVARIANT_TABLE_GAPS: &[char] = &[
    '\u{0130}',
    '\u{a7dd}',
    '\u{a7e2}',
    '\u{ab6c}',
    '\u{ab6d}',
    '\u{1df40}',
    '\u{1df48}',
    '\u{1df4a}',
    '\u{1df4d}',
    '\u{1df51}',
    '\u{1df68}',
    '\u{1df6a}',
    '\u{1df6c}',
    '\u{1df6e}',
    '\u{1df72}',
    '\u{1df74}',
    '\u{1df76}',
    '\u{1df78}',
    '\u{1df7a}',
    '\u{1df7c}',
    '\u{1df7e}',
];

/// `GridInfo.cs` 202's `url.ToLowerInvariant()`.
///
/// The pin lower-cases the arriving text with the invariant culture's own
/// mapping, and that mapping is **per character**: it carries no contextual rule,
/// so a Greek capital sigma answers U+03C3 in every context. Rust's
/// `str::to_lowercase` is not that mapping on either count. It carries a
/// contextual rule — Unicode's final-sigma special casing — which answers U+03C2
/// for the review's sigma and U+03C3 for the capital sigmas in the eight other
/// sigma rows the recording carries, one of them before the very hyphen the
/// review's label puts one behind. The rule's reach is wider and narrower than
/// any single sentence can carry, so `the_two_casings_differ_on_these_rows` below
/// names the rows where the two casings do and do not differ and this document
/// describes none of them. The tables of `str::to_lowercase` carry the
/// twenty-one case pairs [`INVARIANT_TABLE_GAPS`] names that .NET 10.0.15's do
/// not. Read per character and minus those twenty-one the two agree at every code
/// point the sweep measured, so what differs is the contextual rule and the
/// tables, and this function is the per-character mapping with the twenty-one
/// taken out.
///
/// For a foreign home grid that is a different destination and not a different
/// spelling of the same one. The review of Q861 seated `https://ΒΟΛΟΣ-grid.example:8443/`
/// as an arriving circuit's `ProfileServerURI` and read both answers: the pin
/// returned `https://βολοσ-grid.example:8443`, whose outbound name is
/// `xn---grid-i9d7d5ab4b.example`, and the region returned `https://βολος-grid.example:8443`,
/// whose is `xn---grid-i9d7d5ab4a.example`. Notes, pick deletions and preferences
/// are then posted to whichever name the parse answered
/// (`crates/ferroan-region/src/profiles.rs` 1665), so the last code point of the
/// sigma decided where an avatar's writes went. `docs/found/Q861.md` carries the
/// measurement and the fixture the twenty-one rows are in.
///
/// The same mapping keys the remote admin's account-name cache: `UserAccountCache`
/// stores and reads under `name.ToLowerInvariant()` (86, 91, read back at 116) the
/// name `FirstName + " " + LastName` (`RemoteUserAccountServiceConnector.cs` 149).
/// Rust's `str::to_lowercase` there answers the final sigma for a name ending in
/// one, so `Νίκος Avatar` and `ΝΊΚΟΣ Avatar` — U+03C2 for the `ς` the first already
/// carries and U+03C3 for the second's capital `Σ`, two keys apart where Rust
/// answers one — arrive at one entry and the second `admin_update_user` is answered
/// from the cache instead of posting again. In `crates/ferroan-region`,
/// `remote_admin.rs`'s `AccountNameCache` and `grid.rs`'s `AccountRow::name_key`
/// are that consumer, and `docs/found/Q694d.md` carries the two requests.
///
/// The answer borrows the input when no character of it changes, which is the
/// runtime's own short cut and keeps an ASCII URI free of an allocation.
pub fn to_lower_invariant(text: &str) -> Cow<'_, str> {
    if !text.chars().any(lowering_differs) {
        return Cow::Borrowed(text);
    }
    let mut lowered = String::with_capacity(text.len());
    for c in text.chars() {
        if invariant_table_gap(c) {
            lowered.push(c);
            continue;
        }
        for mapped in c.to_lowercase() {
            lowered.push(mapped);
        }
    }
    Cow::Owned(lowered)
}

/// Whether .NET 10.0.15's `ToLowerInvariant` answers something other than `c`
/// for `c`, which is what [`to_lower_invariant`] has to decide per character.
fn lowering_differs(c: char) -> bool {
    if invariant_table_gap(c) {
        return false;
    }
    // `char::to_lowercase` answers an iterator, so one mapped character to
    // something else, or more than one character at all, both differ.
    let mut mapped = c.to_lowercase();
    mapped.next() != Some(c) || mapped.next().is_some()
}

/// Whether `c` is one .NET's invariant table carries no mapping for, and so is
/// left as written. ASCII is excluded because the twenty-one are all above it and
/// the sweep found no ASCII divergence, so an ASCII character never reaches the
/// table lookup.
fn invariant_table_gap(c: char) -> bool {
    !c.is_ascii() && INVARIANT_TABLE_GAPS.contains(&c)
}

impl GridInfo {
    /// The `GridInfo` constructor's resolution of the four values this module
    /// carries, over the region's config and the region's own server URI
    /// (`default_uri`, the pin's `RegionInfo.ServerURI`). An empty or invalid
    /// URI input answers the empty string where the pin throws and refuses to
    /// start the region (`GridInfo.cs` 401-405 and 446-450); the divergence is
    /// the one `names.rs` records and `docs/found/Q544.md` carries.
    pub fn from_config(config: &Config, default_uri: &str) -> Self {
        // `GridInfo.cs` 372-399: `GatekeeperURI` from the three sections,
        // then `[GatekeeperService] ExternalName`, then `[GridService]
        // Gatekeeper`, then the region's own server URI. The chain takes the
        // first non-empty reading, as the constructor's `IsNullOrEmpty`
        // ladder does, and `names.rs`'s `GridHome::from_config` reads it the
        // same way.
        let configured = [
            from_sections(config, "GatekeeperURI", &URI_SECTIONS),
            config.get("GatekeeperService", "ExternalName"),
            config.get("GridService", "Gatekeeper"),
        ]
        .into_iter()
        .flatten()
        .find(|text| !text.is_empty());
        // `GridInfo.cs` 396-400: the flag is set only on the branch that read a
        // configured gatekeeper, so the fall-through to the region's own server
        // URI leaves it false and the pin's linker constructor refuses it.
        let has_hg_config = configured.is_some();
        let gatekeeper_text = configured.unwrap_or(default_uri);
        let gatekeeper = HostUri::parse(gatekeeper_text);
        let gatekeeper_host = match &gatekeeper {
            Parsed::Valid(host) => Some(host),
            Parsed::Empty | Parsed::Invalid => None,
        };
        let gatekeeper_aliases = gatekeeper_aliases(config);

        // `GridInfo.cs` 434-449: `HomeURI` from the three sections; empty,
        // the gatekeeper's own URI when a gatekeeper was configured — the
        // raw string's emptiness, not the parse's — else the region's server
        // URI; empty and no server URI, the constructor's default struct,
        // whose `URI` is the empty string.
        let home =
            match from_sections(config, "HomeURI", &URI_SECTIONS).filter(|text| !text.is_empty()) {
                Some(home) => HostUri::parse(home),
                None if !gatekeeper_text.is_empty() => match gatekeeper_host {
                    Some(host) => Parsed::Valid(host.clone()),
                    None => Parsed::Invalid,
                },
                None if !default_uri.is_empty() => HostUri::parse(default_uri),
                None => Parsed::Empty,
            };

        // `GridInfo.cs` 467-475: `GridName`, then `gridname`, then the
        // pin's default; `GridNick` with neither fallback.
        let mut grid_name = from_sections(config, "GridName", &NAME_SECTIONS)
            .unwrap_or_default()
            .to_owned();
        if grid_name.is_empty() {
            grid_name = from_sections(config, "gridname", &NAME_SECTIONS)
                .unwrap_or_default()
                .to_owned();
        }
        if grid_name.is_empty() {
            grid_name = "Another bad configured grid".to_owned();
        }
        let grid_nick = from_sections(config, "GridNick", &NAME_SECTIONS)
            .unwrap_or_default()
            .to_owned();

        let home_uri = match home {
            Parsed::Valid(host) => host.uri(),
            Parsed::Empty | Parsed::Invalid => String::new(),
        };
        let gatekeeper_uri = match &gatekeeper_host {
            Some(host) => host.uri(),
            None => String::new(),
        };

        Self {
            grid_name,
            grid_nick,
            home_uri,
            gatekeeper_uri,
            gatekeeper,
            gatekeeper_aliases,
            has_hg_config,
        }
    }

    /// `GridInfo.GateKeeperURL`: the gatekeeper's own `URI` with a trailing
    /// slash, or the empty string where the parse failed (`GridInfo.cs` 539-542
    /// and `URIwEndSlash` 319-322 at Pin10). `GatekeeperServer` builds the
    /// `external_name` a refused link answers from it
    /// (`GatekeeperService.LinkLocalRegion`, `GatekeeperService.cs` 234-240),
    /// so this is the value the gatekeeper hands a remote grid back.
    ///
    /// The pin's empty-url case answers `"/"` there, since its `Flags` are
    /// `Empty` and not `None`; that case throws in the constructor
    /// (`GridInfo.cs` 401-405) and never reaches a reader, and Ferroan's
    /// constructor does not throw, so it answers the empty string instead.
    pub fn gatekeeper_url(&self) -> String {
        match &self.gatekeeper {
            Parsed::Valid(host) => format!("{}/", host.uri()),
            Parsed::Empty | Parsed::Invalid => String::new(),
        }
    }

    /// `GridInfo.IsLocalGrid(string)` (`GridInfo.cs` 603-613 at Pin10), the
    /// question the pin's linker asks of a region URI before it links across:
    ///
    /// * `-1` — the argument is not a host this parse accepts,
    /// * `1` — the argument is empty, which the pin counts as local through its
    ///   `Empty` flag,
    /// * `1` — the argument is this grid's own gatekeeper, or an alias of it,
    /// * `0` — anything else.
    ///
    /// The gatekeeper's own equality is the pin's `OSHHTPHost.Equals`
    /// (`GridInfo.cs` 338-345): the port, then the host text, and the scheme
    /// never enters it — an `https` gatekeeper and an `http` argument on the
    /// same host and port are the same grid here. A gatekeeper the parse
    /// refused answers `0` for every valid argument, because the pin's
    /// `Equals` needs both sides' `ValidHost` flag and the refused one has
    /// none. The pin's second form, which resolves the argument through DNS and
    /// can answer `-2`, is not ported: the resolution it would need is
    /// `RegionUri::resolve_dns`, which lives a crate up in `ferroan-services`,
    /// and the linker's own call reads the one-argument form
    /// (`HypergridLinker.cs` 248).
    pub fn is_local_grid(&self, other: &str) -> i32 {
        let found = match HostUri::parse(other) {
            // `Flags & Empty` is set, so the pin returns 1, not -1.
            Parsed::Empty => return 1,
            Parsed::Invalid => return -1,
            Parsed::Valid(found) => found,
        };
        if let Parsed::Valid(gatekeeper) = &self.gatekeeper
            && gatekeeper.port == found.port
            && gatekeeper.host == found.host
        {
            return 1;
        }
        if self
            .gatekeeper_aliases
            .iter()
            .any(|alias| alias.port == found.port && alias.host == found.host)
        {
            return 1;
        }
        0
    }

    /// [`GridInfo::is_local_grid`] read as a boolean, which is the whole
    /// question the pin's `HypergridLinker.IsLocalGrid(string)` asks before it
    /// refuses a link to its own grid (`HypergridLinker.cs` 248-251 at Pin10):
    /// only `1` is local, so `-1` and `0` both let the link go on.
    pub fn is_local_grid_host(&self, other: &str) -> bool {
        self.is_local_grid(other) == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The harness's own server URI: `SceneHelpers.cs` 151 sets the test
    /// scene's `RegionInfo.ServerURI` to it, and the recording's shipped
    /// sections resolve their two URIs from it.
    const SERVER_URI: &str = "http://127.0.0.1:9000/";

    fn info(ini: &str) -> GridInfo {
        GridInfo::from_config(
            &Config::parse(ini).expect("the test ini parses"),
            SERVER_URI,
        )
    }

    fn info_with(ini: &str, default_uri: &str) -> GridInfo {
        GridInfo::from_config(
            &Config::parse(ini).expect("the test ini parses"),
            default_uri,
        )
    }

    /// The shipped stance the recording's `shipped` and `threat` sections
    /// run: no key anywhere, so the name is the pin's default, the nick is
    /// empty and both URIs are the server URI's normalization.
    #[test]
    fn the_shipped_defaults_are_the_pins() {
        let grid = info("[Startup]\nphysics = Jolt\n");
        assert_eq!(grid.grid_name, "Another bad configured grid");
        assert_eq!(grid.grid_nick, "");
        assert_eq!(grid.home_uri, "http://127.0.0.1:9000");
        assert_eq!(grid.gatekeeper_uri, "http://127.0.0.1:9000");
    }

    /// `GridInfo.cs` 467-468: the later of the three name sections wins, and
    /// `[SimulatorFeatures]` over `[GridInfo]` over `[Const]`.
    #[test]
    fn the_later_name_section_overwrites() {
        let grid = info(
            "[Const]\nGridName = Const Name\n\
             [GridInfo]\nGridName = GridInfo Name\n\
             [SimulatorFeatures]\nGridName = Simulator Name\n",
        );
        assert_eq!(grid.grid_name, "Simulator Name");
        let grid = info("[Const]\nGridName = Const Name\n[GridInfo]\nGridName = GridInfo Name\n");
        assert_eq!(grid.grid_name, "GridInfo Name");
        let grid = info("[Const]\nGridName = Const Name\n");
        assert_eq!(grid.grid_name, "Const Name");
    }

    /// An explicitly empty later value overwrites an earlier one and the
    /// `gridname` fallback then decides, as the pin's loop-then-`IsNullOrEmpty`
    /// order does (`GridInfo.cs` 468-470).
    #[test]
    fn an_empty_later_value_falls_through_to_gridname() {
        let grid = info(
            "[GridInfo]\nGridName = First Name\ngridname = Lowercase Name\n\
             [SimulatorFeatures]\nGridName =\n",
        );
        assert_eq!(grid.grid_name, "Lowercase Name");
    }

    /// `GridInfo.cs` 468-470: `gridname` is read only when `GridName` came
    /// up empty, and the default only when both did.
    #[test]
    fn the_lowercase_key_is_the_fallback() {
        let grid = info("[GridInfo]\ngridname = Lowercase Name\n");
        assert_eq!(grid.grid_name, "Lowercase Name");
        let grid = info("[GridInfo]\nGridName = Given Name\ngridname = Lowercase Name\n");
        assert_eq!(grid.grid_name, "Given Name");
        let grid = info("");
        assert_eq!(grid.grid_name, "Another bad configured grid");
    }

    /// `GridInfo.cs` 469: the nick has no fallback and no default.
    #[test]
    fn the_nick_reads_its_own_key() {
        let grid = info("[SimulatorFeatures]\nGridNick = The Nick\n");
        assert_eq!(grid.grid_nick, "The Nick");
        let grid = info("");
        assert_eq!(grid.grid_nick, "");
    }

    /// The `OSHHTPHost` normalization the two `*NoEndSlash` properties carry:
    /// the whole string lower-cased, one trailing slash cut, the scheme's
    /// default port written when none is (`GridInfo.cs` 186-236).
    #[test]
    fn the_host_normalizes_the_way_oshhtphost_does() {
        let uri = |url: &str| match HostUri::parse(url) {
            Parsed::Valid(host) => host.uri(),
            Parsed::Empty | Parsed::Invalid => String::new(),
        };
        assert_eq!(
            HostUri::parse("HTTPS://LocalHost:8080/"),
            Parsed::Valid(HostUri {
                secure: true,
                host: "localhost".to_owned(),
                port: 8080,
            })
        );
        assert_eq!(uri("HTTPS://LocalHost:8080/"), "https://localhost:8080");
        assert_eq!(uri("127.0.0.1"), "http://127.0.0.1:80");
        assert_eq!(uri("https://127.0.0.1"), "https://127.0.0.1:443");
        assert_eq!(uri("http://127.0.0.1:9000/"), "http://127.0.0.1:9000");
        // A path is not this host's to carry: the port text fails `int.TryParse`.
        assert_eq!(HostUri::parse("http://127.0.0.1:9000/x"), Parsed::Invalid);
        // The four-letter "http" throws in the pin's `url[4]`, caught: invalid.
        assert_eq!(HostUri::parse("http"), Parsed::Invalid);
        assert_eq!(HostUri::parse(""), Parsed::Empty);
        assert_eq!(HostUri::parse("http://:9000"), Parsed::Invalid);
        assert_eq!(HostUri::parse("http://127.0.0.1:99999"), Parsed::Invalid);
        assert_eq!(HostUri::parse("http://127.0.0.1:-1"), Parsed::Invalid);
        assert_eq!(HostUri::parse("http://127.0.0.1:abc"), Parsed::Invalid);
    }

    /// The seam [`HostUri::parse_with_host_gate`] is, and the part of the parse it
    /// does not move. This crate cannot call `ferroan-services`'s port of
    /// `Uri.CheckHostName` — that crate depends on this one — so the test stands
    /// in the two answers the recording gives for the forms [`host_name`]
    /// refuses, `name-osgrid-dot` (`osgrid.org.`) and `iri-e9-domain`
    /// (`é.example`) in `fixtures/grid/host-names.txt`, and requires three things:
    /// the default gate still refuses both, which is the divergence
    /// `docs/found/Q861.md` records; a gate answering what the runtime answers
    /// keeps both, host and port as [`HostUri::parse`] would have cut them; and
    /// the gate replaces the host test and nothing else, the port still being
    /// tested before it and the empty string still answering [`Parsed::Empty`].
    #[test]
    fn the_host_gate_is_the_only_part_a_caller_replaces() {
        for host in ["osgrid.org.", "\u{e9}.example"] {
            let url = format!("http://{host}:8080/");
            assert_eq!(
                HostUri::parse(&url),
                Parsed::Invalid,
                "the narrowing refuses {host}, which is the divergence the foreign \
                 profile-write endpoint hands a gate to replace"
            );
            assert_eq!(
                HostUri::parse_with_host_gate(&url, |_| true),
                Parsed::Valid(HostUri {
                    secure: false,
                    host: host.to_owned(),
                    port: 8080,
                }),
                "a gate answering what the runtime answers keeps {host}"
            );
        }
        // The port is tested before the host, so a gate that answers everything
        // still cannot admit a port the pin refuses.
        assert_eq!(
            HostUri::parse_with_host_gate("http://osgrid.org.:99999/", |_| true),
            Parsed::Invalid
        );
        // And a gate that answers nothing refuses a host the narrowing keeps, so
        // the seam widens and narrows on the caller's answer and not on the parse.
        assert_eq!(
            HostUri::parse_with_host_gate("http://localhost:8080/", |_| false),
            Parsed::Invalid
        );
        assert_eq!(HostUri::parse_with_host_gate("", |_| true), Parsed::Empty);
    }

    /// One `URI` row of `fixtures/grid/host-uri.txt`: the case's label, the
    /// arriving text, what `GridInfo.cs` 202's `ToLowerInvariant` answered for
    /// it, whether the constructor kept it, the `URI` it built and the `IdnHost`
    /// the runtime reads back off that `URI`.
    struct UriRow {
        label: String,
        input: String,
        lower: String,
        valid: bool,
        uri: String,
        idn: String,
    }

    /// Every `URI` row of the recording `new OSHHTPHost(url)` made at Pin10
    /// `7dbaf74dd6` on .NET 10.0.15, written by `cargo xtask grid
    /// host-uri-generate` and re-run against this machine's own runtime by
    /// `cargo xtask grid host-uri-verify`.
    ///
    /// A row is `URI <label> <input> <lower> <Valid|Refused> <uri> <idn>`, the
    /// four text fields being UTF-8 hex or `-` for the empty text, and the
    /// `RUNTIME` and `PIN` lines are read because the answers belong to that
    /// pair and to no other: `verify` is what binds the `PIN` to the
    /// `OpenSim-Tranquillity` row of `docs/REFERENCES.md`, and a runtime that is
    /// not the one named re-runs the recording rather than being compared
    /// against it.
    ///
    /// Every hex field is decoded and then re-encoded to the same upper-case
    /// spelling, so a row the test reads differently from the probe — an odd
    /// digit count, lower-case hex, bytes that are not UTF-8 — fails here rather
    /// than answering a name the recording never carried.
    fn uri_rows() -> Vec<UriRow> {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/grid/host-uri.txt");
        let text = std::fs::read_to_string(&path).expect("the host URI recording");
        let mut runtime = None;
        let mut pin = None;
        let mut declared = None;
        let mut rows = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim_end();
            if line.is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split(' ').filter(|field| !field.is_empty()).collect();
            let at = number + 1;
            match fields[0] {
                "RUNTIME" => runtime = Some(fields[1]),
                "PIN" => pin = Some(fields[1]),
                "ROWS" => declared = fields[1].parse::<usize>().ok(),
                "URI" => rows.push(uri_row(line, &fields)),
                other => panic!("line {at}: the recording carries {other}"),
            }
        }
        assert_eq!(
            runtime,
            Some("10.0.15"),
            "the recording's runtime, the one `fixtures/grid/host-names.txt` names"
        );
        let pin = pin.expect("the recording's PIN line");
        assert_eq!(pin.len(), 40, "the recording's pin: {pin}");
        assert!(
            pin.bytes()
                .all(|byte| byte.is_ascii_digit() || byte.is_ascii_hexdigit()),
            "the recording's pin is not hex: {pin}"
        );
        let declared = declared.expect("the recording's ROWS line");
        assert_eq!(rows.len(), declared, "the recording's URI rows");
        rows
    }

    /// One row, its four hex fields decoded and re-checked.
    fn uri_row(line: &str, fields: &[&str]) -> UriRow {
        assert_eq!(
            fields.len(),
            7,
            "{line}: a row is a label, the input, the lower-casing, a verdict, \
             the URI and the IdnHost, each `-` when empty"
        );
        UriRow {
            label: fields[1].to_owned(),
            input: hex_field(line, fields[1], fields[2]),
            lower: hex_field(line, fields[1], fields[3]),
            valid: match fields[4] {
                "Valid" => true,
                "Refused" => false,
                other => panic!("{line}: the verdict {other}"),
            },
            uri: hex_field(line, fields[1], fields[5]),
            idn: hex_field(line, fields[1], fields[6]),
        }
    }

    /// One hex field: `-` for the empty text, and otherwise the UTF-8 bytes of
    /// a string whose upper-case re-encoding is the field itself.
    fn hex_field(line: &str, label: &str, hex: &str) -> String {
        if hex == "-" {
            return String::new();
        }
        let bytes: Vec<u8> = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                let text = std::str::from_utf8(pair)
                    .unwrap_or_else(|error| panic!("{line}: {label} field {hex}: {error}"));
                u8::from_str_radix(text, 16)
                    .unwrap_or_else(|error| panic!("{line}: {label} field {hex}: {error}"))
            })
            .collect();
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|error| panic!("{line}: {label} is not UTF-8: {error}"));
        let reencoded: String = text
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        assert_eq!(
            reencoded, hex,
            "{line}: {label} re-encodes to another spelling"
        );
        text
    }

    /// [`to_lower_invariant`] against the recording's own `ToLowerInvariant`
    /// column, every row of it: `GridInfo.cs` 202 at Pin10 `7dbaf74dd6`, run on
    /// .NET 10.0.15 by `tools/host-uri-oracle`.
    ///
    /// This is the whole of the casing the FIX asks for and it is read, not
    /// transcribed: the expected values are the pinned runtime's answers on the
    /// forty-six arriving texts, and the test compares the port against each one.
    /// The verdict and `URI` columns are not compared here because they need
    /// `Uri.CheckHostName`, which lives in `ferroan-services` above this crate;
    /// `the_recording_reaches_the_endpoint_unchanged` in
    /// `crates/ferroan-region/src/profile_writes.rs` drives the same rows through
    /// the production gate and compares those two columns.
    #[test]
    fn the_invariant_mapping_is_the_pins() {
        let rows = uri_rows();
        assert!(!rows.is_empty(), "the recording holds no rows");
        for row in &rows {
            assert_eq!(
                to_lower_invariant(&row.input).as_ref(),
                row.lower.as_str(),
                "{}: GridInfo.cs 202's answer for the arriving text",
                row.label
            );
            // The verdict column against the text columns, so a row the recording
            // contradicts itself on fails here rather than being read as a casing
            // answer. `GridInfo.cs` 202 runs before the port is read, so a refusal
            // carries its lower-cased text and only the `URI` and the `IdnHost`
            // are empty; a kept host always carries a `URI`, and its `IdnHost`
            // may be empty where the runtime will not read the URI back as an IDN
            // name (`gap-a7dd`).
            if row.valid {
                assert!(
                    !row.uri.is_empty(),
                    "{}: the recording keeps the text and carries no URI",
                    row.label
                );
            } else {
                assert!(
                    row.uri.is_empty() && row.idn.is_empty(),
                    "{}: the recording refuses the text and carries {}",
                    row.label,
                    row.uri
                );
            }
        }
    }

    /// The review's own text end to end, and the assertion that keeps it from
    /// passing by happening to agree: Rust's `str::to_lowercase` — which is what
    /// [`HostUri::parse_with_host_gate`] used before — answers a different host
    /// on the same input, so the test fails if the port ever stops applying the
    /// pin's mapping and starts applying Rust's again.
    #[test]
    fn the_review_s_destination_is_the_pins_and_not_rusts() {
        let arriving = "https://\u{0392}\u{039F}\u{039B}\u{039F}\u{03A3}-grid.example:8443/";
        // `str::to_lowercase` applies Unicode's final-sigma rule here and answers
        // U+03C2, the sigma being behind a capital omega and in front of a
        // hyphen. The rule does not read that simply in every context — see
        // `the_two_casings_differ_on_these_rows` — so the assertion is on this
        // text and not on a description of the rule.
        let rust = arriving.to_lowercase();
        assert!(
            rust.contains('\u{03c2}'),
            "str::to_lowercase no longer applies the final-sigma rule, so this \
             test no longer witnesses the divergence: {rust:?}"
        );
        // `GridInfo.cs` 202's `ToLowerInvariant` carries no contextual rule and
        // answers U+03C3.
        let pin = "https://\u{03b2}\u{03bf}\u{03bb}\u{03bf}\u{03c3}-grid.example:8443/";
        assert_ne!(to_lower_invariant(arriving), rust, "the two mappings agree");
        assert_eq!(to_lower_invariant(arriving), pin);
        // And the parse that reaches the writes carries the pin's host. The host
        // is the outbound name, so the sigma decides which domain an avatar's
        // notes, pick deletions and preferences are posted to.
        assert_eq!(
            HostUri::parse_with_host_gate(arriving, |_| true),
            Parsed::Valid(HostUri {
                secure: true,
                host: "\u{03b2}\u{03bf}\u{03bb}\u{03bf}\u{03c3}-grid.example".to_owned(),
                port: 8443,
            }),
            "the pin's destination for the review's arriving circuit"
        );
        // The recording's own outbound name for that host, which is the number
        // the review measured and the one the region's answer used to differ
        // from in its last digit.
        let row = uri_rows()
            .into_iter()
            .find(|row| row.label == "reviewer-final-sigma")
            .expect("the review's row in the recording");
        assert_eq!(row.input, arriving);
        assert_eq!(row.lower, pin);
        assert_eq!(
            row.uri,
            "https://\u{03b2}\u{03bf}\u{03bb}\u{03bf}\u{03c3}-grid.example:8443"
        );
        assert_eq!(row.idn, "xn---grid-i9d7d5ab4b.example");
        // The short cut: an ASCII URI in lower case is answered as borrowed, as
        // the runtime's own `TextInfo.ToLower` answers it, and anything it maps
        // is owned.
        assert!(matches!(
            to_lower_invariant("http://localhost:8080/"),
            std::borrow::Cow::Borrowed(_)
        ));
        assert!(matches!(
            to_lower_invariant("HTTP://LocalHost:8080/"),
            std::borrow::Cow::Owned(_)
        ));
    }

    /// The twenty-one code points [`INVARIANT_TABLE_GAPS`] names, each checked in
    /// both directions: the port leaves it as written, because that is what .NET
    /// 10.0.15's invariant table does, and Rust's own table still maps it, so the
    /// list is a measurement of a divergence this toolchain has and not a habit
    /// that outlives it. A Rust upgrade that closes one of these gaps fails the
    /// second assertion, and the fix is to re-run the sweep
    /// `tools/host-uri-oracle/README.md` names and move the list.
    #[test]
    fn the_gaps_are_the_ones_the_sweep_found() {
        assert_eq!(INVARIANT_TABLE_GAPS.len(), 21, "the swept gaps");
        for &gap in INVARIANT_TABLE_GAPS {
            let at = format!("U+{:05X}", gap as u32);
            assert!(
                !gap.is_ascii(),
                "{at} is ASCII and the sweep found no ASCII divergence"
            );
            assert_eq!(
                to_lower_invariant(&gap.to_string()),
                gap.to_string(),
                "{at}: the runtime answers it unchanged"
            );
            assert_ne!(
                gap.to_lowercase().next(),
                Some(gap),
                "{at} no longer diverges on this toolchain: re-run the sweep and \
                 move the list"
            );
        }
    }

    /// The two casings over the whole recording, which is what makes the count
    /// the documents quote a measurement rather than an assertion: Rust's
    /// `str::to_lowercase` and `GridInfo.cs` 202's `ToLowerInvariant` leave a
    /// different host on twenty-three of the forty-six rows, and the set is
    /// exactly the two reviewer rows plus one row per [`INVARIANT_TABLE_GAPS`]
    /// entry.
    ///
    /// The other half is the half that is not obvious, and it is the reason this
    /// test exists. The recording carries nine more rows whose text carries a
    /// sigma, eight of them a capital one in one of its contexts, and none of
    /// them moves — not `sigma-hyphen-alpha`, which is a capital sigma in
    /// front of the same hyphen the reviewer's label has and behind the scheme's
    /// solidus rather than behind a letter. A recount that put the sigma rows in
    /// the differing set was checked against this and the count did not move;
    /// what it did find is that the rule's reach cannot be carried by one
    /// sentence, so the sentence is not written anywhere and these rows are the
    /// witness instead.
    #[test]
    fn the_two_casings_differ_on_these_rows() {
        let rows = uri_rows();
        let mut differing: Vec<&str> = Vec::new();
        for row in &rows {
            if row.input.to_lowercase() != row.lower {
                differing.push(row.label.as_str());
            }
        }
        differing.sort_unstable();

        // The set is named from the two sides that generate it, so a row added to
        // the recording reddens here and the documents quoting twenty-three get
        // re-read rather than going stale.
        let mut expected: Vec<&str> = vec!["reviewer-final-sigma", "reviewer-final-sigma-no-port"];
        for &gap in INVARIANT_TABLE_GAPS {
            let carrier = rows.iter().find(|row| row.input.contains(gap));
            let carrier = carrier.unwrap_or_else(|| {
                panic!(
                    "U+{:05X} is in the swept table and in no row of the recording, so the \
                     table and the fixture have come apart",
                    gap as u32
                )
            });
            expected.push(carrier.label.as_str());
        }
        expected.sort_unstable();
        expected.dedup();
        assert_eq!(
            differing, expected,
            "the rows whose host text the two casings leave differently"
        );
        assert_eq!(
            differing.len(),
            23,
            "the count `crates/ferroan-config/README.md`, `notice/q861-profile-writes.md`, \
             `docs/found/Q861.md` and the `the_recording_reaches_the_endpoint_unchanged` doc \
             in `crates/ferroan-region/src/profile_writes.rs` all quote: re-measure all four"
        );

        // The nine agreeing sigma rows, named rather than left to the subtraction
        // above, because they are the ones a reader expects to differ.
        for label in [
            "sigma-word-final",
            "sigma-alone",
            "sigma-sigma",
            "alpha-sigma",
            "sigma-hyphen-alpha",
            "sigma-dot-alpha",
            "sigma-space-alpha",
            "final-sigma-literal",
            "odysseus",
        ] {
            assert!(
                !differing.contains(&label),
                "{label}: `str::to_lowercase` now differs on a sigma row the recording carries \
                 as an agreement, so the final-sigma rule's reach moved on this toolchain and \
                 the count has to be re-measured before it is quoted again"
            );
        }
    }

    /// The port's own grammar, measured at the pin and committed as
    /// `fixtures/grid-port/measurements.txt` (written by
    /// `tools/grid-port-oracle` on .NET 10.0.15 under en-US): every verdict
    /// this test holds is read from that file and re-driven through the
    /// production parse — the sweep's nineteen characters at each end of
    /// `8080`, and each port case's raw parse and then the whole
    /// `HostUri::parse` against the pin's verdict chain — with the file's
    /// SHA-256 against the digest committed beside it, so neither side moves
    /// without the other failing.
    #[test]
    fn the_port_parse_follows_the_pins_try_parse_grammar() {
        use sha2::{Digest, Sha256};
        use std::path::Path;

        let text = include_str!("../../../fixtures/grid-port/measurements.txt");

        // The digest: the file moved only together with its digest.
        let digest = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/grid-port/measurements.sha256"),
        )
        .expect("the measurement's digest");
        let computed: String = Sha256::digest(text.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            digest,
            format!("{computed}\n"),
            "the measurement moved without its digest"
        );

        // The sections: comment lines describe, and `# section <name>`
        // opens one.
        let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("# section ") {
                sections.push((name, Vec::new()));
            } else if line.starts_with('#') || line.trim().is_empty() {
                continue;
            } else {
                sections
                    .last_mut()
                    .expect("a section header precedes every line")
                    .1
                    .push(line);
            }
        }
        let section = |name: &str| -> Vec<&str> {
            sections
                .iter()
                .find(|(n, _)| *n == name)
                .unwrap_or_else(|| panic!("the measurement holds no {name} section"))
                .1
                .clone()
        };
        fn value<'a>(line: &'a str, key: &str) -> &'a str {
            for word in line.split(' ') {
                if let Some(rest) = word.strip_prefix(key)
                    && let Some(found) = rest.strip_prefix('=')
                {
                    return found;
                }
            }
            panic!("the line holds no {key}=: {line}");
        }
        fn boolean(word: &str) -> bool {
            match word {
                "True" => true,
                "False" => false,
                other => panic!("the measurement's boolean {other}"),
            }
        }
        /// The fixture's `in="..."` field, last on the line so its spaces
        /// are safe: the oracle's escapes (\t, \uXXXX, \\, \") decoded.
        fn input(line: &str) -> String {
            let (_, rest) = line
                .split_once(" in=\"")
                .unwrap_or_else(|| panic!("the port line holds no in= field: {line}"));
            let escaped = rest
                .strip_suffix('"')
                .unwrap_or_else(|| panic!("the in= field is not closed: {line}"));
            let mut decoded = String::new();
            let mut chars = escaped.chars();
            while let Some(c) = chars.next() {
                if c != '\\' {
                    decoded.push(c);
                    continue;
                }
                match chars.next() {
                    Some('t') => decoded.push('\t'),
                    Some('\\') => decoded.push('\\'),
                    Some('"') => decoded.push('"'),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        let cp = u32::from_str_radix(&hex, 16)
                            .unwrap_or_else(|e| panic!("the measurement's \\u field {hex}: {e}"));
                        let c =
                            char::from_u32(cp).unwrap_or_else(|| panic!("the code point {hex}"));
                        decoded.push(c);
                    }
                    other => panic!("the measurement's escape \\{other:?}"),
                }
            }
            decoded
        }

        // The sweep: which characters the parse trims at each end, against
        // the production trim set. Every line is re-driven through
        // `try_parse_port` with the digits beside the character.
        let sweep = section("sweep");
        assert_eq!(sweep.len(), 19, "the sweep section's line count moved");
        for line in sweep {
            let cp = u32::from_str_radix(value(line, "cp"), 16)
                .unwrap_or_else(|e| panic!("the measurement's cp {line}: {e}"));
            let c = char::from_u32(cp).expect("the measurement's code point");
            let lead = boolean(value(line, "lead"));
            let trail = boolean(value(line, "trail"));
            assert_eq!(
                try_parse_port(&format!("{c}8080")).is_some(),
                lead,
                "the leading trim at {line}"
            );
            assert_eq!(
                try_parse_port(&format!("8080{c}")).is_some(),
                trail,
                "the trailing trim at {line}"
            );
        }

        // The port cases: each re-driven twice — the raw parse against the
        // measurement's own `parsed` and `tmp` (skipped where the pin's i32
        // parse refused an overflow the i64 one reads), and the whole
        // `HostUri` parse against the pin's verdict chain, which is what the
        // two URI getters answer.
        let ports = section("port");
        assert_eq!(ports.len(), 39, "the port section's line count moved");
        for line in ports {
            let parsed = boolean(value(line, "parsed"));
            let verdict = boolean(value(line, "verdict"));
            let tmp_word = value(line, "tmp");
            let tmp = if tmp_word == "-" {
                None
            } else {
                Some(
                    tmp_word
                        .parse::<i64>()
                        .unwrap_or_else(|e| panic!("the measurement's tmp {line}: {e}")),
                )
            };
            let port_text = input(line);
            if parsed {
                assert_eq!(
                    try_parse_port(&port_text),
                    Some(tmp.expect("a parsed line carries its value")),
                    "the port parse at {line}"
                );
            }
            let got = try_parse_port(&port_text).is_some_and(|port| (0..=65535).contains(&port));
            assert_eq!(got, verdict, "the pin's verdict at {line}");
            let uri = match HostUri::parse(&format!("http://127.0.0.1:{port_text}/")) {
                Parsed::Valid(host) => host.uri(),
                Parsed::Empty | Parsed::Invalid => String::new(),
            };
            let expected = if verdict {
                format!(
                    "http://127.0.0.1:{}",
                    tmp.expect("a verdict line carries its value")
                )
            } else {
                String::new()
            };
            assert_eq!(uri, expected, "the URI the verdict answers at {line}");
        }
    }

    /// `GridInfo.cs` 434-441: with no `HomeURI` the home is the gatekeeper's
    /// own URI when a gatekeeper was configured — the raw string's
    /// emptiness, not the parse's — else the server URI's.
    #[test]
    fn the_home_falls_back_to_the_gatekeeper_then_the_server_uri() {
        let grid = info("[Const]\nGatekeeperURI = 127.0.0.1:9100\n");
        assert_eq!(grid.gatekeeper_uri, "http://127.0.0.1:9100");
        assert_eq!(grid.home_uri, "http://127.0.0.1:9100");
        // A gatekeeper the parse refuses still counts as configured: the home
        // takes its (empty) URI, not the server URI's — the pin throws here,
        // and Ferroan answers the empty string for both.
        let grid = info("[Const]\nGatekeeperURI = http://:9100\n");
        assert_eq!(grid.gatekeeper_uri, "");
        assert_eq!(grid.home_uri, "");
        // No gatekeeper anywhere: the server URI, normalized.
        let grid = info("");
        assert_eq!(grid.home_uri, "http://127.0.0.1:9000");
        // No server URI either: the constructor's default struct, empty.
        let grid = info_with("", "");
        assert_eq!(grid.home_uri, "");
        assert_eq!(grid.gatekeeper_uri, "");
    }

    /// `GridInfo.cs` 372-386: the gatekeeper's three-config fallback ladder,
    /// each rung only when the one before it is empty.
    #[test]
    fn the_gatekeeper_ladder_is_read_in_order() {
        let grid = info("[GatekeeperService]\nExternalName = 127.0.0.1:9200\n");
        assert_eq!(grid.gatekeeper_uri, "http://127.0.0.1:9200");
        let grid = info(
            "[GatekeeperService]\nExternalName = 127.0.0.1:9200\n\
             [GridService]\nGatekeeper = 127.0.0.1:9300\n",
        );
        assert_eq!(grid.gatekeeper_uri, "http://127.0.0.1:9200");
        let grid = info("[GridService]\nGatekeeper = 127.0.0.1:9300\n");
        assert_eq!(grid.gatekeeper_uri, "http://127.0.0.1:9300");
        // The sections' reading beats the ladder: `GatekeeperURI` set, the
        // two service keys ignored.
        let grid = info(
            "[Const]\nGatekeeperURI = 127.0.0.1:9400\n\
             [GridService]\nGatekeeper = 127.0.0.1:9300\n",
        );
        assert_eq!(grid.gatekeeper_uri, "http://127.0.0.1:9400");
        // The three URI sections in order, the later overwriting.
        let grid = info(
            "[Startup]\nGatekeeperURI = 127.0.0.1:9500\n[Hypergrid]\nGatekeeperURI = 127.0.0.1:9600\n",
        );
        assert_eq!(grid.gatekeeper_uri, "http://127.0.0.1:9600");
    }

    /// An empty `GatekeeperURI` in a later section overwrites an earlier one
    /// and the ladder continues at `ExternalName`, as the pin's
    /// `GetConfigVarFromSections`-then-`IsNullOrEmpty` order does.
    #[test]
    fn an_empty_gatekeeper_continues_the_ladder() {
        let grid = info(
            "[Startup]\nGatekeeperURI = 127.0.0.1:9500\n\
             [Hypergrid]\nGatekeeperURI =\n\
             [GatekeeperService]\nExternalName = 127.0.0.1:9200\n",
        );
        assert_eq!(grid.gatekeeper_uri, "http://127.0.0.1:9200");
    }

    /// `m_hasHGconfig` (`GridInfo.cs` 396-400): set only where the ladder read
    /// a configured gatekeeper, so the fall-through to the region's own server
    /// URI leaves it false. Every rung of the ladder sets it.
    #[test]
    fn the_hg_config_flag_marks_the_configured_branch_only() {
        assert!(!info("").has_hg_config);
        assert!(!info_with("", "").has_hg_config);
        assert!(info("[Const]\nGatekeeperURI = 127.0.0.1:9100\n").has_hg_config);
        assert!(info("[GatekeeperService]\nExternalName = 127.0.0.1:9200\n").has_hg_config);
        assert!(info("[GridService]\nGatekeeper = 127.0.0.1:9300\n").has_hg_config);
        // A gatekeeper the parse refuses is still configured: the flag is set
        // and the pin throws on the unresolved host, Ferroan keeps going.
        let grid = info("[Const]\nGatekeeperURI = http://:9100\n");
        assert!(grid.has_hg_config);
        assert_eq!(grid.gatekeeper_uri, "");
    }

    /// `GateKeeperURL` (`GridInfo.cs` 539-542 over `URIwEndSlash` 319-322): the
    /// gatekeeper's own URI with one trailing slash, the empty string where the
    /// parse failed. This is the `external_name` the pin's `LinkLocalRegion`
    /// builds a refused link's answer from (`GatekeeperService.cs` 234-240).
    #[test]
    fn the_gatekeeper_url_carries_one_trailing_slash() {
        let grid = info("[Const]\nGatekeeperURI = 127.0.0.1:9100\n");
        assert_eq!(grid.gatekeeper_url(), "http://127.0.0.1:9100/");
        let grid = info("[Const]\nGatekeeperURI = https://hg.example.org\n");
        assert_eq!(grid.gatekeeper_url(), "https://hg.example.org:443/");
        let grid = info("[Const]\nGatekeeperURI = http://:9100\n");
        assert_eq!(grid.gatekeeper_url(), "");
        // No gatekeeper anywhere: the region's own server URI, as the
        // constructor leaves it. The pin throws here and never reads this.
        let grid = info("");
        assert_eq!(grid.gatekeeper_url(), "http://127.0.0.1:9000/");
    }

    /// `IsLocalGrid(string)` (`GridInfo.cs` 603-613): the four answers, with
    /// the empty string counting as local through the pin's `Empty` flag and
    /// an unparseable argument answering `-1`.
    #[test]
    fn the_local_grid_decision_answers_the_pins_four() {
        let grid = info("[Const]\nGatekeeperURI = 127.0.0.1:9100\n");
        assert_eq!(grid.is_local_grid("127.0.0.1:9100"), 1);
        // The scheme is not part of `OSHHTPHost.Equals` (338-345).
        assert_eq!(grid.is_local_grid("https://127.0.0.1:9100"), 1);
        assert_eq!(grid.is_local_grid("127.0.0.1:9101"), 0);
        assert_eq!(grid.is_local_grid("hg.example.org:9100"), 0);
        // `Flags & Empty` is set, so the pin returns 1 and not -1.
        assert_eq!(grid.is_local_grid(""), 1);
        assert_eq!(grid.is_local_grid("not a host"), -1);
        assert_eq!(grid.is_local_grid("http://:9100"), -1);
        // The linker's whole question is the boolean reading of it.
        assert!(grid.is_local_grid_host("127.0.0.1:9100"));
        assert!(!grid.is_local_grid_host("hg.example.org:9100"));
        assert!(!grid.is_local_grid_host("not a host"));
    }

    /// `GatekeeperURIAlias` (`GridInfo.cs` 409-423): comma-separated, each
    /// piece trimmed and parsed without DNS, only the valid hosts kept, and
    /// membership is what the local-grid decision reads.
    #[test]
    fn an_alias_makes_its_host_local_and_the_invalid_pieces_do_not() {
        // The second piece carries white space either side, which the pin's
        // `alias[i].Trim()` removes and the parse then accepts; the whole-value
        // trim the ini parser already did cannot reach it, since the spaces sit
        // inside the value.
        let grid = info(
            "[Const]\nGatekeeperURI = 127.0.0.1:9100\n\
             GatekeeperURIAlias = first.example, hg.example.org:9200 , http://:9100, not a host\n",
        );
        assert!(grid.is_local_grid_host("first.example"));
        assert!(grid.is_local_grid_host("hg.example.org:9200"));
        assert!(grid.is_local_grid_host("HG.EXAMPLE.ORG:9200"));
        assert!(!grid.is_local_grid_host("hg.example.org:9201"));
        // The gatekeeper itself is local for its own reason, not the alias's.
        assert!(grid.is_local_grid_host("127.0.0.1:9100"));
        // The invalid pieces are skipped and name no host.
        assert!(!grid.is_local_grid_host("http://:9100"));
        assert!(!grid.is_local_grid_host(" not a host"));
        // The alias reads its own port: none written, the scheme's default.
        let grid = info("[Const]\nGatekeeperURIAlias = https://hg.example.org\n");
        assert!(grid.is_local_grid_host("hg.example.org:443"));
        assert!(!grid.is_local_grid_host("hg.example.org:80"));
        // A whitespace-only or absent value keeps nothing.
        let grid = info("[Const]\nGatekeeperURIAlias =   \n");
        assert_eq!(grid.is_local_grid("hg.example.org:9200"), 0);
        // The later of the three sections wins, as for every other read.
        let grid = info(
            "[Startup]\nGatekeeperURIAlias = first.example\n\
             [Hypergrid]\nGatekeeperURIAlias = second.example\n",
        );
        assert!(grid.is_local_grid_host("second.example"));
        assert!(!grid.is_local_grid_host("first.example"));
    }

    /// The count `ferroan_diag::metrics()` holds for drops under
    /// `grid.gatekeeper-aliases`, and 0 before the first. The same delta
    /// reading `parse.rs`'s `ini_bytes_refusals` takes: the report carries no
    /// per-call value, so the count is the only handle a test has.
    fn alias_drops() -> u64 {
        let needle = "ferroan_limit_hits_total{limit=\"grid.gatekeeper-aliases\",action=\"drop\"} ";
        for line in ferroan_diag::metrics().lines() {
            if let Some(count) = line.strip_prefix(needle) {
                return count.trim().parse().expect("the counter is an integer");
            }
        }
        0
    }

    /// The alias cap: 64 hosts kept, the rest dropped and reported under their
    /// own id, with the reported count the number of valid hosts the pin would
    /// have held and not the number of pieces read.
    #[test]
    fn the_alias_cap_keeps_the_first_64_and_reports_the_rest() {
        let aliases: String = (0..70)
            .map(|index| format!("alias{index}.example"))
            .collect::<Vec<_>>()
            .join(",");
        let before = alias_drops();
        let grid = info(&format!("[Const]\nGatekeeperURIAlias = {aliases}\n"));
        assert!(grid.is_local_grid_host("alias63.example"));
        assert!(!grid.is_local_grid_host("alias64.example"));
        assert_eq!(alias_drops() - before, 1);
        // The invalid pieces do not count toward the drop: 64 valid hosts and
        // six unparseable ones report nothing.
        let mut padded = String::new();
        for index in 0..64 {
            padded.push_str(&format!("alias{index}.example,"));
        }
        padded.push_str("http://:1, not a host, http://:2, not a host, http://:3");
        let before = alias_drops();
        let grid = info(&format!("[Const]\nGatekeeperURIAlias = {padded}\n"));
        assert!(grid.is_local_grid_host("alias63.example"));
        assert_eq!(alias_drops(), before);
    }
}
