// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// parcel-media-music.txt: Q491's recording of the P4.G10.5 parcel media and
// music row — the four functions `llSetParcelMusicURL`, `llGetParcelMusicURL`,
// `llParcelMediaCommandList` and `llParcelMediaQuery`, whose pin bodies are
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 10886-10894, 10896-10902,
// 10904-11060 and 11062-11098 at Pin10 7dbaf74dd6. Every answer below is the
// pinned Phlox engine's own, said on channel 0 and hex-encoded; nothing here
// is computed by this file.
//
// The lines read:
//
// - `pin <revision>` — the checkout the run built, as every set writes it.
// - `section <name>` — one script's run. `owned` is the part on a parcel it
//   owns with both agents seated, and runs three scripts over that one state
//   in order — `owned-music`, then `owned-commands`, whose writes are
//   `owned-query`'s starting state — so the query battery reads a parcel the
//   command walk wrote. The other four differ from it in one state each:
//   `other-owner` puts the part's band under somebody else, `group-owned`
//   makes it group-owned by the part's owner, `group-id` makes the part's own
//   owner the band's group so the gate's group leg at 11156 is what admits it,
//   and `no-agent` seats nobody.
//   There is no parcel-less section: `PhloxEngine.ParcelAllowsScripts`
//   (1487-1494) answers false for no parcel, so the engine never starts a
//   script on one and the four bodies' nil-land branches cannot be recorded.
//   docs/found/Q491.md records the reading the Rust compare takes instead.
// - `engine <name>` — `InWorldz.Phlox`, the engine the row's reference bodies
//   belong to (D124).
// - `script <sha256 of the run's source>` and `case <name> <sha256 of its
//   statements>` — the source each section ran and the statements each case
//   holds, so an answer cannot be read without the text that produced it.
// - `parcel <minX> <maxX> <globalID> <owner> <group> <groupOwned> <flags>
//   <musicUrl> <mediaUrl> <mediaId> <mediaAutoScale> <mediaType> <mediaDesc>
//   <mediaWidth> <mediaHeight> <mediaLoop>` — one line per band the recorded
//   land channel serves, the state installed before the run. The text fields
//   are hex.
// - `part-owner <uuid>`, `part-position <x> <y> <z>` and `agent <uuid>
//   <stamp>` — the calling part's own owner, the position the parcel lookup
//   truncates, and one line per seated presence with the
//   `currentParcelUUID` it is stamped with, the field the pin's receiver
//   filter compares (11030).
// - `said <channel> <hex>` — one line per chat the run spoke, in order.
//   Channel 0 is the script's own `llSay`; 2147483647 is `DEBUG_CHANNEL`,
//   which `ScriptShoutError` (269-273) speaks through `ShoutError` (658-662),
//   so a refused argument or an unsupported command reads here as its own
//   line beside the case that raised it.
// - `sent update <agent> <url> <textureId> <autoScale> <type> <desc> <width>
//   <height> <loop>` and `sent command <agent> <flags> <commandName>
//   <commandValue> <time>` — one line per `IClientAPI.SendParcelMediaUpdate`
//   (11050) and `SendParcelMediaCommand` (11057) the run made, in order, each
//   read off the presence the pin called it on. The pin's own mock client
//   answers both with an empty body (`TestClient.cs` 1211-1218), so each
//   seated presence carries a recording proxy over its own client and the
//   arguments are the pin's, not this file's.
// - `stored <field> <value>` — one line per `LandData` field the section's
//   band carries afterwards, read off the land object the channel served, so a
//   write the body made and one it skipped both read here.
// - `wake <ms>` and `state <RunState>` — what the engine left: the sleep the
//   last call put on the frozen clock and the run state it left the script in.
//   `wake none` is a run that left none, which is a script waiting, a call the
//   gate refused before its sleep, or `llGetParcelMusicURL` (10896-10902),
//   which runs none.
// - `queue <count>` — the events the tap left.
//
// The clock is the pin's test seam (`Clock.SetSourceForTesting`), frozen and
// moved by hand past every sleep the run leaves, as `Sleeps.cs` (P4.19o) does.
// That is what lets one script carry a whole battery: each case's
// `ScriptSleep(2000)` suspends the script, the run moves the clock past the
// wake the engine itself chose and pumps again, and the next case's say
// follows. Without it every section would hold one call.
//
// The recorded land channel is this file's, for the reason `RegionIdentity.cs`
// records: `SceneHelpers.SetupScene` installs a `TestLandChannel` whose
// `GetLandObject` answers a **fresh** default `LandData` for every position and
// never a null (`TestLandChannel.cs` 85-93), so a write could not be read back
// and every parcel's `GlobalID` would be the zero UUID the receiver filter
// compares against. The channel here serves stable land objects by position and
// by id. `Scene.Permissions` carries the pin's own `DefaultPermissionsModule`
// as well, because `HasParcelPowers`'s last line is `World.Permissions.IsGod`
// (11163) and the handler-less facade answers **true** for everyone
// (`Scene.Permissions.cs` 883-895): without the module the gate admits a parcel
// the owner does not own and the row's own refusal case reads as an admission.
//
// The Rust compare is
// `crates/ferroan-scene/src/frame/tests/parcel_media_music_replay.rs`. It
// drives the four calls through the frame's scene-call channel — the request
// the bridge's shim posts and the frame thread answers (D39) — one case at a
// time, off the `call` lines this recording carries, and compares each case's
// answer, its shout and the stored fields to the lines beside it. The region
// start would park at the first case: the pin's three writing bodies each
// `ScriptSleep(2000)`, and Ferroan's engine serves that sleep for real.
// `owned-music` is replayed through the production region start as well, and
// its first drive is the end-to-end wiring check: its first case cannot sleep,
// so the drive says it and parks on the second case's write, and the answer's
// `sleep_ms` is what parks it.

using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ParcelMediaMusicSet : RecordingSet
    {
        public override string Name => "parcel-media-music";

        public override string Record(string revision, bool yengine) =>
            RunParcelMediaMusic(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("parcel-music.lsl", CaseScript(MusicCases)),
                ("parcel-music-cases.txt", CaseText(MusicCases)),
                ("parcel-commands.lsl", CaseScript(CommandCases)),
                ("parcel-commands-cases.txt", CaseText(CommandCases)),
                ("parcel-query.lsl", CaseScript(QueryCases)),
                ("parcel-query-cases.txt", CaseText(QueryCases)),
            };
    }

    // ── The identifiers the recording pins ────────────────────────────────────
    //
    // These come before the case arrays and not after them because a C# static
    // field initialiser reads the fields the text it builds names in
    // *declaration* order: a `Case[]` initialiser that interpolates a
    // `static readonly UUID` declared below it encodes `default(UUID)`, and the
    // recording then carries the nil key where an agent belongs. The run checks
    // the three agent cases against the constants they name, so reordering this
    // block cannot put that back silently.

    /// <summary>The part's owner: the agent every gate asks about.</summary>
    private static readonly UUID PmmOwner = new("00000000-0000-0000-0000-000000004911");

    /// <summary>An owner that is not the part's, and the group a group-owned band carries.</summary>
    private static readonly UUID PmmOther = new("00000000-0000-0000-0000-000000004912");
    private static readonly UUID PmmHostGroup = new("00000000-0000-0000-0000-000000004913");

    /// <summary>The two parcels' `GlobalID`s, which the receiver filter compares.</summary>
    private static readonly UUID ParcelA = new("00000000-0000-0000-0000-000000004914");
    private static readonly UUID ParcelB = new("00000000-0000-0000-0000-000000004915");

    /// <summary>The two seated agents and one the scene holds no presence for.</summary>
    private static readonly UUID PmmAgentOne = new("00000000-0000-0000-0000-000000004916");
    private static readonly UUID AgentTwo = new("00000000-0000-0000-0000-000000004917");
    private static readonly UUID AgentStray = new("00000000-0000-0000-0000-000000004918");

    /// <summary>The texture the command walk writes, a key no other case uses.</summary>
    private const string TextureKey = "00000000-0000-0000-0000-000000004919";

    /// <summary>The part's name and the position it rezzes at, inside band A.</summary>
    private const string PmmPrimName = "Q491 parcel media prim";
    private static readonly UUID PartUuid = new("00000000-0000-0000-0000-00000000491a");
    private static readonly Vector3 PmmPrimAt = new(12.5f, 12.5f, 23.0f);

    /// <summary>
    /// `ParcelFlags.AllowOtherScripts` (0x2), the bit
    /// `PhloxEngine.ParcelAllowsScripts` (1487-1494) reads: a band the part
    /// rezzes in must be owned by the part or carry it, or the script starts
    /// paused and never runs (`PhloxExecutionScheduler.cs` 404, 592-594).
    /// </summary>
    private const uint AllowOtherScripts = 0x2;

    /// <summary>The stored media state every band starts at: the eight fields
    /// Q661 records and this row reads and writes.</summary>
    private const string StartMusicUrl = "http://oracle.invalid/start";
    private const string StartMediaUrl = "http://oracle.invalid/start-media";
    private const string StartMediaType = "none/none";
    private const string StartMediaDesc = "starting description";
    private const int StartMediaWidth = 100;
    private const int StartMediaHeight = 200;

    // ── The cases ─────────────────────────────────────────────────────────────

    /// <summary>
    /// One case: its name and the statements it runs, indented into the
    /// `state_entry`. Every case says exactly one line on channel 0, which is
    /// what the run counts; a case whose call is refused runs no sleep and says
    /// at once, and one whose call sleeps is resumed by the run moving the
    /// frozen clock past the wake.
    /// </summary>
    private readonly record struct Case(string Name, string Statements);

    /// <summary>The statements one command case holds, or the empty text for a
    /// name no case carries, which the run's own check then reports.</summary>
    private static string CaseStatements(string name)
    {
        foreach (var one in CommandCases)
            if (one.Name == name) return one.Statements;
        return "";
    }

    /// <summary>One indented statement.</summary>
    private static string PmmStep(string statement) => "        " + statement + ";";

    /// <summary>A case that says one expression and nothing else.</summary>
    private static Case Says(string name, string expression) =>
        new(name, PmmStep($"llSay(0, \"{name} \" + {expression});"));

    /// <summary>
    /// A case that runs <paramref name="calls"/> and then says
    /// <paramref name="expression"/>, which is the shape every write case has.
    /// </summary>
    private static Case Then(string name, string[] calls, string expression)
    {
        var sb = new StringBuilder();
        foreach (var call in calls) sb.Append(PmmStep(call)).Append('\n');
        sb.Append(PmmStep($"llSay(0, \"{name} \" + {expression});"));
        return new Case(name, sb.ToString());
    }

    /// <summary>
    /// The read-back every command case says after its writes: the six stored
    /// fields the query answers, in one list. The recording therefore carries
    /// the after-state of each write and not only of the section's last one,
    /// which is what lets the Rust compare catch a field written wrong and
    /// overwritten by a later case. Auto-scale and loop are not queryable
    /// codes; the section's `sent update` lines carry them.
    /// </summary>
    private const string ReadBack =
        "llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_URL,"
        + " PARCEL_MEDIA_COMMAND_TEXTURE, PARCEL_MEDIA_COMMAND_TYPE,"
        + " PARCEL_MEDIA_COMMAND_DESC, PARCEL_MEDIA_COMMAND_SIZE]), \"|\")";

    private static string Dump(string query) => $"llDumpList2String({query}, \",\")";

    // ── The call lines ────────────────────────────────────────────────────────

    /// <summary>
    /// One `call` line per call a case makes, in the order the script makes
    /// them. The Rust compare drives the frame's scene-call channel with these
    /// rather than running the script: the pin's three writing bodies each
    /// `ScriptSleep(2000)`, so a region start of a whole battery parks at its
    /// first case and the rest never run. The last line's answer is the one the
    /// case's `llSay` renders, so the two lines together carry the case's whole
    /// effect and its answer.
    ///
    /// <c>render</c> is how the answer becomes the said text: <c>raw</c> is the
    /// answer's own text or nothing for a void, <c>list</c> is LSL's
    /// <c>(string)</c> rendering of a list, and <c>dump:&lt;sep&gt;</c> is
    /// <c>llDumpList2String</c> over the answer with the separator named. The
    /// argument is <c>-</c> for none, <c>s:&lt;hex&gt;</c> for a text, and
    /// <c>list:</c> followed by <c>;</c>-separated elements: <c>n:</c> an
    /// <c>PARCEL_MEDIA_COMMAND_*</c> constant the engine declares, <c>v:</c> a
    /// numeric literal as written (so `1.5` stays a float and `512` an
    /// integer, as LSL types them), and <c>s:&lt;hex&gt;</c> a string.
    /// </summary>
    private static string[] PmmCallLines(Case case_)
    {
        var lines = new List<string>();
        foreach (var raw in case_.Statements.Split('\n'))
        {
            string statement = raw.Trim();
            if (statement.EndsWith(";", StringComparison.Ordinal))
            {
                statement = statement.Substring(0, statement.Length - 1).Trim();
            }

            if (statement.Length == 0)
            {
                continue;
            }

            if (statement.StartsWith("llSay(", StringComparison.Ordinal))
            {
                string rendered = PmmSayLine(statement);
                if (rendered.Length > 0)
                {
                    lines.Add(rendered);
                }

                continue;
            }

            lines.Add(PmmCall(statement, "raw"));
        }

        return lines.ToArray();
    }

    /// <summary>The call line of the expression a case's `llSay` renders.</summary>
    private static string PmmSayLine(string statement)
    {
        int plus = statement.IndexOf("\" + ", StringComparison.Ordinal);
        Require(plus >= 0, "a case's say has no expression: " + statement);
        int close = statement.LastIndexOf(')');
        Require(close > plus + 4, "a case's say is not closed: " + statement);
        string expression = statement.Substring(plus + 4, close - (plus + 4)).Trim();
        if (expression.StartsWith("\"", StringComparison.Ordinal))
        {
            // A case that says a literal of its own; every case in this set
            // says one of the four answers, and the write cases say the read
            // back below.
            return string.Empty;
        }

        string render = "raw";
        if (expression.StartsWith("(string)", StringComparison.Ordinal))
        {
            render = "list";
            expression = expression.Substring("(string)".Length).Trim();
        }
        else if (expression.StartsWith("llDumpList2String(", StringComparison.Ordinal))
        {
            const string name = "llDumpList2String(";
            string[] parts = PmmSplit(expression.Substring(
                name.Length, expression.LastIndexOf(')') - name.Length)).ToArray();
            Require(parts.Length == 2, "a dump takes a list and a separator: " + expression);
            render = "dump:" + PmmUnquote(parts[1].Trim());
            expression = parts[0].Trim();
        }

        return PmmCall(expression, render);
    }

    /// <summary>One of the four names this row binds, as a `call` line.</summary>
    private static string PmmCall(string call, string render)
    {
        foreach (var name in new[]
                 {
                     "llGetParcelMusicURL", "llSetParcelMusicURL",
                     "llParcelMediaCommandList", "llParcelMediaQuery",
                 })
        {
            if (!call.StartsWith(name + "(", StringComparison.Ordinal))
            {
                continue;
            }

            Require(call.EndsWith(")", StringComparison.Ordinal), "a call is not closed: " + call);
            string body = call.Substring(name.Length + 1, call.Length - name.Length - 2);
            string[] args = body.Trim().Length == 0
                ? Array.Empty<string>()
                : PmmSplit(body).ToArray();
            int wanted = name == "llGetParcelMusicURL" ? 0 : 1;
            Require(args.Length == wanted, $"{name} takes {wanted} argument(s): {call}");
            if (wanted == 0)
            {
                return $"call {name} {render} -";
            }

            string arg = args[0].Trim();
            if (name == "llSetParcelMusicURL")
            {
                return $"call {name} {render} "
                    + "s:" + Hex(Encoding.UTF8.GetBytes(PmmUnquote(arg)));
            }

            Require(
                arg.StartsWith("[") && arg.EndsWith("]"),
                $"the list argument is a list literal: {arg}");
            var items = new List<string>();
            foreach (string part in PmmSplit(arg.Substring(1, arg.Length - 2)))
            {
                string item = part.Trim();
                if (item.Length == 0)
                {
                    continue;
                }

                if (item.StartsWith("\"", StringComparison.Ordinal))
                {
                    items.Add("s:" + Hex(Encoding.UTF8.GetBytes(PmmUnquote(item))));
                }
                else if (item.StartsWith("PARCEL_MEDIA_COMMAND_", StringComparison.Ordinal))
                {
                    items.Add("n:" + item);
                }
                else
                {
                    Require(
                        double.TryParse(item, NumberStyles.Float, CultureInfo.InvariantCulture,
                            out _),
                        $"an unknown list element: {item}");
                    items.Add("v:" + item);
                }
            }

            return $"call {name} {render} list:" + string.Join(";", items);
        }

        Require(false, "a statement is not one of the four calls: " + call);
        return string.Empty;
    }

    /// <summary>Split on the commas at bracket depth zero, outside a string.</summary>
    private static List<string> PmmSplit(string text)
    {
        var parts = new List<string>();
        int depth = 0;
        bool quoted = false;
        int start = 0;
        for (int index = 0; index < text.Length; index++)
        {
            char c = text[index];
            if (quoted)
            {
                if (c == '\\')
                {
                    index++;
                }
                else if (c == '"')
                {
                    quoted = false;
                }

                continue;
            }

            switch (c)
            {
                case '"':
                    quoted = true;
                    break;
                case '[':
                case '(':
                    depth++;
                    break;
                case ']':
                case ')':
                    depth--;
                    break;
                case ',' when depth == 0:
                    parts.Add(text.Substring(start, index - start));
                    start = index + 1;
                    break;
            }
        }

        Require(!quoted, "a string literal is not closed: " + text);
        parts.Add(text.Substring(start));
        return parts;
    }

    /// <summary>A quoted LSL string's value, with its escapes undone.</summary>
    private static string PmmUnquote(string text)
    {
        Require(
            text.Length >= 2 && text.StartsWith("\"") && text.EndsWith("\""),
            "a string argument is quoted: " + text);
        var sb = new StringBuilder();
        for (int index = 1; index < text.Length - 1; index++)
        {
            if (text[index] == '\\' && index + 1 < text.Length - 1)
            {
                sb.Append(text[index + 1]);
                index++;
            }
            else
            {
                sb.Append(text[index]);
            }
        }

        return sb.ToString();
    }

    /// <summary>
    /// The music URL pair and the query over the stored fields. Phlox stores
    /// what it is given and validates no URL, so a relative text and a blank
    /// one are both stored as written; YEngine's `SetMusicUrl`
    /// (`LandObject.cs` 2047-2066) refuses the first through
    /// `new Uri(url, UriKind.Absolute)` and empties the second, and the two
    /// readings differ here and the recording holds the pin's.
    /// </summary>
    private static readonly Case[] MusicCases =
    {
        Says("get-start", "llGetParcelMusicURL()"),
        Then("set-relative", new[] { "llSetParcelMusicURL(\"not a url\")" }, "llGetParcelMusicURL()"),
        Then("set-blank", new[] { "llSetParcelMusicURL(\"   \")" }, "llGetParcelMusicURL()"),
        Then("set-empty", new[] { "llSetParcelMusicURL(\"\")" }, "llGetParcelMusicURL()"),
        Then("set-stream", new[] { "llSetParcelMusicURL(\"http://oracle.invalid/stream\")" },
            "llGetParcelMusicURL()"),
        Says("query-url", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_URL])")),
        Says("query-desc", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_DESC])")),
        Says("query-texture", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TEXTURE])")),
        Says("query-type", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TYPE])")),
        // The size arm adds two integers (11085-11086), where YEngine's adds
        // two strings (`LSL_Api.cs` 14313-14314).
        Says("query-size", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_SIZE])")),
        Says("query-mixed", Dump(
            "llParcelMediaQuery([PARCEL_MEDIA_COMMAND_URL, PARCEL_MEDIA_COMMAND_SIZE, PARCEL_MEDIA_COMMAND_TYPE])")),
        // The list's own rendering, which shows the two integers beside the
        // three texts and is what an LSL script reading the answer sees.
        Says("query-brackets", "(string)llParcelMediaQuery([PARCEL_MEDIA_COMMAND_SIZE, PARCEL_MEDIA_COMMAND_URL])"),
        // An empty argument list answers the empty list and still sleeps
        // (11096), which the wake line of the last case reads.
        Says("query-empty", Dump("llParcelMediaQuery([])")),
        // A code the enum has no arm for: `NotImplemented` (11090-11091), whose
        // text names the command the way the pin's `Enum.Parse(...).ToString()`
        // did — the name for one of the thirteen and the number for anything
        // else.
        Says("query-unsupported", Dump("llParcelMediaQuery([13])")),
        Says("query-negative", Dump("llParcelMediaQuery([-1])")),
    };

    /// <summary>
    /// The command walk: one case per command the enum names, the combined
    /// walk, the four agent shapes and the refusals the body shouts at. Each
    /// case is followed by nothing of its own — the query battery in
    /// `owned-query` reads what the walk stored.
    /// </summary>
    private static readonly Case[] CommandCases =
    {
        Then("cmd-empty", new[] { "llParcelMediaCommandList([])" }, ReadBack),
        Then("cmd-stop", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_STOP])" }, ReadBack),
        Then("cmd-pause", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_PAUSE])" }, ReadBack),
        Then("cmd-unload", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_UNLOAD])" }, ReadBack),
        // Play and Loop are the two arms that set the loop byte and ask for the
        // update; with no argument arm they store the fields they started from
        // and send an update carrying them, Loop setting the byte and Play
        // clearing it.
        Then("cmd-play", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_PLAY])" }, ReadBack),
        Then("cmd-loop", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_LOOP])" }, ReadBack),
        Then("cmd-url", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_URL, \"http://oracle.invalid/cmd\"])" }, ReadBack),
        Then("cmd-texture", new[] { $"llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_TEXTURE, \"{TextureKey}\"])" }, ReadBack),
        // An unparseable texture is the zero key, not a refusal (10963-10964).
        Then("cmd-texture-bad", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_TEXTURE, \"not-a-key\"])" }, ReadBack),
        // The time arm sets no `update` (10971-10978), so a list carrying only
        // it stores nothing and sends no update.
        Then("cmd-time", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_TIME, 1.5])" }, ReadBack),
        Then("cmd-auto-align", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_AUTO_ALIGN, 1])" }, ReadBack),
        // The pin asks for an integer and takes `== 1`, so any other integer
        // clears the bit (10982).
        Then("cmd-auto-align-zero", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_AUTO_ALIGN, 7])" }, ReadBack),
        Then("cmd-type", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_TYPE, \"audio/mpeg\"])" }, ReadBack),
        Then("cmd-desc", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_DESC, \"the song\"])" }, ReadBack),
        Then("cmd-size", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_SIZE, 512, 256])" }, ReadBack),
        // Size's two-element test is `(i + 2) < Length` (11004), so a lone
        // width is not consumed as the arm's argument: the walk moves one and
        // the width itself becomes the next *command code*, which the `default`
        // arm answers with its own NotImplemented shout. The recording carries
        // that second shout, and the Rust match has to make the same two moves.
        Then("cmd-size-short", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_SIZE, 512])" }, ReadBack),
        Then("cmd-size-bad-second", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_SIZE, 512, \"x\"])" }, ReadBack),
        Then("cmd-size-bad-first", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_SIZE, \"x\", 256])" }, ReadBack),
        // The wrong argument type at the seven arms that take one argument, each
        // shouting its own text; the two SIZE arms shout theirs above. Nine in
        // all — 10938, 10954, 10967, 10975, 10983, 10991, 10999, 11010 and
        // 11012 — and all nine are recorded now. The agent's is the one of the
        // nine with no trailing period and the pin's own at 10938 has none
        // either, where 10954, 10967, 10975, 10983, 10991, 10999, 11010 and
        // 11012 each end in one, so the asymmetry is the pin's and not this
        // transcription's. docs/found/Q491.md records the three that were
        // transcribed and unrecorded until the thirteenth self-review asked.
        Then("cmd-url-bad-arg", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_URL, 5])" }, ReadBack),
        Then("cmd-time-bad-arg", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_TIME, \"x\"])" }, ReadBack),
        Then("cmd-auto-align-bad-arg", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_AUTO_ALIGN, \"x\"])" }, ReadBack),
        Then("cmd-type-bad-arg", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_TYPE, 5])" }, ReadBack),
        Then("cmd-agent-bad-arg", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_AGENT, 5])" }, ReadBack),
        Then("cmd-texture-bad-arg", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_TEXTURE, 5])" }, ReadBack),
        Then("cmd-desc-bad-arg", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_DESC, 5])" }, ReadBack),
        // A command the enum does not name: the `default` arm's
        // `NotImplemented` (11016-11019).
        Then("cmd-unsupported", new[] { "llParcelMediaCommandList([13])" }, ReadBack),
        Then("cmd-unsupported-high", new[] { "llParcelMediaCommandList([99])" }, ReadBack),
        // The named agent. `agent-one` is seated and stamped on this parcel, so
        // it is the one receiver and nothing is written to the land;
        // `agent-two` is stamped on the other band, so the filter refuses it
        // and nothing is sent at all; `stray` names an agent the scene holds no
        // presence for, so `presence` stays null, the walk branch runs and the
        // land is written.
        Then("cmd-agent-one", new[] { $"llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_AGENT, \"{PmmAgentOne}\", PARCEL_MEDIA_COMMAND_STOP])" }, ReadBack),
        Then("cmd-agent-two", new[] { $"llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_AGENT, \"{AgentTwo}\", PARCEL_MEDIA_COMMAND_STOP])" }, ReadBack),
        Then("cmd-agent-stray", new[] { $"llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_AGENT, \"{AgentStray}\", PARCEL_MEDIA_COMMAND_STOP])" }, ReadBack),
        Then("cmd-agent-bad-key", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_AGENT, \"not-a-key\", PARCEL_MEDIA_COMMAND_STOP])" }, ReadBack),
        // The agent arm with no next element skips its test entirely (10931),
        // so the walk runs and writes.
        Then("cmd-agent-alone", new[] { "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_AGENT])" }, ReadBack),
        // The time arm's float at a magnitude .NET renders in exponent form:
        // `F(float)` is `ToString("R")` and writes `1E+20`, where Rust's
        // `Display` writes the expanded decimal. `1.0e20` is one
        // `FLOAT_LITERAL` in the pin's grammar (`LSL.g4` 277-286) and the `v:`
        // element carries the literal as written, so both sides read the same
        // number and the comparison is over the rendering and not the value.
        // It stands before the whole walk so the walk stays the section's last
        // case and its two sends stay the section's last two.
        Then("cmd-time-exponent", new[]
        {
            "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_TIME, 1.0e20, PARCEL_MEDIA_COMMAND_STOP])",
        }, ReadBack),
        // The whole walk in one list: every argument arm but the agent's, in
        // the order the enum names them, with the time arm's `update` left
        // false and the loop arm's byte the last to set it.
        Then("cmd-walk", new[]
        {
            "llParcelMediaCommandList([PARCEL_MEDIA_COMMAND_URL, \"http://oracle.invalid/walk\","
            + $" PARCEL_MEDIA_COMMAND_TEXTURE, \"{TextureKey}\","
            + " PARCEL_MEDIA_COMMAND_TYPE, \"audio/ogg\","
            + " PARCEL_MEDIA_COMMAND_DESC, \"walked\","
            + " PARCEL_MEDIA_COMMAND_SIZE, 640, 480,"
            + " PARCEL_MEDIA_COMMAND_AUTO_ALIGN, 1,"
            + " PARCEL_MEDIA_COMMAND_TIME, 2.25,"
            + " PARCEL_MEDIA_COMMAND_LOOP])",
        }, ReadBack),
    };

    /// <summary>
    /// The query's own battery over the state the command walk left: the five
    /// arms on a written parcel, several codes in one list in the order asked,
    /// the empty list, the one code the enum does not name, the eight named
    /// codes the query has no arm for, the seven *strings* standing where a
    /// code belongs, and the three rows beside them — two more strings and one
    /// float — that tell `Util.Encoding.CastToInt` (`Encoding.cs` 45-83) and
    /// `Util.LslConvert.FloatToInteger` (`LslConvert.cs` 22-26), the two
    /// functions a code element actually reaches through
    /// `LSLList.GetLSLIntegerItem` (`LSLList.cs` 414-435), from the readings
    /// the first draft of the row transcribed.
    /// </summary>
    private static readonly Case[] QueryCases =
    {
        Says("q-after-write-url", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_URL])")),
        Says("q-after-write-size", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_SIZE])")),
        Says("q-after-write-texture", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TEXTURE])")),
        Says("q-after-write-type", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TYPE])")),
        Says("q-after-write-desc", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_DESC])")),
        // Several codes in one list, in the order asked, so a walk that
        // answered one per call or dropped an arm reads differently.
        Says("q-order", Dump(
            "llParcelMediaQuery([PARCEL_MEDIA_COMMAND_DESC, PARCEL_MEDIA_COMMAND_URL,"
            + " PARCEL_MEDIA_COMMAND_SIZE, PARCEL_MEDIA_COMMAND_TYPE, PARCEL_MEDIA_COMMAND_TEXTURE])")),
        // A code the enum does not name shouts and adds nothing, so the list
        // stays as long as the arms that answered.
        Says("q-unsupported-mixed", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_URL, 99])")),
        Says("q-empty", Dump("llParcelMediaQuery([])")),
        // A named code the query has no arm for. Its `default` renders the
        // enum's name and not its number, through the same
        // `((ParcelMediaCommandEnum)…).ToString()` the pin's send recorder
        // renders a `sent command` line's name with (11090-11091). Every other
        // default-arm shout this recording carries is an unnamed code answering
        // its own number and never a name, so these eight are its only
        // measurement of the name-versus-number rendering, and they are all of
        // it that a pin path can reach: the walk has an arm for all thirteen
        // (10925-11021) and the query for five (11074-11086), which leaves
        // exactly these. (The enumeration this sentence used to carry — 13, -1,
        // 99 and the walk's 512 — was already incomplete when the code rows
        // joined the recording, and a regeneration moves it again; the logic it
        // served is what survives.)
        Says("q-named-stop", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_STOP])")),
        Says("q-named-pause", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_PAUSE])")),
        Says("q-named-play", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_PLAY])")),
        Says("q-named-loop", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_LOOP])")),
        Says("q-named-time", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TIME])")),
        Says("q-named-agent", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_AGENT])")),
        Says("q-named-unload", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_UNLOAD])")),
        Says("q-named-auto-align", Dump("llParcelMediaQuery([PARCEL_MEDIA_COMMAND_AUTO_ALIGN])")),
        // A *string* where a code belongs. The walk's list is
        // `InWorldz.Phlox.Types.LSLList`, whose `GetLSLIntegerItem`
        // (LSLList.cs 414-435) hands it to `Util.Encoding.CastToInt`
        // (Encoding.cs 45-83): one leading '+' comes off, the regex
        // `(^[ ]*0[xX][0-9A-Fa-f][0-9A-Fa-f]*)|(^[ ]*-?[0-9][0-9]*)` takes a
        // hex or decimal run, `int.Parse` answers the value — the hex parse
        // reinterprets the 32 bits, so the high half wraps — an overflow
        // answers -1 and a string no arm matches reads 0. These seven are the
        // rows the first draft of this row also carried: the draft transcribed
        // the `LSLInteger` constructor's scanner (LSL_Types.cs 2574-2658)
        // instead — a different class's constructor — and the two agree on
        // every one of these seven, which is why the recording passed over
        // the scanner for ten rounds. The query is the body that shows them,
        // because the codes it answers are five of the thirteen and every
        // other code shouts its own name or number: `"0x1F"` reads 31,
        // `"2147483648"` and `"0xFFFFFFFF"` both read -1, `"abc"` and `""`
        // both read 0 — which is `Stop` and not `Url`, the enum running 0 to
        // 12 — `"7x"` reads 7 and so shouts `Agent`, and a real tab reads 0
        // where a `trim` would have read 7 and shouted `Agent` instead. The
        // three rows beside them are the three the repair added
        // (docs/found/Q491.md bullet 42).
        Says("q-code-hex", Dump("llParcelMediaQuery([\"0x1F\"])")),
        Says("q-code-overflow", Dump("llParcelMediaQuery([\"2147483648\"])")),
        // The hex arm reinterprets the 32 bits: 4294967295 wraps to -1, and
        // the `OverflowException` the catch at 76-79 takes is reserved for
        // runs past eight significant digits — the .NET 10 probe that settled
        // it is docs/found/Q491.md bullet 42's — so the row's -1 is the same
        // -1 `"2147483648"` answers through its decimal overflow. The first
        // draft told this row through the scanner's `uint` accumulation and
        // its unchecked `(int)` at 2614, which wraps the same bits to the same
        // -1 — two readings, one answer, and the row records the answer; a
        // second draft of this comment then told it through the catch, and the
        // probe falsified that too — no throw occurs at eight digits.
        Says("q-code-uint-cast", Dump("llParcelMediaQuery([\"0xFFFFFFFF\"])")),
        Says("q-code-text", Dump("llParcelMediaQuery([\"abc\"])")),
        Says("q-code-empty", Dump("llParcelMediaQuery([\"\"])")),
        Says("q-code-trailing", Dump("llParcelMediaQuery([\"7x\"])")),
        // A real tab, which is not U+0020: the regex's `[ ]` matches no other
        // character, neither arm matches and no match reads 0 (59-62) — which
        // the query has no arm for, so the shout names `Stop` and the answer
        // stays empty. A `trim` would read 7 and shout `Agent` in its place.
        // (A first draft of this comment ended "the answer is the url"; the
        // recording's own line above falsifies it — code 0 has no query arm.)
        Says("q-code-tab", Dump("llParcelMediaQuery([\"\t7\"])")),
        // The three rows the repair added. `"-2147483648"` parses as itself
        // where the scanner's checked accumulation overflowed to -1 — a row
        // that tells the two functions apart; `"0x80000000"` is the high half
        // the hex parse wraps to `int.MinValue`, which the scanner's
        // unchecked `(int)` answers the same way, so the row pins the wrap
        // rule and not a divergence — it is the row that caught the port's
        // first probe table answering -1 through a catch that never fires
        // (docs/found/Q491.md bullet 42); and `3.0e9` is a float element,
        // which `LSLList.GetLSLIntegerItem` reads through
        // `Util.LslConvert.FloatToInteger` (LslConvert.cs 22-26): the guard
        // answers `int.MinValue` where a saturating cast answers 2147483647 —
        // a row that tells the float arm apart. The query's `default` arm
        // renders each code, so each reads off its own shout.
        Says("q-code-neg-min", Dump("llParcelMediaQuery([\"-2147483648\"])")),
        Says("q-code-hex-sign-bit", Dump("llParcelMediaQuery([\"0x80000000\"])")),
        Says("q-code-float-overflow", Dump("llParcelMediaQuery([3.0e9])")),
        // The three rows the convergence review added, so the hex arm's whole
        // boundary is answered by the pin in this recording rather than resting
        // on a probe table whose measurements lived at a scratch path the
        // worktree does not outlive (docs/found/Q491.md bullet 42). Each row
        // tells one wrong reading of the boundary apart from the pin:
        // `"0x89ABCDEF"` is the high half wrapping at a value the sign bit does
        // not cover — -1985229329, where a rule reading the overflow as
        // `value > i32::MAX` answers -1; `"0x0000000080000000"` skips its
        // leading zeros and still wraps to `int.MinValue`, where a digit count
        // that includes them answers -1 through the catch; and
        // `"0x100000000"` is the nine significant digits the catch at
        // `Encoding.cs` 76-79 does take — -1, the hex side of `"2147483648"`'s
        // decimal overflow row, and -1 rather than the 0 a wrap-everything
        // rule answers. The query's `default` arm renders each code, so each
        // reads off its own shout.
        Says("q-code-hex-high-value", Dump("llParcelMediaQuery([\"0x89ABCDEF\"])")),
        Says("q-code-hex-leading-zeros", Dump("llParcelMediaQuery([\"0x0000000080000000\"])")),
        Says("q-code-hex-overflow", Dump("llParcelMediaQuery([\"0x100000000\"])")),
    };

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>Q491's recording: the `owned` group over one state and the five
    /// sections that differ from it in one.</summary>
    private static string RunParcelMediaMusic(string revision, bool yengine)
    {
        Require(!yengine, "the parcel media recording runs Phlox only, and YEngine is up on the scene");
        // The three agent cases interpolate a uuid, and an initialiser reads a
        // `static readonly` field declared below the array as `default(UUID)`.
        // Each is checked against the constant it names.
        Require(CaseStatements("cmd-agent-one").Contains(PmmAgentOne.ToString()),
            "cmd-agent-one does not name PmmAgentOne: the case is missing, or its "
            + "array read a `static readonly` field declared below it as the nil key");
        Require(CaseStatements("cmd-agent-two").Contains(AgentTwo.ToString()),
            "cmd-agent-two does not name AgentTwo: the case is missing, or its "
            + "array read a `static readonly` field declared below it as the nil key");
        Require(CaseStatements("cmd-agent-stray").Contains(AgentStray.ToString()),
            "cmd-agent-stray does not name AgentStray: the case is missing, or its "
            + "array read a `static readonly` field declared below it as the nil key");
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        // The engine clock is the pin's own test seam
        // (`Clock.SetSourceForTesting`), frozen and moved by hand past each
        // wake: every writing body ends in `ScriptSleep(2000)`, so a real clock
        // would take minutes over a battery and read a different wake on every
        // run. `Sleeps.cs` is the same seam over the same wake.
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(
            () => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            // The three scripts share one harness, so the command walk's writes
            // are the query battery's starting state.
            RunGroup(yengine, "owned", new[]
            {
                ("owned-music", MusicCases, PmmOwned),
                ("owned-commands", CommandCases, PmmOwned),
                ("owned-query", QueryCases, PmmOwned),
            }, ref now, sb);

            RunGroup(yengine, "other-owner",
                new[] { ("other-owner", MusicCases, PmmStateOther) }, ref now, sb);
            RunGroup(yengine, "group-owned",
                new[] { ("group-owned", MusicCases, PmmGroup) }, ref now, sb);
            RunGroup(yengine, "group-id",
                new[] { ("group-id", MusicCases, PmmGroupId) }, ref now, sb);
            RunGroup(yengine, "no-agent",
                new[] { ("no-agent", CommandCases, PmmNoAgent) }, ref now, sb);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>
    /// One state's sections. `RunGroup` builds one harness per group, so the
    /// three `owned` sections run in order over one scene and each of the other
    /// four states runs its single section on a harness of its own. Every
    /// state carries the two bands, because a script only runs where
    /// `PhloxEngine.ParcelAllowsScripts` (1487-1494) allows one and that
    /// answers false for no parcel: a parcel-less region could never start the
    /// battery the four bodies' nil-land branches read. docs/found/Q491.md
    /// records what follows from that.
    ///
    /// `PartOwner` is the owner the part the script runs in carries, which is
    /// the `user` every gate asks about. It is `PmmOwner` in four states and
    /// `PmmHostGroup` in the fifth, and that one difference is what puts a call
    /// past the owner test at 11153 and onto the group leg at 11156.
    /// </summary>
    private readonly record struct SectionState(
        string Name, bool OtherOwner, bool GroupOwned, bool SeatAgents, UUID PartOwner);

    private static SectionState PmmOwned => new("owned", false, false, true, PmmOwner);
    private static SectionState PmmStateOther => new("other-owner", true, false, true, PmmOwner);
    private static SectionState PmmGroup => new("group-owned", false, true, true, PmmOwner);
    private static SectionState PmmNoAgent => new("no-agent", false, false, false, PmmOwner);

    /// <summary>
    /// The state that reaches `HasParcelPowers`'s group leg. Band A is group-owned
    /// by <see cref="PmmHostGroup"/> and owned by <see cref="PmmOther"/>, and the
    /// part is owned by <see cref="PmmHostGroup"/> too, so `land.OwnerID == user`
    /// at 11153 is false and `land.GroupID == user` at 11156 is what admits the
    /// call. The membership leg at 11157 stays unreachable here: it asks
    /// `World.RequestModuleInterface<IGroupsModule>()` (11169), and the harness
    /// registers no groups module, so the `?.` answers null and
    /// `HasGroupPower` returns false at 11170. That is a fact about this
    /// harness and not about the leg: docs/found/Q491.md records both, and its
    /// bullet 29 names the fake the pin's own test tree already carries and the
    /// one line a recorded case would need the recording to grow.
    /// </summary>
    private static SectionState PmmGroupId => new("group-id", true, true, true, PmmHostGroup);

    /// <summary>
    /// One group: the harness its sections share, the state installed on it,
    /// the part built and one script rez'd into it per section. A group whose
    /// sections share the harness runs them in order over one scene, which is
    /// what makes `owned-query` read what `owned-commands` stored; the others
    /// run one section each and so share nothing.
    /// </summary>
    private static void RunGroup(
        bool yengine, string group, (string Section, Case[] Cases, SectionState State)[] runs,
        ref ulong now, StringBuilder sb)
    {
        using var h = Harness(yengine);
        var state = runs[0].State;
        var channel = Install(h, state);
        var sent = new List<string>();
        if (state.SeatAgents) SeatAgents(h, channel, sent);
        var part = PmmAddScriptPart(h, state.PartOwner);
        foreach (var (section, cases, _) in runs)
        {
            // The sends and the says are one list over the group, so each
            // section records the ones its own run made and not the ones
            // before it.
            int from = sent.Count;
            int say_from = h.SaidOn.Count;
            sb.Append(RunScript(h, section, part, cases, channel, sent, from, say_from, ref now));
        }
    }

    // ── One script's run ──────────────────────────────────────────────────────

    /// <summary>
    /// One `parcel` line per band: the band's two bounds, the land object's
    /// identity and its `ParcelFlags` word, and the nine media and music fields
    /// the four bodies read and write. The order is the channel's, so a replay
    /// installs the bands in the order the recording names them and compares
    /// the `stored` groups back in it.
    /// </summary>
    private static List<string> PmmParcelLines(ParcelLandChannel channel)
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
                + PmmBoolText(data.IsGroupOwned) + " "
                + data.Flags.ToString(CultureInfo.InvariantCulture) + " "
                + Hex(Encoding.UTF8.GetBytes(data.MusicURL)) + " "
                + Hex(Encoding.UTF8.GetBytes(data.MediaURL)) + " "
                + data.MediaID.ToString() + " "
                + data.MediaAutoScale.ToString(CultureInfo.InvariantCulture) + " "
                + Hex(Encoding.UTF8.GetBytes(data.MediaType)) + " "
                + Hex(Encoding.UTF8.GetBytes(data.MediaDescription)) + " "
                + data.MediaWidth.ToString(CultureInfo.InvariantCulture) + " "
                + data.MediaHeight.ToString(CultureInfo.InvariantCulture) + " "
                + PmmBoolText(data.MediaLoop));
        }

        return lines;
    }

    /// <summary>
    /// One script over one harness: rez it, pump past every sleep the frozen
    /// clock leaves, and write the section's head, its says, its sends, its
    /// stored fields, its wake and its queue.
    /// </summary>
    private static string RunScript(
        SchedulerHarness h, string section, SceneObjectPart part, Case[] cases,
        ParcelLandChannel channel, List<string> sent, int from, int say_from,
        ref ulong now)
    {
        // The state the section starts from, read before the run. The three
        // `owned` sections share one harness, so a band read after the run
        // carries the writes the sections before it made and the replay would
        // install a state the section never started from; the `stored` lines at
        // the foot of the section carry what it leaves behind.
        var parcels = PmmParcelLines(channel);
        // The channel-0 says already in the harness, which is not the same
        // index as `say_from`: the list carries the DEBUG_CHANNEL shouts too,
        // and the settle test counts one and the recorder skips the other.
        int zero_before = h.SaidOn.Count(pair => pair.Channel == 0);
        string source = CaseScript(cases);
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);

        // Pump until every case has said and the script is waiting, moving the
        // frozen clock past each sleep the run leaves. The advance is the wake
        // the engine itself chose, read off the script's state, and not one
        // this file typed; the wall-clock cap is `Cap`, as every other run's
        // is, and a pass that did nothing sleeps a millisecond the way
        // `PumpUntil` does.
        var until = DateTime.UtcNow + Cap;
        bool settled = false;
        while (!settled)
        {
            if (DateTime.UtcNow >= until) break;
            bool pending = tap.Pass();
            string phase = h.RunStateOf(item);
            if (phase == "Sleeping")
            {
                // The wake the engine itself chose, read off the script's own
                // state and not one this file typed, and a pump so the
                // scheduler serves it.
                var rs = (RuntimeState)h.StateOf(item);
                ulong clock = InWorldz.Phlox.Util.Clock.Now;
                now = (rs.NextWakeup > clock ? rs.NextWakeup : clock) + 1;
                tap.PumpFor(TimeSpan.FromMilliseconds(5));
                continue;
            }
            settled = h.SaidOn.Count(pair => pair.Channel == 0)
                    >= zero_before + cases.Length
                && phase == "Waiting";
            if (!settled && !pending) Thread.Sleep(1);
        }
        Require(settled, "the script did not settle: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(200));

        var sb = new StringBuilder();
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Require(h.Engine.Name == "InWorldz.Phlox", "the recording ran on " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (var case_ in cases)
        {
            Line(sb, "case " + case_.Name + " "
                + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(case_.Statements))));
            // The calls the Rust compare drives, in the order the script makes
            // them; the last one's answer is the case's said line.
            foreach (string call in PmmCallLines(case_)) Line(sb, call);
        }
        foreach (var line in parcels) Line(sb, line);
        Line(sb, "part-owner " + part.OwnerID.ToString());
        Line(sb, "part-position " + F(part.AbsolutePosition.X) + " " + F(part.AbsolutePosition.Y)
            + " " + F(part.AbsolutePosition.Z));
        foreach (var line in channel.Agents()) Line(sb, line);
        foreach (var (chatChannel, message) in h.SaidOn.Skip(say_from))
        {
            Line(sb, "said " + chatChannel.ToString(CultureInfo.InvariantCulture) + " "
                + Hex(Encoding.UTF8.GetBytes(message)));
        }
        foreach (var line in sent.Skip(from)) Line(sb, line);
        // The stored fields, read off the land object the channel served, so a
        // write the body made and one it skipped both read.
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
            Line(sb, "stored media-loop " + PmmBoolText(data.MediaLoop));
        }
        (string wake, string state) = PmmSleepRead(h, item);
        Line(sb, "wake " + wake);
        Line(sb, "state " + state);
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    // ── The harness and the state ─────────────────────────────────────────────

    /// <summary>
    /// A harness with the pin's chat module and the pin's own
    /// `DefaultPermissionsModule`. The module is what makes
    /// `World.Permissions.IsGod` (11163) answer the pin's rule: the
    /// handler-less facade answers true for every agent
    /// (`Scene.Permissions.cs` 883-895), so without it `HasParcelPowers`
    /// admits a parcel the owner does not own and the row's own refusal case
    /// cannot be recorded. Its `Initialise` reads `permissionmodules` and
    /// `serverside_object_permissions` from `[Startup]`/`[Permissions]`
    /// (143-158) and an empty config leaves both at their shipped defaults, so
    /// enforcement is on.
    /// </summary>
    private static SchedulerHarness Harness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(
            h.Scene, h.Config, new ChatModule(), new DefaultPermissionsModule());
        Require(h.Scene.RequestModuleInterface<IPermissionsModule>() != null,
            "the permissions module did not register");
        return h;
    }

    /// <summary>
    /// Installs the section's land channel over the harness's own: two bands,
    /// the part's under the part at `[0, 128)` and another at `[128, 256)`.
    /// Both carry `ParcelFlags.AllowOtherScripts`, which is what lets the
    /// script start on the `other-owner` and `group-owned` states' band.
    /// </summary>
    private static ParcelLandChannel Install(SchedulerHarness h, SectionState state)
    {
        var channel = new ParcelLandChannel(h.Scene);
        channel.Add(0, 128, ParcelA, state.OtherOwner ? PmmOther : PmmOwner,
            state.GroupOwned ? PmmHostGroup : UUID.Zero, state.GroupOwned,
            AllowOtherScripts, "q491-" + state.Name);
        channel.Add(128, 256, ParcelB, PmmOther, UUID.Zero, false, AllowOtherScripts, "q491-other");
        h.Scene.LandChannel = channel;
        Require(ReferenceEquals(h.Scene.LandChannel, channel),
            "the scene did not take the recorded land channel");
        return channel;
    }

    /// <summary>
    /// Seats the two agents and stamps each with the parcel it must be filtered
    /// by: `agent-one` on the band the part rezzes in, `agent-two` on the
    /// other. Each carries a recording proxy over its own client, because the
    /// pin's mock answers both parcel media sends with an empty body.
    /// </summary>
    private static void SeatAgents(SchedulerHarness h, ParcelLandChannel channel, List<string> sent)
    {
        foreach (var (agent, parcel) in new[] { (PmmAgentOne, channel.First), (AgentTwo, channel.Second) })
        {
            var presence = SceneHelpers.AddScenePresence(h.Scene, agent);
            Require(presence != null, "the scene did not seat " + agent);
            presence.IsChildAgent = false;
            var real = (TestClient)presence.ControllingClient;
            Require(real != null, "the seated presence carries no client");
            presence.ControllingClient = ParcelMediaProxy.Wrap(real, agent, sent);
            presence.currentParcelUUID = parcel;
            Require(presence.currentParcelUUID == parcel, "the presence's stamp did not take");
            channel.Agent(agent, parcel);
        }
    }

    /// <summary>
    /// The part the region scripts run in, owned by the state's `PartOwner` and
    /// rezzed inside band A, built the way every recording set's is so the
    /// answers carry the owner the pin's `m_host.OwnerID` reads.
    /// </summary>
    private static SceneObjectPart PmmAddScriptPart(SchedulerHarness h, UUID owner)
    {
        var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero,
            Quaternion.Identity, Vector3.Zero)
        {
            Name = PmmPrimName,
            UUID = PartUuid,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PmmPrimAt;
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the script's part");
        Require(part.AbsolutePosition == PmmPrimAt,
            "the part did not take the position the band lookup truncates");
        return part;
    }

    // ── The scripts ───────────────────────────────────────────────────────────

    /// <summary>One section's script: every case's statements in order.</summary>
    private static string CaseScript(Case[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var case_ in cases) sb.Append(case_.Statements).Append('\n');
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>Every case's name and statements, tab separated.</summary>
    private static string CaseText(Case[] cases)
    {
        var sb = new StringBuilder();
        foreach (var case_ in cases)
        {
            sb.Append(case_.Name).Append('\t')
                .Append(case_.Statements.Replace("\n        ", " | ")).Append('\n');
        }
        return sb.ToString();
    }

    private static string PmmBoolText(bool value) => value ? "true" : "false";

    private static (string Wake, string State) PmmSleepRead(SchedulerHarness h, UUID item)
    {
        string state = h.RunStateOf(item);
        if (state != "Sleeping") return ("none", state);
        var rs = (RuntimeState)h.StateOf(item);
        return ((rs.NextWakeup - InWorldz.Phlox.Util.Clock.Now).ToString(CultureInfo.InvariantCulture),
            state);
    }

    // ── The recorded land channel ─────────────────────────────────────────────

    /// <summary>
    /// A land channel that answers stable land objects by position and by id,
    /// for the reason <c>RegionIdentity.cs</c> records: the harness's
    /// <c>TestLandChannel</c> answers a fresh default <c>LandData</c> per
    /// lookup and never null, so a write could not be read back and every
    /// parcel's <c>GlobalID</c> would be the zero UUID the receiver filter
    /// compares against. Everything else here is the pin's own.
    /// </summary>
    private sealed class ParcelLandChannel : ILandChannel
    {
        private readonly Scene m_scene;
        private readonly List<Band> m_parcels = new();
        private readonly List<string> m_agents = new();

        public ParcelLandChannel(Scene scene)
        {
            m_scene = scene;
        }

        public float BanLineSafeHeight => 100f;

        /// <summary>The first band's parcel id, the stamp agent one carries.</summary>
        public UUID First => m_parcels.Count > 0 ? m_parcels[0].Land.GlobalID : UUID.Zero;

        /// <summary>The second band's parcel id, the stamp agent two carries.</summary>
        public UUID Second => m_parcels.Count > 1 ? m_parcels[1].Land.GlobalID : UUID.Zero;

        /// <summary>
        /// One parcel covering `[minX, maxX)` in integer metres across every Y,
        /// with the eight stored media fields and the music URL at the state
        /// every section starts from.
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
            land.LandData.MusicURL = StartMusicUrl;
            land.LandData.MediaURL = StartMediaUrl;
            land.LandData.MediaID = UUID.Zero;
            land.LandData.MediaAutoScale = 0;
            land.LandData.MediaType = StartMediaType;
            land.LandData.MediaDescription = StartMediaDesc;
            land.LandData.MediaWidth = StartMediaWidth;
            land.LandData.MediaHeight = StartMediaHeight;
            land.LandData.MediaLoop = false;
            m_parcels.Add(new Band(minX, maxX, land));
        }

        public void Agent(UUID agent, UUID parcel) =>
            m_agents.Add("agent " + agent.ToString() + " " + parcel.ToString());

        public List<string> Agents() => m_agents.ToList();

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

        public void UpdateLandObject(int localID, LandData data) { }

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

    // ── The recording proxy over the pin's mock client ────────────────────────

    /// <summary>
    /// A proxy over one seated presence's client that records the two parcel
    /// media sends the pin's body makes (`LSLSystemAPI.cs` 11050 and 11057) and
    /// forwards everything else. The pin's own mock answers both with an empty
    /// body (`TestClient.cs` 1211-1218), so without this the recording could
    /// not tell a walk that reached the parcel from one that reached nobody,
    /// and the row's live clause — "the bot receives
    /// `ParcelMediaCommandMessage` and `ParcelMediaUpdate`" — would have no
    /// pin-side reading at all.
    ///
    /// Not sealed: `DispatchProxy.Create` generates a subclass of this type,
    /// and [`Wrap`](ParcelMediaProxy.Wrap) casts the answer back to fill the
    /// three fields the recorded sends name.
    /// </summary>
    private class ParcelMediaProxy : DispatchProxy
    {
        private IClientAPI m_inner;
        private UUID m_agent;
        private List<string> m_lines;
        private readonly Dictionary<MethodInfo, MethodInfo> m_resolved = new();

        // DispatchProxy.Create's `new()` constraint needs a constructor a
        // caller outside the class can reach, which a private nested class's
        // implicit one is not.
        public ParcelMediaProxy()
        {
        }

        public static IClientAPI Wrap(IClientAPI inner, UUID agent, List<string> lines)
        {
            var proxy = Create<IClientAPI, ParcelMediaProxy>();
            var tap = (ParcelMediaProxy)proxy;
            tap.m_inner = inner;
            tap.m_agent = agent;
            tap.m_lines = lines;
            // The proxy has to forward at all before a run depends on it: one
            // read through it, answered by the client it wraps.
            Require(Equals(((IClientAPI)proxy).AgentId, inner.AgentId),
                "the recording proxy did not forward a read to the client it wraps");
            return proxy;
        }

        protected override object Invoke(MethodInfo targetMethod, object[] args)
        {
            switch (targetMethod.Name)
            {
                case "SendParcelMediaUpdate":
                    m_lines.Add("sent update " + m_agent.ToString() + " "
                        + Hex(Encoding.UTF8.GetBytes((string)args[0])) + " "
                        + args[1].ToString() + " "
                        + Convert.ToString(args[2], CultureInfo.InvariantCulture) + " "
                        + Hex(Encoding.UTF8.GetBytes((string)args[3])) + " "
                        + Hex(Encoding.UTF8.GetBytes((string)args[4])) + " "
                        + Convert.ToString(args[5], CultureInfo.InvariantCulture) + " "
                        + Convert.ToString(args[6], CultureInfo.InvariantCulture) + " "
                        + Convert.ToString(args[7], CultureInfo.InvariantCulture));
                    break;
                case "SendParcelMediaCommand":
                    var command = (ParcelMediaCommandEnum)args[1];
                    m_lines.Add("sent command " + m_agent.ToString() + " "
                        + Convert.ToString(args[0], CultureInfo.InvariantCulture) + " "
                        + command.ToString() + " "
                        + ((int)command).ToString(CultureInfo.InvariantCulture) + " "
                        + F((float)args[2]));
                    break;
            }
            var resolved = Resolve(targetMethod);
            return resolved.Invoke(m_inner, args);
        }

        private MethodInfo Resolve(MethodInfo method)
        {
            if (m_resolved.TryGetValue(method, out var known)) return known;
            var found = m_inner.GetType().GetMethod(method.Name,
                method.GetParameters().Select(parameter => parameter.ParameterType).ToArray());
            Require(found != null, "the proxy could not resolve " + method.Name + " on the client");
            m_resolved[method] = found;
            return found;
        }
    }
}