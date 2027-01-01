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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/Framework/Monitoring/MonitorModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Framework.Console/CommandConsole.cs
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's console legs of a server-initiated teleport (Q482c).
//!
//! [`TerrainFrame::server_teleport`] is the one narrow internal call the
//! script side will use later; Q482b's LSL bindings name the scene-call arm
//! of the same rule. This module is the region's operational surface over
//! that call: `teleport home`, `teleport within` and `teleport region`, the
//! three forms the pin's LSL bodies reach through `World` —
//! `llTeleportAgentHome` (`LSLSystemAPI.cs` 4452-4473 at Pin10
//! `7dbaf74dd6`), the empty-landmark leg of `llTeleportAgent` (4599-4635) and
//! `llTeleportAgentGlobalCoords` (4638-4652). The live harness drives these
//! over the remote console for the Ferroan side of the `script-teleport`
//! scenario; the C# side of that run is triggered by the capture patch's
//! probe module instead, because the pin has no teleport console command.
//! This is a Ferroan surface the way `diag dump` is, registered the way
//! `monitor report` is (`status.rs`, after `MonitorModule.cs` 91-94).
//!
//! The bodies' `SendTeleportStart(DisableCancel)` pre-start is not part of
//! this surface: it belongs to the LSL binding Q482b writes, and the frame's
//! answer carries the delivery the region's own machinery performs. The
//! console waits for the frame's rule — the same `Pending` answer the region
//! wiring awaits — so the operator (or the bot) reads the refusal the pin's
//! rule would produce: `NoPresence` is `GetScenePresence`'s null leg
//! (`Scene.cs` 5391-5393), `NotDelivered` the circuit seat's bounded queue.
//!
//! Arguments are external input: every word is parsed with a structured
//! answer, never a panic, and the position and look must be finite. The
//! handle takes decimal or `0x`-hex; `0x0003e8000003e800` is tile (1000,1000),
//! the pack `Util.RegionGridLocToHandle` writes.

use std::sync::Arc;

use ferroan_scene::{ServerTeleport, ServerTeleportRefusal, TerrainFrame};
use uuid::Uuid;

/// The help tree entry the console serves with the session, in the shape the
/// pin's `CommandConsole` writes (`CommandConsole.cs` 545-589): one command
/// under its word, `Module` General, `Shared` false, the description empty.
pub const TELEPORT_HELP: &str = r#"<Level Name="teleport"><Command><Module>General</Module><Shared>False</Shared><HelpText>teleport</HelpText><LongHelp>Queues a server-initiated teleport for one agent. The forms are: teleport home AGENT; teleport within AGENT X Y Z [LOOKX LOOKY LOOKZ]; teleport region AGENT HANDLE X Y Z [LOOKX LOOKY LOOKZ].</LongHelp><Description></Description></Command></Level>"#;

/// The one usage line every parse failure carries.
const USAGE: &str = "the forms are: teleport home AGENT; teleport within AGENT X Y Z [LOOKX LOOKY LOOKZ]; teleport region AGENT HANDLE X Y Z [LOOKX LOOKY LOOKZ]";

/// The default look, the one the pin's bodies carry when the caller passes
/// none worth normalizing: `TeleportAgentWithinRegion` zeroes `lookAt.Z` and
/// replaces a horizontal vector under 0.01 with (1, 0) (`EntityTransferModule.cs`
/// 753-759 at Pin10), so (1, 0, 0) is what both sides send unchanged.
const DEFAULT_LOOK: [f32; 3] = [1.0, 0.0, 0.0];

/// Registers `teleport` on the remote console, the way `main.rs` registers
/// `monitor report`: unconditionally, with the frame the scene loaded or
/// `None` when it loaded none — a region without a scene answers that the
/// request has nowhere to go.
pub fn register_teleport_commands(
    log_guard: &ferroan_log::Guard,
    frame: Option<&Arc<TerrainFrame>>,
) {
    let frame = frame.cloned();
    log_guard.register_console_command(&["teleport"], TELEPORT_HELP, move |args| {
        teleport_command(frame.as_deref(), args)
    });
}

/// One console call: the arguments in, the answer line out. The frame's rule
/// runs on the frame thread and the answer comes back over the same
/// `Pending` the region wiring awaits; `blocking_wait` is safe here because
/// the console dispatches registered commands through `spawn_blocking`, a
/// thread that is not a runtime worker (`console.rs` in ferroan-log).
fn teleport_command(frame: Option<&TerrainFrame>, args: &[&str]) -> String {
    let parsed = match parse(args) {
        Ok(parsed) => parsed,
        Err(text) => return text,
    };
    let Some(frame) = frame else {
        return format!("teleport: {} refused: the region has no scene", parsed.leg);
    };
    match frame.server_teleport(parsed.agent, parsed.spec) {
        Ok(pending) => match pending.blocking_wait() {
            Ok(Ok(())) => format!("teleport: {} queued for {}", parsed.leg, parsed.agent),
            Ok(Err(refusal)) => format!(
                "teleport: {} refused for {}: {}",
                parsed.leg,
                parsed.agent,
                refusal_reason(refusal)
            ),
            Err(error) => format!(
                "teleport: {} was not answered for {}: {error}",
                parsed.leg, parsed.agent
            ),
        },
        Err(error) => format!(
            "teleport: {} was not answered for {}: {error}",
            parsed.leg, parsed.agent
        ),
    }
}

/// The refusal's sentence, the three answers the frame's rule gives.
fn refusal_reason(refusal: ServerTeleportRefusal) -> &'static str {
    match refusal {
        ServerTeleportRefusal::NoPresence => "no presence for the agent",
        ServerTeleportRefusal::NoSender => "the region installed no teleport sender",
        ServerTeleportRefusal::NotDelivered => "the agent's circuit seat did not take it",
    }
}

/// One parsed call: the leg's word for the answer, the agent, and the spec
/// the frame takes.
#[derive(Debug)]
struct Parsed {
    leg: &'static str,
    agent: Uuid,
    spec: ServerTeleport,
}

/// The arguments after the command word. The agent is every form's second
/// word; the legs differ only in what follows it.
fn parse(args: &[&str]) -> Result<Parsed, String> {
    let Some((&leg, rest)) = args.split_first() else {
        return Err(format!("teleport: {USAGE}"));
    };
    let Some(agent_word) = rest.first().copied() else {
        return Err(format!("teleport: {leg} takes an agent; {USAGE}"));
    };
    let agent = Uuid::parse_str(agent_word)
        .map_err(|_| format!("teleport: the agent is not a uuid: {agent_word}"))?;
    let (leg, spec) = match leg {
        "home" => {
            if rest.len() != 1 {
                return Err(format!("teleport: home takes the agent alone; {USAGE}"));
            }
            ("home", ServerTeleport::Home)
        }
        "within" => {
            let (position, look_at) = numbers(&rest[1..], leg)?;
            (
                "within",
                ServerTeleport::WithinRegion {
                    position,
                    look_at,
                    // The pin's bodies pass `ViaLocation` on this leg
                    // (`LSLSystemAPI.cs` 4604-4610 at Pin10); the circuit
                    // folds `Godlike` and `IsFlying` downstream, as the pin
                    // adds them.
                    flags: ferroan_client::VIA_LOCATION,
                },
            )
        }
        "region" => {
            let Some(handle_word) = rest.get(1).copied() else {
                return Err(format!("teleport: region takes a handle; {USAGE}"));
            };
            let handle = parse_handle(handle_word)?;
            let (position, look_at) = numbers(&rest[2..], leg)?;
            (
                "region",
                ServerTeleport::Region {
                    handle,
                    position,
                    look_at,
                    flags: ferroan_client::VIA_LOCATION,
                },
            )
        }
        _ => return Err(format!("teleport: {leg} is not a leg; {USAGE}")),
    };
    Ok(Parsed { leg, agent, spec })
}

/// Three numbers, then optionally three more: the position and the look.
/// The look defaults to [`DEFAULT_LOOK`]. Every word parses as an `f32` and
/// every component must be finite — a NaN position would leave the packets
/// the circuit encodes.
fn numbers(words: &[&str], leg: &str) -> Result<([f32; 3], [f32; 3]), String> {
    let (position_words, look_words): (&[&str], &[&str]) = match words.len() {
        3 => (&words[..3], &[]),
        6 => (&words[..3], &words[3..]),
        _ => {
            return Err(format!(
                "teleport: {leg} takes X Y Z and an optional look; {USAGE}"
            ));
        }
    };
    let position = [
        num(position_words[0])?,
        num(position_words[1])?,
        num(position_words[2])?,
    ];
    let look_at = if look_words.is_empty() {
        DEFAULT_LOOK
    } else {
        [
            num(look_words[0])?,
            num(look_words[1])?,
            num(look_words[2])?,
        ]
    };
    if !position
        .iter()
        .chain(look_at.iter())
        .all(|value| value.is_finite())
    {
        return Err("teleport: the position and the look must be finite".to_string());
    }
    Ok((position, look_at))
}

fn num(word: &str) -> Result<f32, String> {
    word.parse::<f32>()
        .map_err(|_| format!("teleport: {word} is not a number"))
}

/// The destination handle, decimal or `0x`-hex. A `u64` accepts every value
/// the pack writes; nothing outside that range parses.
///
/// There is deliberately no bound past the `u64` parse, and no limit id goes
/// with one: the handle is an identifier, not a size, so parsing it bounds
/// what the value can be — no allocation, no growth, no count. The console
/// is an authenticated operator surface (the way `diag dump` is), and the
/// cross leg's whole purpose is a handle outside this region — the pin's
/// `llTeleportAgentGlobalCoords` body passes any global handle, and this
/// item's own live scenario teleports to the neighbour's. A neighbourhood
/// check would refuse the form. A far handle rides the same source hop the
/// viewer's own `TeleportLocationRequest` rides, with a viewer-supplied
/// handle bounded the same way; a destination the hop cannot reach answers
/// the pin's `TeleportFailed` through it. The position and the look carry
/// their own finiteness guard, and the agent is parsed as a uuid.
fn parse_handle(word: &str) -> Result<u64, String> {
    let (digits, radix) = match word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
        Some(digits) => (digits, 16),
        None => (word, 10),
    };
    u64::from_str_radix(digits, radix)
        .map_err(|_| format!("teleport: the handle is not a number: {word}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENT: &str = "4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55";

    #[test]
    fn the_three_forms_parse_and_the_rest_answers_usage() {
        let home = parse(&["home", AGENT]).unwrap();
        assert_eq!(home.leg, "home");
        assert_eq!(home.agent.to_string(), AGENT);
        assert!(matches!(home.spec, ServerTeleport::Home));

        let within = parse(&["within", AGENT, "40", "200", "30"]).unwrap();
        assert_eq!(within.leg, "within");
        assert!(matches!(
            within.spec,
            ServerTeleport::WithinRegion {
                position: [40.0, 200.0, 30.0],
                look_at: [1.0, 0.0, 0.0],
                flags: 16,
            }
        ));

        let looked = parse(&["within", AGENT, "40", "200", "30", "0.5", "0", "0.25"]).unwrap();
        assert!(matches!(
            looked.spec,
            ServerTeleport::WithinRegion {
                look_at: [0.5, 0.0, 0.25],
                ..
            }
        ));

        let region = parse(&["region", AGENT, "0x0003e8000003e800", "40", "200", "30"]).unwrap();
        assert_eq!(region.leg, "region");
        assert!(matches!(
            region.spec,
            ServerTeleport::Region {
                handle: 0x0003e8000003e800,
                position: [40.0, 200.0, 30.0],
                look_at: [1.0, 0.0, 0.0],
                flags: 16,
            }
        ));
        let decimal = parse(&[
            "region",
            AGENT,
            "1099511628032000",
            "1",
            "2",
            "3",
            "0",
            "1",
            "0",
        ])
        .unwrap();
        assert!(matches!(
            decimal.spec,
            ServerTeleport::Region {
                handle: 0x0003e8000003e800,
                look_at: [0.0, 1.0, 0.0],
                ..
            }
        ));

        for args in [
            vec![],
            vec!["home"],
            vec!["home", AGENT, "extra"],
            vec!["sideways", AGENT],
            vec!["within", AGENT, "1", "2"],
            vec!["within", AGENT, "1", "2", "3", "4", "5"],
            vec!["region", AGENT],
        ] {
            let text = parse(&args).unwrap_err();
            assert!(text.starts_with("teleport: "), "{text}");
            assert!(text.contains("teleport home AGENT"), "{text}");
        }
        let text = parse(&["within", "not-a-uuid", "1", "2", "3"]).unwrap_err();
        assert!(text.contains("is not a uuid"), "{text}");
        let text = parse(&["within", AGENT, "1", "two", "3"]).unwrap_err();
        assert!(text.contains("is not a number"), "{text}");
        let text = parse(&["region", AGENT, "nope", "1", "2", "3"]).unwrap_err();
        assert!(text.contains("the handle is not a number"), "{text}");
    }

    #[test]
    fn a_non_finite_position_is_refused() {
        // `f32`'s parser accepts both words, so the finiteness guard is the
        // only thing between them and the packets.
        for word in ["inf", "-inf", "NaN"] {
            let error = parse(&["within", AGENT, word, "2", "3"]).unwrap_err();
            assert!(
                error.contains("must be finite"),
                "{word} passed the guard: {error}"
            );
        }
    }

    #[test]
    fn the_command_without_a_scene_says_so() {
        let text = teleport_command(None, &["home", AGENT]);
        assert_eq!(text, "teleport: home refused: the region has no scene");
    }

    /// The real frame answers through the real rule: an agent the scene holds
    /// no presence for is the null leg, and the answer carries the refusal's
    /// sentence. The delivery and the sink refusals are the frame's own tests
    /// (`ferroan-scene` `frame.rs`); here the wiring, the wait and the
    /// sentence are what is under test.
    #[test]
    fn the_command_over_a_frame_refuses_the_absent_agent() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let text = teleport_command(
            Some(&Arc::new(frame)),
            &["within", AGENT, "40", "200", "30"],
        );
        assert_eq!(
            text,
            format!("teleport: within refused for {AGENT}: no presence for the agent")
        );
    }

    // The dispatch this command rides is tested where it lives: the real
    // console router answers it in
    // `crates/ferroan-region/tests/teleport_console_dispatch.rs`, through
    // `register_console_command`, the session and the served line — not a
    // reproduction of `spawn_blocking` here.

    #[test]
    fn the_handle_takes_decimal_and_hex() {
        assert_eq!(parse_handle("256").unwrap(), 256);
        assert_eq!(parse_handle("0x100").unwrap(), 256);
        assert_eq!(parse_handle("0X100").unwrap(), 256);
        assert!(parse_handle("0x10000000000000000").is_err());
        assert!(parse_handle("-1").is_err());
    }
}
