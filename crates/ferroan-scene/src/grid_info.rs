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
//     GatekeeperURI, HomeURI, GridName and GridNick resolution, and the
//     OSHHTPHost normalization behind HomeURLNoEndSlash and
//     GateKeeperURLNoEndSlash)
//   Source/OpenSim.Framework/Util.cs (GetConfigVarFromSections)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The gatekeeper and the home are not resolved through DNS: C# refuses to
// start the region when it cannot resolve the configured host (GridInfo.cs
// 401-405 and 446-450), and Ferroan answers the parsed URI or the empty
// string instead, the divergence `crates/ferroan-region/src/names.rs`
// records for the same constructor's gatekeeper read. The scheme-aware
// `HostUri` parse here is the URI-formatting twin of that file's
// comparison-only `HttpHost`: the same `OSHHTPHost` rules, keeping the scheme
// so `URI` formats the way the pin's does.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's grid identity (Q544, P4.G22.1): the four values the six
//! `osGet*` grid getters read off the pin's `Scene.SceneGridInfo`, resolved
//! from the region config the way `GridInfo`'s constructor resolves them.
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
//! What the constructor resolves beyond these four — the aliases, the search
//! and destination-guide and economy URLs, the stun servers, `HasHGConfig` —
//! belongs to the rows that read them (the economy URL is Q709's
//! `RegionConfig.grid_economy_url`) and is not ported here.

use ferroan_config::Config;

/// The four grid answers `osGetGridName`, `osGetGridNick`,
/// `osGetGridHomeURI` and `osGetGridGatekeeperURI` read (`GridInfo.cs`
/// 467-475, 539-547 and 570-577 at Pin10). The two URIs are the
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
}

/// The three sections `GridInfo`'s constructor reads the two URIs from
/// (`GridInfo.cs` 370).
const URI_SECTIONS: [&str; 3] = ["Const", "Startup", "Hypergrid"];

/// The three sections the constructor reads the grid name and nick from
/// (`GridInfo.cs` 467).
const NAME_SECTIONS: [&str; 3] = ["Const", "GridInfo", "SimulatorFeatures"];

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
struct HostUri {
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
#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    Empty,
    Invalid,
    Valid(HostUri),
}

impl HostUri {
    /// The `OSHHTPHost` constructor without the DNS resolution, following
    /// `names.rs`'s `HttpHost::parse` rule for rule and keeping the scheme.
    fn parse(url: &str) -> Parsed {
        if url.is_empty() {
            return Parsed::Empty;
        }
        let url = url.to_lowercase();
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
        if !host_name(host) {
            return Parsed::Invalid;
        }
        Parsed::Valid(HostUri {
            secure,
            host: host.to_owned(),
            port,
        })
    }

    /// `URI`: the scheme, the host and the port, always with the port.
    fn uri(&self) -> String {
        format!(
            "{}://{}:{}",
            if self.secure { "https" } else { "http" },
            self.host,
            self.port
        )
    }
}

/// The ASCII white space the pin's port parse trims, measured on the
/// recording runtime (.NET 10.0.15, en-US — the probe `docs/found/Q544.md`
/// names): `NumberStyles.Integer`'s white space is this ASCII set, and not
/// the wider one `Char.IsWhiteSpace` answers — NBSP, U+0085 and the
/// Unicode spaces are white space to it and the parse still refuses them.
fn port_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r' | ' ')
}

/// The pin's `int.TryParse(sport, out tmp)` at `GridInfo.cs` 232, measured
/// on the recording runtime: leading ASCII white space, the optional sign
/// and the digits, then trailing ASCII white space and NULs — in that
/// order and nothing else. The NULs ride only behind the white space: the
/// probe's `"8080 \0"` answers and its `"8080\0 "` does not, so the two
/// trims cannot be one. A leading NUL is not white space and refuses, and
/// an i64 overflow refuses as the pin's i32 one does; the caller's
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
        let gatekeeper = [
            from_sections(config, "GatekeeperURI", &URI_SECTIONS),
            config.get("GatekeeperService", "ExternalName"),
            config.get("GridService", "Gatekeeper"),
        ]
        .into_iter()
        .flatten()
        .find(|text| !text.is_empty())
        .unwrap_or(default_uri);
        let gatekeeper_host = match HostUri::parse(gatekeeper) {
            Parsed::Valid(host) => Some(host),
            Parsed::Empty | Parsed::Invalid => None,
        };

        // `GridInfo.cs` 434-449: `HomeURI` from the three sections; empty,
        // the gatekeeper's own URI when a gatekeeper was configured — the
        // raw string's emptiness, not the parse's — else the region's server
        // URI; empty and no server URI, the constructor's default struct,
        // whose `URI` is the empty string.
        let home =
            match from_sections(config, "HomeURI", &URI_SECTIONS).filter(|text| !text.is_empty()) {
                Some(home) => HostUri::parse(home),
                None if !gatekeeper.is_empty() => match &gatekeeper_host {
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

        Self {
            grid_name,
            grid_nick,
            home_uri: match home {
                Parsed::Valid(host) => host.uri(),
                Parsed::Empty | Parsed::Invalid => String::new(),
            },
            gatekeeper_uri: match gatekeeper_host {
                Some(host) => host.uri(),
                None => String::new(),
            },
        }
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

    /// The port's own grammar, measured at the pin: `int.TryParse` under
    /// en-US on .NET 10.0.15 answers leading and trailing ASCII white
    /// space around the digits, refuses the Unicode spaces
    /// `Char.IsWhiteSpace` also names, and takes NULs only behind the
    /// white space, never before it (the probe `docs/found/Q544.md` names,
    /// every case below one of its measured inputs).
    #[test]
    fn the_port_parse_follows_the_pins_try_parse_grammar() {
        let uri = |url: &str| match HostUri::parse(url) {
            Parsed::Valid(host) => host.uri(),
            Parsed::Empty | Parsed::Invalid => String::new(),
        };
        // The white space a config value can carry around the port: the pin
        // trims it, so the same host and port answer.
        assert_eq!(uri("http://127.0.0.1: 9000/"), "http://127.0.0.1:9000");
        assert_eq!(uri("http://127.0.0.1:9000 /"), "http://127.0.0.1:9000");
        assert_eq!(uri("http://127.0.0.1:\t9000/"), "http://127.0.0.1:9000");
        assert_eq!(uri("http://127.0.0.1: +9000/"), "http://127.0.0.1:9000");
        // The spaces `Char.IsWhiteSpace` names and the parse still refuses.
        assert_eq!(uri("http://127.0.0.1:\u{a0}9000/"), "");
        assert_eq!(uri("http://127.0.0.1:9000\u{2000}/"), "");
        // The NULs: behind the white space they answer, before it they do not.
        assert_eq!(uri("http://127.0.0.1:9000\u{0}/"), "http://127.0.0.1:9000");
        assert_eq!(uri("http://127.0.0.1:9000 \u{0}/"), "http://127.0.0.1:9000");
        assert_eq!(uri("http://127.0.0.1:9000\u{0} /"), "");
        // All-white-space port text is not a number, as the pin's fails.
        assert_eq!(uri("http://127.0.0.1:   /"), "");
        // The sign: `AllowLeadingSign` takes it before the digits, and the
        // pin's own range check refuses the negative.
        assert_eq!(uri("http://127.0.0.1:-9000/"), "");
        assert_eq!(uri("http://127.0.0.1:- 9000/"), "");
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
}
