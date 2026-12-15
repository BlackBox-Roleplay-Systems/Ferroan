// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// grid-info.txt: Q544's recording (P4.G22.1, Grid names and URIs) — the six
// `osGet*` grid getters' pin behavior. Six sections, one harness each:
//
// - shipped: the shipped stance, no `[OSSL]` key at all, on the test scene's
//   own `SceneGridInfo` — the one `Scene.cs` 948 builds from the scene's
//   empty config and `RegionInfo.ServerURI` (`SceneHelpers.cs` 151 sets it to
//   `http://127.0.0.1:9000/`). This is the row's "the shipped `[GridInfo]`
//   values": the grid name is the constructor's `"Another bad configured
//   grid"` default (`GridInfo.cs` 473-474), the nick is empty, and both URIs
//   are the server URI's `OSHHTPHost` normalization. The two names answer —
//   their bodies are ungated (`LSLSystemAPI.cs` 11753 and 11756, the plan's
//   "no `OsslCheck`") — and the first Moderate call, `osGetGridHomeURI`,
//   dies with the gate's threat-level refusal at the default `VeryLow`
//   maximum (`OsslGate.cs` 208-212), the script stopped.
// - threat: `OSFunctionThreatLevel = Moderate`, the ceiling the four gated
//   calls need, on a region whose engine config carries the
//   `[GridInfoService]` section: the `login` key and a custom key. All six
//   answer: the two names from the shipped defaults, both URIs from the
//   server-URI fallback, `login` the raw config value — trailing slash and
//   all, which a binding that normalized it would drop — the custom key's
//   value, an absent key's empty string, and the empty key the body's own
//   guard answers empty (`LSLSystemAPI.cs` 11783).
// - configured: the same `[OSSL]` and `[GridInfoService]`, and the scene's
//   `SceneGridInfo` replaced the way the `Scene` constructor builds it —
//   `new GridInfo(gridCfg, RegionInfo.ServerURI)` — from a config that sets
//   `GridName` in both `[GridInfo]` and `[SimulatorFeatures]` (the later
//   section overwrites, `Util.cs` 2135-2173), `GridNick` in `[GridInfo]`,
//   and the two URIs from `[Const]`: an `HTTPS://LocalHost:8080/` home that
//   exercises the whole `OSHHTPHost` normalization (lower-cased, one
//   trailing slash cut, the scheme kept) and a bare `127.0.0.1` gatekeeper
//   that exercises the scheme's default port.
// - lowercase-key: `gridname` — the lowercase key the constructor falls back
//   to when `GridName` came up empty (`GridInfo.cs` 468-469) — is the only
//   name key, on a scene grid config with no URI keys, so both URIs answer
//   the server-URI fallback again and the `[GridInfoService]` reads answer
//   empty with no section at all.
// - allow-line: the per-function `Allow_` lines, both ways.
//   `Allow_osGetGridHomeURI = true` allows that call whatever the threat
//   level (`OsslGate.cs` 213-215's ALL control), and
//   `Allow_osGetGridCustom = false` refuses the next with
//   `{function} disabled in region configuration`, so a binding that ignored
//   the line, or read the wrong function's line, fails. The shipped lines
//   for all four are estate forms
//   (`osslDefaultEnable.ini` 134-137, which expand to `ESTATE_MANAGER,
//   ESTATE_OWNER`); Ferroan's gate ships `NoWorld`, which grants no role
//   token, so the accepted-estate-owner half waits for the Phase 5 estate
//   data under D229 and `docs/found/Q544.md` records it. `true` and `false`
//   are the two the gate reads without a world.
// - switch-off: the master switch off (`[OSSL] AllowOSFunctions = false`),
//   on the shipped scene grid. The two names still answer — their bodies
//   reach neither the gate nor a helper that does, which is what the
//   binding markers' `gate=none` key keeps Ferroan's side of — and
//   `osGetGridHomeURI` dies with the bare `Check()`'s text, "OSSL
//   Permission Error: All unsafe OSSL funtions disabled", the upstream
//   typo and all (`OsslGate.cs` 115-119), the switch tested first
//   (`OsslGate.cs` 121-123).
//
// The Phlox bodies are the reference (D124): upstream YEngine
// (`OSSL_Api.cs` 2638-2692) falls back to the login server's `GridUserInfo`
// for `osGetGridLoginURI` and `osGetGridCustom`, and the Phlox ports do not
// make that fallback — their own comments at `LSLSystemAPI.cs` 11765 and
// 11779 record it — so the recording holds the no-fallback answers and the
// difference is recorded, not followed.
//
// The scripts are the three inputs: grid-info-gated.lsl (the two names and
// the first gated call), grid-info-all.lsl (all six, the custom key present,
// absent and empty) and grid-info-allow.lsl (the allowed call beside the
// refused one). Each section rez's with its own asset key and records it on
// its `asset` line, one key per section for the loader's bytecode cache the
// way `CreationAssetPrefix` does. Every section records the config it ran
// under — the `ossl` lines, the `service` lines of the `[GridInfoService]`
// keys, the `gridinfo` lines of the scene grid config it installed and the
// `server-uri` the harness's scene carries — so the replay rebuilds the same
// readings from the recording alone.
// `crates/ferroan-scene/src/frame/tests/grid_info_replay.rs` replays every
// section through the region-start path.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class GridInfoSet : RecordingSet
    {
        public override string Name => "grid-info";

        public override string Record(string revision, bool yengine) => RunGridInfo(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("grid-info-gated.lsl", GridInfoGatedScript),
                ("grid-info-all.lsl", GridInfoAllScript),
                ("grid-info-allow.lsl", GridInfoAllowScript),
            };
    }

    // ── The scripts (Q544, P4.G22.1) ─────────────────────────────────────────

    // The shipped-stance script: the two ungated names in brackets, so an
    // empty name, a wrong default or a kill all read differently on the
    // record, then the first Moderate call, which the gate stops the script
    // on — the "home=" line is never said.
    private const string GridInfoGatedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"name=[\" + osGetGridName() + \"]\");\n"
        + "        llSay(0, \"nick=[\" + osGetGridNick() + \"]\");\n"
        + "        llSay(0, \"home=[\" + osGetGridHomeURI() + \"]\");\n"
        + "    }\n}\n";

    // The all-six script under a stance that lets every call through: the two
    // names, both URIs, the `login` key, a custom key present, one absent and
    // the empty key, then "done" — so a section that stopped early or said a
    // wrong count fails the run.
    private const string GridInfoAllScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"name=[\" + osGetGridName() + \"]\");\n"
        + "        llSay(0, \"nick=[\" + osGetGridNick() + \"]\");\n"
        + "        llSay(0, \"home=[\" + osGetGridHomeURI() + \"]\");\n"
        + "        llSay(0, \"gatekeeper=[\" + osGetGridGatekeeperURI() + \"]\");\n"
        + "        llSay(0, \"login=[\" + osGetGridLoginURI() + \"]\");\n"
        + "        llSay(0, \"custom=[\" + osGetGridCustom(\"ferroan-grid-key\") + \"]\");\n"
        + "        llSay(0, \"absent=[\" + osGetGridCustom(\"absent-key\") + \"]\");\n"
        + "        llSay(0, \"empty=[\" + osGetGridCustom(\"\") + \"]\");\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The allow-line script: the allowed call's line, then the refused one.
    // "after" is never said under the refusal, the script stopped.
    private const string GridInfoAllowScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"home=[\" + osGetGridHomeURI() + \"]\");\n"
        + "        llSay(0, \"custom=[\" + osGetGridCustom(\"ferroan-grid-key\") + \"]\");\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    // The six asset keys, one per section: the loader's bytecode cache is a
    // file keyed on the asset id, so a section that rezzed on an earlier
    // section's key would start the earlier section's compiled script and
    // never see its own source (the reason `CreationAssetPrefix` exists).
    private const string GridInfoAssetPrefix = "00000000-0000-0000-0000-00000544";

    private static UUID GridAsset(int section) =>
        new(GridInfoAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    // The `[GridInfoService]` keys the `threat` and `configured` sections
    // install: the `login` key carries a trailing slash on purpose, the raw
    // passthrough a normalizing binding would drop, and the custom key's
    // value is the one the script asks for.
    private const string GridInfoLoginUrl = "http://login.ferroan.test:9001/";
    private const string GridInfoCustomValue = "grid-custom-value";

    // ── The run ─────────────────────────────────────────────────────────────

    private static string RunGridInfo(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── shipped: the shipped stance on the scene's own SceneGridInfo.
        // The two names answer and the first Moderate call dies, so the
        // section records the answers beside the stop.
        using (var h = GridHarness(yengine))
        {
            Line(sb, "section shipped");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl (shipped)");
            Line(sb, "server-uri " + h.Scene.RegionInfo.ServerURI);
            UUID asset = GridAsset(1);
            UUID item = h.RezScript(GridInfoGatedScript, asset);
            WriteGridRun(sb, h, "shipped", item, GridInfoGatedScript, asset, 3, expectStop: true);
        }

        // ── threat: the ceiling the four gated calls need, on the shipped
        // scene grid and the engine's [GridInfoService] section.
        using (var h = GridHarness(
            yengine,
            ("OSSL", "OSFunctionThreatLevel", "Moderate"),
            ("GridInfoService", "login", GridInfoLoginUrl),
            ("GridInfoService", "ferroan-grid-key", GridInfoCustomValue)))
        {
            Line(sb, "section threat");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel = Moderate");
            Line(sb, "service login = " + GridInfoLoginUrl);
            Line(sb, "service ferroan-grid-key = " + GridInfoCustomValue);
            Line(sb, "server-uri " + h.Scene.RegionInfo.ServerURI);
            UUID asset = GridAsset(2);
            UUID item = h.RezScript(GridInfoAllScript, asset);
            WriteGridRun(sb, h, "threat", item, GridInfoAllScript, asset, 9, expectStop: false);
        }

        // ── configured: the same stances, and the scene grid config the
        // section installs the way `Scene.cs` 948 builds it — a configured
        // `GridInfo` over the scene's own `RegionInfo.ServerURI`. The two
        // name keys in two sections are the later-section-overwrites rule,
        // the two URIs are the `OSHHTPHost` normalization's two shapes.
        using (var h = GridHarness(
            yengine,
            ("OSSL", "OSFunctionThreatLevel", "Moderate"),
            ("GridInfoService", "login", GridInfoLoginUrl),
            ("GridInfoService", "ferroan-grid-key", GridInfoCustomValue)))
        {
            var gridConfig = new IniConfigSource();
            gridConfig.AddConfig("SimulatorFeatures").Set("GridName", "Simulator Features Name");
            // One `AddConfig` per section — a second call for the same name
            // throws, so the section's two keys are set off one handle.
            var gridSection = gridConfig.AddConfig("GridInfo");
            gridSection.Set("GridName", "GridInfo Name");
            gridSection.Set("GridNick", "Grid Nick");
            var constSection = gridConfig.AddConfig("Const");
            constSection.Set("HomeURI", "HTTPS://LocalHost:8080/");
            constSection.Set("GatekeeperURI", "127.0.0.1");
            h.Scene.SceneGridInfo = new GridInfo(gridConfig, h.Scene.RegionInfo.ServerURI);
            Line(sb, "section configured");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel = Moderate");
            Line(sb, "service login = " + GridInfoLoginUrl);
            Line(sb, "service ferroan-grid-key = " + GridInfoCustomValue);
            Line(sb, "gridinfo SimulatorFeatures GridName = Simulator Features Name");
            Line(sb, "gridinfo GridInfo GridName = GridInfo Name");
            Line(sb, "gridinfo GridInfo GridNick = Grid Nick");
            Line(sb, "gridinfo Const HomeURI = HTTPS://LocalHost:8080/");
            Line(sb, "gridinfo Const GatekeeperURI = 127.0.0.1");
            Line(sb, "server-uri " + h.Scene.RegionInfo.ServerURI);
            UUID asset = GridAsset(3);
            UUID item = h.RezScript(GridInfoAllScript, asset);
            WriteGridRun(sb, h, "configured", item, GridInfoAllScript, asset, 9, expectStop: false);
        }

        // ── lowercase-key: the constructor's `gridname` fallback, on a scene
        // grid with no URI keys and an engine with no `[GridInfoService]`.
        using (var h = GridHarness(yengine, ("OSSL", "OSFunctionThreatLevel", "Moderate")))
        {
            var gridConfig = new IniConfigSource();
            gridConfig.AddConfig("GridInfo").Set("gridname", "Lowercase Key Grid");
            h.Scene.SceneGridInfo = new GridInfo(gridConfig, h.Scene.RegionInfo.ServerURI);
            Line(sb, "section lowercase-key");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel = Moderate");
            Line(sb, "gridinfo GridInfo gridname = Lowercase Key Grid");
            Line(sb, "server-uri " + h.Scene.RegionInfo.ServerURI);
            UUID asset = GridAsset(4);
            UUID item = h.RezScript(GridInfoAllScript, asset);
            WriteGridRun(sb, h, "lowercase-key", item, GridInfoAllScript, asset, 9, expectStop: false);
        }

        // ── allow-line: the per-function lines, both ways, at the shipped
        // threat maximum: the home answers under its `true` line and the
        // custom key dies under its `false` one.
        using (var h = GridHarness(
            yengine,
            ("OSSL", "Allow_osGetGridHomeURI", "true"),
            ("OSSL", "Allow_osGetGridCustom", "false")))
        {
            Line(sb, "section allow-line");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl Allow_osGetGridHomeURI = true");
            Line(sb, "ossl Allow_osGetGridCustom = false");
            Line(sb, "server-uri " + h.Scene.RegionInfo.ServerURI);
            UUID asset = GridAsset(5);
            UUID item = h.RezScript(GridInfoAllowScript, asset);
            WriteGridRun(sb, h, "allow-line", item, GridInfoAllowScript, asset, 2, expectStop: true);
        }

        // ── switch-off: the master switch off. The two names answer — the
        // `gate=none` markers' stance — and the home dies with the bare
        // `Check()`'s text.
        using (var h = GridHarness(yengine, ("OSSL", "AllowOSFunctions", "false")))
        {
            Line(sb, "section switch-off");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl AllowOSFunctions = false");
            Line(sb, "server-uri " + h.Scene.RegionInfo.ServerURI);
            UUID asset = GridAsset(6);
            UUID item = h.RezScript(GridInfoGatedScript, asset);
            WriteGridRun(sb, h, "switch-off", item, GridInfoGatedScript, asset, 3, expectStop: true);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the grid-info sections: the empty `[Chat]` section the
    /// other ossl sets carry and the section's config lines, each an
    /// `(Section, Key, Value)` triple. The engine name is required to be the
    /// recording's.
    /// </summary>
    private static SchedulerHarness GridHarness(bool yengine, params (string Section, string Key, string Value)[] keys)
    {
        var h = new SchedulerHarness(cfg =>
        {
            cfg.AddConfig("Chat");
            foreach (var (section, key, value) in keys)
            {
                // `AddConfig` throws on a section that already exists (Nini's
                // `ConfigCollection.Add`), so two keys of one section take the
                // section the `Time.cs` `??` pattern does: reuse, then set.
                (cfg.Configs[section] ?? cfg.AddConfig(section)).Set(key, value);
            }
        }, withYEngine: yengine);
        RequireEngines(h, yengine);
        return h;
    }

    /// <summary>
    /// One script's run, as `Creation.cs`'s `WriteRun` runs it: pump until
    /// the gate stopped it or it said every line and waits, then the says,
    /// the state, the status and the queue. A run that neither settles nor
    /// stops fails, and so does one that settles when the section expects a
    /// stop or says the wrong count when it does not.
    /// </summary>
    private static void WriteGridRun(
        StringBuilder sb,
        SchedulerHarness h,
        string name,
        UUID item,
        string script,
        UUID asset,
        int sayCount,
        bool expectStop)
    {
        var tap = new EventTap(h, item);
        bool stopped = tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap);
        if (expectStop)
        {
            Require(stopped, "the " + name + " section's script was not stopped by the gate: " + h.Diagnose(item));
        }
        else
        {
            Require(
                tap.PumpUntil(() => h.SaidOn.Count >= sayCount && h.RunStateOf(item) == "Waiting", Cap),
                "the " + name + " section's script did not say every line: " + h.Diagnose(item));
        }
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        if (expectStop)
        {
            Require(
                status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                "the " + name + " section's stopped script's status is " + status);
            Require(!h.IsOnRunQueue(item), "the " + name + " section's stopped script is still on the run queue");
        }
        else
        {
            Require(
                h.RunStateOf(item) == "Waiting",
                "the " + name + " section's script is " + h.RunStateOf(item) + ", not Waiting");
            Require(
                h.SaidOn.Count == sayCount,
                $"the {name} section said {h.SaidOn.Count} lines, not {sayCount}");
        }
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        // The asset the run rez's with, which a gate's stop shout names. The
        // replay carries the same key on its own item, so the two shouts are
        // compared as bytes and not as a shape.
        UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
        Require(carried == asset, $"the item's asset is {carried}, not this section's {asset}");
        Line(sb, "asset " + carried.ToString());
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "status " + status);
        Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
        Line(sb, "queue " + tap.Queue().Count);
    }
}