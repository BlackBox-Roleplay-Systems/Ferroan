// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The engine's anti-abuse switches the format-string, chat, HTTP and linked
//! message rows read: `[InWorldz.Phlox] FormatStringThrottle` (`iwFormatString`'s
//! 100 ms), `[InWorldz.Phlox] ChatThrottle` (the 15 ms the over-limit shout's
//! `ChatSleep` takes), `[InWorldz.Phlox] HttpInFlightThrottle` (the
//! `HttpInFlightThrottle` back-pressure `llHTTPRequest` runs under — the
//! per-object and per-region in-flight caps and the throttle's 80 ms, Q372),
//! and `[InWorldz.Phlox] LinkMessageThrottle` (the 50 ms a linked message
//! leaves when a receiver's event queue is 20% or more full, P4.23/Q275).
//!
//! The pin reads all four in `PhloxEngine.Initialise`
//! (`PhloxEngine.cs` 304, 307, 310 and 311), default `true` where each
//! property is declared (185, 191, 204 and 210), through Nini's `GetBoolean`, which
//! raises on a value that is neither `true` nor `false` — the same raise the
//! OSSL gate's booleans make (`OsslGate.cs` 94-95), and the same refusal
//! shape [`crate::ossl_gate::OsslConfigError::Boolean`] answers. A region
//! whose section holds a bad boolean does not start, as the pin's
//! `Initialise` throws out of the module and the region does not start
//! (`RegionModulesControllerPlugin.cs` 401, no catch).
//!
//! Without the `[InWorldz.Phlox]` section the pin's `Initialise` returns
//! before any of the four reads (`PhloxEngine.cs` 252-256), so all four
//! properties keep their `true` initializers; this reads them the same way.
//! `ChatThrottle`
//! is read here because the format row's over-limit path takes its 15 ms
//! under it, and P4.23 (Q275) gives the chat calls theirs from the same
//! reading: the frame's chat handlers carry the switch on the `Scene` they
//! read it from, the native body of `llSay` — the one chat call the binding
//! serves rather than the scene, and the one whose 15 ms the pin's `say`
//! section records — carries it in the shim's own `t_chat_throttle`, and
//! `ScriptThread::set_engine_throttles` puts both there from this struct.

use std::fmt;

use ferroan_config::Config;

use crate::ossl_gate::dotnet_bool;

/// The switches, read once where the pin reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineThrottles {
    /// `[InWorldz.Phlox] FormatStringThrottle`, default `true`
    /// (`PhloxEngine.cs` 203-204, 310): `iwFormatString`'s 100 ms when the
    /// clock moves during a replacement.
    pub format_string_throttle: bool,
    /// `[InWorldz.Phlox] ChatThrottle`, default `true`
    /// (`PhloxEngine.cs` 185, 304): the 15 ms `ChatSleep` leaves after a chat
    /// call speaks (`LSLSystemAPI.cs` 257-261 at Pin10) and the one
    /// `ScriptShoutError` leaves after its shout (269-272). P4.23 (Q275)
    /// carries both on the scene chat calls' answers.
    pub chat_throttle: bool,
    /// `[InWorldz.Phlox] HttpInFlightThrottle`, default `true`
    /// (`PhloxEngine.cs` 207-210, 311): `llHTTPRequest`'s back-pressure —
    /// the per-object (10) and per-region (200) in-flight caps and the 80 ms
    /// refusal sleep. `false` removes both caps and the sleep, and the
    /// throttle's per-second buckets keep running.
    pub http_in_flight_throttle: bool,
    /// `[InWorldz.Phlox] LinkMessageThrottle`, default `true`
    /// (`PhloxEngine.cs` 190-191, 307): the 50 ms a linked message leaves when
    /// a receiver's event queue is 20% or more full
    /// (`LinkMessageBackPressure`, `LSLSystemAPI.cs` 305-323). `false` removes
    /// the sleep and leaves the posts.
    pub link_message_throttle: bool,
}

impl EngineThrottles {
    /// The pin's defaults: all switches on.
    #[must_use]
    pub const fn defaults() -> Self {
        Self {
            format_string_throttle: true,
            chat_throttle: true,
            http_in_flight_throttle: true,
            link_message_throttle: true,
        }
    }

    /// Read the keys from the region's resolved configuration, with
    /// Nini's `GetBoolean` semantics.
    ///
    /// # Errors
    ///
    /// [`EngineThrottleError::Boolean`] when a key holds a value that is
    /// neither `true` nor `false`, case-insensitive, after the trim — the
    /// pin's `Initialise` throws there and the region does not start.
    pub fn from_config(config: &Config) -> Result<Self, EngineThrottleError> {
        let has_section = config.section_names().any(|name| name == "InWorldz.Phlox");
        if !has_section {
            return Ok(Self::defaults());
        }
        let keys: Vec<(String, String)> = config
            .keys("InWorldz.Phlox")
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        Ok(Self {
            format_string_throttle: boolean(&keys, "FormatStringThrottle")?,
            chat_throttle: boolean(&keys, "ChatThrottle")?,
            http_in_flight_throttle: boolean(&keys, "HttpInFlightThrottle")?,
            link_message_throttle: boolean(&keys, "LinkMessageThrottle")?,
        })
    }
}

fn boolean(keys: &[(String, String)], key: &'static str) -> Result<bool, EngineThrottleError> {
    match keys.iter().find(|(name, _)| name == key) {
        None => Ok(true),
        Some((_, value)) => dotnet_bool(value).ok_or_else(|| EngineThrottleError::Boolean {
            section: "InWorldz.Phlox".to_owned(),
            key,
            value: value.clone(),
        }),
    }
}

/// The reader's structured error, shaped as the OSSL gate's boolean error is
/// (`OsslGate.cs` 94-95 raises the same Nini exception for the same reason).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineThrottleError {
    /// The key holds neither `true` nor `false`, case-insensitive.
    Boolean {
        /// The section the pin reads: `InWorldz.Phlox`.
        section: String,
        /// `FormatStringThrottle`, `ChatThrottle`,
        /// `HttpInFlightThrottle` or `LinkMessageThrottle`.
        key: &'static str,
        /// The stored value.
        value: String,
    },
}

impl fmt::Display for EngineThrottleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boolean {
                section,
                key,
                value,
            } => {
                write!(
                    f,
                    "[{section}] {key}: expected true or false, got {value:?}"
                )
            }
        }
    }
}

impl std::error::Error for EngineThrottleError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_hold_without_the_section() {
        let config = Config::parse("[Startup]\nSomething = 1\n").expect("parses");
        assert_eq!(
            EngineThrottles::from_config(&config).expect("reads"),
            EngineThrottles::defaults()
        );
    }

    /// The four literals, not the reader against itself.
    ///
    /// `the_defaults_hold_without_the_section` above compares
    /// [`EngineThrottles::from_config`] with [`EngineThrottles::defaults`] and
    /// stays green when both move together, which is the one change Q275's
    /// review required a test to refuse: the pin's four properties are
    /// initialised `true` (`PhloxEngine.cs` 185, 191, 204 and 210) and
    /// `Initialise` reads all four (304, 307, 310 and 311), so a region whose
    /// ini carries no `[InWorldz.Phlox]` section runs with every throttle on.
    /// `chat_throttle` carries the 15 ms a throttled `llSay` leaves under
    /// (`LSLSystemAPI.cs` 257-261) and the four scene-answered chat calls'
    /// pauses, and a region that silently stopped throttling chat is a
    /// difference from the pin no recording replay would see: the replays run
    /// with the switch off, in the test config's one shared place.
    #[test]
    fn every_throttle_defaults_to_on() {
        let defaults = EngineThrottles::defaults();
        assert!(
            defaults.format_string_throttle,
            "FormatStringThrottle defaults to on (`PhloxEngine.cs` 204, 310)"
        );
        assert!(
            defaults.chat_throttle,
            "ChatThrottle defaults to on (`PhloxEngine.cs` 185, 304)"
        );
        assert!(
            defaults.http_in_flight_throttle,
            "HttpInFlightThrottle defaults to on (`PhloxEngine.cs` 210, 311)"
        );
        assert!(
            defaults.link_message_throttle,
            "LinkMessageThrottle defaults to on (`PhloxEngine.cs` 191, 307)"
        );

        // The same four read out of a config: the section absent, and the
        // section present with none of the four keys. Nini's `GetBoolean` on a
        // missing key is the property's own initializer.
        for ini in [
            "[Startup]\nphysics = Jolt\n",
            "[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nEnabled = true\n",
        ] {
            let config = Config::parse(ini).expect("parses");
            let read = EngineThrottles::from_config(&config).expect("reads");
            assert_eq!(read, defaults, "read from {ini:?}");
        }
    }

    #[test]
    fn the_section_reads_the_keys() {
        let config = Config::parse(
            "[InWorldz.Phlox]\nEnabled = true\nFormatStringThrottle = false\nChatThrottle = FALSE\n\
            HttpInFlightThrottle = false\nLinkMessageThrottle = false\n",
        )
        .expect("parses");
        let throttles = EngineThrottles::from_config(&config).expect("reads");
        assert!(!throttles.format_string_throttle);
        // The upper-case `FALSE` reads as false: Nini's `GetBoolean` is
        // case-insensitive after the trim, and so is the read.
        assert!(!throttles.chat_throttle);
        assert!(!throttles.http_in_flight_throttle);
        assert!(!throttles.link_message_throttle);
        let config = Config::parse("[InWorldz.Phlox]\nChatThrottle = true\n").expect("parses");
        let throttles = EngineThrottles::from_config(&config).expect("reads");
        assert!(throttles.format_string_throttle);
        assert!(throttles.chat_throttle);
        // The absent keys keep the pin's default: on (`PhloxEngine.cs` 307,
        // 311).
        assert!(throttles.http_in_flight_throttle);
        assert!(throttles.link_message_throttle);
    }

    #[test]
    fn a_bad_boolean_is_an_error() {
        for key in [
            "FormatStringThrottle",
            "ChatThrottle",
            "HttpInFlightThrottle",
            "LinkMessageThrottle",
        ] {
            let config =
                Config::parse(&format!("[InWorldz.Phlox]\n{key} = yes\n")).expect("parses");
            match EngineThrottles::from_config(&config) {
                Err(EngineThrottleError::Boolean {
                    section,
                    key: k,
                    value,
                }) => {
                    assert_eq!(section, "InWorldz.Phlox");
                    assert_eq!(k, key);
                    assert_eq!(value, "yes");
                }
                other => panic!("{key} answered {other:?}"),
            }
        }
    }
}
