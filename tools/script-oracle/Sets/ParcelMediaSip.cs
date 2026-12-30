// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// parcel-media-sip.txt: Q521's recording of the P4.G15.5 parcel media, music and
// SIP row — the three functions `osSetParcelMusicURL`, `osSetParcelMediaURL`
// and `osSetParcelSIPAddress`, whose pin bodies are
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13727-13733, 13735-13741 and
// 13743-13754 at Pin10 7dbaf74dd6, over `LandObject.SetMusicUrl`
// (`Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs` 2047-2066),
// `SetMediaUrl` (2022-2041), `SendLandUpdateToAvatarsOverMe` (1001-1026) and
// `SendLandProperties` (490-526). Every answer below is the pinned Phlox
// engine's own; nothing here is computed by this file.
//
// The lines read:
//
// - `pin <revision>` — the checkout the run built, as every set writes it.
// - `section <name>` — one script's run on one harness. Four sections, each on
//   a harness of its own: `owner` rezzes the part on the band it owns with both
//   agents seated and runs the nine-case battery over the two URL setters and
//   the SIP call; `other-owner` rezzes the same owner's part on the band
//   somebody else owns, which is what puts the pin's second door at 13750 in
//   front of the SIP call; and the two `gate-*` sections carry one `[OSSL]` key
//   each and one call each, both of which the gate stops before the body runs.
// - `engine <name>` — `InWorldz.Phlox`, the engine the row's reference bodies
//   belong to (D124).
// - `ossl <keys>` — the `[OSSL]` configuration the section's harness carries, or
//   `(no keys)` for none. No keys is the gate's own default stance
//   (`OsslGate.cs` 94-96): with no `Allow_<function>` and no
//   `Creators_<function>` line the function is left at `THREATLEVEL` (138-142)
//   and the maximum stays `VeryLow` (96), so all three of this row's calls —
//   `TlVeryLow` at 13730, 13738 and 13746 — are admitted by
//   `level <= m_maxThreatLevel` (208-210) and what the sections record is the
//   row's own behaviour rather than a refusal. The shipped
//   `osslDefaultEnable.ini` is the other stance and not this recording's: its
//   `ESTATE_MANAGER,ESTATE_OWNER` lines (107-109) ask for a role token, which
//   Ferroan's gate has no world to answer.
// - `script <sha256 of the run's source>` and `case <name> <sha256 of its
//   statements>` — the source each section ran and the statements each case
//   holds, so an answer cannot be read without the text that produced it.
// - `call <function> <hex of the argument>` — the one call each case makes, in
//   the order the script makes them. This is what the Rust compare drives.
// - `parcel <minX> <maxX> <globalID> <owner> <group> <groupOwned> <flags>
//   <musicUrl> <mediaUrl>` — one line per band the recorded land channel
//   serves, the state installed before the run. The text fields are hex.
// - `part-owner <uuid>` and `part-position <x> <y> <z>` — the calling part's own
//   owner, which is the `user` the gate asks about and the `m_host.OwnerID` the
//   owner test at 13750 compares, and the position the parcel lookup truncates.
//   The two gate sections carry neither: their script is killed at the gate,
//   before the body reads a part, and rezzes into the harness prim instead.
// - `asset <uuid>` and `asset-item <uuid>` — the two ids a gate section rezzes
//   under, recorded because the pin's kill shout names the asset
//   (`PhloxExecutionScheduler.cs` 3475) and that shout is one of its lines.
// - `agent <uuid> <x> <y> <z>` — one line per seated root, with the position
//   `SendLandUpdateToAvatarsOverMe`'s `ContainsPoint` (1015) reads. This walk
//   compares positions and not `currentParcelUUID`: the stamp is what
//   `llParcelMediaCommandList`'s receiver filter reads (11030, Q491) and it is
//   written here at 1024 rather than consulted.
// - `said <channel> <hex>` — one line per chat the run spoke, in order. Channel
//   0 is the script's own `llSay`, one per case, which is what the run counts;
//   2147483647 is `DEBUG_CHANNEL`, which `ScriptShoutError` (269-273) speaks
//   through `ShoutError` (658-663), so the two SIP refusals read here as their
//   own lines beside the case that raised them. A gate section's one line is the
//   engine's kill shout instead, which carries the gate's own words after the
//   asset id recorded above it.
// - `after <case> <minX> <maxX> <musicUrl> <mediaUrl>` — both bands' two URL
//   fields read after the case that just said, so a write the setter made and
//   one the `Uri` constructor refused both read per case and not only at the
//   foot of the section. The seven media fields the setter does not touch are
//   carried once per section by the `stored` lines.
// - `update <localID>` — one line per `LandChannel.UpdateLandObject` the run
//   made, which is the setter's second half (2064-2065 and 2039-2040) and the
//   call a port
//   that only walked would skip.
// - `sent properties <agent> <seq> <parcelGlobalID> <musicUrl> <mediaUrl>` — one
//   line per `IClientAPI.SendLandProperties` (`IClientAPI.cs` 1294-1296) the run
//   made, in order,
//   read off the presence the pin called it on through the pin's own
//   `TestClient.OnSentLandProperties` seam (`Mock/TestClient.cs` 1184-1189).
//   **This is the row's live check.** The manager settled that it means the
//   parcel properties update with the new music and media address and not a
//   `ParcelMediaUpdate` (420), and the two URL fields here are read off the land
//   object inside the event handler, at the instant of the send, so a line
//   carries the address the viewer was told about and not the address the
//   section happened to end on. A case the setter refused sends nothing, and the
//   absence of its line is the witness.
// - `stored <field> <value>` — one line per band per field the section's band
//   carries afterwards, the nine media and music fields Q491 reads and this row
//   writes two of, so a write the body made and one it skipped both read.
// - `state <RunState>`, `status <...>` and `on-run-queue <...>` — what the
//   engine left. A gate section's script is killed, and `status` carries the
//   pin's own `RunState=Killed` and `GeneralEnable=False` as `Creation.cs`
//   records them; the other three run to `Waiting`.
// - `queue <count>` — the events the tap left.
//
// The recorded land channel is this file's, for the reason `RegionIdentity.cs`
// records and `ParcelMediaMusic.cs` records again: `SceneHelpers.SetupScene`
// installs a `TestLandChannel` whose `GetLandObject` answers a **fresh** default
// `LandData` for every position and never a null (`TestLandChannel.cs` 85-93),
// so a write could not be read back. This channel serves stable land objects by
// position and by id, and — unlike Q491's, whose walk never asked — it gives
// each band the square bitmap `LandObject.ContainsPoint` (399-409) reads, built
// the way the pin's own `StockRegion.AddParcel` builds one
// (`LandObject.cs` `GetSquareLandBitmap` 1365-1369 over `ModifyLandBitmapSquare`
// 1381-1407) and
// not by hand. Without that the walk at 1015 would answer false for every agent
// on a fresh land object's all-false bitmap and the live check would record
// nothing at all.
//
// The two seated agents stand apart because of that same walk: one over the
// band the part rezzes in and one over the other, so a port that walked to every
// avatar on the region rather than to those over the parcel would carry a second
// `sent properties` line per write and the recording would show it.
//
// `owner-media-long` carries a 262-byte URL. The pin has no bound on the text it
// stores — `LandData.MediaURL = url` at 2031 is the whole of its write — and the
// bound Ferroan adds (`parcel.script-url-bytes`,
// `docs/limits/parcel.script-url-bytes.md`) is measured against the carrier that
// takes the URL to a viewer, the `ParcelProperties` element's text budget, so 262
// bytes sit inside it. This line is the recording's witness that the two agree on
// the text, and the Rust compare reads the band and the send against it in full.
//
// The Rust compare is
// `crates/ferroan-scene/src/frame/tests/parcel_media_sip_replay.rs`, and it runs
// on two drives. The first posts the three calls through the frame's scene-call
// channel — the request the bridge's shim posts and the frame thread answers
// (D39) — one case at a time, off the `call` lines this recording carries, and
// compares each case's answer, its shout, both bands' `after` fields, the nine
// `stored` fields after the last case and the `sent properties` lines to the
// lines beside them. The `update` lines enter that compare as a **count** and
// not as ids, because the pin's local ids run from zero and
// `test_parcel_media_bands` assigns Ferroan's from one: the pin raised one per
// write, so the recording's count is set against every send Ferroan's walk made.
// The second drive rezzes `owner` and both gate sections through
// `TerrainFrame::start_rez_script`, the door the agent-inventory rez runs, and
// compares every say the engine handed over in order beside that section's kill,
// its run state, its stored fields and its sends.

using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ParcelMediaSipSet : RecordingSet
    {
        public override string Name => "parcel-media-sip";

        public override string Record(string revision, bool yengine) =>
            RunParcelMediaSip(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("parcel-media-sip-owner.lsl", SipCaseScript(SipOwnerCases)),
                ("parcel-media-sip-owner-cases.txt", SipCaseText(SipOwnerCases)),
                ("parcel-media-sip-other.lsl", SipCaseScript(SipOtherCases)),
                ("parcel-media-sip-other-cases.txt", SipCaseText(SipOtherCases)),
                ("parcel-media-sip-gate-master.lsl", SipCaseScript(SipGateMasterCases)),
                ("parcel-media-sip-gate-master-cases.txt", SipCaseText(SipGateMasterCases)),
                ("parcel-media-sip-gate-function.lsl", SipCaseScript(SipGateFunctionCases)),
                ("parcel-media-sip-gate-function-cases.txt", SipCaseText(SipGateFunctionCases)),
            };
    }

    // ── The identifiers the recording pins ────────────────────────────────────

    /// <summary>The part's owner in three of the four sections: the agent the
    /// gate asks about and `m_host.OwnerID` compares at 13750.</summary>
    private static readonly UUID SipOwner = new("00000000-0000-0000-0000-000000005211");

    /// <summary>The owner of the band the `other-owner` section rezzes on, and
    /// therefore not the part's owner there.</summary>
    private static readonly UUID SipOther = new("00000000-0000-0000-0000-000000005212");

    /// <summary>The two bands' `GlobalID`s, which the `sent properties` line
    /// names.</summary>
    private static readonly UUID SipParcelA = new("00000000-0000-0000-0000-000000005213");
    private static readonly UUID SipParcelB = new("00000000-0000-0000-0000-000000005214");

    /// <summary>The two seated roots: one over each band.</summary>
    private static readonly UUID SipAgentOne = new("00000000-0000-0000-0000-000000005215");
    private static readonly UUID SipAgentTwo = new("00000000-0000-0000-0000-000000005216");

    /// <summary>The calling part's own key, its name and the two positions it is
    /// rezzed at — inside band A and inside band B.</summary>
    private static readonly UUID SipPartUuid = new("00000000-0000-0000-0000-000000005217");
    private const string SipPrimName = "Q521 parcel media SIP prim";
    private static readonly Vector3 SipPrimAtA = new(12.5f, 12.5f, 23.0f);
    private static readonly Vector3 SipPrimAtB = new(200.5f, 200.5f, 23.0f);

    /// <summary>Where the two seated roots stand, each well inside its band and
    /// clear of the boundary at 128, so the walk's `ContainsPoint` answers what
    /// the section's name says whatever the boundary cells hold.</summary>
    private static readonly Vector3 SipAgentOneAt = new(10.0f, 10.0f, 23.0f);
    private static readonly Vector3 SipAgentTwoAt = new(200.0f, 200.0f, 23.0f);

    /// <summary>The asset and the item the two gate sections rez under. The pin's
    /// kill shout names the script's asset — `Script {script.Script.AssetId}
    /// encountered a problem and was stopped: {e.Message}`
    /// (`PhloxExecutionScheduler.cs` 3475) — so a section whose script the harness
    /// rezzed at a random asset would record a UUID no second run produces, and
    /// its `verify` would refuse its own recording. `FormatStrings.cs` 53-57 and
    /// 285-317 and `Inertia.cs` 345 pin theirs for the same reason; the two
    /// recording sections keep the harness's random pair, because no line of
    /// theirs carries either id and a fresh pair per section is what keeps the
    /// loader's disk bytecode cache — keyed on the asset id alone and shared by
    /// every harness of one process — from handing one section another's
    /// (`tools/script-oracle/entries/prim-media.md`, Q557's measured collision).</summary>
    private static readonly UUID SipGateMasterAsset = new("00000000-0000-0000-0000-000000005218");
    private static readonly UUID SipGateMasterItem = new("00000000-0000-0000-0000-000000005219");
    private static readonly UUID SipGateFunctionAsset = new("00000000-0000-0000-0000-000000005220");
    private static readonly UUID SipGateFunctionItem = new("00000000-0000-0000-0000-000000005221");

    /// <summary>
    /// `ParcelFlags.AllowOtherScripts` (0x2), the bit
    /// `PhloxEngine.ParcelAllowsScripts` (1487-1494) reads: a band the part
    /// rezzes in must be owned by the part or carry it, or the script starts
    /// paused and never runs. Both bands carry it, because the `other-owner`
    /// section's band belongs to somebody else and its script must still start.
    /// </summary>
    private const uint SipAllowOtherScripts = 0x2;

    /// <summary>The stored state every band starts at, the two URL fields this
    /// row writes and the seven the prim media and parcel media commands own and
    /// the setter leaves where they are.</summary>
    private const string SipStartMusicUrl = "http://oracle.invalid/q521-start";
    private const string SipStartMediaUrl = "http://oracle.invalid/q521-start-media";
    private const string SipStartMediaType = "none/none";
    private const string SipStartMediaDesc = "starting description";
    private const int SipStartMediaWidth = 100;
    private const int SipStartMediaHeight = 200;

    /// <summary>A URL the absolute `Uri` constructor accepts and that is 262
    /// bytes long: inside the text budget Ferroan's bound is tied to, and inside
    /// none the pin has either.
    /// Measured on .NET 10.0.114 for Linux, and by this crate's own port in
    /// `crates/ferroan-llsd/src/dotnet_uri.rs`'s
    /// `matches_the_dotnet_absolute_constructor_on_the_q521_corpus`.</summary>
    private static string SipLongUrl() => "http://oracle.invalid/" + new string('a', 240);

    // ── The cases ─────────────────────────────────────────────────────────────

    /// <summary>
    /// One case: its name, the one call it makes and the statements it runs,
    /// indented into the `state_entry`. Every case says exactly one line on
    /// channel 0, which is what the run counts; a case whose call the gate stops
    /// says nothing and the script dies.
    /// </summary>
    private readonly record struct SipCase(string Name, string Function, string Argument, string Statements);

    /// <summary>
    /// One case: the call and then the case's own label on channel 0. The
    /// argument is escaped for LSL, and no argument in this set carries a quote
    /// or a backslash, so the escaper is a guard and not a load-bearing path.
    /// </summary>
    private static SipCase SipCall(string name, string function, string argument) =>
        new(name, function, argument,
            "        " + function + "(" + SipQuoted(argument) + "); llSay(0, \"" + name + "\");");

    private static string SipQuoted(string text)
    {
        var sb = new StringBuilder("\"");
        foreach (char c in text)
        {
            if (c == '"' || c == '\\') sb.Append('\\');
            sb.Append(c);
        }

        return sb.Append('"').ToString();
    }

    /// <summary>
    /// The `owner` battery, in the order the script runs it, so that every case's
    /// effect is told apart by its neighbour and not by the section's foot alone:
    /// `owner-music-refused` follows the write that stores
    /// `http://oracle.invalid/q521-music` and must leave it there, and
    /// `owner-media-refused` follows the write that stores the stream URL and
    /// must leave it there. The blank cases follow a write each, so an emptied
    /// field is not confused with one never stored. `owner-media-long` is last of
    /// the eight writes and its 262 bytes are what the band ends on.
    /// </summary>
    private static readonly SipCase[] SipOwnerCases =
    {
        SipCall("owner-music-accepted", "osSetParcelMusicURL", "http://oracle.invalid/q521-music"),
        SipCall("owner-music-refused", "osSetParcelMusicURL", "not a url"),
        SipCall("owner-music-upper", "osSetParcelMusicURL", "HTTP://ORACLE.INVALID/UPPER"),
        SipCall("owner-music-blank", "osSetParcelMusicURL", "   "),
        SipCall("owner-media-accepted", "osSetParcelMediaURL", "https://oracle.invalid:8443/stream?a=1#b"),
        SipCall("owner-media-refused", "osSetParcelMediaURL", "oracle.invalid/q521"),
        SipCall("owner-media-blank", "osSetParcelMediaURL", ""),
        SipCall("owner-media-long", "osSetParcelMediaURL", SipLongUrl()),
        SipCall("owner-sip", "osSetParcelSIPAddress", "sip:owner@oracle.invalid"),
    };

    /// <summary>
    /// The `other-owner` battery. The first two are the setter's own arms again,
    /// on a band the part's owner does not own: neither `SetMusicUrl` nor
    /// `SetMediaUrl` asks anything about ownership, so both write and both walk,
    /// and the recording's `sent properties` line names the agent over *that*
    /// band. The third is the row's other door — 13750's owner test, which the
    /// SIP call alone has — and it answers a shout and not a throw, so the script
    /// survives it and says its label.
    /// </summary>
    private static readonly SipCase[] SipOtherCases =
    {
        SipCall("other-music", "osSetParcelMusicURL", "http://oracle.invalid/q521-other"),
        SipCall("other-media", "osSetParcelMediaURL", "http://oracle.invalid/q521-other-media"),
        SipCall("other-sip", "osSetParcelSIPAddress", "sip:other@oracle.invalid"),
    };

    /// <summary>
    /// The master switch: `[OSSL] AllowOSFunctions = false` answers at
    /// `OsslGate.cs` 123-124 before `Test` is reached, so the call throws the
    /// bare `Check`'s text and the script dies with it — the upstream typo "funtions"
    /// and all — and nothing on the band moves.
    /// </summary>
    private static readonly SipCase[] SipGateMasterCases =
    {
        SipCall("gate-master-music", "osSetParcelMusicURL", "http://oracle.invalid/q521-gate"),
    };

    /// <summary>
    /// The per-function line: `Allow_osSetParcelSIPAddress = false` leaves
    /// `AllowedControl` at 0 and `Test` answers `{function} disabled in region
    /// configuration` at 213. This is the section that tells the gate's
    /// refusal apart from the body's own: the SIP call raises no shout here,
    /// because the throw at 13746 is before the owner test at 13750 and before
    /// the voice-module test at 13752.
    /// </summary>
    private static readonly SipCase[] SipGateFunctionCases =
    {
        SipCall("gate-function-sip", "osSetParcelSIPAddress", "sip:gate@oracle.invalid"),
    };

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunParcelMediaSip(string revision, bool yengine)
    {
        Require(!yengine, "the parcel media and SIP recording runs Phlox only, and YEngine is up on the scene");
        // The three bodies carry no `ScriptSleep` (13727-13754), so unlike
        // Q491's four this run needs no frozen clock: every case runs inside
        // `state_entry` and the script reaches `Waiting` or `Killed` on the
        // engine's own schedule.
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunSipSection(yengine, SipOwnerSection, SipOwnerCases, sb);
        RunSipSection(yengine, SipOtherSection, SipOtherCases, sb);
        RunSipSection(yengine, SipGateMasterSection, SipGateMasterCases, sb);
        RunSipSection(yengine, SipGateFunctionSection, SipGateFunctionCases, sb);
        return sb.ToString();
    }

    /// <summary>
    /// One section's state, in one of two shapes. A recording section carries the
    /// part the calls rezz into — its owner and the position it stands at, which
    /// together decide which band the calls land on and whether 13750's owner test
    /// passes — and a zero asset. A gate section carries the opposite: no part at
    /// all, and the pinned asset and item the harness prim's script rezzes under,
    /// because the kill shout names the asset. Both carry the one `[OSSL]` key the
    /// harness sets, null for the gate's own default stance, and whether the gate
    /// is expected to stop the script.
    /// </summary>
    private readonly record struct SipSection(
        string Name,
        UUID PartOwner,
        Vector3 PartAt,
        string OsslKey,
        string OsslValue,
        bool ExpectStop,
        UUID Asset,
        UUID Item);

    private static SipSection SipOwnerSection
        => new("owner", SipOwner, SipPrimAtA, null, null, false, UUID.Zero, UUID.Zero);

    private static SipSection SipOtherSection
        => new("other-owner", SipOwner, SipPrimAtB, null, null, false, UUID.Zero, UUID.Zero);

    private static SipSection SipGateMasterSection => new(
        "gate-master-off", UUID.Zero, Vector3.Zero, "AllowOSFunctions", "false", true,
        SipGateMasterAsset, SipGateMasterItem);

    private static SipSection SipGateFunctionSection => new(
        "gate-function-off", UUID.Zero, Vector3.Zero, "Allow_osSetParcelSIPAddress", "false", true,
        SipGateFunctionAsset, SipGateFunctionItem);

    /// <summary>
    /// One section on one harness: install the bands, seat the two roots over
    /// them with the pin's own `OnSentLandProperties` seam on each client, rez
    /// the part's script, pump it to its end state, and write the section's head,
    /// its cases and calls, the state it started from, its says, its per-case
    /// after-state, its updates, its sends, its stored fields and its end state.
    /// </summary>
    private static void RunSipSection(
        bool yengine, SipSection section, SipCase[] cases, StringBuilder sb)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                // `IConfig.Set` answers nothing, so a section with a key states it
                // as one statement and a section without one adds no section at
                // all: the gate then reads `[InWorldz.Phlox]` in the place of
                // `[OSSL]` (OsslGate.cs 88) and finds no key there either.
                if (section.OsslKey != null)
                    cfg.AddConfig("OSSL").Set(section.OsslKey, section.OsslValue);
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        var channel = SipInstall(h);
        var sent = new List<string>();
        var updates = new List<string>();
        SipSeat(h, channel, sent);
        // A recording section rezzes into the part it builds. A gate section
        // rezzes into the harness prim under the ids it pins instead, because the
        // kill shout names the asset and the harness randomises it.
        SceneObjectPart part = null;
        if (section.Asset.IsZero())
        {
            part = SipAddPart(h, section.PartOwner, section.PartAt);
        }
        // The state the section starts from, read before the rez.
        var parcels = SipParcelLines(channel);
        string source = SipCaseScript(cases);
        UUID item = section.Asset.IsZero()
            ? h.RezScriptInto(part, source)
            : h.RezScript(source, section.Asset, section.Item);
        var tap = new EventTap(h, item);

        var after = new List<string>();
        int seen = 0;
        var until = DateTime.UtcNow + Cap;
        bool settled = false;
        while (!settled)
        {
            if (DateTime.UtcNow >= until) break;
            bool pending = tap.Pass();
            // The cases that have said, each with the two bands read after it.
            // The say is the case's last statement and the call is before it, so
            // a say observed here means the write has landed.
            int said = h.SaidOn.Count(pair => pair.Channel == 0);
            while (seen < said && seen < cases.Length)
            {
                after.AddRange(SipAfterLines(channel, cases[seen].Name));
                seen++;
            }

            string phase = h.RunStateOf(item);
            settled = section.ExpectStop ? phase == "Killed" : said >= cases.Length && phase == "Waiting";
            if (!settled && !pending) Thread.Sleep(1);
        }

        Require(settled, "the script did not settle: " + h.Diagnose(item));
        // The band updates the run made, read off the channel: one section runs
        // on one harness, so this is the section's own and not a neighbour's.
        updates.AddRange(channel.Updates());
        if (section.ExpectStop)
        {
            string status = h.StatusOf(item);
            Require(
                status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                "the stopped script's status is " + status);
            Require(!h.IsOnRunQueue(item), "the stopped script is still on the run queue");
            // The gate stops the body, so neither the setter nor the walk runs:
            // a send here would mean the call reached 13732's land lookup.
            Require(sent.Count == 0, "the gate stopped the script but the walk still sent " + sent.Count);
            Require(updates.Count == 0, "the gate stopped the script but the band was still updated");
            // The gate's own words reach the recording inside the engine's kill
            // shout, and the key in that shout is the asset this section pinned:
            // requiring the prefix ties the recorded line to that id and would
            // catch a harness that went back to randomising it
            // (`FormatStrings.cs` 311-312 does the same for its three).
            Require(h.SaidOn.Count == 1, "the gate section said " + h.SaidOn.Count + " lines, not one");
            var (shoutChannel, shoutMessage) = h.SaidOn[0];
            Require(
                shoutChannel == global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL,
                "the gate's shout is on channel " + shoutChannel);
            Require(
                shoutMessage.StartsWith(
                    "Script error: Script " + section.Asset
                        + " encountered a problem and was stopped: ",
                    StringComparison.Ordinal),
                "the gate's shout is " + shoutMessage);
        }
        else
        {
            // A section whose write walked to nobody would record no live check at
            // all, which is the failure this row's manager decision is about.
            Require(sent.Count > 0, "the section's write walked to nobody, so the recording carries no live check");
            Require(updates.Count > 0, "the section's write never reached UpdateLandObject");
        }

        tap.PumpFor(TimeSpan.FromMilliseconds(200));

        Line(sb, "section " + section.Name);
        Line(sb, "engine " + h.Engine.Name);
        Require(h.Engine.Name == "InWorldz.Phlox", "the recording ran on " + h.Engine.Name);
        Line(sb, "ossl " + (section.OsslKey == null ? "(no keys)" : section.OsslKey + " = " + section.OsslValue));
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (var case_ in cases)
        {
            Line(sb, "case " + case_.Name + " "
                + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(case_.Statements))));
            Line(sb, "call " + case_.Function + " " + Hex(Encoding.UTF8.GetBytes(case_.Argument)));
        }

        foreach (var line in parcels) Line(sb, line);
        if (part != null)
        {
            Line(sb, "part-owner " + part.OwnerID.ToString());
            Line(sb, "part-position " + F(part.AbsolutePosition.X) + " " + F(part.AbsolutePosition.Y)
                + " " + F(part.AbsolutePosition.Z));
        }
        else
        {
            // The two ids the kill shout's asset has to match, recorded beside the
            // shout they appear in rather than left to be inferred from it.
            Line(sb, "asset " + section.Asset.ToString());
            Line(sb, "asset-item " + section.Item.ToString());
        }
        foreach (var line in channel.Agents()) Line(sb, line);
        foreach (var (chatChannel, message) in h.SaidOn)
        {
            Line(sb, "said " + chatChannel.ToString(CultureInfo.InvariantCulture) + " "
                + Hex(Encoding.UTF8.GetBytes(message)));
        }

        foreach (var line in after) Line(sb, line);
        foreach (var line in updates) Line(sb, line);
        lock (sent)
        {
            foreach (var line in sent) Line(sb, line);
        }

        foreach (var band in channel.Bands())
        {
            var data = band.Data;
            Line(sb, "stored music-url " + Hex(Encoding.UTF8.GetBytes(data.MusicURL)));
            Line(sb, "stored media-url " + Hex(Encoding.UTF8.GetBytes(data.MediaURL)));
            Line(sb, "stored media-id " + data.MediaID.ToString());
            Line(sb, "stored media-auto-scale "
                + data.MediaAutoScale.ToString(CultureInfo.InvariantCulture));
            Line(sb, "stored media-type " + Hex(Encoding.UTF8.GetBytes(data.MediaType)));
            Line(sb, "stored media-desc " + Hex(Encoding.UTF8.GetBytes(data.MediaDescription)));
            Line(sb, "stored media-width " + data.MediaWidth.ToString(CultureInfo.InvariantCulture));
            Line(sb, "stored media-height " + data.MediaHeight.ToString(CultureInfo.InvariantCulture));
            Line(sb, "stored media-loop " + SipBoolText(data.MediaLoop));
        }

        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "status " + h.StatusOf(item));
        Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
        Line(sb, "queue " + tap.Queue().Count);
    }

    // ── The scripts ───────────────────────────────────────────────────────────

    /// <summary>One section's script: every case's statements in order.</summary>
    private static string SipCaseScript(SipCase[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var case_ in cases) sb.Append(case_.Statements).Append('\n');
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>Every case's name and statements, tab separated.</summary>
    private static string SipCaseText(SipCase[] cases)
    {
        var sb = new StringBuilder();
        foreach (var case_ in cases)
            sb.Append(case_.Name).Append('\t').Append(case_.Statements.TrimStart()).Append('\n');
        return sb.ToString();
    }

    private static string SipBoolText(bool value) => value ? "true" : "false";

    // ── The harness and the state ─────────────────────────────────────────────

    /// <summary>
    /// Installs the section's land channel over the harness's own: two bands, the
    /// first over `[0, 128)` in integer metres and owned by <see cref="SipOwner"/>
    /// and the second over `[128, 256)` and owned by <see cref="SipOther"/>. Both
    /// carry `ParcelFlags.AllowOtherScripts` and both carry the square bitmap
    /// `ContainsPoint` reads. The part's band is the one its position falls in,
    /// which is what decides the SIP call's owner test and which band the two
    /// URL setters write.
    /// </summary>
    private static SipLandChannel SipInstall(SchedulerHarness h)
    {
        var channel = new SipLandChannel(h.Scene);
        channel.Add(0, 128, SipParcelA, SipOwner, UUID.Zero, false, SipAllowOtherScripts, "q521-a");
        channel.Add(128, 256, SipParcelB, SipOther, UUID.Zero, false, SipAllowOtherScripts, "q521-b");
        h.Scene.LandChannel = channel;
        Require(ReferenceEquals(h.Scene.LandChannel, channel),
            "the scene did not take the recorded land channel");
        // The walk's own question, asked of the channel before the run so a
        // region whose size or whose bitmaps are not what the section's names
        // assume stops here and not in a recording that says nothing happened.
        Require(channel.First.ContainsPoint((int)SipAgentOneAt.X, (int)SipAgentOneAt.Y),
            "band A does not contain the first seated root, so the walk would send to nobody");
        Require(!channel.First.ContainsPoint((int)SipAgentTwoAt.X, (int)SipAgentTwoAt.Y),
            "band A contains the second seated root, so a walk to every avatar would read as this one");
        Require(channel.Second.ContainsPoint((int)SipAgentTwoAt.X, (int)SipAgentTwoAt.Y),
            "band B does not contain the second seated root, so the other-owner section would send to nobody");
        Require(!channel.Second.ContainsPoint((int)SipAgentOneAt.X, (int)SipAgentOneAt.Y),
            "band B contains the first seated root, so a walk to every avatar would read as this one");
        return channel;
    }

    /// <summary>
    /// Seats the two roots, one over each band, and puts the pin's own
    /// `OnSentLandProperties` seam on each one's client so the parcel properties
    /// the walk sends are recorded with the two address fields the land object
    /// carries at the instant of the send. No proxy is needed: the seam is the
    /// pin's, and unlike the parcel media methods (`Mock/TestClient.cs`
    /// 1211-1218) `SendLandProperties` raises it.
    /// </summary>
    private static void SipSeat(SchedulerHarness h, SipLandChannel channel, List<string> sent)
    {
        foreach (var (agent, at) in new[] { (SipAgentOne, SipAgentOneAt), (SipAgentTwo, SipAgentTwoAt) })
        {
            var presence = SceneHelpers.AddScenePresence(h.Scene, agent);
            Require(presence != null, "the scene did not seat " + agent);
            presence.IsChildAgent = false;
            // The walk at 1015 reads the presence's absolute position and not the
            // parcel stamp, and the harness seats every root at the region's
            // origin (`SceneHelpers.GenerateCommonAgentData` 458), so both would
            // otherwise stand on band A and the recording could not tell a walk
            // over the parcel from one to the whole region.
            presence.AbsolutePosition = at;
            Require(presence.AbsolutePosition == at,
                "the seated presence did not take the position the walk reads");
            var client = presence.ControllingClient as TestClient;
            Require(client != null, "the seated presence carries no test client");
            Require(client.SceneAgent != null,
                "the seated presence's client carries no SceneAgent, which LandObject.SendLandProperties (493-495) dereferences");
            UUID seated = agent;
            client.OnSentLandProperties += (seq, lo) =>
            {
                lock (sent)
                {
                    sent.Add("sent properties " + seated.ToString() + " "
                        + seq.ToString(CultureInfo.InvariantCulture) + " "
                        + lo.GlobalID.ToString() + " "
                        + Hex(Encoding.UTF8.GetBytes(lo.LandData.MusicURL)) + " "
                        + Hex(Encoding.UTF8.GetBytes(lo.LandData.MediaURL)));
                }
            };
            channel.Agent(seated, at);
        }
    }

    /// <summary>
    /// The part the region scripts run in, owned by the section's `PartOwner` and
    /// rezzed at the section's position, built the way every recording set's is so
    /// the answers carry the owner the pin's `m_host.OwnerID` reads at 13750.
    /// </summary>
    private static SceneObjectPart SipAddPart(SchedulerHarness h, UUID owner, Vector3 at)
    {
        var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero,
            Quaternion.Identity, Vector3.Zero)
        {
            Name = SipPrimName,
            UUID = SipPartUuid,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the script's part");
        Require(part.AbsolutePosition == at,
            "the part did not take the position the band lookup truncates");
        return part;
    }

    /// <summary>
    /// One `parcel` line per band: the band's two bounds, the land object's
    /// identity, its `ParcelFlags` word and its two address fields, read before
    /// the run. The order is the channel's, so a replay installs the bands in the
    /// order the recording names them and compares the `after` and `stored`
    /// groups back in it.
    /// </summary>
    private static List<string> SipParcelLines(SipLandChannel channel)
    {
        var lines = new List<string>();
        foreach (var band in channel.Bands())
        {
            var data = band.Data;
            lines.Add("parcel " + band.MinX.ToString(CultureInfo.InvariantCulture) + " "
                + band.MaxX.ToString(CultureInfo.InvariantCulture) + " "
                + data.GlobalID.ToString() + " "
                + data.OwnerID.ToString() + " "
                + data.GroupID.ToString() + " "
                + SipBoolText(data.IsGroupOwned) + " "
                + data.Flags.ToString(CultureInfo.InvariantCulture) + " "
                + Hex(Encoding.UTF8.GetBytes(data.MusicURL)) + " "
                + Hex(Encoding.UTF8.GetBytes(data.MediaURL)));
        }

        return lines;
    }

    /// <summary>
    /// The two bands' two address fields after one case. Both bands, so a write
    /// to the part's own band reads as leaving the other where it was.
    /// </summary>
    private static List<string> SipAfterLines(SipLandChannel channel, string name)
    {
        var lines = new List<string>();
        foreach (var band in channel.Bands())
        {
            var data = band.Data;
            lines.Add("after " + name + " "
                + band.MinX.ToString(CultureInfo.InvariantCulture) + " "
                + band.MaxX.ToString(CultureInfo.InvariantCulture) + " "
                + Hex(Encoding.UTF8.GetBytes(data.MusicURL)) + " "
                + Hex(Encoding.UTF8.GetBytes(data.MediaURL)));
        }

        return lines;
    }

    // ── The recorded land channel ─────────────────────────────────────────────

    /// <summary>
    /// A land channel that answers stable land objects by position and by id and
    /// gives each one the square bitmap its `ContainsPoint` reads, for the reason
    /// `RegionIdentity.cs` and `ParcelMediaMusic.cs` record. Everything else here
    /// is the pin's own.
    /// </summary>
    private sealed class SipLandChannel : ILandChannel
    {
        private readonly Scene m_scene;
        private readonly List<Band> m_parcels = new();
        private readonly List<string> m_agents = new();
        private readonly List<string> m_updates = new();

        public SipLandChannel(Scene scene)
        {
            m_scene = scene;
        }

        public float BanLineSafeHeight => 100f;

        /// <summary>The first band's land object, which the `owner` section's
        /// part rezzes in and which the install's own checks ask.</summary>
        public ILandObject First => m_parcels.Count > 0 ? m_parcels[0].Land : null;

        /// <summary>The second band's land object.</summary>
        public ILandObject Second => m_parcels.Count > 1 ? m_parcels[1].Land : null;

        /// <summary>
        /// One parcel covering `[minX, maxX)` in integer metres across every Y,
        /// with the square bitmap over those metres set and the nine media and
        /// music fields at the state every section starts from.
        /// </summary>
        public void Add(int minX, int maxX, UUID globalId, UUID owner, UUID group,
            bool groupOwned, uint flags, string name)
        {
            var land = new LandObject(owner, groupOwned, m_scene);
            land.LandData.GlobalID = globalId;
            land.LandData.LocalID = m_parcels.Count;
            land.LandData.GroupID = group;
            land.LandData.Flags = flags;
            land.LandData.Name = name;
            land.LandData.MusicURL = SipStartMusicUrl;
            land.LandData.MediaURL = SipStartMediaUrl;
            land.LandData.MediaID = UUID.Zero;
            land.LandData.MediaAutoScale = 0;
            land.LandData.MediaType = SipStartMediaType;
            land.LandData.MediaDescription = SipStartMediaDesc;
            land.LandData.MediaWidth = SipStartMediaWidth;
            land.LandData.MediaHeight = SipStartMediaHeight;
            land.LandData.MediaLoop = false;
            // The pin's own idiom (`StockRegion.AddParcel`): the square bitmap
            // over the band's metres and nothing else, which is what
            // `ContainsPoint` (399-409) answers from. A fresh land object's
            // bitmap is all false, and without this the walk at 1015 would find
            // nobody over any parcel and the row's live check would record
            // nothing at all.
            land.SetLandBitmap(land.GetSquareLandBitmap(minX, 0, maxX, 256));
            m_parcels.Add(new Band(minX, maxX, land));
        }

        public void Agent(UUID agent, Vector3 at) =>
            m_agents.Add("agent " + agent.ToString() + " "
                + F(at.X) + " " + F(at.Y) + " " + F(at.Z));

        public List<string> Agents() => m_agents.ToList();

        /// <summary>One line per `UpdateLandObject` the run made, which is the
        /// setter's second half at 2064-2065 and 2039-2040.</summary>
        public List<string> Updates() => m_updates.ToList();

        public List<(int MinX, int MaxX, LandData Data)> Bands() =>
            m_parcels.Select(band => (band.MinX, band.MaxX, band.Land.LandData)).ToList();

        private ILandObject At(float x, float y)
        {
            if (float.IsNaN(x) || float.IsNaN(y)) return null;
            var metreX = (int)x;
            var metreY = (int)y;
            // Outside the region is no parcel, as the pin's own lookup answers.
            if (metreX < 0 || metreY < 0 || metreX >= 256 || metreY >= 256) return null;
            foreach (var band in m_parcels)
            {
                if (metreX >= band.MinX && metreX < band.MaxX) return band.Land;
            }

            return null;
        }

        public ILandObject GetLandObject(int x, int y) => At(x, y);

        public ILandObject GetLandObject(float x, float y) => At(x, y);

        public ILandObject GetLandObject(Vector3 position) => At(position.X, position.Y);

        public ILandObject GetLandObjectClippedXY(float x, float y) => At(x, y);

        public ILandObject GetLandObject(int localID) =>
            localID >= 0 && localID < m_parcels.Count ? m_parcels[localID].Land : null;

        public ILandObject GetLandObject(UUID GlobalID)
        {
            foreach (var band in m_parcels)
            {
                if (band.Land.GlobalID == GlobalID) return band.Land;
            }

            return null;
        }

        public List<ILandObject> AllParcels() => m_parcels.Select(band => band.Land).ToList();

        public List<ILandObject> ParcelsNearPoint(Vector3 position) => new();

        public void Clear(bool setupDefaultParcel) => m_parcels.Clear();

        public bool IsForcefulBansAllowed() => false;

        public void UpdateLandObject(int localID, LandData data) =>
            m_updates.Add("update " + localID.ToString(CultureInfo.InvariantCulture));

        public void SendParcelsOverlay(IClientAPI client) { }

        public void ReturnObjectsInParcel(int localID, uint returnType, UUID[] agentIDs,
            UUID[] taskIDs, IClientAPI remoteClient) { }

        public void setParcelObjectMaxOverride(overrideParcelMaxPrimCountDelegate overrideDel) { }

        public void setSimulatorObjectMaxOverride(overrideSimulatorMaxPrimCountDelegate overrideDel) { }

        public void SetParcelOtherCleanTime(IClientAPI remoteClient, int localID, int otherCleanTime) { }

        public void Join(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id) { }

        public void Subdivide(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id) { }

        public void sendClientInitialLandInfo(IClientAPI remoteClient, bool overlay) { }

        public void ClearAllEnvironments() { }

        private readonly record struct Band(int MinX, int MaxX, ILandObject Land);
    }
}