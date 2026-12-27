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
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (AddRegion 181, RegisterCommands 2698-2716, HandleClearCommand
//      2718-2735, HandleShowCommand 2737-2768, AppendParcelsSummaryReport
//      2770-2804 and AppendParcelReport 2806-2878 — the last two are the report
//      legs of `land show`, which are not ported, docs/found/Q703.md)
//   Source/OpenSim.Framework.Console/ConsoleBase.cs (Prompt 142-151)
//   Source/OpenSim.Framework.Console/ConsoleUtil.cs (TryParseConsoleInt
//     182-193)
//   Source/OpenSim.Framework.Console/RemoteConsole.cs (ReadLine 260-334)
//   Source/OpenSim.Framework.Console/CommandConsole.cs (AddCommand 290-330,
//     ProcessTreeLevel 545-589)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The help trees are read and not measured: no oracle runs the pin's `AddCommand`
// and `ProcessTreeLevel`, which is the reason `estate_console.rs` gives for the
// same two of its own.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's land console commands (Q703): `land clear` and `land show`,
//! registered beside `monitor report`, `teleport` and the estate commands.
//!
//! The pin's registration is `LandManagementModule.RegisterCommands`
//! (`Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs`
//! 2698-2716) and its two handlers `HandleClearCommand` (2718-2735) and
//! `HandleShowCommand` (2737-2768), at Tranquillity
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. The reset `land clear` runs is
//! [`ferroan_scene::parcels::clear`] behind
//! [`ferroan_scene::TerrainFrame::land_clear`], and the two queues it leaves
//! are the region's land store and land removals, which is what makes the reset
//! survive a restart: the load reads every `land` row for the region, so one
//! parcel after a restart is one row after a clear.
//!
//! `land show` ports its two argument legs and not its two report legs. The
//! report needs the parcel's start and end points, which [`ferroan_scene`]'s
//! `Parcel` does not carry, the three OpenMetaverse enum spellings
//! (`ParcelFlags`, `LandingType`, `ParcelStatus`) and `Vector3.ToString`, and
//! the six prim counts, none of which a recording at the pin gives yet. Both
//! legs therefore answer with no line at all — the console writes nothing for an
//! empty answer — and record what they left at debug, below the level the console
//! mirrors, so that the gap adds no line to the scrollback either;
//! docs/found/Q703.md records it and the row's split names it.
//!
//! The pin's guard at 2720 and 2740 — `ConsoleScene is null || ConsoleScene ==
//! m_scene` — has no counterpart here: `ferroan-log`'s console holds no
//! per-session scene, so every session is this region's and the guard is
//! always true. docs/found/Q703.md records it.

use std::sync::Arc;

use ferroan_log::{Answer, ConsoleHandle};
use ferroan_scene::TerrainFrame;
use ferroan_scene::land_console::LandCleared;

/// `land clear`'s help tree (2701-2706), the shape
/// `CommandConsole.ProcessTreeLevel` (545-589) writes: `Module` the
/// registration's category, `Shared` false, `HelpText` the `help` argument,
/// `LongHelp` the `longhelp` argument and `Description` the `descriptivehelp`
/// one (290-330). The angle brackets are the pin's: `CreateTextNode` escapes
/// them, so an operator's `help` reads `<local-land-id>` and not a tag.
const CLEAR_HELP: &str = r#"<Level Name="land"><Level Name="clear"><Command><Module>Land</Module><Shared>False</Shared><HelpText>land clear</HelpText><LongHelp>Clear all the parcels from the region.</LongHelp><Description>Command will ask for confirmation before proceeding.</Description></Command></Level></Level>"#;
/// `land show`'s help tree (2708-2715), with the pin's own newline inside the
/// `descriptivehelp` text (2713-2714), which `CreateTextNode` carries into the
/// text node as it stands.
const SHOW_HELP: &str = "<Level Name=\"land\"><Level Name=\"show\"><Command><Module>Land</Module><Shared>False</Shared><HelpText>land show [&lt;local-land-id&gt;]</HelpText><LongHelp>Show information about the parcels on the region.</LongHelp><Description>If no local land ID is given, then summary information about all the parcels is shown.\nIf a local land ID is given then full information about that parcel is shown.</Description></Command></Level></Level>";

/// The words each command is registered under. `ferroan-log`'s console matches
/// a command by prefix and hands the handler the words after them (the
/// registered-command arm of its dispatch, `console.rs` 903-928), so these are
/// the pin's command strings already split the way the pin's console splits a
/// line, and `args[0]` here is the pin's `args[2]` there.
const CLEAR_WORDS: &[&str] = &["land", "clear"];
/// 2709.
const SHOW_WORDS: &[&str] = &["land", "show"];

/// `ConsoleBase.cs` 142-151's default, which 2724 passes and 148-149 answers an
/// empty line with.
const CLEAR_DEFAULT: &str = "n";

/// What a console call reads: the region's frame and the name its two messages
/// carry.
///
/// `region` is `m_scene.Name` (2723, 2728, 2732), captured at registration from
/// the region's own config name — the string `settings::region_info_model_for`
/// hands `RegionInfoModel::new` as the sim name, so it is the same text the
/// frame's answer carries and the two are equal on every region.
pub struct LandConsole {
    frame: Arc<TerrainFrame>,
    region: Arc<str>,
}

impl Clone for LandConsole {
    fn clone(&self) -> Self {
        Self {
            frame: Arc::clone(&self.frame),
            region: Arc::clone(&self.region),
        }
    }
}

impl LandConsole {
    /// One console surface over the region's frame and name.
    pub fn new(frame: Arc<TerrainFrame>, region: &str) -> Self {
        Self {
            frame,
            region: Arc::from(region),
        }
    }
}

/// Registers the two commands on the remote console, the way
/// `register_estate_console_commands` registers the five: unconditionally,
/// because `RegisterCommands` (2698-2716) runs whenever a console exists and
/// the pin's own guard is `MainConsole.Instance is null`, which is Ferroan's
/// `[Network] ConsoleUser` being unset.
///
/// `land clear` is registered through the asking form, because it is the pin's
/// `MainConsole.Instance.Prompt` (2722-2724) and not a plain answer: the
/// handler runs on the console's blocking thread and `ConsoleHandle::ask`
/// blocks there, which is the shape `RemoteConsole.cs` 263-265 requires of
/// `ReadLine` and the reason `Guard::register_console_prompt_command` exists.
pub fn register_land_commands(log_guard: &ferroan_log::Guard, console: LandConsole) {
    let clearing = console.clone();
    log_guard.register_console_prompt_command(CLEAR_WORDS, CLEAR_HELP, move |_args, handle| {
        clear(&clearing, handle)
    });
    let showing = console.clone();
    log_guard.register_console_command(SHOW_WORDS, SHOW_HELP, move |args| show(&showing, args));
}

/// `HandleClearCommand` (2718-2735).
///
/// The question goes to the session that asked, and the answer decides. Every
/// answer but a typed `y` takes the pin's `else` leg, because the pin's `Prompt`
/// answers with its default whenever it cannot read a line — `CanPrompt` false
/// (`ConsoleBase.cs` 143-144), or an empty line (148-149) — and Ferroan's other
/// four answers are all a line that never arrived.
fn clear(console: &LandConsole, handle: &ConsoleHandle) -> String {
    let answer = handle.ask(&clear_question(&console.region), CLEAR_DEFAULT);
    if !confirmed(&answer) {
        return aborted_line(&console.region);
    }
    match read_cleared(console) {
        Err(refusal) => refusal,
        // A scene holding no parcel map: the pin's module always holds a land
        // list, so this leg is Ferroan's own and answers with one line naming
        // the refusal rather than with a line claiming a clear that ran.
        Ok(cleared) if !cleared.reset => {
            tracing::warn!(
                "ferroan-region: a land clear reached a region holding no parcels; nothing was reset"
            );
            "land console: the region holds no parcels".to_owned()
        }
        Ok(cleared) => cleared_line(&cleared.region),
    }
}

/// `HandleShowCommand` (2737-2768), the two argument legs of it.
fn show(console: &LandConsole, args: &[&str]) -> String {
    match show_args(args) {
        ShowArgs::Summary => {
            // 2741-2742: `AppendParcelsSummaryReport` (2770-2804), the
            // `ConsoleDisplayTable` over every parcel. Not ported: it needs the
            // same start and end points and owner names the detail report does
            // (docs/found/Q703.md). The pin prints a table and this prints
            // nothing, which is a gap and not an answer.
            //
            // The gap is logged at debug and not at warn because this is the
            // leg an operator reaches most often and the record would go to the
            // console's own scrollback: `ferroan-log` mirrors every event at
            // `Settings::default_level`, which is INFO, so a warn would put a
            // line on the console the pin's console never writes and an empty
            // answer would stop being empty. A missing report is a fact about
            // the build and not an event on the region, so it is recorded where
            // a debug run reads it and nowhere the operator cannot avoid it.
            tracing::debug!(
                "ferroan-region: `land show` with no local id needs the parcels' summary report, which is not ported"
            );
            String::new()
        }
        ShowArgs::BadInteger(text) => {
            // 2748-2749, through `ConsoleUtil.TryParseConsoleInt`
            // (`ConsoleUtil.cs` 182-193): the complaint carries the raw text,
            // not the trimmed one, and the handler returns without reading the
            // region.
            format!("ERROR: {text} is not a valid integer")
        }
        ShowArgs::Id(local_id) => match read_known(console, local_id) {
            // 2751-2757: `m_landList.TryGetValue` answers nothing.
            Ok(false) => format!("No parcel found with local ID {local_id}"),
            Ok(true) => {
                // 2760-2762: `AppendParcelReport` (2806-2878), the 45-row
                // `ConsoleDisplayList`. Not ported, for the reason the summary
                // gives plus the three OpenMetaverse enum spellings and the six
                // prim counts (docs/found/Q703.md). Debug and not warn for the
                // reason the summary leg gives: this is the leg the row's good
                // id reaches, so a warn would answer it with a line the pin's
                // console does not write.
                tracing::debug!(
                    "ferroan-region: `land show {local_id}` needs the parcel report, which is not ported"
                );
                String::new()
            }
            Err(refusal) => refusal,
        },
    }
}

/// What `HandleShowCommand` decides from its arguments before it reads the
/// region.
#[derive(Debug)]
enum ShowArgs {
    /// `args.Length <= 2` (2741): no local id was given.
    Summary,
    /// `int.TryParse` refused (2748): the raw text the complaint carries.
    BadInteger(String),
    /// A local id was given and it parsed.
    Id(i32),
}

/// 2741-2750: the pin's `args` are the whole command line and `args[2]` is the
/// local id, so this reads the first word after the registered two. Extra words
/// are ignored, as `args[2]` is the only one the handler reads.
fn show_args(args: &[&str]) -> ShowArgs {
    let Some(word) = args.first() else {
        return ShowArgs::Summary;
    };
    match crate::create_region::parse_int32_text(word) {
        Ok(local_id) => ShowArgs::Id(local_id),
        // `TryParseConsoleInt` never throws and carries the text it was given.
        Err(_) => ShowArgs::BadInteger((*word).to_owned()),
    }
}

/// 2723: the question `MainConsole.Instance.Prompt` puts to the session, over
/// `ConsoleBase.Prompt` (142-151) and `RemoteConsole.ReadLine` (260-334).
fn clear_question(region: &str) -> String {
    format!("Are you sure that you want to clear all land parcels from {region} (y or n)")
}

/// 2726: `response.Equals("y", StringComparison.InvariantCultureIgnoreCase)`.
/// The comparison folds ASCII case and nothing else, which for `y` and `Y` is
/// the invariant culture's answer; a line with white around it is not `y`, and
/// `ConsoleBase.Prompt` trims nothing (147-149 replaces an empty line only).
fn confirmed(answer: &Answer) -> bool {
    matches!(answer, Answer::Text(text) if text.eq_ignore_ascii_case("y"))
}

/// 2728: `Output("Cleared all parcels from {0}", m_scene.Name)`.
fn cleared_line(region: &str) -> String {
    format!("Cleared all parcels from {region}")
}

/// 2732: `Output("Aborting clear of all parcels from {0}", m_scene.Name)`.
fn aborted_line(region: &str) -> String {
    format!("Aborting clear of all parcels from {region}")
}

/// `Clear(true)` through the frame, waited for the way `teleport_console` waits
/// for a server-initiated teleport: the console dispatches a registered command
/// on a `spawn_blocking` thread, which is not a runtime worker, so
/// [`ferroan_scene::Pending::blocking_wait`] is safe here and is what keeps the
/// handler's line honest about a reset that has run.
///
/// The pin has no leg where this fails — its scene is beside the module — so
/// the refusal is Ferroan's own and answers the way `estate console` answers a
/// read that cannot reach the scene.
fn read_cleared(console: &LandConsole) -> Result<LandCleared, String> {
    let pending = match console.frame.land_clear() {
        Ok(pending) => pending,
        Err(error) => {
            tracing::warn!("ferroan-region: the land console could not reach the frame: {error}");
            return Err("land console: the region has no scene".to_owned());
        }
    };
    match pending.blocking_wait() {
        Ok(cleared) => Ok(cleared),
        Err(error) => {
            tracing::warn!("ferroan-region: the land console could not read the region: {error}");
            Err("land console: the region could not be read".to_owned())
        }
    }
}

/// 2751-2757's `m_landList.TryGetValue(landLocalId)`, which is the same lookup
/// [`TerrainFrame::parcel_known`] already answers: the stored parcel by its
/// local id, and nothing for an id below 1 or one a join removed.
fn read_known(console: &LandConsole, local_id: i32) -> Result<bool, String> {
    let pending = match console.frame.parcel_known(local_id) {
        Ok(pending) => pending,
        Err(error) => {
            tracing::warn!("ferroan-region: the land console could not reach the frame: {error}");
            return Err("land console: the region has no scene".to_owned());
        }
    };
    match pending.blocking_wait() {
        Ok(known) => Ok(known),
        Err(error) => {
            tracing::warn!("ferroan-region: the land console could not read the region: {error}");
            Err("land console: the region could not be read".to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGION: &str = "Ferroan Test";

    /// 2722-2724's interpolated question, byte for byte.
    #[test]
    fn the_question_is_the_pins_own() {
        assert_eq!(
            clear_question(REGION),
            "Are you sure that you want to clear all land parcels from Ferroan Test (y or n)"
        );
    }

    /// 2728 and 2732's two format strings, and the default 2724 passes.
    #[test]
    fn the_two_output_lines_and_the_default_are_the_pins_own() {
        assert_eq!(
            cleared_line(REGION),
            "Cleared all parcels from Ferroan Test"
        );
        assert_eq!(
            aborted_line(REGION),
            "Aborting clear of all parcels from Ferroan Test"
        );
        assert_eq!(CLEAR_DEFAULT, "n");
    }

    /// 2726 takes `y` and nothing else, case-insensitive. Every other answer is
    /// the pin's `else` leg, including the four Ferroan ones, because each is a
    /// line that never arrived and `ConsoleBase.Prompt` answers those with its
    /// default (143-144, 148-149).
    #[test]
    fn only_a_typed_y_confirms() {
        for text in ["y", "Y"] {
            assert!(confirmed(&Answer::Text(text.to_owned())), "{text} confirms");
        }
        for text in [
            "n", "N", "", "yes", "y ", " y", "y\n", "yy", "yeah", "1", "true",
        ] {
            assert!(
                !confirmed(&Answer::Text(text.to_owned())),
                "{text:?} does not confirm"
            );
        }
        assert!(!confirmed(&Answer::SessionGone));
        assert!(!confirmed(&Answer::TimedOut));
        assert!(!confirmed(&Answer::Stopped));
        assert!(!confirmed(&Answer::AlreadyOpen));
    }

    /// 2741: `args.Length <= 2` is no local id.
    #[test]
    fn no_word_is_the_summary_leg() {
        assert!(matches!(show_args(&[]), ShowArgs::Summary));
    }

    /// 2748-2749: the complaint carries the raw text, and the grammar is
    /// `int.TryParse`'s — `NumberStyles.Integer` under en-US, which is what
    /// `create_region::parse_int32_text` reads and what the `console` fixture
    /// group measures at the pin (`console parse int [1,000] ->
    /// EX:FormatException`).
    #[test]
    fn a_word_that_is_not_an_integer_is_the_complaint_leg() {
        for word in [
            "abc",
            "",
            " ",
            "1.0",
            "1,000",
            "1e3",
            "0x10",
            "-",
            "+",
            "99999999999999",
            "7x",
        ] {
            match show_args(&[word]) {
                ShowArgs::BadInteger(text) => assert_eq!(text, word, "{word:?} is carried raw"),
                other => panic!("{word:?} answered {other:?}"),
            }
        }
    }

    /// 2747-2748's `args[2]`, and the white and the sign `NumberStyles.Integer`
    /// carries. A run past `i32` is the pin's `OverflowException`, which
    /// `TryParse` answers with false and not with a throw, so it is the
    /// complaint leg and not the id leg.
    #[test]
    fn a_word_that_is_an_integer_is_the_id_leg() {
        for (word, expected) in [
            ("1", 1),
            ("7", 7),
            (" 7 ", 7),
            ("+7", 7),
            ("-1", -1),
            ("0", 0),
            ("2147483647", i32::MAX),
            ("-2147483648", i32::MIN),
        ] {
            match show_args(&[word]) {
                ShowArgs::Id(local_id) => assert_eq!(local_id, expected, "{word:?}"),
                other => panic!("{word:?} answered {other:?}"),
            }
        }
    }

    /// 2748 reads `args[2]` and nothing after it, so a fourth word is ignored.
    #[test]
    fn words_after_the_local_id_are_ignored() {
        assert!(matches!(show_args(&["7", "extra"]), ShowArgs::Id(7)));
        assert!(matches!(
            show_args(&["abc", "extra"]),
            ShowArgs::BadInteger(_)
        ));
    }

    /// The two help trees carry the pin's own four strings, with the angle
    /// brackets of 2710's `help` argument escaped as `CreateTextNode` escapes
    /// them and 2713-2714's newline standing.
    #[test]
    fn the_help_trees_carry_the_pins_own_text() {
        for (help, text, long, description) in [
            (
                CLEAR_HELP,
                "land clear",
                "Clear all the parcels from the region.",
                "Command will ask for confirmation before proceeding.",
            ),
            (
                SHOW_HELP,
                "land show [&lt;local-land-id&gt;]",
                "Show information about the parcels on the region.",
                "If no local land ID is given, then summary information about all the parcels is shown.\nIf a local land ID is given then full information about that parcel is shown.",
            ),
        ] {
            assert!(help.contains("<Module>Land</Module>"), "{text}");
            assert!(help.contains("<Shared>False</Shared>"), "{text}");
            assert!(help.contains(&format!("<HelpText>{text}</HelpText>")));
            assert!(help.contains(&format!("<LongHelp>{long}</LongHelp>")));
            assert!(help.contains(&format!("<Description>{description}</Description>")));
        }
    }
}
