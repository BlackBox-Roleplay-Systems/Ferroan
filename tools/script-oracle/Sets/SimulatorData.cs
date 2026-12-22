// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// simulator-data.txt: Q460's environment functions (P4.G7.8). Four sections
// on the frozen engine clock: the `llGetEnv` key table with a configured
// [Chat]/[GridInfoService] and a named grid (env-configured), the same table
// on the shipped harness defaults, where the grid name is GridInfo's
// stand-in and llGetEnv answers "" (env-standin), the four `DATA_SIM_*`
// codes for this region plus an unknown code and a mixed-case local name
// (sim-local), and the neighbour legs (sim-neighbour): a plain registered
// neighbour whose stored flags come out RegionOnline-only, a hypergrid
// neighbour whose +Hyperlink config key and region secret send the POS
// answer to the secret's handle instead of its own metres, and a missing
// name's default replies. The neighbours ride the pin's own registration
// path — RegionGridServicesConnector.RegisterRegion over the harness's
// NullRegionData — so the values the scripts receive are the ones the grid
// store holds, and the flags a registration stores are the pin's own merge
// of the [GridService] config with RegionOnline. The volatile answers —
// the frame counter, the start instant, the up time and the three version
// texts — are recorded as tokens the Ferroan replay normalizes to the same
// way (Q435's answers 4 and 5); every other answer is recorded as the engine
// said it. simulator-data.lsl holds the scripts behind the same marker lines.

using System.Net;
using System.Reflection;
using Nini.Config;
using OpenSim.Framework;
using OpenSim.Services.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class SimulatorDataSet : RecordingSet
    {
        public override string Name => "simulator-data";

        public override string Record(string revision, bool yengine) => RunSimulatorData(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("simulator-data.lsl", SimulatorDataLsl()) };
    }

    // The harness region: SceneHelpers' "Unit test region" at (1000, 1000),
    // 256 m cells, world location (256000, 256000) and external host
    // "127.0.0.1" (SceneHelpers.cs 114 and 146-151).
    private const string LocalRegion = "Unit test region";

    // The neighbours the neighbour section registers: a plain one at tile
    // (1001, 1000) and a hypergrid one at tile (1002, 1000) whose secret
    // carries tile (1008, 1001) — the answer the Hyperlink branch must give.
    private const string PlainNeighbour = "NeighbourRegion";
    private const string HypergridNeighbour = "HypergridNeighbour";
    private const string MissingNeighbour = "NoSuchRegionAnywhere";
    private const int PlainLocX = 256256;
    private const int PlainLocY = 256000;
    private const int HypergridLocX = 256512;
    private const int HypergridLocY = 256000;
    private const uint SecretLocX = 258048;
    private const uint SecretLocY = 256256;

    // The env keys whose answers move between runs: the frame counter, the
    // region's start instant, the seconds since it, and the three version
    // texts (the pin's assembly version and its CLR runtime suffix are not
    // Ferroan's — Q435's answer 5 records Ferroan's own string in the pin's
    // layout, and the token is what both sides normalize to).
    private static readonly string[] VolatileEnvKeys =
    {
        "frame_number", "region_start_time", "region_up_time",
        "sim_version", "long_version", "short_version",
    };

    /// <summary>One `llRequestSimulatorData` call the run makes: the script's
    /// name and section family, the queried name and the data code.</summary>
    private readonly record struct SimCall(string Name, string Family, string Query, string Code);

    private static readonly SimCall[] SimCalls =
    {
        // The local region: each code the pin's body answers (LSLSystemAPI.cs
        // 16861-16870), an unknown code (16847-16851: a second of sleep, the
        // all-zeros key and no event), and the local match's case insensitivity
        // (16861, StringComparison.OrdinalIgnoreCase).
        new("pos-local", "local", LocalRegion, "DATA_SIM_POS"),
        new("status-local", "local", LocalRegion, "DATA_SIM_STATUS"),
        new("rating-local", "local", LocalRegion, "DATA_SIM_RATING"),
        new("release-local", "local", LocalRegion, "128"),
        new("code99", "local", LocalRegion, "99"),
        new("case-local", "local", "UNIT TEST REGION", "DATA_SIM_STATUS"),
        // The plain neighbour: the stored flags are RegionOnline-only (the
        // registration's merge), so the POS answer reads the region's own
        // metres (16888-16889) and the rating derives from the registered
        // access level (21 -> MATURE, Util.cs 2689-2697).
        new("pos-neighbour", "neighbour", PlainNeighbour, "DATA_SIM_POS"),
        new("status-neighbour", "neighbour", PlainNeighbour, "DATA_SIM_STATUS"),
        new("rating-neighbour", "neighbour", PlainNeighbour, "DATA_SIM_RATING"),
        new("release-neighbour", "neighbour", PlainNeighbour, "128"),
        // The hypergrid neighbour: the +Hyperlink config key puts the bit in
        // the stored flags, and the secret's handle beats the region's own
        // metres (16878-16887); access 42 -> ADULT.
        new("pos-hypergrid", "neighbour", HypergridNeighbour, "DATA_SIM_POS"),
        new("rating-hypergrid", "neighbour", HypergridNeighbour, "DATA_SIM_RATING"),
        // The missing name: the grid answers no region, and the body's default
        // replies stand (16872) — "UNKNOWN" for RATING, "unknown" for the rest.
        new("status-missing", "neighbour", MissingNeighbour, "DATA_SIM_STATUS"),
        new("rating-missing", "neighbour", MissingNeighbour, "DATA_SIM_RATING"),
    };

    // The unknown-code call raises no dataserver event (16850-16851, "raise no
    // event, as upstream"), so its script carries no dataserver handler.
    private static readonly string[] NoEventCalls = { "code99" };

    /// <summary>The env script: every key the pin's table carries, in the
    /// table's own order, then the twin key and the two proofs the name is
    /// matched in any letter case (16921) and an unknown key answers ""
    /// (16953).</summary>
    private static string EnvScript()
    {
        string[] keys =
        {
            "agent_limit", "dynamic_pathfinding", "estate_id", "estate_name",
            "frame_number", "region_cpu_ratio", "region_idle", "region_product_name",
            "region_product_sku", "region_start_time", "region_up_time", "sim_channel",
            "sim_version", "simulator_hostname", "region_max_prims", "region_object_bonus",
            "whisper_range", "chat_range", "shout_range", "grid", "script_engine",
            "region_size_x", "region_size_y", "region_size_z", "short_version",
            "long_version", "platform", "grid_management", "grid_nick", "grid_name",
            "no_such_key", "AGENT_LIMIT",
        };
        var sb = new StringBuilder();
        sb.Append("default {\n    state_entry() {\n");
        foreach (string key in keys)
            sb.Append("        llSay(0, \"" + key + " \" + llGetEnv(\"" + key + "\"));\n");
        sb.Append("        llSay(0, \"env done\");\n    }\n}\n");
        return sb.ToString();
    }

    /// <summary>One neighbour call's script: the query, the code, the key's
    /// line and — for every call but the unknown code — the event's line.</summary>
    private static string SimScript(SimCall call)
    {
        var sb = new StringBuilder();
        sb.Append("key gQ = NULL_KEY;\n");
        sb.Append("default {\n");
        sb.Append("    state_entry() {\n");
        sb.Append("        gQ = llRequestSimulatorData(\"" + call.Query + "\", " + call.Code + ");\n");
        sb.Append("        if (gQ != NULL_KEY) llSay(0, \"" + call.Name + " key\");\n");
        sb.Append("        else llSay(0, \"" + call.Name + " null\");\n");
        sb.Append("    }\n");
        if (!NoEventCalls.Contains(call.Name))
        {
            sb.Append("    dataserver(key query_id, string data) {\n");
            sb.Append("        if (query_id == gQ) llSay(0, \"" + call.Name + " ds \" + data);\n");
            sb.Append("    }\n");
        }
        sb.Append("}\n");
        return sb.ToString();
    }

    private static (string Name, string Source)[] SimulatorDataScriptList()
    {
        var list = new List<(string Name, string Source)> { ("env", EnvScript()) };
        foreach (SimCall call in SimCalls)
            list.Add((call.Name, SimScript(call)));
        return list.ToArray();
    }

    /// <summary>simulator-data.lsl: the scripts, each behind a
    /// "// == &lt;name> ==" marker line.</summary>
    private static string SimulatorDataLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in SimulatorDataScriptList())
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// Q460's recording: four sections, four harnesses, the frozen engine
    /// clock moved by hand past each section's one-second sleep (the body's
    /// `ScriptSleep(1000)` travels with the deferred call's return,
    /// LSLSystemAPI.cs 241-251, and the sweep's 35 s deadline never comes
    /// near a frozen clock). Each section asserts the behavior the row names
    /// before it records what the engine said.
    /// </summary>
    private static string RunSimulatorData(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section configured = RunEnv(true, yengine);
            Section standin = RunEnv(false, yengine);
            Section local = RunSimLocal(yengine, ref now);
            Section neighbour = RunSimNeighbour(yengine, ref now);
            Section[] sections = { configured, standin, local, neighbour };
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the simulator-data sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the simulator-data run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in SimulatorDataScriptList())
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            frozen = false;
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>One said line, hex-encoded the way the OsslInfo and Time sets
    /// carry them: `said &lt;channel&gt; &lt;hex&gt;`.</summary>
    private static void SaidLine(StringBuilder sb, string message)
        => Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));

    /// <summary>
    /// The `llGetEnv` key table on one harness: `configured` sets the
    /// [Chat] distances, the [GridInfoService] texts and a named grid; the
    /// stand-in run leaves the shipped defaults, where the grid name is
    /// GridInfo's stand-in and the answer is "". The volatile answers are
    /// recorded as tokens — the frame counter, the start instant and the up
    /// time checked as the numbers they are, the three version texts checked
    /// against the scene and the assembly — and every other answer as the
    /// engine said it.
    /// </summary>
    private static Section RunEnv(bool configured, bool yengine)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false");
                if (configured)
                {
                    var chat = cfg.Configs["Chat"] ?? cfg.AddConfig("Chat");
                    chat.Set("whisper_distance", "15");
                    chat.Set("say_distance", "22");
                    chat.Set("shout_distance", "110");
                    var gridInfo = cfg.Configs["GridInfoService"] ?? cfg.AddConfig("GridInfoService");
                    gridInfo.Set("platform", "unix");
                    gridInfo.Set("gridmanagement", "mgmt.example.net");
                    gridInfo.Set("gridnick", "nick.example.net");
                }
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        if (configured)
            // The pin's own test seam for the grid name (GetEnvProductKeysTests
            // sets it the same way): SceneGridInfo.GridName, which EnvGridName
            // (LSL_Api.cs 6830-6838) reads and maps the stand-in to "".
            h.Scene.SceneGridInfo.GridName = "Example Test Grid";

        UUID item = h.RezScript(EnvScript());
        if (!h.PumpUntil(() => CountSaid(h, "env done") == 1, Cap))
            throw new InvalidOperationException("the env script never finished: " + h.Diagnose(item));

        // The transcript: the 32 key lines in the script's order, then the
        // closing line.
        string[] said = ScriptLines(h);
        Require(said.Length == 33 && said[32] == "env done",
            "the env script said [" + said.Length + "] lines, the last [" + (said.Length > 32 ? said[32] : "?") + "]");

        string version = h.Scene.GetSimulatorVersion();
        string shortVersion = OpenSim.VersionInfo.VersionNumber;
        var sb = new StringBuilder();
        Line(sb, "section " + (configured ? "env-configured" : "env-standin"));
        for (int i = 0; i < 32; i++)
        {
            string line = said[i];
            int space = line.IndexOf(' ');
            Require(space > 0, "the env line [" + line + "] carries no key");
            string key = line[..space];
            string value = line[(space + 1)..];
            switch (key)
            {
                case "frame_number":
                case "region_start_time":
                case "region_up_time":
                    // The counters move: the digits prove the shape, the token
                    // carries the value both sides normalize to.
                    Require(value.Length > 0 && value.All(char.IsDigit),
                        "the env key " + key + " answered [" + value + "], not a number");
                    SaidLine(sb, key + " " + (key == "frame_number" ? "<frame>"
                        : key == "region_start_time" ? "<start>" : "<up>"));
                    continue;
                case "sim_version":
                case "long_version":
                    Require(value == version,
                        "the env key " + key + " answered [" + value + "], the scene holds [" + version + "]");
                    SaidLine(sb, key + " <version>");
                    continue;
                case "short_version":
                    Require(value == shortVersion,
                        "the env key short_version answered [" + value + "], the assembly holds [" + shortVersion + "]");
                    SaidLine(sb, key + " <shortver>");
                    continue;
            }
            if (configured)
            {
                switch (key)
                {
                    case "whisper_range":
                        Require(value == "15", "the configured whisper_range answered [" + value + "]");
                        break;
                    case "chat_range":
                        Require(value == "22", "the configured chat_range answered [" + value + "]");
                        break;
                    case "shout_range":
                        Require(value == "110", "the configured shout_range answered [" + value + "]");
                        break;
                    case "platform":
                        Require(value == "unix", "the configured platform answered [" + value + "]");
                        break;
                    case "grid_management":
                        Require(value == "mgmt.example.net", "the configured grid_management answered [" + value + "]");
                        break;
                    case "grid_nick":
                        Require(value == "nick.example.net", "the configured grid_nick answered [" + value + "]");
                        break;
                    case "grid":
                    case "grid_name":
                        Require(value == "Example Test Grid", "the configured " + key + " answered [" + value + "]");
                        break;
                }
            }
            else
            {
                switch (key)
                {
                    case "whisper_range":
                        Require(value == "10", "the stand-in whisper_range answered [" + value + "]");
                        break;
                    case "chat_range":
                        Require(value == "20", "the stand-in chat_range answered [" + value + "]");
                        break;
                    case "shout_range":
                        Require(value == "100", "the stand-in shout_range answered [" + value + "]");
                        break;
                    case "grid":
                    case "grid_name":
                        // GridInfo's stand-in maps to "" (LSL_Api.cs 6833-6837).
                        Require(value == "", "the stand-in " + key + " answered [" + value + "], not the empty text");
                        break;
                    case "platform":
                    case "grid_management":
                    case "grid_nick":
                        Require(value == "", "the stand-in " + key + " answered [" + value + "]");
                        break;
                }
            }
            // The keys both runs share, checked against the harness's own state.
            switch (key)
            {
                case "agent_limit":
                    Require(value == h.Scene.RegionInfo.RegionSettings.AgentLimit.ToString(),
                        "agent_limit answered [" + value + "], the settings hold ["
                        + h.Scene.RegionInfo.RegionSettings.AgentLimit + "]");
                    break;
                case "estate_id":
                    Require(value == h.Scene.RegionInfo.EstateSettings.EstateID.ToString(),
                        "estate_id answered [" + value + "]");
                    break;
                case "estate_name":
                    Require(value == (h.Scene.RegionInfo.EstateSettings.EstateName ?? ""),
                        "estate_name answered [" + value + "]");
                    break;
                case "region_product_name":
                    Require(value == (h.Scene.RegionInfo.RegionType ?? ""),
                        "region_product_name answered [" + value + "]");
                    break;
                case "region_max_prims":
                    Require(value == h.Scene.RegionInfo.ObjectCapacity.ToString(),
                        "region_max_prims answered [" + value + "]");
                    break;
                case "region_object_bonus":
                    Require(value == ((float)h.Scene.RegionInfo.RegionSettings.ObjectBonus).ToString(),
                        "region_object_bonus answered [" + value + "]");
                    break;
                case "simulator_hostname":
                    Require(value == (h.Scene.RegionInfo.ExternalHostName ?? ""),
                        "simulator_hostname answered [" + value + "]");
                    break;
                case "region_size_x":
                    Require(value == h.Scene.RegionInfo.RegionSizeX.ToString(), "region_size_x answered [" + value + "]");
                    break;
                case "region_size_y":
                    Require(value == h.Scene.RegionInfo.RegionSizeY.ToString(), "region_size_y answered [" + value + "]");
                    break;
                case "region_size_z":
                    Require(value == OpenSim.Framework.Constants.RegionHeight.ToString(),
                        "region_size_z answered [" + value + "]");
                    break;
                case "script_engine":
                    // Q435's answer 4: the pin's Phlox answer.
                    Require(value == "Phlox", "script_engine answered [" + value + "]");
                    break;
                case "no_such_key":
                    Require(value == "", "the unknown key answered [" + value + "]");
                    break;
                case "AGENT_LIMIT":
                    // The name in any letter case (16921): the twin of the
                    // first line, agent_limit.
                    Require(value == said[0][(said[0].IndexOf(' ') + 1)..],
                        "the upper-case key answered [" + value + "], agent_limit answered [" + said[0] + "]");
                    break;
            }
            SaidLine(sb, line);
        }
        SaidLine(sb, said[32]);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The four codes for this region, the unknown code's no-event answer and
    /// the local match's case insensitivity: one harness, six scripts, each
    /// parked in its own deferred call (the pin's advisor defers every one —
    /// LSLSystemAPI.cs 91-177), the frozen clock moved past the one-second
    /// sleep, and every script's key line required before its event line —
    /// the order the pin's sleeping script produces (the handler resumes and
    /// says the key's line, and the queued event runs after it).
    /// </summary>
    private static Section RunSimLocal(bool yengine, ref ulong now)
    {
        using var h = SimHarness(yengine);
        var items = RezSimScripts(h, "local");
        PumpSimCalls(h, ref now, items, "local");
        var sb = new StringBuilder();
        Line(sb, "section sim-local");
        EmitSimSection(sb, h, "local");
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The neighbour legs: one harness, the plain and the hypergrid neighbour
    /// registered through the pin's own registration path, eight scripts. The
    /// plain neighbour's stored flags are RegionOnline-only (the
    /// registration's merge, GridService.cs 361-380), so its POS answer reads
    /// its own metres; the hypergrid one carries the +Hyperlink config key and
    /// a region secret whose handle beats them (LSLSystemAPI.cs
    /// 16878-16889); the missing name answers the body's default replies
    /// (16872).
    /// </summary>
    private static Section RunSimNeighbour(bool yengine, ref ulong now)
    {
        using var h = SimHarness(yengine);
        RegisterNeighbours(h);
        var items = RezSimScripts(h, "neighbour");
        PumpSimCalls(h, ref now, items, "neighbour");
        var sb = new StringBuilder();
        Line(sb, "section sim-neighbour");
        EmitSimSection(sb, h, "neighbour");
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>A harness for the sim sections: the chat throttle off, as the
    /// service run's, so no frozen-clock rate window can refuse a line.</summary>
    private static SchedulerHarness SimHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"), withYEngine: yengine);
        RequireEngines(h, yengine);
        return h;
    }

    /// <summary>Rezzes the section's scripts, in the call list's order.</summary>
    private static UUID[] RezSimScripts(SchedulerHarness h, string family)
    {
        var items = new List<UUID>();
        foreach (SimCall call in SimCalls.Where(c => c.Family == family))
            items.Add(h.RezScript(SimScript(call)));
        Require(items.Count == SimCalls.Count(c => c.Family == family),
            "the " + family + " section rezzed " + items.Count + " scripts");
        return items.ToArray();
    }

    /// <summary>
    /// Moves the frozen clock past the body's one-second sleep and pumps until
    /// every script of the family has answered: its key line exactly once, and
    /// its event's line exactly once for the scripts that have a handler. Then
    /// the order: each event's line follows its key's line in the transcript,
    /// and the unknown-code script raised no event at all.
    /// </summary>
    private static void PumpSimCalls(SchedulerHarness h, ref ulong now, UUID[] items, string family)
    {
        Require(items.Length == SimCalls.Count(c => c.Family == family),
            "the " + family + " pump was given " + items.Length + " scripts");
        var until = DateTime.UtcNow + Cap;
        while (!SimAnswered(h, family))
        {
            now += 1100;
            h.PumpUntil(() => SimAnswered(h, family), TimeSpan.FromMilliseconds(200));
            if (DateTime.UtcNow >= until)
                throw new InvalidOperationException("the " + family + " calls never all answered: ["
                    + string.Join("|", ScriptLines(h)) + "]");
        }
        string[] said = ScriptLines(h);
        foreach (SimCall call in SimCalls.Where(c => c.Family == family))
        {
            int keyAt = Array.FindIndex(said, s => s == call.Name + " key" || s == call.Name + " null");
            Require(keyAt >= 0, "the " + call.Name + " script never said its key line");
            if (NoEventCalls.Contains(call.Name))
            {
                Require(!said.Any(s => s.StartsWith(call.Name + " ds")),
                    "the unknown-code call raised an event");
                continue;
            }
            int dsAt = Array.FindIndex(said, s => s.StartsWith(call.Name + " ds "));
            Require(dsAt > keyAt,
                "the " + call.Name + " script's event did not follow its key line: ["
                + string.Join("|", said) + "]");
        }
    }

    /// <summary>Every script of the family has said its key line exactly once
    /// and, when it has a handler, its event's line exactly once.</summary>
    private static bool SimAnswered(SchedulerHarness h, string family)
    {
        foreach (SimCall call in SimCalls.Where(c => c.Family == family))
        {
            int keys = CountSaid(h, call.Name + " key") + CountSaid(h, call.Name + " null");
            if (keys != 1) return false;
            if (NoEventCalls.Contains(call.Name)) continue;
            int ds = h.SaidOn.Count(s => s.Channel == 0 && s.Message.StartsWith(call.Name + " ds "));
            if (ds != 1) return false;
        }
        return true;
    }

    /// <summary>The section's recorded lines: every script's key line then
    /// its event line, in the call list's order — the canonical view the
    /// Ferroan replay reproduces by running the scripts one drive at a time.
    /// The event's data is recorded as the engine said it, and checked
    /// against the answer the row names for the call.</summary>
    private static void EmitSimSection(StringBuilder sb, SchedulerHarness h, string family)
    {
        string[] said = ScriptLines(h);
        foreach (SimCall call in SimCalls.Where(c => c.Family == family))
        {
            int keyAt = Array.FindIndex(said, s => s == call.Name + " key" || s == call.Name + " null");
            Require(keyAt >= 0, "the " + call.Name + " script never said its key line");
            // Every call but the unknown code answers a query key; the unknown
            // code answers the all-zeros key (16850), which is what its line
            // says and what the Ferroan replay must reproduce.
            string expected = NoEventCalls.Contains(call.Name) ? call.Name + " null" : call.Name + " key";
            Require(said[keyAt] == expected,
                "the " + call.Name + " call answered [" + said[keyAt] + "], not [" + expected + "]");
            SaidLine(sb, said[keyAt]);
            if (NoEventCalls.Contains(call.Name)) continue;
            int dsAt = Array.FindIndex(said, s => s.StartsWith(call.Name + " ds "));
            Require(dsAt >= 0, "the " + call.Name + " script's event never landed");
            string data = said[dsAt][(call.Name + " ds ").Length..];
            switch (call.Name)
            {
                case "pos-local":
                    Require(data == "<256000, 256000, 0>", "the local POS answered [" + data + "]");
                    break;
                case "status-local":
                case "case-local":
                case "status-neighbour":
                    Require(data == "up", "the " + call.Name + " STATUS answered [" + data + "]");
                    break;
                case "rating-local":
                    Require(data == "PG", "the local RATING answered [" + data + "]");
                    break;
                case "rating-neighbour":
                    Require(data == "MATURE", "the plain neighbour's RATING answered [" + data + "]");
                    break;
                case "rating-hypergrid":
                    Require(data == "ADULT", "the hypergrid neighbour's RATING answered [" + data + "]");
                    break;
                case "release-local":
                case "release-neighbour":
                    Require(data == "OpenSim", "the " + call.Name + " RELEASE answered [" + data + "]");
                    break;
                case "pos-neighbour":
                    Require(data == "<" + PlainLocX + ", " + PlainLocY + ", 0>",
                        "the plain neighbour's POS answered [" + data + "], not the secret's");
                    break;
                case "pos-hypergrid":
                    Require(data == "<" + SecretLocX + ", " + SecretLocY + ", 0>",
                        "the hypergrid POS answered [" + data + "], not its own metres");
                    break;
                case "status-missing":
                    Require(data == "unknown", "the missing name's STATUS answered [" + data + "]");
                    break;
                case "rating-missing":
                    Require(data == "UNKNOWN", "the missing name's RATING answered [" + data + "]");
                    break;
            }
            SaidLine(sb, said[dsAt]);
        }
    }

    /// <summary>
    /// Registers the two neighbours through the pin's own path —
    /// `RegionGridServicesConnector.RegisterRegion` over the harness's
    /// `!static` NullRegionData — so the store, the name lookup and the flags
    /// question all run as the pin runs them. The stored flags are the
    /// registration's own merge (GridService.cs 361-380): RegionOnline for
    /// the plain neighbour, and for the hypergrid one the +Hyperlink config
    /// key the registration reads from the [GridService] section, set here on
    /// the local service's own config through the connector's private field —
    /// the harness's engine config is a different source, and the pin's
    /// registration reads the one the connector was initialised with.
    /// </summary>
    private static void RegisterNeighbours(SchedulerHarness h)
    {
        IGridService grid = h.Scene.GridService;
        UUID scope = h.Scene.RegionInfo.ScopeID;
        ulong secret = ((ulong)SecretLocX << 32) | SecretLocY;

        string plain = grid.RegisterRegion(scope, new OpenSim.Services.Interfaces.GridRegion
        {
            RegionID = new UUID("4e4e4e4e-0000-4000-8000-000000000001"),
            RegionName = PlainNeighbour,
            RegionLocX = PlainLocX,
            RegionLocY = PlainLocY,
            RegionSizeX = 256,
            RegionSizeY = 256,
            // Access 21: the maturity boundary ConvertAccessLevelToMaturity
            // puts at 1 (Util.cs 2689-2697), the RATING answer's MATURE.
            Access = 21,
            RegionSecret = string.Empty,
            InternalEndPoint = new IPEndPoint(IPAddress.Loopback, 9001),
            ExternalHostName = "neighbour.example.net",
            HttpPort = 9001,
        });
        Require(plain.Length == 0, "the plain neighbour did not register: " + plain);

        SetGridServiceConfig(h, "Region_" + HypergridNeighbour, "+Hyperlink");
        string hyper = grid.RegisterRegion(scope, new OpenSim.Services.Interfaces.GridRegion
        {
            RegionID = new UUID("4e4e4e4e-0000-4000-8000-000000000002"),
            RegionName = HypergridNeighbour,
            // The decoy metres: the registration's own position, which the
            // Hyperlink branch must not answer.
            RegionLocX = HypergridLocX,
            RegionLocY = HypergridLocY,
            RegionSizeX = 256,
            RegionSizeY = 256,
            // Access 42: above the boundary, the ADULT answer.
            Access = 42,
            // The secret's decimal handle: the destination the Hyperlink
            // branch answers (LSLSystemAPI.cs 16881-16887).
            RegionSecret = secret.ToString(),
            InternalEndPoint = new IPEndPoint(IPAddress.Loopback, 9002),
            ExternalHostName = "hyper.example.net",
            HttpPort = 9002,
        });
        Require(hyper.Length == 0, "the hypergrid neighbour did not register: " + hyper);
    }

    /// <summary>The local grid service's own config section, reached through
    /// the connector's private field: the source `RegisterRegion` reads the
    /// flag merge from (GridService.cs 237, 371-376).</summary>
    private static void SetGridServiceConfig(SchedulerHarness h, string key, string value)
    {
        object local = SimPrivateField(h.Scene.GridService, "m_LocalGridService");
        object source = SimPrivateField(local, "m_config");
        var config = (IConfigSource)source;
        var section = config.Configs["GridService"] ?? config.AddConfig("GridService");
        section.Set(key, value);
    }

    private static object SimPrivateField(object target, string name)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null) return field.GetValue(target)!;
        }
        throw new InvalidOperationException(name + " was not found");
    }
}