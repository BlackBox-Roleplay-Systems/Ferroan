// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// ground-edits.txt: Q458's llModifyLand, llSetGroundTexture and
// llGetGroundTexture recording (the P4.G7.6 row), five sections on five
// scene states:
//
// - texture_owner, texture_manager and texture_denied: one texture script —
//   the four initial corner reads, four corner sets with readbacks, a named
//   inventory item, a missing name, the parsed zero UUID, the corner-7 clamp
//   on a set and the -1 and 99 clamps on a get — rezzed into a part owned by
//   the estate's owner, by one of its managers, and by a stranger who is
//   neither. The gate is EstateSettings.IsEstateManagerOrOwner
//   (LSLSystemAPI.cs 21516-21520, EstateSettings.cs 376-379): the owner and
//   manager sections record every set landing on its corner, the stranger
//   section records the pin's refusal — "llSetGroundTexture: requires estate
//   manager permissions" on DEBUG_CHANNEL (SlConst.cs 77), spoken by
//   ShoutError (LSLSystemAPI.cs 658-663) through SimChat, so each refused
//   set is followed on channel 2147483647 by its readback answering the
//   untouched corner. RegionSettings pins the four corners to this set's own
//   UUIDs (the setters map only the zero UUID, RegionSettings.cs 225-254),
//   so an initial read is neither a default texture nor another section's
//   value; the set_named case resolves through FindInventoryItem's ordinal
//   name match on AssetType.Texture (LSLSystemAPI.cs 19519-19527); set_zero
//   parses as the zero UUID and the setter maps it to
//   DEFAULT_TERRAIN_TEXTURE_1, which the readback carries; set_missing hits
//   the silent return at 21527 — and the set plants a notecard carrying that
//   exact name, so the resolve's type conjunct is observable too: the pin
//   skips the notecard at 19524 and returns silently exactly as for a truly
//   missing name, while a port that dropped the type conjunct resolves the
//   notecard and answers its asset.
// - modify_allow and modify_denied: one brush script — 29 llModifyLand calls
//   (actions 0-5 against brushes 0-3, then the five cast cases: unknown 6,
//   256 wrapping to Flatten, -1 wrapping to 255 (unknown), brush 256
//   wrapping to 0, brush -1 wrapping to 255, which takes the size>2 arm) —
//   each followed by 17 llGround reads around the part, on the filled
//   terrain with the part's owner a stranger. The allow section's parcel
//   carries AllowTerraform, so CanTerraformLand (PermissionsModule.cs
//   2029-2073) answers true for every cell and every brush paints; the deny
//   section's parcel carries no flag and the stranger is neither its owner
//   nor estate staff, allowed stays false, and every readback answers the
//   untouched fill. The pin's whole brush path runs here through the real
//   script call: llModifyLand (LSLSystemAPI.cs 6717-6733) truncates both
//   arguments to bytes — the (byte) casts wrap — and hands the module
//   ModifyTerrain(owner, AbsolutePosition, brush, action); the module's size
//   ladder and duration table (TerrainModule.cs 522-555) and its
//   client_OnModifyTerrain paint path (1365-1544, cooldown 1363 and
//   1369-1370, the busy lock 1371, the god check 1378, the per-cell
//   CanTerraformLand 1409, the estate limits 1052-1070 and 1424-1425, the
//   unknown-action LogDebug arm 1428-1430, the 20 ms cooldown reset in the
//   finally 1535-1542) are the pin's own. The 50 ms sleep before each brush
//   keeps the cooldown clear on both engines; a brush inside it, inside the
//   lock, or denied by permissions is a silent drop on both sides, and Q624's
//   WaitMsBefore fixtures prove the drop mechanism itself.
//
// The answers are the script's own exact F text (the pin's float spelling),
// one llSay line per case on channel 0 and the refusals on channel
// 2147483647, in arrival order. ground-edits-texture.lsl and
// ground-edits-modify.lsl are the scripts; their -cases.txt files the name
// and expression of every said line. The Rust compare in
// crates/ferroan-scene/src/frame/tests/ground_edits_replay.rs replays all
// five sections on the Ferroan frame through the region-start path over the
// same fill, the same estate, the same parcels and the same part positions.
//
// The sections run rezz into the placed part (the harness's RezScriptInto,
// the engine's OnRezScript through reflection), which is the rez entry; the
// answers are the engine's and the terrain's. The --yengine flag stands
// YEngine up beside Phlox as in every other set, but the scripts rez into
// the harness's Phlox engine, where llSetGroundTexture and llGetGroundTexture
// exist (LSLSystemAPI.cs 21510, 22328), so the files do not move with it.
//
// Two pin behaviours have no frame-side seam and are recorded as
// divergences, not cases (docs/found/Q458.md): RegionSettings.Save()
// (21539) fires OnSave with no subscriber here, and Ferroan's frame writes
// no settings row; TriggerEstateToolsSunUpdate (21541) has no subscribers at
// the pin (EventManager.cs 2938-2948, none anywhere in Source), so neither
// a save nor a sun update is observable in this recording. StoreUndoState
// (TerrainModule.cs 1563-1564) is empty at the pin. The part is the section
// owner's root, and a recording part has one part: the brush goes to
// m_host.OwnerID and m_host.AbsolutePosition, which the single-part part
// answers exactly.

using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.CoreModules.World.Terrain;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class GroundEditsSet : RecordingSet
    {
        public override string Name => "ground-edits";

        public override string Record(string revision, bool yengine) => RunGroundEdits(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("ground-edits-texture.lsl", TextureScript),
                ("ground-edits-texture-cases.txt", CasesText(TextureCases)),
                ("ground-edits-modify.lsl", ModifyScript),
                ("ground-edits-modify-cases.txt", CasesText(ModifyCases)),
            };
    }

    // ── The pinned ids of this row (Q458) ─────────────────────────────────────
    //
    // The 0000045800xx block is this row's alone: no other set or fixture
    // names it. The estate is Lord and Manager; Stranger is the part owner
    // the gate and the terraform checks must refuse; Landlord owns the
    // parcel; the parts carry their own ids so the Rust compare can place
    // the same five.

    private static readonly UUID GeLord = new("00000000-0000-0000-0000-000004580001");
    private static readonly UUID GeManager = new("00000000-0000-0000-0000-000004580002");
    private static readonly UUID GeStranger = new("00000000-0000-0000-0000-000004580003");
    private static readonly UUID GeLandlord = new("00000000-0000-0000-0000-000004580004");
    private static readonly UUID GeParcelGlobal = new("00000000-0000-0000-0000-000004580005");

    private static readonly UUID GePartOwner = new("00000000-0000-0000-0000-000004580011");
    private static readonly UUID GePartManager = new("00000000-0000-0000-0000-000004580012");
    private static readonly UUID GePartDenied = new("00000000-0000-0000-0000-000004580013");
    private static readonly UUID GePartAllow = new("00000000-0000-0000-0000-000004580014");
    private static readonly UUID GePartDeny = new("00000000-0000-0000-0000-000004580015");

    // The four initial corner textures: this set's own UUIDs, so the initial
    // reads answer values no default and no other section produces.
    private static readonly UUID GeInit0 = new("00000000-0000-0000-0000-000004580021");
    private static readonly UUID GeInit1 = new("00000000-0000-0000-0000-000004580022");
    private static readonly UUID GeInit2 = new("00000000-0000-0000-0000-000004580023");
    private static readonly UUID GeInit3 = new("00000000-0000-0000-0000-000004580024");

    // The values the sets write, and the named inventory item's ids.
    private static readonly UUID GeSet0 = new("00000000-0000-0000-0000-000004580031");
    private static readonly UUID GeSet1 = new("00000000-0000-0000-0000-000004580032");
    private static readonly UUID GeSet2 = new("00000000-0000-0000-0000-000004580033");
    private static readonly UUID GeSet3 = new("00000000-0000-0000-0000-000004580034");
    private static readonly UUID GeSet4 = new("00000000-0000-0000-0000-000004580035");
    private static readonly UUID GeNamedAsset = new("00000000-0000-0000-0000-000004580041");
    private static readonly UUID GeNamedItem = new("00000000-0000-0000-0000-000004580042");

    // The type-filter probe: a notecard carrying the missing name's exact
    // text, so set_missing's resolve meets a name whose item is not a
    // texture. FindInventoryItem's type conjunct (19524) skips it and the
    // silent return at 21527 fires exactly as for a truly missing name, so
    // the recording keeps its bytes; a port that dropped the conjunct
    // resolves the notecard and answers its asset, and the readback fails.
    // The decoy cannot carry the texture's own name: the pin's task
    // inventory renames a colliding name to "<name> 1"
    // (SceneObjectPartInventory.cs FindAvailableInventoryName 1011-1027,
    // reached through AddInventoryItem 1032-1035 and 1071-1074), which
    // would drop the texture from the resolve entirely and move the
    // recording. The notecard's name is unique, so neither item is renamed.
    // The ids are this set's own, past the named item's.
    private static readonly UUID GeNotecardAsset = new("00000000-0000-0000-0000-000004580043");
    private static readonly UUID GeNotecardItem = new("00000000-0000-0000-0000-000004580044");

    private const string GeNamedTexture = "My Ground Texture";
    private const string GeMissingTexture = "No Such Texture";

    // The part's place, the ground set's own: the fractional parts put the
    // center read on one triangle of its cell, and the brush centers on the
    // part's Z as Flatten's target height (client_OnModifyTerrain passes
    // pos.Z, TerrainModule.cs 556).
    private static readonly Vector3 GePartAt = new(100.25f, 100.75f, 33.5f);

    // The terrain fill: the pin's own recipe (TerrainWindMediaBoxTests.Ground),
    // as the ground sections use — a slope with curvature on both axes. Every
    // term is an exact multiple of 1/16 below 2^8, so every cell height is
    // exact in a float on both sides, and the modulo term keeps no two
    // neighbouring corners equal.
    private static float GeTerrainHeight(int x, int y)
        => 0.5f * x + 0.25f * y + 0.0625f * ((x * x + y * y) % 16);

    private static void GeFillTerrain(Scene scene)
    {
        var map = scene.Heightmap;
        for (int x = 0; x < map.Width; x++)
            for (int y = 0; y < map.Height; y++)
                map[x, y] = GeTerrainHeight(x, y);
    }

    // ── The texture cases (Q458) ──────────────────────────────────────────────

    private static readonly (string Name, string Expr)[] TextureCases =
    {
        // The four corners as the section pinned them: a handler that read
        // another corner, the default texture or the zero UUID answers other
        // text here.
        ("get0", "llGetGroundTexture(0)"),
        ("get1", "llGetGroundTexture(1)"),
        ("get2", "llGetGroundTexture(2)"),
        ("get3", "llGetGroundTexture(3)"),
        // Each corner set through its own corner, read back: the four sets
        // and the four readbacks separate the corner argument from the value.
        ("set_corner0", "llGetGroundTexture(0)"),
        ("set_corner1", "llGetGroundTexture(1)"),
        ("set_corner2", "llGetGroundTexture(2)"),
        ("set_corner3", "llGetGroundTexture(3)"),
        // The named item through the inventory fallback, on corner 2: a
        // handler without the fallback answers the corner's old value.
        ("set_named", "llGetGroundTexture(2)"),
        // The missing name: the pin returns silently at 21527, so the corner
        // keeps its value; a handler that wrote the zero or the default here
        // answers other text.
        ("set_missing", "llGetGroundTexture(3)"),
        // The parsed zero: TryParse succeeds, so the zero reaches the setter
        // and the setter maps it to DEFAULT_TERRAIN_TEXTURE_1 (21522-21527,
        // RegionSettings.cs 230). A handler that returned on the zero, or
        // that wrote it raw, answers other text.
        ("set_zero", "llGetGroundTexture(0)"),
        // The set's clamp: corner 7 lands on 3 (21530); an unclamped handler
        // writes no corner and the readback keeps the previous value.
        ("set_corner_high", "llGetGroundTexture(3)"),
        // The get's clamps: -1 reads corner 0 and 99 reads corner 3
        // (22332); an unclamped get answers the zero UUID's text, which is
        // a value no other case produces.
        ("get_corner_low", "llGetGroundTexture(-1)"),
        ("get_corner_high", "llGetGroundTexture(99)"),
    };

    // The set each case performs before its readback, empty where the case
    // only reads. One list, so the script and the case file cannot drift.
    private static readonly Dictionary<string, string> GeTextureSet = new()
    {
        ["set_corner0"] = $"llSetGroundTexture(\"{GeSet0}\", 0)",
        ["set_corner1"] = $"llSetGroundTexture(\"{GeSet1}\", 1)",
        ["set_corner2"] = $"llSetGroundTexture(\"{GeSet2}\", 2)",
        ["set_corner3"] = $"llSetGroundTexture(\"{GeSet3}\", 3)",
        ["set_named"] = $"llSetGroundTexture(\"{GeNamedTexture}\", 2)",
        ["set_missing"] = $"llSetGroundTexture(\"{GeMissingTexture}\", 3)",
        ["set_zero"] = "llSetGroundTexture(\"00000000-0000-0000-0000-000000000000\", 0)",
        ["set_corner_high"] = $"llSetGroundTexture(\"{GeSet4}\", 7)",
    };

    private static string TextureScript
    {
        get
        {
            var sb = new StringBuilder(2048);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, expr) in TextureCases)
            {
                if (GeTextureSet.TryGetValue(name, out string? set))
                    sb.Append("        ").Append(set).Append(";\n");
                sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The brush cases (Q458) ────────────────────────────────────────────────

    // The 29 brushes: actions 0-5 (Flatten, Raise, Lower, Smooth, Noise,
    // Revert — TerrainModule.cs 55-63) against brushes 0-3, then the five
    // cast cases. Each brush is followed by 17 reads, so every effect's
    // footprint shows at the center and one metre out on each axis, and the
    // five wrap cases answer the module the bytes the LSL arguments cast to.
    private static readonly (int Action, int Brush)[] ModifyBrushes = BuildModifyBrushes();

    private static (int Action, int Brush)[] BuildModifyBrushes()
    {
        var brushes = new List<(int Action, int Brush)>(29);
        for (int action = 0; action <= 5; action++)
            for (int brush = 0; brush <= 3; brush++)
                brushes.Add((action, brush));
        brushes.Add((6, 0));    // an unknown action: the module's LogDebug arm
        brushes.Add((256, 0));  // (byte)256 wraps to Flatten
        brushes.Add((-1, 0));   // (byte)-1 wraps to 255: unknown
        brushes.Add((0, 256));  // (byte)256 wraps to brush 0
        brushes.Add((0, -1));   // (byte)-1 wraps to 255: the size>2 arm
        return brushes.ToArray();
    }

    private static readonly (string Suffix, float Dx, float Dy)[] ModifyOffsets =
    {
        ("c", 0f, 0f),
        ("w1", -1f, 0f), ("w2", -2f, 0f), ("w3", -3f, 0f), ("w4", -4f, 0f),
        ("e1", 1f, 0f), ("e2", 2f, 0f), ("e3", 3f, 0f), ("e4", 4f, 0f),
        ("s1", 0f, -1f), ("s2", 0f, -2f), ("s3", 0f, -3f), ("s4", 0f, -4f),
        ("n1", 0f, 1f), ("n2", 0f, 2f), ("n3", 0f, 3f), ("n4", 0f, 4f),
    };

    private static readonly (string Name, string Expr)[] ModifyCases = BuildModifyCases();

    private static (string Name, string Expr)[] BuildModifyCases()
    {
        var cases = new List<(string Name, string Expr)>(ModifyBrushes.Length * ModifyOffsets.Length);
        for (int i = 0; i < ModifyBrushes.Length; i++)
        {
            var (action, brush) = ModifyBrushes[i];
            string stem = $"b{i:D2}_{ArgText("a", action)}_{ArgText("r", brush)}";
            foreach (var (suffix, dx, dy) in ModifyOffsets)
                cases.Add(($"{stem}_{suffix}", $"F(llGround(<{OffsetText(dx)},{OffsetText(dy)},0.0>))"));
        }
        return cases.ToArray();
    }

    // An LSL argument's name text: the value, or m plus its magnitude when
    // negative, so the case names carry the arguments the script passes.
    private static string ArgText(string prefix, int value)
        => value >= 0 ? prefix + value.ToString(CultureInfo.InvariantCulture)
                      : "m" + (-value).ToString(CultureInfo.InvariantCulture);

    private static string OffsetText(float value)
        => value.ToString("0.0", CultureInfo.InvariantCulture);

    private static string ModifyScript
    {
        get
        {
            var sb = new StringBuilder(ModifyCases.Length * 64);
            sb.Append(ExactText);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            for (int i = 0; i < ModifyBrushes.Length; i++)
            {
                var (action, brush) = ModifyBrushes[i];
                // The 50 ms sleep keeps the module's 20 ms cooldown clear on
                // both engines: a brush inside it is a silent drop, and a
                // recording must not depend on pump timing near a limit.
                sb.Append("        llSleep(0.05);\n");
                sb.Append("        llModifyLand(")
                  .Append(action.ToString(CultureInfo.InvariantCulture)).Append(", ")
                  .Append(brush.ToString(CultureInfo.InvariantCulture)).Append(");\n");
                for (int c = 0; c < ModifyOffsets.Length; c++)
                {
                    var (name, expr) = ModifyCases[i * ModifyOffsets.Length + c];
                    sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
                }
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunGroundEdits(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        string textureHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TextureScript)));
        string modifyHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ModifyScript)));

        // The texture sections: one script, three part owners. The denied
        // section says every case plus the eight refusals.
        int textureSaid = TextureCases.Length;
        int deniedSaid = TextureCases.Length + GeTextureSet.Count;
        RunTextureSection(sb, "texture_owner", GePartOwner, textureHash, yengine, textureSaid);
        RunTextureSection(sb, "texture_manager", GePartManager, textureHash, yengine, textureSaid);
        RunTextureSection(sb, "texture_denied", GePartDenied, textureHash, yengine, deniedSaid);

        // The brush sections: one script, two parcels — one that allows the
        // terraform and one that does not.
        RunModifySection(sb, "modify_allow", GePartAllow, allowTerraform: true, modifyHash, yengine);
        RunModifySection(sb, "modify_denied", GePartDeny, allowTerraform: false, modifyHash, yengine);

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the ground-edits sections: the chat throttle's config
    /// the said runs use, as the ground sections use. The scripts rez into
    /// the harness's Phlox engine under either flag.
    /// </summary>
    private static SchedulerHarness GroundEditsHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        return h;
    }

    /// <summary>
    /// The estate every section runs under: Lord owns it, Manager manages
    /// it, and the setup's random owner goes away with the replacement —
    /// in place, because a LandObject built later captures the settings
    /// object's reference (LandObject.cs 331).
    /// </summary>
    private static void GroundEditsEstate(SchedulerHarness h)
    {
        h.Scene.RegionInfo.EstateSettings.EstateOwner = GeLord;
        h.Scene.RegionInfo.EstateSettings.AddEstateManager(GeManager);
    }

    private static void RunTextureSection(StringBuilder sb, string section, UUID partId,
        string scriptHash, bool yengine, int expected)
    {
        using var h = GroundEditsHarness(yengine);
        GroundEditsEstate(h);
        var settings = h.Scene.RegionInfo.RegionSettings;
        settings.TerrainTexture1 = GeInit0;
        settings.TerrainTexture2 = GeInit1;
        settings.TerrainTexture3 = GeInit2;
        settings.TerrainTexture4 = GeInit3;
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        UUID owner = partId == GePartOwner ? GeLord : partId == GePartManager ? GeManager : GeStranger;
        var part = GroundEditPrim(h, owner, partId, GePartAt);
        // The type-filter probe, ahead of the named item exactly as the
        // replay plants it: a notecard carrying the missing name's exact
        // text, so set_missing's resolve meets a name whose item is not a
        // texture and the pin's type conjunct (19524) skips it. AssetType.
        // Notecard is 7 in the OpenMetaverse 1.2.9 this builds against,
        // measured off the built OpenMetaverse.Types.dll. Its name is
        // unique, so FindAvailableInventoryName (1011-1027) renames neither
        // this item nor the texture below.
        part.Inventory.AddInventoryItem(new TaskInventoryItem
        {
            Name = GeMissingTexture,
            AssetID = GeNotecardAsset,
            ItemID = GeNotecardItem,
            Type = (int)AssetType.Notecard,
            InvType = (int)InventoryType.Notecard,
        }, true);
        // The named item, planted before the rez so the script finds it and
        // no changed event races the run. The denied part carries it too:
        // the gate at 21516-21519 answers before the lookup at 21525, and
        // the recording proves that order.
        part.Inventory.AddInventoryItem(new TaskInventoryItem
        {
            Name = GeNamedTexture,
            AssetID = GeNamedAsset,
            ItemID = GeNamedItem,
            Type = (int)AssetType.Texture,
            InvType = (int)InventoryType.Texture,
        }, true);

        var run = RunGroundEditsSection(h, part, TextureScript, expected);
        WriteGroundEditsSection(sb, section, h, scriptHash, run);
    }

    private static void RunModifySection(StringBuilder sb, string section, UUID partId,
        bool allowTerraform, string scriptHash, bool yengine)
    {
        using var h = GroundEditsHarness(yengine);
        // The fill and its baked baseline, installed before AddRegion so the
        // module adopts both (TerrainModule.cs 243-260) and the Revert
        // effects are constructed over the baseline (706-730); a Bakedmap
        // already on the scene also keeps AddRegion off UpdateBakedMap's
        // SaveBakedTerrain (757).
        GeFillTerrain(h.Scene);
        h.Scene.Bakedmap = h.Scene.Heightmap.MakeCopy();
        GroundEditsEstate(h);
        h.Scene.LandChannel = new TerraformChannel(h.Scene, GeLandlord, allowTerraform);
        SceneHelpers.SetupSceneModules(
            h.Scene, h.Config, new ChatModule(), new DefaultPermissionsModule(), new TerrainModule());

        // The stranger: neither the parcel's owner nor estate staff, so the
        // allow section's flag is the only thing that answers true.
        var part = GroundEditPrim(h, GeStranger, partId, GePartAt);

        var run = RunGroundEditsSection(h, part, ModifyScript, ModifyCases.Length);
        WriteGroundEditsSection(sb, section, h, scriptHash, run);
    }

    /// <summary>A prim at <paramref name="at"/>, owned by <paramref name="owner"/>,
    /// placed the way the ground sections place theirs.</summary>
    private static SceneObjectPart GroundEditPrim(SchedulerHarness h, UUID owner, UUID id, Vector3 at)
    {
        var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = id,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        return part;
    }

    /// <summary>
    /// One section's run: rez the script into <paramref name="part"/>, pump
    /// until it said every line and waits, and record the lines and the
    /// queue. The run fails loudly unless the script settled on every case.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunGroundEditsSection(
        SchedulerHarness h, SceneObjectPart part, string script, int expected)
    {
        UUID item = h.RezScriptInto(part, script);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= expected && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the ground-edits script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the ground-edits script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != expected)
            throw new InvalidOperationException($"the ground-edits run said {h.SaidOn.Count} lines, not {expected}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's lines: its name, the engine, the script hash,
    /// every said line with its own channel — 0 for the cases and
    /// 2147483647 for the refusals — and the queue.</summary>
    private static void WriteGroundEditsSection(StringBuilder sb, string section, SchedulerHarness h,
        string scriptHash, (List<(int Channel, string Message)> Said, int Queue) run)
    {
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + scriptHash);
        foreach (var (channel, message) in run.Said)
            Line(sb, "said " + channel.ToString(CultureInfo.InvariantCulture) + " " +
                       Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "queue " + run.Queue.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// The land channel for the brush sections: one parcel over the whole
    /// region, answering every lookup the terraform path makes —
    /// GetLandObjectClippedXY from CanTerraformLand (PermissionsModule.cs
    /// 2052) and the rest for completeness — with the section's owner and,
    /// when asked, the AllowTerraform flag. The harness's TestLandChannel
    /// answers "NO LAND" for every point (owner Zero, flags 0), which denies
    /// everyone but the estate override, so neither section could run on it.
    /// </summary>
    private sealed class TerraformChannel : ILandChannel
    {
        private readonly ILandObject m_parcel;

        public TerraformChannel(Scene scene, UUID owner, bool allowTerraform)
        {
            var data = new LandData
            {
                GlobalID = GeParcelGlobal,
                LocalID = 1,
                Name = "Q458 Parcel",
                Description = "",
                OwnerID = owner,
            };
            if (allowTerraform)
                data.Flags |= (uint)ParcelFlags.AllowTerraform;
            m_parcel = new LandObject(data, scene);
        }

        public float BanLineSafeHeight => 100f;

        public List<ILandObject> AllParcels() => new() { m_parcel };

        public ILandObject GetLandObject(int x, int y) => m_parcel;

        public ILandObject GetLandObject(float x, float y) => m_parcel;

        public ILandObject GetLandObjectClippedXY(float x, float y) => m_parcel;

        public ILandObject GetLandObject(Vector3 position) => m_parcel;

        public List<ILandObject> ParcelsNearPoint(Vector3 position) => new() { m_parcel };

        public ILandObject GetLandObject(int localID) => m_parcel;

        public ILandObject GetLandObject(UUID globalID) => m_parcel;

        public void Clear(bool setupDefaultParcel) { }

        public bool IsForcefulBansAllowed() => false;

        public void UpdateLandObject(int localID, LandData data) { }

        public void SendParcelsOverlay(IClientAPI client) { }

        public void ReturnObjectsInParcel(int localID, uint returnType, UUID[] agentIDs, UUID[] taskIDs,
            IClientAPI remoteClient) { }

        public void setParcelObjectMaxOverride(overrideParcelMaxPrimCountDelegate overrideDel) { }

        public void setSimulatorObjectMaxOverride(overrideSimulatorMaxPrimCountDelegate overrideSimDel) { }

        public void SetParcelOtherCleanTime(IClientAPI remoteClient, int localID, int otherCleanTime) { }

        public void Join(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id) { }

        public void Subdivide(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id) { }

        public void sendClientInitialLandInfo(IClientAPI remoteClient, bool overlay) { }

        public void ClearAllEnvironments() { }
    }
}