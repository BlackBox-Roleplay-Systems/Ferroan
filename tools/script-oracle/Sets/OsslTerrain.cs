// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// ossl-terrain.txt: Q519's eight os* terrain calls (the P4.G15.3 row) —
// osSetTerrainHeight, osTerrainSetHeight, osGetTerrainHeight,
// osTerrainGetHeight, osTerrainFlush, osSetTerrainTexture,
// osSetTerrainTextures and osSetTerrainTextureHeight — recorded on the Phlox
// harness the row's oracle runs, with the estate module the three texture
// writes go through added to the scene the way the pin's own rig adds it
// (EstateChangeSpreadTests.cs 38-42: Initialise, AddRegion, nothing else).
//
// The sections and what each proves:
//
// - heights: the row's "heights at three points" and "a set past the region".
//   Three interior points and the deprecated pair's point are set and read
//   back in one run, every answer said through the exact F text, and the four
//   cells are read off the scene's own heightmap after the run — the stored
//   channel, not the script's answer, so a write that answered 1 without
//   landing fails here. The past-the-region pair runs on both names: the
//   coordinate shout (the function's own name in the text, 13437-13446) and
//   the 0 / 0f answers beside it.
// - textures: "each texture slot". osSetTerrainTexture writes the four
//   classic slots and then its three refusals (the level outside 0-3, the
//   all-zeroes text through the estate method's zero return, 229-230); the
//   four-slot form runs at type 2 (both sets), type 0 (the classic slots
//   only, with the empty entries the zero the write skips) and type 1 (the
//   PBR slots only), then the inventory-name walk with a texture and a
//   material item planted on the part — the type-0 call's material name is
//   the refusal the fallback gate makes (the material type is looked up only
//   at type 1, 13782), and the type-1 call proves both lookups and
//   the write. The three shout forms close the section: the list length, the
//   type outside 0-2 and the name the part holds nothing under. Every run is
//   proved by the eight-slot settings read beside it, the region settings the
//   estate methods assign (228-254, 256-328), read the way the pin's harness
//   reads a stored field.
// - elevations: osSetTerrainTextureHeight's four corners and the invalid
//   corner, with the two clamp cases the properties run (RegionSettings.cs
//   286-339 over Constants.cs 60-61: -1000 in is -100, 5000 out is 4000),
//   proved by the eight-elevation read beside the run.
// - flush: the call's silence. The pin's TaintTerrain reaches viewers, not
//   the script, and the harness scene registers no terrain module, so the
//   recording is the run's own says around two flushes — the second inside
//   the 60-second window the per-script stamp suppresses (13490) — and the
//   script alive after them. The gate section's kill is the function's other
//   observable.
// - gate: the master switch off (AllowOSFunctions=false), the kill osSetTerrainFlush's
//   OsslCheck throws, the marker say and the shout beside it, in the
//   RunOsDisabled shape the inertia set's gate section records. The kill is
//   the frame handler's own, not the generated arm's: the flush's marker
//   carries `gate=handler`, because the pin's body stamps before it checks
//   (13491 ahead of 13492) and a test in front would take no stamp.
// - threat: the shipped threat stance (the gate's own default, recorded
//   explicitly so the replay builds the same one): osSetTerrainHeight's High
//   call refused at the handler's own gate test, the refusal's text (the two
//   spaces after "denied" and all) carried by the kill shout. This is the
//   section that proves the handler runs the gate.
// - gate-reset: the same master switch and the same script as gate, and the
//   second call the first one's stamp owes. The kill stamps (13491) before
//   the gate refuses (13492); the scheduler's reset of the crashed script
//   runs a fresh state_entry over the same Interpreter and so the same
//   LSLSystemAPI (`PhloxExecutionScheduler.cs` 841-903, `Interpreter.cs`
//   122-126, `LSLSystemAPI.cs` 691-696, which clears no field of the kind),
//   so the flush inside the minute returns at the throttle (13490) before
//   any gate test, and the script says its after marker and lives. A port
//   that let a master-switch test run in front of the stamp kills this
//   second call too, which is the one difference the gate section alone
//   cannot show: both record one kill and one marker.
//
// The runs rezz into the placed part (the harness's RezScriptInto), as the
// inertia sections run; the write runs say nothing, their proof being the
// settings and heightmap reads beside them. The gate sections' assets are
// pinned because the kill shout names the asset.
//
// The estate writes' tail steps: RegionSettings.Save() raises OnSave, which
// nothing in the harness subscribes, and TriggerRegionInfoChange() runs the
// region's change timer and event — neither reaches a recorded line, and both
// are the omissions docs/found/Q519.md records. sendRegionHandshakeToAll()
// finds no client on the harness scene and sends nothing.

using OpenSim.Region.CoreModules.World.Estate;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class OsslTerrainSet : RecordingSet
    {
        public override string Name => "ossl-terrain";

        public override string Record(string revision, bool yengine) => RunOsslTerrain(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("ossl-terrain-heights.lsl", OsslTerrainHeightsScript),
                ("ossl-terrain-base.lsl", OsslTerrainBaseScript),
                ("ossl-terrain-badtext.lsl", OsslTerrainBadTextScript),
                ("ossl-terrain-two.lsl", OsslTerrainTwoScript),
                ("ossl-terrain-classic.lsl", OsslTerrainClassicScript),
                ("ossl-terrain-pbr.lsl", OsslTerrainPbrScript),
                ("ossl-terrain-names.lsl", OsslTerrainNamesScript),
                ("ossl-terrain-shouts.lsl", OsslTerrainShoutsScript),
                ("ossl-terrain-elevations.lsl", OsslTerrainElevationsScript),
                ("ossl-terrain-flush.lsl", OsslTerrainFlushScript),
                ("ossl-terrain-gate.lsl", OsslTerrainGateScript),
                ("ossl-terrain-threat.lsl", OsslTerrainThreatScript),
            };
    }

    // ── The pinned ids (Q519) ─────────────────────────────────────────────────

    // Every id a recorded line names, in the row's block: the texture keys the
    // settings reads show, the planted items' assets the name walk writes and
    // the two gate assets the kill shouts carry.
    private const string KeyA = "00000000-0000-0000-0000-000005190001";
    private const string KeyB = "00000000-0000-0000-0000-000005190002";
    private const string KeyC = "00000000-0000-0000-0000-000005190003";
    private const string KeyD = "00000000-0000-0000-0000-000005190004";
    private const string KeyE = "00000000-0000-0000-0000-000005190005";
    private const string KeyZero = "00000000-0000-0000-0000-000000000000";
    private const string KeyF0 = "00000000-0000-0000-0000-000005190006";
    private const string KeyF1 = "00000000-0000-0000-0000-000005190007";
    private const string KeyF2 = "00000000-0000-0000-0000-000005190008";
    private const string KeyF3 = "00000000-0000-0000-0000-000005190009";
    private const string KeyG0 = "00000000-0000-0000-0000-00000519000a";
    private const string KeyG2 = "00000000-0000-0000-0000-00000519000c";
    private const string KeyH1 = "00000000-0000-0000-0000-00000519000d";
    private const string KeyH3 = "00000000-0000-0000-0000-00000519000f";
    private const string KeyJ0 = "00000000-0000-0000-0000-000005190010";
    private const string KeyJ1 = "00000000-0000-0000-0000-000005190011";
    private const string KeyJ2 = "00000000-0000-0000-0000-000005190012";
    private const string KeyJ3 = "00000000-0000-0000-0000-000005190013";

    // The planted items the name walk finds: a texture and a material under
    // names no key looks like, the pair the type-1 fallback exists for.
    private static readonly UUID PlantedTexture = new("00000000-0000-0000-0000-000005190030");
    private static readonly UUID PlantedMaterial = new("00000000-0000-0000-0000-000005190031");
    private const string PlantedTextureName = "planted-texture";
    private const string PlantedMaterialName = "planted-material";

    // The three kill-shaped sections' assets, named by their kill shouts.
    // gate-reset's is its own though it runs the gate section's script: the
    // first of its two runs dies under this asset's name, so a recording that
    // swapped the two sections would carry a shout naming the wrong one.
    private static readonly UUID GateAssetMaster = new("00000000-0000-0000-0000-000005190020");
    private static readonly UUID GateAssetThreat = new("00000000-0000-0000-0000-000005190021");
    private static readonly UUID GateAssetReset = new("00000000-0000-0000-0000-000005190022");

    // The config lines the sections record, the replay builds the same gate
    // from: High for the sections whose gated calls must run, the master
    // switch off and the shipped VeryLow for the three kill-shaped sections.
    private const string HighConfig = "OSFunctionThreatLevel=High";
    private const string MasterOffConfig = "AllowOSFunctions=false";
    private const string ShippedConfig = "OSFunctionThreatLevel=VeryLow";

    // ── The scripts (Q519) ────────────────────────────────────────────────────

    // The heights run: three interior points and the deprecated pair's point,
    // each set answered and read back through the exact F text, then the
    // past-the-region pair on both names. The shouts the refusals make land
    // between the says that name them, as the calls run before the llSay.
    private static string OsslTerrainHeightsScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            sb.Append("        llSay(0, \"set1 \" + (string)osSetTerrainHeight(10, 20, 76.5));\n");
            sb.Append("        llSay(0, \"get1 \" + F(osGetTerrainHeight(10, 20)));\n");
            sb.Append("        llSay(0, \"set2 \" + (string)osSetTerrainHeight(100, 50, -42.25));\n");
            sb.Append("        llSay(0, \"get2 \" + F(osGetTerrainHeight(100, 50)));\n");
            sb.Append("        llSay(0, \"set3 \" + (string)osSetTerrainHeight(200, 100, 0.0));\n");
            sb.Append("        llSay(0, \"get3 \" + F(osGetTerrainHeight(200, 100)));\n");
            sb.Append("        llSay(0, \"dset \" + (string)osTerrainSetHeight(5, 6, 33.25));\n");
            sb.Append("        llSay(0, \"dget \" + F(osTerrainGetHeight(5, 6)));\n");
            sb.Append("        llSay(0, \"oob-set \" + (string)osSetTerrainHeight(256, 0, 1.0));\n");
            sb.Append("        llSay(0, \"oob-get \" + F(osGetTerrainHeight(256, 0)));\n");
            sb.Append("        llSay(0, \"doob-set \" + (string)osTerrainSetHeight(-1, 5, 1.0));\n");
            sb.Append("        llSay(0, \"doob-get \" + F(osTerrainGetHeight(0, 256)));\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // The four slots, then the refusals: the level outside 0-3 on both sides
    // (the silent return, 13759), and the all-zeroes text — which parses, so
    // it is the estate method's own zero return (229-230) that stays silent.
    // The key E differs from A to D so a refusal that wrote anyway would show.
    private static string OsslTerrainBaseScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        osSetTerrainTexture(0, \"" + KeyA + "\");\n"
        + "        osSetTerrainTexture(1, \"" + KeyB + "\");\n"
        + "        osSetTerrainTexture(2, \"" + KeyC + "\");\n"
        + "        osSetTerrainTexture(3, \"" + KeyD + "\");\n"
        + "        osSetTerrainTexture(-1, \"" + KeyE + "\");\n"
        + "        osSetTerrainTexture(4, \"" + KeyE + "\");\n"
        + "        osSetTerrainTexture(0, \"" + KeyZero + "\");\n"
        + "    }\n}\n";

    // The parse refusal's own texts: a string no UUID is and the empty string,
    // both at a key parameter. The engine's own type check is what these two
    // calls meet — the section records whether the script compiles at all,
    // and the replay builds whatever it answers.
    private static string OsslTerrainBadTextScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        osSetTerrainTexture(0, \"not-a-key\");\n"
        + "        osSetTerrainTexture(1, \"\");\n"
        + "    }\n}\n";

    // Type 2: both sets, all four slots.
    private static string OsslTerrainTwoScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        osSetTerrainTextures([\"" + KeyF0 + "\", \"" + KeyF1 + "\", \"" + KeyF2 + "\", \"" + KeyF3 + "\"], 2);\n"
        + "    }\n}\n";

    // Type 0: the classic slots, the empty entries the zero the write skips
    // (13779), so slots 1 and 3 keep the type-2 run's keys.
    private static string OsslTerrainClassicScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        osSetTerrainTextures([\"" + KeyG0 + "\", \"\", \"" + KeyG2 + "\", \"\"], 0);\n"
        + "    }\n}\n";

    // Type 1: the PBR slots, the empty entries again, so the classic set keeps
    // the classic run's writes and the PBR slots 0 and 2 keep the type-2 run's.
    private static string OsslTerrainPbrScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        osSetTerrainTextures([\"\", \"" + KeyH1 + "\", \"\", \"" + KeyH3 + "\"], 1);\n"
        + "    }\n}\n";

    // The name walk. The first call's material name is the refusal the
    // fallback gate makes: at type 0 the material type is not looked up
    // (13782), so the name the part holds only under Material answers
    // the third ShoutError and nothing is written. The second call at type 1
    // finds both — the texture name on the first lookup, the material name on
    // the fallback — and writes the four PBR slots.
    private static string OsslTerrainNamesScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        osSetTerrainTextures([\"" + PlantedTextureName + "\", \"" + PlantedMaterialName + "\", \"" + KeyJ0 + "\", \"" + KeyJ1 + "\"], 0);\n"
        + "        osSetTerrainTextures([\"" + PlantedTextureName + "\", \"" + PlantedMaterialName + "\", \"" + KeyJ2 + "\", \"" + KeyJ3 + "\"], 1);\n"
        + "    }\n}\n";

    // The three shout forms: the list length, the type outside 0-2, and the
    // name the part holds nothing under at either lookup.
    private static string OsslTerrainShoutsScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        osSetTerrainTextures([\"" + KeyA + "\", \"" + KeyB + "\", \"" + KeyC + "\"], 0);\n"
        + "        osSetTerrainTextures([\"" + KeyA + "\", \"" + KeyB + "\", \"" + KeyC + "\", \"" + KeyD + "\"], 3);\n"
        + "        osSetTerrainTextures([\"no-such-item\", \"" + KeyB + "\", \"" + KeyC + "\", \"" + KeyD + "\"], 0);\n"
        + "    }\n}\n";

    // The four corners and the invalid one, with the clamp's two cases at
    // corner 1: -1000 in is -100 and 5000 out is 4000 through the properties
    // (RegionSettings.cs 286-339). Corner 4 is the estate method's
    // default: return (706-707) — a wrap into slot 0 would overwrite the
    // corner-0 pair the read shows.
    private static string OsslTerrainElevationsScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        osSetTerrainTextureHeight(0, 5.0, 70.0);\n"
        + "        osSetTerrainTextureHeight(1, -1000.0, 5000.0);\n"
        + "        osSetTerrainTextureHeight(2, 10.5, 60.25);\n"
        + "        osSetTerrainTextureHeight(3, 2.5, 90.0);\n"
        + "        osSetTerrainTextureHeight(4, 1.0, 2.0);\n"
        + "    }\n}\n";

    // The flush's silence: markers around two flushes, the second inside the
    // window the per-script stamp suppresses. The script says nothing else —
    // TaintTerrain reaches viewers, and the harness scene has none and no
    // terrain module.
    private static string OsslTerrainFlushScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"flush-before\");\n"
        + "        osTerrainFlush();\n"
        + "        llSay(0, \"flush-between\");\n"
        + "        osTerrainFlush();\n"
        + "        llSay(0, \"flush-after\");\n"
        + "    }\n}\n";

    // The kill sections' scripts: a marker, the gated call, a marker the kill
    // never reaches. The reset section runs this one too — its first run dies
    // at the call exactly as the gate section's does, and its second, over
    // the reset, reaches the marker the throttle lets it through to.
    private static string OsslTerrainGateScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osTerrainFlush();\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    private static string OsslTerrainThreatScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osSetTerrainHeight(10, 20, 76.5);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    // ── The reads ─────────────────────────────────────────────────────────────

    /// <summary>A double as its round-trip text, the harness's own reading.</summary>
    private static string D(double value) => value.ToString("R", ServerCulture);

    /// <summary>
    /// The eight slots the estate methods assign, in the order the recording
    /// names them: TerrainTexture1-4 then TerrainPBR1-4 (228-254, 256-328).
    /// </summary>
    private static string TerrainSettingsRead(SchedulerHarness h)
    {
        var rs = h.Scene.RegionInfo.RegionSettings;
        return "settings "
            + rs.TerrainTexture1 + " " + rs.TerrainTexture2 + " " + rs.TerrainTexture3 + " " + rs.TerrainTexture4
            + " " + rs.TerrainPBR1 + " " + rs.TerrainPBR2 + " " + rs.TerrainPBR3 + " " + rs.TerrainPBR4;
    }

    /// <summary>
    /// The eight elevations the corner write assigns, corner order SW, NW, SE,
    /// NE (686-713) — Elevation1 of every corner then Elevation2.
    /// </summary>
    private static string TerrainElevationsRead(SchedulerHarness h)
    {
        var rs = h.Scene.RegionInfo.RegionSettings;
        return "elevations "
            + D(rs.Elevation1SW) + " " + D(rs.Elevation1NW) + " " + D(rs.Elevation1SE) + " " + D(rs.Elevation1NE)
            + " " + D(rs.Elevation2SW) + " " + D(rs.Elevation2NW) + " " + D(rs.Elevation2SE) + " " + D(rs.Elevation2NE);
    }

    /// <summary>
    /// One stored heightmap cell, the channel's own reading — the proof the
    /// height call's write landed where it named, beside the script's answer.
    /// </summary>
    private static string HeightmapRead(SchedulerHarness h, int x, int y) =>
        "heightmap " + x + " " + y + " " + ((float)h.Scene.Heightmap[x, y]).ToString("R", ServerCulture);

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The seven sections: the heights and their stored cells, the texture slots
    /// with the settings read beside every run, the elevations, the flush's
    /// silence, and the three kill-shaped sections — the two kills and the
    /// reset whose second call the first kill's stamp owes.
    /// </summary>
    private static string RunOsslTerrain(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        RunTerrainHeights(sb, yengine);
        RunTerrainTextures(sb, yengine);
        RunTerrainElevations(sb, yengine);
        RunTerrainFlush(sb, yengine);
        RunTerrainGate(
            sb, yengine, "gate", MasterOffConfig,
            cfg => cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false"),
            GateAssetMaster, OsslTerrainGateScript,
            "OSSL Permission Error: All unsafe OSSL funtions disabled");
        RunTerrainGateReset(sb, yengine);
        RunTerrainGate(
            sb, yengine, "threat", ShippedConfig,
            cfg => cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "VeryLow"),
            GateAssetThreat, OsslTerrainThreatScript,
            "OSSL Permission Error: osSetTerrainHeight permission denied.  Allowed threat level is VeryLow but function threat level is High");

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the terrain sections: the chat config the said runs use,
    /// the chat module that records every llSay, and the estate module the
    /// three texture writes go through, added as the pin's own rig adds it.
    /// </summary>
    private static SchedulerHarness TerrainHarness(bool yengine, Action<IConfigSource> configure)
    {
        var h = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                configure?.Invoke(cfg);
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        var estate = new EstateManagementModule();
        estate.Initialise(new IniConfigSource());
        estate.AddRegion(h.Scene);
        return h;
    }

    /// <summary>
    /// One section's harness on the High threat line, with the placed part the
    /// runs rezz into.
    /// </summary>
    private static (SchedulerHarness Harness, SceneObjectPart Part) TerrainSection(bool yengine)
    {
        var h = TerrainHarness(yengine, cfg => cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "High"));
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        return (h, part);
    }

    /// <summary>
    /// One run of a section: rez the script into the part, pump until it
    /// settled on its cases and waits, and write the run's lines — its name,
    /// its script's hash, every line it said and the queue it left. The run
    /// fails loudly unless the script settled and said exactly the recorded
    /// number of lines.
    /// </summary>
    private static void RunTerrainSection(
        SchedulerHarness h, StringBuilder sb, SceneObjectPart part,
        string name, string script, int says)
    {
        int before = h.SaidOn.Count;
        UUID item = h.RezScriptInto(part, script);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the ossl-terrain " + name + " script did not settle: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the ossl-terrain " + name + " script is " + h.RunStateOf(item));
        var runSaid = h.SaidOn.Skip(before).ToList();
        if (runSaid.Count != says)
            throw new InvalidOperationException($"the ossl-terrain {name} run said {runSaid.Count} lines, not {says}");
        Line(sb, "run " + name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        foreach (var (channel, message) in runSaid)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>The heights section: the run, then the four stored cells.</summary>
    private static void RunTerrainHeights(StringBuilder sb, bool yengine)
    {
        var (h, part) = TerrainSection(yengine);
        using var _ = h;
        Line(sb, "section heights");
        Line(sb, "config " + HighConfig);
        Line(sb, "engine " + h.Engine.Name);
        // Twelve says and the four coordinate shouts: the set/get pairs of
        // three points and the deprecated pair, then the past-the-region pair
        // on both names.
        RunTerrainSection(h, sb, part, "heights", OsslTerrainHeightsScript, 16);
        Line(sb, HeightmapRead(h, 10, 20));
        Line(sb, HeightmapRead(h, 100, 50));
        Line(sb, HeightmapRead(h, 200, 100));
        Line(sb, HeightmapRead(h, 5, 6));
    }

    /// <summary>
    /// The textures section: the settings read, then every run with the read
    /// beside it. The order is the state's: the four slots and the refusals,
    /// the type-2 both-set write, the type-0 classic write over it, the type-1
    /// PBR write, the name walk, and the three shout forms last so the final
    /// read shows the writes none of them made.
    /// </summary>
    private static void RunTerrainTextures(StringBuilder sb, bool yengine)
    {
        var (h, part) = TerrainSection(yengine);
        using var _ = h;
        // The two planted items the name walk finds, added the way the pin's
        // own rig adds an inventory item (Animation.cs 475-485): a
        // TaskInventoryItem under the pinned asset ids, before the runs.
        part.Inventory.AddInventoryItem(
            new TaskInventoryItem
            {
                ItemID = UUID.Random(),
                AssetID = PlantedTexture,
                Name = PlantedTextureName,
                Type = (int)AssetType.Texture,
                InvType = (int)InventoryType.Texture,
            },
            false);
        part.Inventory.AddInventoryItem(
            new TaskInventoryItem
            {
                ItemID = UUID.Random(),
                AssetID = PlantedMaterial,
                Name = PlantedMaterialName,
                Type = (int)AssetType.Material,
                InvType = (int)InventoryType.Material,
            },
            false);
        Line(sb, "section textures");
        Line(sb, "config " + HighConfig);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, TerrainSettingsRead(h));
        RunTerrainSection(h, sb, part, "base", OsslTerrainBaseScript, 0);
        Line(sb, TerrainSettingsRead(h));
        RunTerrainSection(h, sb, part, "badtext", OsslTerrainBadTextScript, 0);
        Line(sb, TerrainSettingsRead(h));
        RunTerrainSection(h, sb, part, "two", OsslTerrainTwoScript, 0);
        Line(sb, TerrainSettingsRead(h));
        RunTerrainSection(h, sb, part, "classic", OsslTerrainClassicScript, 0);
        Line(sb, TerrainSettingsRead(h));
        RunTerrainSection(h, sb, part, "pbr", OsslTerrainPbrScript, 0);
        Line(sb, TerrainSettingsRead(h));
        // The name walk's first call shouts once (the material name at type 0)
        // and writes nothing; the second writes the four PBR slots.
        RunTerrainSection(h, sb, part, "names", OsslTerrainNamesScript, 1);
        Line(sb, TerrainSettingsRead(h));
        RunTerrainSection(h, sb, part, "shouts", OsslTerrainShoutsScript, 3);
        Line(sb, TerrainSettingsRead(h));
    }

    /// <summary>The elevations section: the read, the run, the read.</summary>
    private static void RunTerrainElevations(StringBuilder sb, bool yengine)
    {
        var (h, part) = TerrainSection(yengine);
        using var _ = h;
        Line(sb, "section elevations");
        Line(sb, "config " + HighConfig);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, TerrainElevationsRead(h));
        RunTerrainSection(h, sb, part, "elevations", OsslTerrainElevationsScript, 0);
        Line(sb, TerrainElevationsRead(h));
    }

    /// <summary>The flush section: the run's three markers and the silence.</summary>
    private static void RunTerrainFlush(StringBuilder sb, bool yengine)
    {
        var (h, part) = TerrainSection(yengine);
        using var _ = h;
        Line(sb, "section flush");
        Line(sb, "config " + HighConfig);
        Line(sb, "engine " + h.Engine.Name);
        RunTerrainSection(h, sb, part, "flush", OsslTerrainFlushScript, 3);
    }

    /// <summary>
    /// One kill section, in the RunOsDisabled shape the inertia set's gate
    /// section records: the config line, the script's hash and asset, the
    /// marker and the kill shout, the stopped status and the queue.
    /// </summary>
    private static void RunTerrainGate(
        StringBuilder sb, bool yengine, string name, string config,
        Action<IConfigSource> configure, UUID asset, string script, string reason)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false");
                configure(cfg);
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        UUID item = h.RezScript(script, asset);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap))
            throw new InvalidOperationException("the ossl-terrain " + name + " script was not killed: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        if (!status.Contains("RunState=Killed") || !status.Contains("GeneralEnable=False"))
            throw new InvalidOperationException("the ossl-terrain " + name + " script's status is " + status);
        if (h.IsOnRunQueue(item))
            throw new InvalidOperationException("the ossl-terrain " + name + " script is still on the run queue");
        if (h.SaidOn.Count != 2)
            throw new InvalidOperationException($"the ossl-terrain {name} script said {h.SaidOn.Count} lines, not two");
        var (shoutChannel, shoutMessage) = h.SaidOn[1];
        string expected =
            "Script error: Script " + asset +
            " encountered a problem and was stopped: " + reason;
        if (shoutChannel != global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL || shoutMessage != expected)
            throw new InvalidOperationException("the ossl-terrain " + name + " script's shout is " + shoutChannel + " " + shoutMessage);

        Line(sb, "section " + name);
        Line(sb, "config " + config);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "asset " + asset);
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "status " + status);
        Line(sb, "on-run-queue false");
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// The reset section: the master switch off and the gate section's own
    /// script, run twice over one reset. The first run dies at the flush's
    /// OsslCheck (13492) after the stamp (13491) is taken, so the kill it
    /// records is the gate section's kill and nothing more. The reset is the
    /// scheduler's own — `ResetOnScheduler` queues `ResetScript`, and
    /// `ResetNow` (841-903) takes a crashed script back: `TerminatedReason`
    /// cleared, `GeneralEnable` on, a fresh `state_entry` posted, over the
    /// same `Interpreter` and so the same `SyscallShim` and `LSLSystemAPI`
    /// (`Interpreter.cs` 122-126, `m_Apis` 164, the API built once at 276).
    /// `OnScriptReset` clears no field of the kind (691-696), so
    /// `m_lastOsTerrainFlush` (13484) survives it and the second flush is
    /// inside the minute: the body returns at the throttle (13490) before it
    /// reaches the gate, the script says its after marker and settles Waiting.
    /// <para>
    /// The recorded lines are both runs' says in order with a `reset` line
    /// between them and the settled status after. A port that ran a
    /// master-switch test in front of the stamp takes none on the first run
    /// and kills the second: the pump below would then never see Waiting, and
    /// were it to settle killed the four-say and status checks would name it.
    /// </para>
    /// </summary>
    private static void RunTerrainGateReset(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false");
                cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        UUID item = h.RezScript(OsslTerrainGateScript, GateAssetReset);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap))
            throw new InvalidOperationException("the ossl-terrain gate-reset script was not killed: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string killed = h.StatusOf(item);
        if (!killed.Contains("RunState=Killed") || !killed.Contains("GeneralEnable=False"))
            throw new InvalidOperationException("the ossl-terrain gate-reset script's first status is " + killed);
        if (!killed.Contains("terminated=OSSL Permission Error: All unsafe OSSL funtions disabled"))
            throw new InvalidOperationException("the ossl-terrain gate-reset script's first stop is not the master switch's: " + killed);
        if (h.IsOnRunQueue(item))
            throw new InvalidOperationException("the ossl-terrain gate-reset script is still on the run queue after the kill");
        var first = h.SaidOn.ToList();
        if (first.Count != 2)
            throw new InvalidOperationException($"the ossl-terrain gate-reset script said {first.Count} lines before the kill, not two");
        if (first[1].Item1 != global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL)
            throw new InvalidOperationException("the ossl-terrain gate-reset script's kill line is not on the debug channel");

        // The state the pump above proved, which the reset line carries: a
        // killed script is the one `ResetNow` takes back (841-903), and the
        // recorded word is what the harness read rather than a word this file
        // assumes.
        string killed_state = h.RunStateOf(item);

        // The pin's reset of a crashed script, which keeps the API object the
        // stamp lives in.
        h.ResetOnScheduler(item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the ossl-terrain gate-reset script did not settle after the reset — the second flush was refused where the pin returns at the throttle: "
                + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        if (!status.Contains("RunState=Waiting") || !status.Contains("GeneralEnable=True"))
            throw new InvalidOperationException("the ossl-terrain gate-reset script's settled status is " + status);
        var all = h.SaidOn.ToList();
        if (all.Count != 4)
            throw new InvalidOperationException($"the ossl-terrain gate-reset script said {all.Count} lines over both runs, not four");
        if (all[0] != first[0] || all[1] != first[1])
            throw new InvalidOperationException("the ossl-terrain gate-reset script's second run displaced the first run's lines");
        if (all[2].Item2 != "before" || all[3].Item2 != "after")
            throw new InvalidOperationException(
                $"the ossl-terrain gate-reset script's second run said {all[2].Item2} and {all[3].Item2}, not before and after");

        Line(sb, "section gate-reset");
        Line(sb, "config " + MasterOffConfig);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(OsslTerrainGateScript))));
        Line(sb, "asset " + GateAssetReset);
        foreach (var (channel, message) in first)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "reset " + killed_state);
        foreach (var (channel, message) in all.Skip(first.Count))
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "status " + status);
        Line(sb, "on-run-queue false");
        Line(sb, "queue " + tap.Queue().Count);
    }
}