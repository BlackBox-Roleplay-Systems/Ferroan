// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.CoreModules.World.Terrain;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.TerrainBrushOracle;

/// <summary>
/// Observations of the pinned terrain brushes: <c>client_OnModifyTerrain</c>
/// (<c>TerrainModule.cs</c> 1365-1543 at Pin10 7dbaf74dd6) driven through the
/// module's own event wiring, the six <c>PaintEffect</c> brushes, the six
/// <c>FloodEffect</c> brushes, <c>CanTerraformLand</c>
/// (<c>PermissionsModule.cs</c> 2029-2072), <c>EnforceEstateLimits</c>
/// (1052-1071) and <c>LimitChannelChanges</c>
/// (1078-1114), the 20 ms cooldown (1369-1370 with the <c>finally</c> at
/// 1537-1541), and the terrain check's patch send
/// (<c>EventManager_TerrainCheckUpdatesAsync</c> 907-943 through the legacy
/// <c>SendToClients</c> 1126-1165).
///
/// Q739 (P5.18h) adds the terrain bake: <c>client_OnBakeTerrain</c>
/// (1546-1554) behind the packet's <c>terrain</c>/<c>bake</c> case
/// (<c>LLClientView.cs</c> 11235-11262), with both <c>CanIssueEstateCommand</c>
/// verdicts recorded on every case (the packet's <c>false</c> flag at 11236,
/// the handler's <c>true</c> at 1551), the baked map's digest before and
/// after the delegate, the <c>StoreBakedTerrain</c> calls
/// <c>UpdateBakedMap</c> ends with (757, <c>Scene.cs</c> 2291-2296) with the
/// stored map's digest, the live map's fate, and the after-bake brushes that
/// prove the revert baseline moved.
///
/// Q728 (P5.18l) adds the flood branch: <c>client_OnModifyTerrain</c>'s
/// <c>else</c> (1433-1533), which a packet whose corners differ reaches. It
/// builds the selection's own mask twice — every cell asked on its own for
/// <c>parcelLocalID == -1</c> (1471-1484), and the named parcel's
/// <c>GetLandBitmap()</c> walked a metre at a time through its 4 m cells for
/// any other id (1487-1515) — and records the six <c>FloodEffect</c> brushes
/// over it, with the parcel's bitmap filled from the case's own rectangle so
/// the flood walks real land. The land channel answers both lookups the
/// branch makes, <c>GetLandObject(int localID)</c> (78) and
/// <c>GetLandObjectClippedXY</c>, and each branch's unknown-action debug line
/// is recorded under its own key (1430, 1531).
/// </summary>
/// <remarks>
/// The scene is a real <c>Scene</c> over a real <c>RegionInfo</c> with a real
/// <c>TerrainModule</c> and a real <c>DefaultPermissionsModule</c>; the land
/// channel, the account service, the groups module and the viewer are
/// recording <c>DispatchProxy</c> stand-ins. The brush reaches the handler
/// through the delegate the module subscribed on
/// <c>EventManager_OnNewClient</c> (1000-1006), fired in the argument order
/// and with the brush size <c>HandlerModifyLand</c>
/// (<c>LLClientView.cs</c> 9283-9307) computes — that three-line rule is
/// transcribed below with its citation, because the real handler needs an
/// <c>LLClientView</c>. The check walk runs through the module's own async
/// body invoked synchronously, so the recorded patch order is the pin's
/// order; one case proves the public trigger and its
/// <c>OnTerrainTainted</c> event reach the same walk. Every changed cell is
/// recorded with its exact <c>f32</c> bits, and every sent patch's body with
/// the pinned compressor's own output. Nothing here reimplements a decision.
/// </remarks>
static class Program
{
    const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// <summary>
    /// The fixture map is 32 by 32 metres: two patches per axis, enough for
    /// the taint fold, the estate-limit walk and the parcel split to bite, and
    /// small enough that a whole-map case stays readable.
    /// </summary>
    const int Map = 32;

    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID EstateOwner = Id("e1");
    static readonly UUID Manager = Id("e2");
    static readonly UUID ParcelOwner = Id("a1");
    static readonly UUID Landlord = Id("a2");
    static readonly UUID Stranger = Id("b1");
    static readonly UUID ParcelGroup = Id("f1");
    static readonly UUID OtherGroup = Id("f2");

    /// <summary>
    /// The group ids as the case records carry them: a <c>UUID</c> string,
    /// the form the fixture's group fields parse from.
    /// </summary>
    static readonly string GroupIdText = ParcelGroup.ToString();
    static readonly string OtherGroupText = OtherGroup.ToString();

    /// <summary>
    /// The `<c>[Startup]</c>` keys <c>DefaultPermissionsModule.Initialise</c>
    /// reads; the same record the parcel-props oracle uses, so the two oracles
    /// wire the module the same way.
    /// </summary>
    record Settings(
        string permissionmodules = "DefaultPermissionsModule",
        bool serverside_object_permissions = true,
        bool allow_grid_gods = true,
        bool region_owner_is_god = false,
        bool region_manager_is_god = false,
        bool force_grid_gods_only = false,
        bool automatic_gods = false,
        bool implicit_gods = false,
        bool propagate_permissions = true)
    {
        public IConfigSource Config()
        {
            var config = new IniConfigSource();
            var startup = config.AddConfig("Startup");
            foreach (var setting in JsonSerializer.SerializeToElement(this).EnumerateObject())
                startup.Set(setting.Name, setting.Value.ToString());
            return config;
        }
    }

    /// <summary>
    /// One <c>OnModifyTerrain</c> event's worth of arguments — the packet's
    /// <c>ModifyBlock</c> plus one <c>ParcelData</c> block, as
    /// <c>HandlerModifyLand</c> fires them (<c>LLClientView.cs</c> 9301-9306).
    /// <c>North == South &amp;&amp; East == West</c> selects the point branch
    /// (1380) and anything else the flood branch (1433-1533), so a case picks
    /// its branch by its own four corners; the Q624 rows are all points and the
    /// Q728 rows are all floods. The event's <c>height</c> reaches the brushes
    /// in the <c>rz</c> slot, which only <c>FlattenSphere</c> and
    /// <c>FlattenArea</c> read (their target); the event's <c>seconds</c> is
    /// the <c>strength</c> every brush reads — Raise and Lower's amplitude
    /// included (RaiseSphere.cs 55, LowerSphere.cs 55, RaiseArea.cs 45,
    /// LowerArea.cs 45), so the default brush raises 4 metres.
    /// <c>LocalId</c> is the block's own <c>LocalID</c>, the tenth argument and
    /// the flood branch's <c>parcelLocalID</c> (1365): -1 asks every cell of
    /// the selection on its own (1471-1484), and any other id asks the
    /// permission once for the named parcel (1487-1488) and then walks that
    /// parcel's own bitmap (1494-1515). The point branch reads it nowhere but
    /// a commented-out debug line (1377), and the bake handler does not take
    /// it, so the Q624 and Q739 rows leave it at the sentinel and no cell they
    /// record can move on it. Q624 derived the parcel under the brush instead
    /// and recorded nothing; this row states the field and records it, and
    /// docs/found/Q728.md carries the change.
    /// </summary>
    record Brush(
        byte Action = 1,
        float Height = 0f,
        float Seconds = 4f,
        float BrushSize = 4f,
        byte BrushIndex = 2,
        bool UseExtended = true,
        float North = 16f,
        float West = 16f,
        float South = 16f,
        float East = 16f,
        int LocalId = -1);

    /// <summary>
    /// One parcel of the land channel. <c>Cells</c> is the rectangle the
    /// recording channel answers for: the whole map, its west half or its east
    /// half. It is also the parcel's <c>LandBitmap</c> — the flood branch's own
    /// read of the parcel (1494-1515) — filled cell by cell at each cell's
    /// origin metre, so the rectangle the clipped lookup answers and the
    /// bitmap the flood walks agree on every cell. <c>Flags</c> defaults to
    /// <c>LandData</c>'s own default flags (LandData.cs 60-64), as a stored
    /// parcel's do; the terraform rule reads only the <c>AllowTerraform</c>
    /// bit (PermissionsModule.cs 2062).
    /// </summary>
    record Parcel(
        string Cells = "all",
        string Owner = "owner",
        string GroupId = null,
        bool GroupOwned = false,
        uint Flags = BaseFlags);

    /// <summary>
    /// <c>LandData</c>'s own default flags (LandData.cs 60-64): AllowFly,
    /// AllowOtherScripts, AllowLandmark, CreateObjects, AllowDeedToGroup,
    /// AllowAPrimitiveEntry and AllowVoiceChat. None is
    /// <c>AllowTerraform</c> (16).
    /// </summary>
    const uint BaseFlags = 0x2800_204b;

    /// <summary>One named heightmap generator. <c>Value</c> is the base height.</summary>
    record MapSpec(string Kind = "flat", float Value = 18f);

    /// <summary>One observation input.</summary>
    record Case(
        string Id,
        MapSpec Map = null,
        // Null installs the map itself as the baked baseline.
        MapSpec Baked = null,
        Parcel[] Parcels = null,
        string Actor = "owner",
        int UserLevel = 0,
        bool Member = false,
        // The group the membership answer covers; null is the parcel group the
        // cases own. A case that asks about another group sets this to it.
        string MemberGroup = null,
        ulong Powers = 0,
        bool EstateManagers = false,
        bool BlockTerraform = false,
        // `[Startup] serverside_object_permissions = false`: the module's
        // `m_bypassPermissions` (PermissionsModule.cs 158).
        bool Bypass = false,
        bool NoModule = false,
        double RaiseLimit = 100,
        double LowerLimit = -100,
        Brush[] Brushes = null,
        // Milliseconds to sleep before each brush (index-aligned with
        // `Brushes`), so a case can land a brush inside or outside the pin's
        // 20 ms cooldown.
        int[] WaitMsBefore = null,
        // Fires the check through the public `TriggerTerrainCheckUpdates` and
        // waits for `OnTerrainTainted`, proving the wiring the synchronous
        // walk cases invoke directly.
        bool Wiring = false,
        // Q739: fires the `OnBakeTerrain` delegate the module subscribed
        // (`TerrainModule.cs` 1003) after the brushes, the way
        // `HandleEstateOwnerMessage`'s `terrain`/`bake` case fires it
        // (LLClientView.cs 11243-11245) once the packet's gate at 11236 has
        // passed. The two `CanIssueEstateCommand` verdicts are recorded on
        // every case, baked or not; the bake block itself is recorded only
        // where this is set.
        bool Bake = false,
        // Q739: brushes fired after the bake, each 30 ms after the last —
        // the bake stamps no cooldown of its own, but the brush before it
        // did, and the pin's window (1369-1370, 1537-1541) refuses a brush
        // inside it. The `bake-then-revert` case uses these to prove the
        // revert baseline moved: the second raise lifts the map above the
        // new baked, and the revert at full strength comes back down to it.
        Brush[] AfterBake = null);

    static readonly Case[] Cases =
    [
        // The row's case: a point brush over adjoining parcels with different
        // permissions on a non-flat heightmap. The brush at (16, 16) with size
        // 4 spans x 12..20, so it crosses the x = 16 parcel line: the owner's
        // west cells paint and the stranger's east cells refuse, cell by cell
        // through the per-cell allow mask (1384-1415).
        new("point-raise-across-parcels-owner",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "stranger")],
            Actor: "owner"),
        // The same brush from a stranger: neither parcel is the stranger's,
        // neither carries the flag, and the stranger holds no membership, so
        // every cell of the box refuses and nothing paints.
        new("point-raise-stranger-refused",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "landlord")],
            Actor: "stranger"),
        // The estate override (2035-2036) answers before any parcel lookup:
        // the manager paints both sides.
        new("point-raise-estate-manager",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "stranger")],
            Actor: "manager", EstateManagers: true),
        // The estate owner is an estate manager by `IsEstateManagerOrOwner`
        // (EstateSettings.cs 376-379), so the same override reaches them.
        new("point-raise-estate-owner",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "stranger")],
            Actor: "estate-owner"),
        // `BlockTerraform` (2040-2041) refuses everyone but the estate's
        // managers, whatever the parcel allows.
        new("block-terraform-owner-refused",
            BlockTerraform: true,
            Actor: "owner"),
        new("block-terraform-manager-painted",
            BlockTerraform: true,
            Actor: "manager", EstateManagers: true),
        new("block-terraform-estate-owner-painted",
            BlockTerraform: true,
            Actor: "estate-owner"),
        // The parcel's `AllowTerraform` flag (2062) admits a stranger to that
        // parcel alone: the east half paints, the unflagged west refuses.
        new("allow-terraform-flag-stranger",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"),
                      new Parcel("east", "landlord", Flags: BaseFlags | 16)],
            Actor: "stranger"),
        // The group rule (2068-2069): a group-owned parcel admits a member
        // holding `AllowEditLand` (GroupPowers 1 << 23). The parcel's owner is
        // a third name, so only the group rule can admit the stranger.
        new("group-member-with-power",
            Parcels: [new Parcel("all", "landlord", GroupId: GroupIdText, GroupOwned: true)],
            Actor: "stranger", Member: true, Powers: 8388608),
        // The same member without the power bit refuses: the rule reads the
        // bit, not the membership.
        new("group-member-without-power",
            Parcels: [new Parcel("all", "landlord", GroupId: GroupIdText, GroupOwned: true)],
            Actor: "stranger", Member: true, Powers: 0),
        // A non-member of the owning group refuses.
        new("group-non-member",
            Parcels: [new Parcel("all", "landlord", GroupId: GroupIdText, GroupOwned: true)],
            Actor: "stranger", Member: false, Powers: 8388608),
        // A different group's power does not admit: the membership answer
        // covers the other group, and the lookup asks for the parcel's.
        new("group-other-group",
            Parcels: [new Parcel("all", "landlord", GroupId: GroupIdText, GroupOwned: true)],
            Actor: "stranger", Member: true, MemberGroup: OtherGroupText, Powers: 8388608),
        // `m_bypassPermissions` (2032) answers the value from
        // `[Startup] serverside_object_permissions = false` (158): the
        // stranger paints the landlord's parcel. The same key makes
        // `IsGridAdministrator` answer `m_bypassPermissionsValue` (640-643),
        // whose initializer is true (82), so `IsAdministrator` (617-631) reports
        // the stranger as a god and `IsGod` skips the estate clamp. The default
        // ±100 limits here cannot show that — a +4 raise reaches neither — and
        // `bypass-skips-limits` below records it with a limit that would bind.
        new("bypass-stranger-painted",
            Parcels: [new Parcel("all", "landlord")],
            Actor: "stranger", Bypass: true),
        // With no permissions module the handler-less facade answers true to
        // both of the handler's questions: `CanTerraformLand`
        // (Scene.Permissions.cs 833-845) finds no handler and admits the
        // stranger, and `IsGod` (883-895) finds no `OnIsAdministrator` handler
        // — `DefaultPermissionsModule.Initialise` returns at 150-151 before 257
        // subscribes it — and answers true, so `EnforceEstateLimits`
        // (1424-1425) never runs. The default ±100 limits do not clamp a +4
        // raise either way, so this row proves the admission alone and
        // `no-module-skips-limits` below records the skip.
        new("no-module-stranger-painted",
            Parcels: [new Parcel("all", "landlord")],
            Actor: "stranger", NoModule: true),
        // A god skips `EnforceEstateLimits` (1424-1426): with the raise limit
        // at 0.5 the +4 raise stays whole. The grid level reaches
        // `IsAdministrator` through the account service (640-660) because the
        // scene holds no presence.
        new("god-skips-limits",
            Parcels: [new Parcel("all", "landlord")],
            Actor: "stranger", UserLevel: 200, RaiseLimit: 0.5),
        // The same 0.5 m limit under the two other configurations that make
        // `IsGod` true for a stranger: no permissions module, where the facade
        // finds no handler (Scene.Permissions.cs 883-895), and
        // `serverside_object_permissions = false`, where the module's bypass
        // answers `m_bypassPermissionsValue` (640-643, true at 82) and
        // `IsAdministrator` (617-631) reports the stranger as a god. Both
        // record the raise whole — the same 45 cells `god-skips-limits`
        // records, the centre at exactly 22.0 (`41b00000`) — where a fold that
        // reads the administrator rule instead of `IsGod` clamps all 45 to
        // 18.5 (`41940000`), the value `limits-clamp-nongod` below records.
        new("no-module-skips-limits",
            Parcels: [new Parcel("all", "landlord")],
            Actor: "stranger", NoModule: true, RaiseLimit: 0.5),
        new("bypass-skips-limits",
            Parcels: [new Parcel("all", "landlord")],
            Actor: "stranger", Bypass: true, RaiseLimit: 0.5),
        // The same limit without a god: `LimitChannelChanges` (1078-1114)
        // clamps the painted cells against the baked map, so the raise stops
        // at +0.5. The default brush raises +4 (its `seconds` is the
        // strength).
        new("limits-clamp-nongod",
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner", RaiseLimit: 0.5),
        // The lower limit clamps the same way on the way down.
        new("lower-limit-clamp",
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner", LowerLimit: -0.5,
            Brushes: [new Brush(Action: 2)]),
        // `Lower`'s own floor, which is not the estate's: a map below the
        // brush's amplitude drives the sphere's centre to a negative height and
        // LowerSphere.cs 56-57 clamps that to exactly 0 instead of writing it.
        // `lower-limit-clamp` above never reaches the floor either: its 4 m
        // amplitude drives every one of its cells more than the estate's -0.5 m
        // lower limit allows, and `LimitChannelChanges` (TerrainModule.cs 1078,
        // 1105-1107) holds a painted cell to `bakedHeight + minDelta`, so all 45
        // of its recorded cells are the clamped 17.5 on the default 18 m map —
        // nowhere near 0 — and without this row a `<` for the `<=`, or a written
        // negative, replays green.
        new("lower-clamps-to-zero",
            Map: new MapSpec("flat", 2f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 2)]),
        // `Revert` blends back to `m_baked` (RevertSphere through 1420): the
        // slope map reverts to the flat 20 baseline at full strength, which
        // the event carries in `seconds`.
        new("revert-to-baked",
            Map: new MapSpec("slope", 16f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 5, Seconds: 1f)]),
        // `Smooth` averages the neighbours through its delta map; the bump's
        // edge cells move.
        new("smooth-nonflat",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 3, Seconds: 0.5f)]),
        // `Noise` adds the pin's Perlin field; the integers wrap exactly as
        // the C# unchecked hash does (TerrainUtil.cs 71-76).
        new("noise-deterministic",
            Map: new MapSpec("flat", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 4, Seconds: 0.5f)]),
        // `Flatten` drives the cells inside the falloff toward the target height
        // (FlattenSphere.cs 54-62). At this strength 0.8 the factor
        // `strength * (1 - distancefactor)` stays below 1 at every cell, so this
        // row records the blend; the row below records the outright assignment a
        // viewer's default strength reaches. This is the one case where the
        // event's `height` (`rz`) lands.
        new("flatten-to-height",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 0, Height: 22f, Seconds: 0.8f)]),
        // The same brush at the strength the comment above the default `Brush`
        // gives it: `seconds` 4 puts the factor at 1 or above inside the sphere,
        // so FlattenSphere.cs 59-60 assigns the target outright for those cells
        // and blends for the rest. A blend that assigns, or an assignment that
        // blends, replays green on `flatten-to-height` alone — its factor never
        // reaches 1 there — so both halves need a row of their own.
        new("flatten-assigns-at-full-strength",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 0, Height: 22f, Seconds: 4f)]),
        // An action outside the six (1382, 1428-1431): the debug line lands
        // and nothing changes. The captured line is recorded with the case.
        new("unknown-action",
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 7)]),
        // Two blocks in one packet: `HandlerModifyLand` fires both events back
        // to back (9294-9306), and the module's single cooldown field (1363)
        // stamps after the first, so the second returns at 1369-1370 without
        // touching the map. The packet paints its first block alone.
        new("multi-block-first-only",
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(North: 16, West: 16, South: 16, East: 16),
                      new Brush(North: 8, West: 8, South: 8, East: 8)]),
        // The same cooldown across a gap: a brush 30 ms after the first lands
        // outside the pin's 20 ms window and paints. The `finally` (1537-1541)
        // released the lock, so the second handler takes it.
        new("after-window-paints",
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(North: 16, West: 16, South: 16, East: 16),
                      new Brush(North: 8, West: 8, South: 8, East: 8)],
            WaitMsBefore: [0, 30]),
        // The brush size scales the box: size 8 spans x 8..24.
        new("size-8-raise",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner", Brushes: [new Brush(BrushSize: 8f)]),
        // The old viewer's fallback: no extended block, so the size is
        // `1 << min(index, 2)` (9298-9300) — index 1 answers 2 m.
        new("index-fallback",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(UseExtended: false, BrushIndex: 1)]),
        // Index 255 saturates the same shift to `1 << 2` = 4.
        new("index-255-fallback",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(UseExtended: false, BrushIndex: 255)]),
        // The huge extended size: `(int)(west - brushSize + 0.5)` at 3e9 is
        // the cast question Q570 measured on .NET 10 — the saturating cast
        // clamps the box to the whole map, which the pin records here.
        new("huge-extended-brush",
            Map: new MapSpec("flat", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(BrushSize: 3e9f)]),
        // The bounds clamps at the low corner (1388-1394): a brush at (0, 0)
        // paints the cells it can, startX and startY clamped to 0.
        new("point-at-min-edge",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(North: 0, West: 0, South: 0, East: 0)]),
        // And at the high corner (1396-1401): endX and endY clamp to 31.
        new("point-at-max-edge",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(North: 31, West: 31, South: 31, East: 31)]),
        // The public wiring: `TriggerTerrainCheckUpdates` (EventManager.cs
        // 1530) hands the walk to the thread pool (896-903), the walk finds
        // the taints and fires `OnTerrainTainted` (932-935) after sending the
        // patches. The recorded patches are the same the synchronous cases
        // record for the same brush.
        new("wiring-public-trigger",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner", Wiring: true),

        // ---- Q739 (P5.18h): the terrain bake. `client_OnBakeTerrain`
        // (TerrainModule.cs 1546-1554) behind the packet's `terrain`/`bake`
        // case (LLClientView.cs 11235-11262): the row closes on the baked
        // heightmap when the caller is the estate owner or an administrator,
        // and on a manager who is neither writing nothing past the packet's
        // gate. Every case records both gates' verdicts — the packet's
        // `CanIssueEstateCommand(agentId, false)` at 11236 and the
        // handler's with the owner flag at 1551 — and the bake block records
        // the baked map's digest before and after, the `StoreBakedTerrain`
        // calls `UpdateBakedMap` ends with (757, Scene.cs 2291-2296) with
        // the stored map's digest, and the live map's fate. The seven pure
        // rows set `Brushes: []` — without it the case's brush loop fires
        // the default raise brush (`c.Brushes ?? [new Brush()]`) and paints
        // the map the row bakes; `bake-then-revert` keeps its explicit
        // brushes on purpose.

        // The estate owner bakes: the live flat 18 replaces the flat 20
        // baseline, the row is written with the same cells, and the live map
        // is untouched. The owner passes both gates — the owner is an estate
        // manager by `IsEstateManagerOrOwner` (EstateSettings.cs 376-379),
        // so the packet's gate answers through `IsEstateManager` too.
        new("bake-estate-owner",
            Map: new MapSpec("flat", 18f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "estate-owner", Brushes: [], Bake: true),
        // The bake copies the live map cell for cell, not a resampled or
        // rebuilt one: the non-flat bump goes in whole, over the flat 20
        // baseline.
        new("bake-captures-nonflat-map",
            Map: new MapSpec("bump", 18f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "estate-owner", Brushes: [], Bake: true),
        // A grid administrator bakes without being estate staff: the packet
        // gate answers through `IsAdministrator` (617-631, the grid level
        // through `IsGridAdministrator` 640-660), and so does the handler's.
        new("bake-administrator",
            Map: new MapSpec("flat", 18f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "stranger", UserLevel: 200, Brushes: [], Bake: true),
        // The row's closing case: a manager who is neither the owner nor an
        // administrator. The packet's gate admits the manager (the
        // `IsEstateManager` arm at 1559), the delegate fires, and
        // `client_OnBakeTerrain`'s owner-flag ask (1551,
        // `IsEstateOwner` at EstateSettings.cs 381-384) refuses: the bake
        // writes nothing — the baked map stands and no row is stored.
        new("bake-manager-not-owner-not-admin",
            Map: new MapSpec("flat", 18f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "manager", EstateManagers: true, Brushes: [], Bake: true),
        // A stranger fails the packet's gate itself (11236): the pin never
        // fires the delegate. The case fires it anyway — the handler's own
        // owner gate refuses as well — so the recording shows the write is
        // nothing's to do, whichever gate the region runs.
        new("bake-stranger-refused",
            Map: new MapSpec("flat", 18f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "stranger", Brushes: [], Bake: true),
        // The bypass key (`serverside_object_permissions = false`,
        // PermissionsModule.cs 158): both gates answer
        // `m_bypassPermissionsValue` (1551, true at 82) before any rule, and
        // the stranger's bake writes.
        new("bake-bypass",
            Map: new MapSpec("flat", 18f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "stranger", Bypass: true, Brushes: [], Bake: true),
        // No permissions module: the facade finds no handler and answers
        // true to both flags (Scene.Permissions.cs 867-880), and the
        // stranger's bake writes.
        new("bake-no-module",
            Map: new MapSpec("flat", 18f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "stranger", NoModule: true, Brushes: [], Bake: true),
        // The baseline moved, and so did what `Revert` blends toward: the
        // estate owner raises (18 up toward the cos-sphere's +4 — the parcel
        // belongs to the account owner, so the pin's estate override is what
        // admits the brush, `CanTerraformLand`'s `GenericEstatePermission`
        // arm at PermissionsModule.cs 2034-2036 through `IsEstateManager`
        // (674-679), and the same override passes both bake gates), the bake
        // copies the raised map into `m_baked` and rebuilds the revert
        // effects over it (755-756), a second raise at strength 2 lifts the
        // box again (centre 22.0 to 24.0), and the revert at full strength
        // comes back down to the new baseline: the centre cell records the
        // first raise's own 22.0 (`41b00000`), where a baseline left at the
        // flat 20 would record 20.0 (`41a00000`) there — the pin's revert
        // lands its centre on `m_baked` exactly, as `revert-to-baked` shows
        // — and the eight rim cells record what the moved baseline blends
        // them to. A revert that never ran would record nothing changed at
        // all.
        new("bake-then-revert",
            Map: new MapSpec("flat", 18f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "estate-owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f)],
            Bake: true,
            AfterBake: [new Brush(Action: 1, Seconds: 2f),
                        new Brush(Action: 5, Seconds: 1f)]),

        // ---- Q728 (P5.18l): the terrain flood. `client_OnModifyTerrain`'s
        // `else` (TerrainModule.cs 1433-1533), which a packet whose corners
        // differ reaches (1380). The selection is x 8..24, y 8..16 throughout
        // unless a case says otherwise, so it crosses the x = 16 parcel line
        // the way the point rows' box does; `LocalId -1` asks every cell of it
        // on its own (1471-1484) and any other id asks the named parcel once
        // (1487-1492) and then walks that parcel's `LandBitmap` a metre at a
        // time through its 4 m cells (1494-1515).
        new("flood-raise-across-parcels-owner",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "stranger")],
            Actor: "owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // The same selection from a stranger: neither parcel is the stranger's,
        // neither carries the flag, so `allowed` stays false (1442, 1518) and
        // the branch returns before `StoreUndoState` and the effect.
        new("flood-raise-stranger-refused",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "landlord")],
            Actor: "stranger",
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // The estate override (2035-2036) answers before any parcel lookup, so
        // the manager paints the whole selection whichever parcel each cell
        // belongs to.
        new("flood-raise-estate-manager",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "stranger")],
            Actor: "manager", EstateManagers: true,
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // The parcel's `AllowTerraform` flag (2062) admits a stranger to that
        // parcel alone: under `LocalId -1` the east half of the selection
        // paints and the unflagged west refuses, cell by cell.
        new("flood-allow-terraform-flag-stranger",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"),
                      new Parcel("east", "landlord", Flags: BaseFlags | 16)],
            Actor: "stranger",
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // `BlockTerraform` (2040-2041) refuses everyone but the estate's
        // managers, whatever the parcel allows.
        new("flood-block-terraform-owner-refused",
            BlockTerraform: true,
            Actor: "owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // `parcelLocalID` 1 against the same selection: the permission is asked
        // once for the named parcel (1487) and the bitmap walk then marks only
        // that parcel's own cells (1494-1515). The selection reaches x 24 and
        // the west parcel's bitmap stops at x 15, so the east two thirds change
        // nothing — the same 72 cells `flood-raise-across-parcels-owner` records
        // for `-1`, but reached by the bitmap rather than by a per-cell refusal.
        // What separates the two mechanisms is
        // `flood-parcel-bitmap-outside-the-parcel` below, where the actor is
        // admitted for the parcel it names and the selection still lies wholly
        // outside it.
        new("flood-parcel-id-names-one-parcel",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "stranger")],
            Actor: "owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f, LocalId: 1,
                North: 16, West: 8, South: 8, East: 24)]),
        // The named parcel is a stranger's and the actor owns neither: the
        // once-asked permission (1487-1488) refuses and the bitmap is never
        // walked.
        new("flood-parcel-id-foreign-refused",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "landlord")],
            Actor: "owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f, LocalId: 2,
                North: 16, West: 8, South: 8, East: 24)]),
        // The missing parcel, on the id below zero that reaches it. `-5` is
        // below 0, so `CanTerraformLand`'s own encoding (PermissionsModule.cs
        // 2048-2053) sends it to `GetLandObjectClippedXY(-1, -1)` — the parcel
        // at the region's south-west cell, the owner's, which admits — and the
        // branch's own `GetLandObject(-5)` (1490-1492) then finds nothing and
        // returns. An id at or above 0 cannot show this return for an actor the
        // estate permission does not admit: the same lookup inside the
        // permission refuses it first (2055-2056), as
        // `flood-parcel-id-foreign-refused` records. `GenericEstatePermission`
        // (2035-2036) answers before any lookup, so an estate manager naming a
        // missing id is admitted with no parcel resolved and the branch's own
        // miss is the only refusal left. No row here combines the two — this
        // branch's one estate row, `flood-raise-estate-manager`, names no id
        // and so takes the `-1` arm — and the frame test
        // `a_flood_naming_a_parcel_the_map_does_not_hold_paints_nothing` in
        // `crates/ferroan-scene/src/frame.rs` carries the return instead.
        // docs/found/Q728.md records the correction.
        new("flood-parcel-id-missing",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "stranger")],
            Actor: "owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f, LocalId: -5,
                North: 16, West: 8, South: 8, East: 24)]),
        // A selection with no part in the region (1437-1440): every corner past
        // the map, so the guard's `west < m_channel.Width` fails and the branch
        // returns. Clamped into the region it would have changed the edge's
        // row and column, which is the comment above the guard's own reason.
        new("flood-selection-outside-region",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: 50, West: 40, South: 40, East: 50)]),
        // The same guard on the other side: a selection entirely west of the
        // region, where `east >= 0` is the comparison that fails.
        new("flood-selection-west-of-region",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: -10, West: -20, South: -20, East: -10)]),
        // A selection partly outside and partly in: the guard admits it, and
        // the bound box's clamps (1450-1468) pull `startX` up to 0 while
        // `endX`, `startY` and `endY` stand. The plain `(int)` truncation the
        // flood uses is not the point branch's `+ 0.5` (1388), and it truncates
        // toward zero rather than down, so all four fractional corners land
        // where a floor would not: -8.7 at -8 (then clamped), 4.3 at 4, 8.9 at
        // 8 and 12.5 at 12. A corner rounded up instead opens the box one cell
        // wider on three of its four sides.
        new("flood-selection-straddling-negative",
            Map: new MapSpec("flat", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: 12.5f, West: -8.7f, South: 4.3f, East: 8.9f)]),
        // The six `FloodEffect` bodies over the selection. `Flatten` blends
        // toward its target at `seconds * 0.04` (FlattenArea.cs 46, 63-70),
        // the clamp into `[0, MaxTerrainHeightmap]` at 41-44 being this form's
        // own and `FlattenSphere`'s not.
        new("flood-flatten-to-height",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 0, Height: 22f, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // And at the strength where the factor reaches 1, the outright
        // assignment at FlattenArea.cs 47-58. A blend that assigns, or an
        // assignment that blends, replays green on the row above alone.
        new("flood-flatten-assigns-at-full-strength",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 0, Height: 22f, Seconds: 32f,
                North: 16, West: 8, South: 8, East: 24)]),
        // `Lower` subtracts and clamps a result below 0 to exactly 0
        // (LowerArea.cs 45-47), landing the selection on the same flat 2 m map
        // `lower-clamps-to-zero` does. Its compare is `< 0f` where the point
        // branch's `LowerSphere.cs` 56-57 is `<= 0f`, and that is not a
        // difference any row can see: a result of exactly 0 ends at 0 either
        // way, so this row witnesses the clamp and not the operator.
        new("flood-lower-clamps-at-zero",
            Map: new MapSpec("flat", 2f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 2, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 16)]),
        // `Smooth` averages over a box of half the selection's own span on each
        // axis, capped at 4 (SmoothArea.cs 39-45) — not the brush size, which
        // the flood never reads. At `seconds` 4 the factor is 0.008, above the
        // 1e-4 floor at 48.
        new("flood-smooth-nonflat",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 3, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // `Noise` adds the pin's Perlin field at the cell's normalized position
        // (NoiseArea.cs 49-50), the same call the point branch's `NoiseSphere`
        // makes, and clamps a result below 0 at 0 (51-52).
        new("flood-noise-deterministic",
            Map: new MapSpec("flat", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 4, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // `Revert` doubles its strength (RevertArea.cs 52) where
        // `RevertSphere` does not, so `seconds` 1 puts it at 2 and the outright
        // assignment at 53-66 lands every masked cell on the baked map — the
        // upper clamp `RevertSphere.cs` 49-50 has is not here, and this row's
        // factor of 2 is past both.
        new("flood-revert-to-baked",
            Map: new MapSpec("slope", 16f),
            Baked: new MapSpec("flat", 20f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 5, Seconds: 1f,
                North: 16, West: 8, South: 8, East: 24)]),
        // An action outside the six on the flood side (1435, 1529-1532): the
        // branch's own debug line, `Unknown terrain flood type`, recorded under
        // its own key beside the point branch's (1430).
        new("flood-unknown-action",
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner",
            Brushes: [new Brush(Action: 7,
                North: 16, West: 8, South: 8, East: 24)]),
        // `if (!god) EnforceEstateLimits(startX, endX, startY, endY)`
        // (1525-1526): the flood's own bound box, not the selection's metre
        // range and not the map. With the raise limit at 0.5 the +4 stops at
        // the baked map's +0.5, and the clamp's own 16 m step from `startX`
        // (1052-1071) reaches the box's far column.
        new("flood-limits-clamp-nongod",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "owner")],
            Actor: "owner", RaiseLimit: 0.5,
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // The same limit under a god, which skips the clamp entirely
        // (1525-1526): the raise stays whole.
        new("flood-god-skips-limits",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("all", "landlord")],
            Actor: "stranger", UserLevel: 200, RaiseLimit: 0.5,
            Brushes: [new Brush(Action: 1, Seconds: 4f,
                North: 16, West: 8, South: 8, East: 24)]),
        // The bitmap bounds the flood even when the permission passed: the
        // named parcel is the west one, the selection lies wholly east of it,
        // so every metre's cell names the other parcel and `allowed` stays
        // false (1518) with nothing marked. A port that walked the selection
        // instead of the parcel's bitmap paints all 81 cells here.
        new("flood-parcel-bitmap-outside-the-parcel",
            Map: new MapSpec("bump", 18f),
            Parcels: [new Parcel("west", "owner"), new Parcel("east", "stranger")],
            Actor: "owner",
            Brushes: [new Brush(Action: 1, Seconds: 4f, LocalId: 1,
                North: 16, West: 20, South: 8, East: 28)]),
    ];

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    static object Observe(Case c)
    {
        UUID actor = ActorId(c.Actor);
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = Map,
            RegionSizeY = Map,
            // Q739: the id `SaveBakedTerrain` stores the row under
            // (`Scene.cs` 2294-2295 passes `RegionInfo.RegionID`), recorded
            // with each `StoreBakedTerrain` call so the row is proven to be
            // the region's own and not some other's.
            RegionID = Id("739"),
        };
        info.EstateSettings.EstateOwner = EstateOwner;
        if (c.EstateManagers)
            info.EstateSettings.AddEstateManager(Manager);
        // `EnforceEstateLimits` reads the two limits straight from the region
        // settings (TerrainModule.cs 1081-1082); the setters clamp as the
        // serializer does (RegionSettings.cs 353, 360).
        info.RegionSettings.BlockTerraform = c.BlockTerraform;
        info.RegionSettings.TerrainRaiseLimit = c.RaiseLimit;
        info.RegionSettings.TerrainLowerLimit = c.LowerLimit;

        var mapSpec = c.Map ?? new MapSpec();
        var bakedSpec = c.Baked ?? mapSpec;
        var settings = new Settings(serverside_object_permissions: !c.Bypass);
        var config = settings.Config();
        var scene = new FixtureScene(info, config);

        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[0] == Scope && (UUID)a[1] == actor
                ? new UserAccount { UserLevel = c.UserLevel }
                : throw Unexpected(m)));
        scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
        {
            if (m != "GetMembershipData" || a.Length != 2)
                throw Unexpected(m);
            return c.Member && MemberOf(c, (UUID)a[0])
                ? new GroupMembershipData { GroupPowers = c.Powers }
                : null;
        }));

        // Q739: the bakedterrain write. `UpdateBakedMap` ends with
        // `m_scene.SaveBakedTerrain()` (TerrainModule.cs 757), which is
        // `SimulationDataService.StoreBakedTerrain(Bakedmap.GetTerrainData(),
        // RegionID)` (Scene.cs 2291-2296) — the recording service stands in
        // for the grid connector's and records every call with the stored
        // map's digest, so the replay proves the row's content and not
        // merely that a write happened. A case that does not bake must
        // record no call: the proxy answers nothing else, so any other
        // method fails the run loudly.
        var storeCalls = new List<object>();
        scene.RegisterModuleInterface<ISimulationDataService>(
            InputProxy.For<ISimulationDataService>((m, a) =>
            {
                if (m != "StoreBakedTerrain"
                    || a.Length != 2
                    || a[0] is not TerrainData data
                    || a[1] is not UUID stored)
                    throw Unexpected(m);
                storeCalls.Add(new
                {
                    region = stored.ToString(),
                    digest = DigestTerrainData(data),
                });
                return null;
            }));

        if (!c.NoModule)
        {
            var module = new DefaultPermissionsModule();
            module.Initialise(config);
            module.AddRegion(scene);
            if (scene.RequestModuleInterface<IPermissionsModule>() is not DefaultPermissionsModule)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");
        }

        // The land channel: the recording proxy answers the clipped-XY lookup
        // `CanTerraformLand` makes (PermissionsModule.cs 2052) from the case's
        // rectangles, and hands back the real `LandObject`s.
        var specs = c.Parcels ?? [new Parcel()];
        var parcels = new List<LandObject>();
        for (int i = 0; i < specs.Length; i++)
        {
            var spec = specs[i];
            var land = new LandData
            {
                GlobalID = Id("c" + i),
                LocalID = i + 1,
                Name = "P" + i,
                Description = "",
                OwnerID = ActorId(spec.Owner),
                GroupID = spec.GroupId is { Length: > 0 } group ? new UUID(group) : UUID.Zero,
                IsGroupOwned = spec.GroupOwned,
                Flags = spec.Flags,
            };
            parcels.Add(new LandObject(land, scene));
        }
        scene.LandChannel = InputProxy.For<ILandChannel>((m, a) =>
        {
            // `ILandChannel.GetLandObject(int localID)` (ILandChannel.cs 78):
            // the flood branch's named-parcel lookup (TerrainModule.cs
            // 1490-1492) and `CanTerraformLand`'s own encoding for an id at or
            // above 0 (PermissionsModule.cs 2048-2049) both reach it. The
            // interface declares a two-int `GetLandObject(x, y)` too, so the
            // single-argument form is the one answered here, and an id the
            // list does not hold answers null — the dictionary miss the pin
            // returns on (LandManagementModule.cs 957-963).
            if (m == "GetLandObject" && a.Length == 1 && a[0] is int localId)
                return parcels.FirstOrDefault(p => p.LandData.LocalID == localId);
            if (m != "GetLandObjectClippedXY" || a.Length != 2)
                throw Unexpected(m);
            float x = (float)a[0];
            float y = (float)a[1];
            for (int i = 0; i < specs.Length; i++)
            {
                if (InCells(specs[i].Cells, x, y))
                    return parcels[i];
            }
            return null;
        });

        // The heightmap and its baked baseline, installed before `AddRegion`
        // so the module adopts both (TerrainModule.cs 243-260) and
        // `InstallDefaultEffects` constructs `RevertSphere` over the baseline
        // (706-730).
        var channel = new TerrainChannel(new TerrainData(Heights(mapSpec)));
        var bakedChannel = new TerrainChannel(new TerrainData(Heights(bakedSpec)));
        scene.Heightmap = channel;
        scene.Bakedmap = bakedChannel;

        // Each parcel's `LandBitmap` — the array the flood branch walks
        // (1494-1515), one bit per 4 m cell — filled from the case's own
        // rectangle at each cell's origin metre. That is the same test the
        // clipped lookup above answers, so the permission walk and the bitmap
        // walk cannot disagree about which metre belongs to which parcel.
        //
        // The `LandObject(LandData, Scene)` constructor these parcels are built
        // with (920) does not allocate the array; only the owner-and-scene one
        // does (`LandObject.cs` 346 for a null scene, 357 for a real one), and
        // the archiver installs one on a `LandData`-built object the same way
        // (`ArchiveReadRequest.cs` 917-943, which sets the property from a map
        // it computed). So the dimensions below are the pin's own pair at 357 —
        // the region's size over `Constants.LandUnit`, read from the
        // `RegionInfo` the constructor reads at 333-335 — and the array is
        // handed over through the setter `LandManagementModule` uses for a
        // stored bitmap (318, 1284, 1295, 1955), which also recomputes the
        // geometry and repacks `LandData.Bitmap`. `UpdateGeometryValues`
        // null-checks the heightmap (1306, 1325), so this runs once both maps
        // are installed above.
        int cellsX = (int)(scene.RegionInfo.RegionSizeX / Constants.LandUnit);
        int cellsY = (int)(scene.RegionInfo.RegionSizeY / Constants.LandUnit);
        for (int i = 0; i < parcels.Count; i++)
        {
            var bitmap = new bool[cellsX, cellsY];
            for (int cx = 0; cx < cellsX; cx++)
            {
                for (int cy = 0; cy < cellsY; cy++)
                {
                    bitmap[cx, cy] = InCells(
                        specs[i].Cells,
                        cx * Constants.LandUnit,
                        cy * Constants.LandUnit);
                }
            }
            parcels[i].SetLandBitmap(bitmap);
        }

        // The module's static logger rebinds to the ambient factory on first
        // use (DeferredLogger.cs 24-50), so the capture below records the
        // pin's own debug lines.
        var logs = new LogCapture();
        LoggerProvider.LoggerFactory = logs.Factory;
        var terrain = new TerrainModule();
        terrain.Initialise(config);
        terrain.AddRegion(scene);

        // The viewer: a recording client the module subscribes through the
        // real event (`EventManager_OnNewClient`, 1000-1006), then joined to
        // the scene's client manager the way `Scene` adds one (Scene.cs
        // 3433) so `ForEachClient` (5957-5960) reaches it.
        var patches = new List<int[]>();
        var fired = new ModifyTerrain[1];
        // Q739: the bake delegate, the one the module subscribed on
        // `EventManager_OnNewClient` (TerrainModule.cs 1003) beside the
        // brush's (1002). Firing it is the pin's
        // `c.OnBakeTerrain?.Invoke(c)` (LLClientView.cs 11244) with the
        // client the packet gate at 11236 admitted; the handler's own
        // owner gate (1551) runs inside it, as in the pin.
        var bakeFired = new BakeTerrain[1];
        var endpoint = new IPEndPoint(IPAddress.Loopback, 20000 + parcels.Count);
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => actor,
            "get_RemoteEndPoint" => endpoint,
            "SendLayerData" => RecordPatch(patches, a),
            "add_OnModifyTerrain" => CaptureBrush(fired, a),
            "remove_OnModifyTerrain" => fired[0] = null,
            "add_OnBakeTerrain" => CaptureBake(bakeFired, a),
            "remove_OnBakeTerrain" => bakeFired[0] = null,
            _ => throw Unexpected(m),
        });
        scene.EventManager.TriggerOnNewClient(client);
        if (fired[0] is null)
            throw new InvalidOperationException("the module did not subscribe OnModifyTerrain");
        AddClient(scene, client);

        // The brushes, each fired exactly as `HandlerModifyLand` fires it
        // (LLClientView.cs 9301-9306): user, height, seconds, brushSize,
        // action, north, west, south, east, parcelLocalID. The pin splits the
        // two branches on the corners alone (1380), so a case's brush decides
        // which one it reaches and nothing here does.
        var brushes = c.Brushes ?? [new Brush()];
        var start = Snapshot(channel);
        var steps = new List<object>();
        var current = start;
        for (int i = 0; i < brushes.Length; i++)
        {
            var brush = brushes[i];
            if (c.WaitMsBefore is { } waits && i < waits.Length && waits[i] > 0)
                Thread.Sleep(waits[i]);
            fired[0](actor, brush.Height, brush.Seconds, SizeOf(brush), brush.Action,
                brush.North, brush.West, brush.South, brush.East, brush.LocalId);
            var after = Snapshot(channel);
            steps.Add(new
            {
                changed = Changed(current, after),
                digest = Digest(after),
            });
            current = after;
        }

        // Q739: the two gates, on every case — the packet's
        // `CanIssueEstateCommand(agentId, false)` (LLClientView.cs 11236)
        // and the handler's with the owner flag (TerrainModule.cs 1551) —
        // read straight off the facade, the same calls the pin makes, in the
        // pin's order. The replay reads them into the region's two-fold
        // gate, so a fold that swapped the manager arm for the owner arm, or
        // dropped one, reddens a row here.
        var gates = new
        {
            manager = scene.Permissions.CanIssueEstateCommand(actor, false),
            owner = scene.Permissions.CanIssueEstateCommand(actor, true),
        };

        // The bake block: the delegate fired, the baked map's digest before
        // and after, the `StoreBakedTerrain` calls, the live map's fate, and
        // any after-bake brushes' steps. `bakedBefore` is recorded even for
        // a case that writes nothing, so the replay can prove the baseline
        // stood still.
        object bake = null;
        if (c.Bake)
        {
            var bakedBefore = Snapshot(scene.Bakedmap);
            var liveBefore = Snapshot(channel);
            if (bakeFired[0] is null)
                throw new InvalidOperationException("the module did not subscribe OnBakeTerrain");
            bakeFired[0](client);
            var bakedAfter = Snapshot(scene.Bakedmap);
            var liveAfter = Snapshot(channel);
            var stores = storeCalls.ToArray();
            var afterBrushes = new List<object>();
            if (c.AfterBake is { } after)
            {
                for (int i = 0; i < after.Length; i++)
                {
                    // The bake stamps no cooldown — `client_OnBakeTerrain`
                    // never touches `NextModifyTerrainTime` — but the brush
                    // before it did, and the pin's window (1369-1370,
                    // 1537-1541) refuses a brush inside it. Every
                    // after-bake brush waits out the 20 ms, the way
                    // `WaitMsBefore` does for the pre-bake ones.
                    Thread.Sleep(30);
                    var brush = after[i];
                    var before = Snapshot(channel);
                    fired[0](actor, brush.Height, brush.Seconds, SizeOf(brush), brush.Action,
                        brush.North, brush.West, brush.South, brush.East, brush.LocalId);
                    var afterHeights = Snapshot(channel);
                    afterBrushes.Add(new
                    {
                        changed = Changed(before, afterHeights),
                        digest = Digest(afterHeights),
                    });
                }
            }
            bake = new
            {
                bakedBefore = Digest(bakedBefore),
                bakedAfter = Digest(bakedAfter),
                storeCalls = stores,
                liveChanged = Changed(liveBefore, liveAfter),
                liveDigest = Digest(liveAfter),
                afterBrushes = afterBrushes.ToArray(),
            };
        }

        // The check walk. The synchronous cases invoke the module's own async
        // body (907-943) on this thread, so the recorded order is the pin's;
        // the wiring case runs the public trigger and waits for the event the
        // walk fires after its sends.
        bool taintedEvent = false;
        if (c.Wiring)
        {
            using var done = new ManualResetEventSlim();
            scene.EventManager.OnTerrainTainted += () =>
            {
                taintedEvent = true;
                done.Set();
            };
            scene.EventManager.TriggerTerrainCheckUpdates();
            if (!done.Wait(TimeSpan.FromSeconds(30)))
                throw new TimeoutException($"case {c.Id}: the pinned check never finished");
        }
        else
        {
            var walk = typeof(TerrainModule).GetMethod(
                "EventManager_TerrainCheckUpdatesAsync",
                BindingFlags.NonPublic | BindingFlags.Instance);
            if (walk is null)
                throw new InvalidOperationException("EventManager_TerrainCheckUpdatesAsync is missing");
            walk.Invoke(terrain, new object[] { null });
        }

        // The patch bodies: the pinned compressor's own output for every
        // patch the walk sent, the same call `SendLayerData` makes per patch
        // (LLClientView.cs 1826) and the same layer type it computes
        // (1800-1801).
        var terrData = channel.GetTerrainData();
        byte kind = (terrData.SizeX > Constants.RegionSize || terrData.SizeY > Constants.RegionSize)
            ? (byte)TerrainPatch.LayerType.LandExtended
            : (byte)TerrainPatch.LayerType.Land;
        var bodies = new List<object>();
        foreach (var patch in patches)
        {
            var buffer = new byte[4096];
            var bitpack = new BitPack(buffer, 0);
            OpenSimTerrainCompressor.CreatePatchFromTerrainData(bitpack, terrData, patch[0], patch[1]);
            // `BytePos` steps back one byte when the packing ends byte-aligned
            // (the getter `crates/ferroan-scene/src/bits.rs` mirrors, and the pin's
            // framing shows the `+ 1` at LLClientView.cs 1837 and 1865), so the
            // hex runs one byte past it: an aligned
            // body's last byte would otherwise be missing, and the reader takes
            // the first `BytePos * 8 + BitPos` bits — `(BytePos + 1) * 8` when
            // `BitPos` is 0 — either way. The extra byte is zero in both cases.
            bodies.Add(new
            {
                patchX = patch[0],
                patchY = patch[1],
                bits = Convert.ToHexString(buffer, 0, bitpack.BytePos + 1).ToLowerInvariant(),
                bitPos = bitpack.BitPos,
            });
        }

        // The pin's debug line for an unknown action, one per branch: the
        // point branch's `m_log.LogDebug("Unknown terrain brush type " +
        // action)` (1430) and the flood branch's
        // `m_log.LogDebug("Unknown terrain flood type " + action)` (1531).
        // Two prefixes, because the two lines differ in one word and a reader
        // that took either for the other would not see the branch the case
        // reached.
        var unknownLines = logs.Lines
            .Where(line => line.Level == LogLevel.Debug
                && line.Message.StartsWith("Unknown terrain brush type", StringComparison.Ordinal))
            .Select(line => line.Message)
            .ToArray();
        var floodUnknownLines = logs.Lines
            .Where(line => line.Level == LogLevel.Debug
                && line.Message.StartsWith("Unknown terrain flood type", StringComparison.Ordinal))
            .Select(line => line.Message)
            .ToArray();

        return new
        {
            id = c.Id,
            map = mapSpec,
            baked = bakedSpec,
            parcels = specs,
            actor = c.Actor,
            userLevel = c.UserLevel,
            member = c.Member,
            memberGroup = c.MemberGroup,
            powers = c.Powers,
            estateManagers = c.EstateManagers,
            blockTerraform = c.BlockTerraform,
            bypass = c.Bypass,
            noModule = c.NoModule,
            // `bool god = m_scene.Permissions.IsGod(user)`
            // (TerrainModule.cs 1378), the facade's own answer recorded rather
            // than restated: true when `OnIsAdministrator` has no handler
            // (Scene.Permissions.cs 883-895), which is the region with no
            // `DefaultPermissionsModule` (`PermissionsModule.cs` 150-151
            // returns before 257 subscribes it), and the module's
            // `IsAdministrator` (617-631) when it does. The brush's gate is
            // `if (!god) EnforceEstateLimits(...)` (1424-1425), and the two
            // configurations where the handler is absent or bypassing are the
            // ones the administrator rule answers differently.
            isGod = scene.Permissions.IsGod(actor),
            raiseLimit = c.RaiseLimit,
            lowerLimit = c.LowerLimit,
            wiring = c.Wiring,
            waitMsBefore = c.WaitMsBefore,
            brushes = brushes,
            startDigest = Digest(start),
            steps,
            kind,
            patches = patches.Select(patch => new[] { patch[0], patch[1] }).ToArray(),
            bodies,
            unknownActionLogs = unknownLines,
            floodUnknownLogs = floodUnknownLines,
            taintedEvent,
            // Q739: the two gates' verdicts, and the bake block where the
            // case fired the delegate.
            gates,
            bake,
        };
    }

    /// <summary>
    /// The brush size <c>HandlerModifyLand</c> computes per block: the
    /// extended list's value when it reaches the block, else the old viewer's
    /// index through <c>1 &lt;&lt; min(index, 2)</c> (<c>LLClientView.cs</c>
    /// 9296-9300, the LLToolBrushLand comment and all).
    /// </summary>
    static float SizeOf(Brush brush) =>
        brush.UseExtended
            ? brush.BrushSize
            : 1 << Math.Min((int)brush.BrushIndex, 2);

    static bool InCells(string cells, float x, float y) => cells switch
    {
        "all" => true,
        "west" => x < Map / 2f,
        "east" => x >= Map / 2f,
        _ => throw new InvalidOperationException($"unknown cells {cells}"),
    };

    static double[,] Heights(MapSpec spec)
    {
        var heights = new double[Map, Map];
        for (int x = 0; x < Map; x++)
        {
            for (int y = 0; y < Map; y++)
            {
                heights[x, y] = spec.Kind switch
                {
                    "flat" => spec.Value,
                    "slope" => spec.Value + x * 0.5,
                    "bump" => x >= 8 && x < 16 && y >= 8 && y < 24 ? spec.Value + 6 : spec.Value,
                    _ => throw new InvalidOperationException($"unknown map {spec.Kind}"),
                };
            }
        }
        return heights;
    }

    /// <summary>The whole map as one raster of exact <c>f32</c> values, y outer.</summary>
    static float[] Snapshot(ITerrainChannel channel)
    {
        var heights = new float[Map * Map];
        for (int y = 0; y < Map; y++)
        {
            for (int x = 0; x < Map; x++)
                heights[y * Map + x] = channel[x, y];
        }
        return heights;
    }

    /// <summary>
    /// The cells whose bits changed, as (x, y, the new bits as eight hex
    /// digits), in raster order.
    /// </summary>
    static object[] Changed(float[] before, float[] after)
    {
        var changed = new List<object>();
        for (int i = 0; i < before.Length; i++)
        {
            if (BitConverter.SingleToUInt32Bits(before[i]) == BitConverter.SingleToUInt32Bits(after[i]))
                continue;
            int y = i / Map;
            int x = i - y * Map;
            changed.Add(new object[] { x, y, Bits(after[i]) });
        }
        return changed.ToArray();
    }

    static string Bits(float value) =>
        BitConverter.SingleToUInt32Bits(value).ToString("x8");

    /// <summary>
    /// The map's digest: SHA-256 over every cell's four little-endian bits in
    /// the raster order, so the Rust replay proves the cells that did not
    /// change as well as the ones that did.
    /// </summary>
    static string Digest(float[] heights)
    {
        var bytes = new byte[heights.Length * 4];
        for (int i = 0; i < heights.Length; i++)
            BitConverter.TryWriteBytes(bytes.AsSpan(i * 4), heights[i]);
        return Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
    }

    static object RecordPatch(List<int[]> patches, object[] a)
    {
        if (a.Length != 1 || a[0] is not int[] map)
            throw Unexpected("SendLayerData");
        patches.Add(map);
        return null;
    }

    static object CaptureBrush(ModifyTerrain[] fired, object[] a)
    {
        if (a.Length != 1 || a[0] is not ModifyTerrain handler)
            throw Unexpected("add_OnModifyTerrain");
        fired[0] = handler;
        return null;
    }

    /// <summary>
    /// The bake delegate's capture (Q739): the module subscribes
    /// <c>OnBakeTerrain</c> on <c>EventManager_OnNewClient</c>
    /// (<c>TerrainModule.cs</c> 1003), the same way it subscribes the brush,
    /// and the packet's case fires it with the client alone
    /// (<c>LLClientView.cs</c> 11244).
    /// </summary>
    static object CaptureBake(BakeTerrain[] fired, object[] a)
    {
        if (a.Length != 1 || a[0] is not BakeTerrain handler)
            throw Unexpected("add_OnBakeTerrain");
        fired[0] = handler;
        return null;
    }

    /// <summary>
    /// The digest of the <c>TerrainData</c> a <c>StoreBakedTerrain</c> call
    /// carried (Q739): the same raster SHA-256 the fixture's other digests
    /// use, over the stored map's exact <c>f32</c> bits, so the replay
    /// proves the row's content cell for cell.
    /// </summary>
    static string DigestTerrainData(TerrainData data)
    {
        var heights = new float[data.SizeX * data.SizeY];
        for (int y = 0; y < data.SizeY; y++)
        {
            for (int x = 0; x < data.SizeX; x++)
                heights[y * data.SizeX + x] = data[x, y];
        }
        return Digest(heights);
    }

    /// <summary>
    /// Joins the viewer to the scene's client manager the way
    /// <c>Scene</c> adds one at connect (Scene.cs 3433): the field is
    /// protected on <c>SceneBase.cs</c> (107) and <c>ClientManager.Add</c> reads
    /// the client's <c>AgentId</c> and <c>RemoteEndPoint</c> (ClientManager.cs
    /// 75-85), both of which the recording proxy answers.
    /// </summary>
    static void AddClient(Scene scene, IClientAPI client)
    {
        FieldInfo field = null;
        for (Type type = typeof(Scene); type is not null; type = type.BaseType)
        {
            field = type.GetField("m_clientManager",
                BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly);
            if (field is not null)
                break;
        }
        if (field is null)
            throw new InvalidOperationException("Scene.m_clientManager is missing");
        var manager = field.GetValue(scene)
            ?? throw new InvalidOperationException("the scene has no client manager");
        var added = manager
            .GetType()
            .GetMethod("Add")
            ?.Invoke(manager, new object[] { client });
        if (added is not true)
            throw new InvalidOperationException("ClientManager.Add refused the viewer");
    }

    static UUID ActorId(string actor) => actor switch
    {
        "owner" => ParcelOwner,
        "landlord" => Landlord,
        "estate-owner" => EstateOwner,
        "manager" => Manager,
        "stranger" => Stranger,
        _ => throw new InvalidOperationException($"unknown actor {actor}"),
    };

    static bool MemberOf(Case c, UUID group) =>
        // The membership the case holds covers one group: the parcel's by
        // default, and the other one for the case that proves the lookup asks
        // for the parcel's group only.
        group == (c.MemberGroup is { Length: > 0 } held ? new UUID(held) : ParcelGroup);

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: TerrainBrushOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        if (args[3] != Pin)
        {
            Console.Error.WriteLine($"terrain-brush: revision {args[3]} is not the pin {Pin}");
            return 2;
        }
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        // The regression-test dispatch mode (Util.cs 3379-3388): the
        // thread-pool hand-off runs the callback inline and its exceptions
        // rise to this code, the mode OpenSim's own test harness uses. The
        // wiring case's public trigger then completes synchronously, and a
        // walk that throws fails the run instead of vanishing into the log.
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        string json;
        int count;
        try
        {
            var rows = Cases.Select(input => new { input, observed = Observe(input) }).ToArray();
            count = rows.Length;
            var fixture = new
            {
                revision = args[3],
                mapSize = Map,
                patchSize = Constants.TerrainPatchSize,
                regionSize = Constants.RegionSize,
                users = new
                {
                    scope = Scope.ToString(),
                    estateOwner = EstateOwner.ToString(),
                    manager = Manager.ToString(),
                    parcelOwner = ParcelOwner.ToString(),
                    landlord = Landlord.ToString(),
                    stranger = Stranger.ToString(),
                    parcelGroup = ParcelGroup.ToString(),
                    otherGroup = OtherGroup.ToString(),
                },
                cases = rows,
            };
            var options = new JsonSerializerOptions
            {
                WriteIndented = true,
                PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            };
            json = JsonSerializer.Serialize(fixture, options).ReplaceLineEndings("\n") + "\n";
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"terrain-brush: {error}");
            return 1;
        }

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"terrain-brush: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("terrain-brush: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine($"terrain-brush: {count} cases {args[0]} passed");
        return 0;
    }
}

/// <summary>
/// The ambient log factory's recorder: the module's debug lines land here
/// whole, so the unknown-action case can record the pin's exact text.
/// <c>LoggerProvider.LoggerFactory</c> rebinds on first use
/// (<c>DeferredLogger.cs</c> 24-50), so installing a fresh capture per case
/// reaches the module's static logger.
/// </summary>
sealed class LogCapture
{
    public List<(LogLevel Level, string Message)> Lines { get; } = new();

    public ILoggerFactory Factory { get; }

    public LogCapture() => Factory = new CaptureFactory(Lines);

    sealed class CaptureFactory(ICollection<(LogLevel Level, string Message)> lines) : ILoggerFactory
    {
        public ILogger CreateLogger(string categoryName) => new CaptureLogger(lines);

        public void AddProvider(ILoggerProvider provider)
        {
        }

        public void Dispose()
        {
        }
    }

    sealed class CaptureLogger(ICollection<(LogLevel Level, string Message)> lines) : ILogger
    {
        public IDisposable BeginScope<TState>(TState state)
            where TState : notnull => NullScope.Instance;

        public bool IsEnabled(LogLevel logLevel) => true;

        public void Log<TState>(
            LogLevel logLevel,
            EventId eventId,
            TState state,
            Exception exception,
            Func<TState, Exception, string> formatter) =>
            lines.Add((logLevel, formatter(state, exception)));
    }

    sealed class NullScope : IDisposable
    {
        public static readonly NullScope Instance = new();

        public void Dispose()
        {
        }
    }
}

public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;

    public static T For<T>(Func<string, object[], object> read)
        where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}