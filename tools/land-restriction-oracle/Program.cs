// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q511c (P4.G14.1c): the land rule on a teleport inside the region. This program
// runs the pin's own `Scene.TestLandRestrictions` (Scene.cs 4593-4647) and the
// `ScenePresence.LocalTeleport` (ScenePresence.cs 1909-2000) that calls it, at
// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, over parcels seeded through
// the pin's own `LandManagementModule`, and records what the rule answers for
// each of the row's cases: the clamp, the god, a banned parcel with a free
// neighbour and without one, and the access list.
//
// The rule does more than refuse, and the row names only part of it. A position
// outside the region is narrowed first (4595-4603) and the narrowed value goes
// back to the caller through the `ref` parameters *even when the call is
// refused*, because the narrowing runs before the judgement and 4611 and 4637
// both return without touching them again; a god is let through before the
// parcel is looked at (4606-4607), so a god over a banned parcel is admitted and
// unmoved and a god over a region with no parcels at all is admitted too; on a
// banned or restricted parcel the avatar is moved to the nearest parcel that
// lets them in (4618-4624, 4639-4643) and the call succeeds, and it refuses only
// when there is none (4626-4637), with the ban sentence when the parcel under
// them bans and the access-list sentence when it restricts.
// `GetNearestAllowedParcel` (Scene.cs 6211-6248) ranks every parcel the channel
// holds that is neither, by the squared distance from its centre, and answers
// null when the channel is null or holds none; `LandObject.GetNearestPoint`
// (179-182) then marches inside the chosen one.
//
// The compare is Rust against C# (D150):
// `crates/ferroan-scene/src/frame/tests/land_restriction_replay.rs` holds
// Ferroan's `test_land_restrictions` against the recorded `allowed`, `end_*` and
// reason of every `rule` row, and its `apply_local_teleport` against the `door`
// rows' position and packet flags. Nothing here runs Ferroan and no Ferroan
// round trip is a fixture.
//
// What the program does, and where each piece comes from:
//
// - The real rule, on the pin's own judgements. Every case builds its own
//   `TestScene` through `SceneHelpers.SetupScene` (Tests/OpenSim.Tests.Common/
//   Helpers/SceneHelpers.cs 117-125, whose 4-argument form hands
//   `Constants.RegionSize` - 256 - as both sizes at 124, so `RegionInfo.
//   RegionSizeX/Y` are 256 and the (1000, 1000) pair at 114 is the region's
//   location and not its size), installs the pin's `LandManagementModule` the
//   way `ServicesConnectorModule` does (`Initialise` 131-150, `AddRegion`
//   152-182 - whose 160 is what replaces the `TestLandChannel` the setup put in
//   place - and `RegionLoaded` 184-190), and seeds three bands through the
//   module's own `AddLandObject` (739-746). The rule then runs through
//   `Scene.TestLandRestrictions` itself, so the clamp, the god fold, the four
//   judgements, the ranking and the march are the pin's and not a transcription
//   of them.
// - The bands are seeded through `LandObject.SetLandBitmap` (1342-1346) and not through the
//   `LandBitmap` property (71-75), and that is the difference between this rig
//   and the one `tools/access-list-oracle` takes. The property only stores the
//   array; `ForceUpdateLandInfo` (1188-1331) is what computes `m_centerPoint`
//   (1277-1278) and the two AABBs (1295-1327), and both are what
//   `GetNearestPointAlongDirection` (185-187, forwarding to the `Vector2`
//   overload at 190-318) reads - a parcel with no bitmap has `Vector2.Zero` for
//   all three and `minx == maxx`, so the march answers null at 201, 212 or 219
//   for every direction and every "moved to a free neighbour" row here
//   would be vacuous. `GetSquareLandBitmap` (1365-1369) takes metres, divides by
//   `Constants.LandUnit` and treats its end as exclusive (1391-1399), so the
//   three bands are 0-100, 100-200 and 200-256 and together cover the region with
//   no hole. A hole would matter: the module's `GetLandObject(float, float)`
//   (972-975) forwards to the indexed `GetLandObject(int, int, bool)` (1029-1055),
//   which indexes `m_landList[m_landIDList[x / 4, y / 4]]` and catches only
//   `IndexOutOfRangeException` (1050), so a hole raises a `KeyNotFoundException`
//   out of 4610 rather than answering the null the rule expects.
// - The god leg is the pin's own fold. `Scene.Permissions.IsGod` (Scene.
//   Permissions.cs 883-895, reached through the `SceneBase.Permissions` property
//   at 169) returns true when no handler is registered, which is why every rig in
//   the pin's own tests registers `_ => false`. `Scene.Permissions` is the one
//   `ScenePermissions` the `Scene` built and the one every `LandObject` captured at
//   its own construction (327, 350), so a handler registered here reaches the
//   judgements at 878 and 909 as well as the rule's own leg at 4606. Each case has
//   its own scene, so the handler is per scene and no case is affected by the one
//   before it.
// - The other three exemptions are cases of their own: the estate owner or a
//   manager (`EstateSettings.IsEstateManagerOrOwner`, at 881, 912 and 794),
//   `TaxFree` (207, at 875, 906 and 788) and the parcel's own owner (884-885,
//   915-916, 797-798). `LandObject` captures `m_estateSettings` at construction
//   (331, 353), so the estate is set before any band is built.
// - The ban and access rows are the pin's own entries. `IsBannedFromLand_inner`
//   (890-902) reads `LandData.Flags & ParcelFlags.UseBanList` and then a
//   `ParcelAccessList` entry whose `Flags == AccessList.Ban` and whose `AgentID`
//   is the agent, admitted while `Expires == 0 || Expires > now`;
//   `IsRestrictedFromLand_inner` (921-975) takes the other shape of the same list
//   under `UseAccessList`, where an agent with neither a group nor an
//   `AccessList.Access` row is restricted (956-960). `Expires` is 0 (permanent) or
//   1 (always past against `Util.UnixTimeSinceEpoch()`), so no row reads a clock
//   and `verify` compares byte for byte.
// - The bands are built **clean** and the case's own flags and rows are written
//   onto them afterwards, for the reason `tools/access-list-oracle` gives at its
//   `SeedBand` (Program.cs 2081-2121): `Scene.NewUserConnection` runs this same
//   rule before it adds the presence, so a case whose parcel bans its own avatar
//   could never land it through the harness. A `rule` case has no presence, so the
//   rows go on straight away; a `door` case seats the presence first and writes
//   them after.
// - The `door` rows drive the real `LocalTeleport` over a real presence, which is
//   what makes the rule's answer observable as a move or as nothing.
//   `SceneHelpers.AddScenePresence` (543-561) seats one with a real
//   `TestClient`; this rig passes its own subclass, because `TestClient.
//   SendLocalTeleport` (Tests/OpenSim.Tests.Common/Mock/TestClient.cs 746-748) is
//   a virtual empty body and records nothing, so the packet the pin sends at 1988
//   has to be caught by an override, and the look vector and the `tpflags` it
//   carries are recorded beside the move.
//   **The presence keeps its physics actor**, which is the opposite of Q511b's rig
//   and for the opposite reason. `ScenePresence.Flying` (328-336) is not a field:
//   its getter is `PhysicsActor != null && PhysicsActor.Flying` and its setter does
//   nothing at all with no actor held, so an actor-free presence reads `Flying`
//   false whatever 1958-1959 wrote and the `tpflags` 1962-1964 builds carries
//   `ViaLocation` alone - every door row would answer 16, and the `IsFlying` bit
//   would be unwitnessed rather than wrong. `BasicPhysicsActor.Flying` (88) is a
//   plain auto-property, so the bit is real on this rig. What the actor costs is
//   the momentum readback Q511b's rig removes it for: `Velocity`'s getter reads
//   through to a held actor at 881, so the `m_velocity` the gate at 1993-1997
//   stores would be shadowed on every read. No door row here records a velocity,
//   and the clamp and the gate that fixture records are its subject and not this
//   one's.
//   `flags` is 8 on four of the five door rows, the bit 1957 tests to set `Flying`,
//   so the `(flags & 0x1e)` gate at 1955 opens, the position is written at 1987,
//   `SendLocalTeleport` goes out at 1988 carrying `ViaLocation | IsFlying`, and the
//   momentum gate at 1993 (`flags & 1`) stays shut. The fifth carries 2: it opens
//   the same gate, leaves `Flying` alone so `tpflags` is `ViaLocation` only, and
//   runs the look leg at 1966-1973 on a look the case gives as `<0, 3, 4>` -
//   zeroed in Z, normalised, and so `<0, 1, 0>` in the packet rather than what the
//   caller asked for.
// - `Allowed` and `Reason` are `-` on a `door` row. `LocalTeleport` takes the
//   reason in a discarded `out` (1940) and records nothing of the rule's answer, so
//   the only witness the door leaves is the packet: `-` in `flags` is 1941's
//   return, a number is the `tpflags` 1962-1964 built. The rule's own answer for the
//   same configuration is the `rule` row beside it.
//
// The region name goes into the access-list sentence (4634-4635), so every scene
// is named after its own case - `Land-<name>` - and the names stay unique, as
// `GridService.RegisterRegion` requires (GridService.cs 310-320, reached through
// the throw at Scene.cs 2424-2425).

using System.Globalization;
using System.Text;

using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.LandRestrictionOracle;

internal static class Program
{
    // ── The rig's fixed ids and geometry ──────────────────────────────────────

    /// <summary>
    /// The region's own size on both axes, as <c>SceneHelpers.cs</c> 124 hands it.
    /// </summary>
    private const int RegionSize = 256;

    /// <summary>
    /// The flat ground every scene is given, in metres. <c>SceneHelpers</c> already
    /// ran <c>LoadWorldMap</c> (204) and generated a PinHead island, so this
    /// overwrites it the way <c>tools/access-list-oracle</c> does at 2199. The rule
    /// never reads it - <c>ForceUpdateLandInfo</c> tolerates a null heightmap at
    /// 1306 and 1324 - but <c>LocalTeleport</c>'s ground leg at 1950 calls
    /// <c>GetGroundHeight</c> (Scene.cs 6128-6130) unguarded.
    /// </summary>
    private const float TerrainHeight = 20f;

    private static readonly UUID EstateOwner = Id("511c000");
    private static readonly UUID Agent = Id("511c001");
    private static readonly UUID Stranger = Id("511c002");
    private static readonly UUID WestOwner = Id("511c010");
    private static readonly UUID MiddleOwner = Id("511c011");
    private static readonly UUID EastOwner = Id("511c012");

    /// <summary>
    /// The three parcel ids, one per band. <c>AddLandObject</c> does not read them
    /// with no prim-count module registered (749-751) and nothing records them; they
    /// are fixed so that two runs seed the same parcels.
    /// </summary>
    private static readonly UUID[] BandGlobals = [Id("511c101"), Id("511c102"), Id("511c103")];

    /// <summary>
    /// The seat every <c>door</c> row's presence takes before the call: inside the
    /// west band and 2 m up, so neither the boundary clamp at 1914-1938 nor the
    /// rule's own narrowing at 4595-4603 binds.
    /// </summary>
    private static readonly Vector3 SeatPosition = new(50f, 128f, 2f);

    /// <summary>
    /// The third vector every <c>door</c> row passes. <c>flags</c> 8 opens the gate
    /// at 1955 without bits 2 or 4, so 1966-1985 leaves the presence's own look
    /// alone and the recorded packet carries that and not this; it is carried
    /// because the binding the row adds gives the call a third vector.
    /// </summary>
    private static readonly Vector3 Look = new(0f, 1f, 0f);

    private static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    // ── The parcels ───────────────────────────────────────────────────────────

    /// <summary>
    /// One access-list row: the agent, the expiry stamp (0 is permanent, 1 is always
    /// past) and the entry's own <c>AccessList</c> value.
    /// </summary>
    private readonly record struct Row(UUID Agent, int Expires, uint Entry);

    /// <summary>
    /// A band's <c>LandData.Flags</c> and its access rows. <c>Flags</c> 0 carries
    /// neither <c>ParcelFlags.UseBanList</c> (0x400) nor <c>UseAccessList</c>
    /// (0x200), which is what <c>LandData</c>'s own default holds (60-64), so a
    /// clean band neither bans nor restricts anybody.
    /// </summary>
    private readonly record struct BandSeed(uint Flags, Row[] Rows);

    /// <summary>
    /// One band: the metre span it owns on X, its owner and its seed. The spans are
    /// 0-100, 100-200 and 200-256, so together they cover the region and
    /// <c>AddLandObject</c>'s overlap test (769-793) never refuses.
    /// </summary>
    private readonly record struct Band(int From, int To, UUID Owner, BandSeed Seed);

    private static Band West(BandSeed seed) => new(0, 100, WestOwner, seed);
    private static Band Middle(BandSeed seed) => new(100, 200, MiddleOwner, seed);
    private static Band East(BandSeed seed) => new(200, 256, EastOwner, seed);

    /// <summary>A band that admits everybody.</summary>
    private static BandSeed Clean() => new(0u, []);

    /// <summary>A band that bans the agents it lists and restricts nobody.</summary>
    private static BandSeed Banned(params (UUID Agent, int Expires)[] agents)
        => new((uint)ParcelFlags.UseBanList,
            agents.Select(a => new Row(a.Agent, a.Expires, (uint)AccessList.Ban)).ToArray());

    /// <summary>
    /// A band that is private to everybody who is not its owner, a god or a group
    /// member: <c>UseAccessList</c> set with no rows, so 956-960 restricts the agent.
    /// </summary>
    private static BandSeed Private() => new((uint)ParcelFlags.UseAccessList, []);

    /// <summary>The same band with one agent on its access list, permanently.</summary>
    private static BandSeed PrivateFor(UUID agent)
        => new((uint)ParcelFlags.UseAccessList, [new Row(agent, 0, (uint)AccessList.Access)]);

    /// <summary>
    /// The same, with an expired row: admitted by 983's
    /// <c>Expires == 0 || Expires &gt; now</c> only while the stamp is live, and 1 is
    /// never live.
    /// </summary>
    private static BandSeed PrivateExpired(UUID agent)
        => new((uint)ParcelFlags.UseAccessList, [new Row(agent, 1, (uint)AccessList.Access)]);

    private static Band[] AllClean() => [West(Clean()), Middle(Clean()), East(Clean())];

    private static Band[] AllSame(BandSeed seed) => [West(seed), Middle(seed), East(seed)];

    // ── The cases ─────────────────────────────────────────────────────────────

    /// <summary>
    /// One recorded case. A <c>rule</c> case calls
    /// <c>Scene.TestLandRestrictions</c> directly and records the rule's own answer;
    /// a <c>door</c> case seats a presence and calls <c>ScenePresence.LocalTeleport</c>,
    /// which is the door the row's binding reaches, and records what the call did to
    /// the avatar.
    /// </summary>
    private sealed class Case
    {
        /// <summary><c>"rule"</c> or <c>"door"</c>, and the fixture's first column.</summary>
        public required string Kind { get; init; }

        /// <summary>The case's name, the fixture's second column, and the tail of the scene's region name.</summary>
        public required string Name { get; init; }

        /// <summary>
        /// Whether <c>Scene.Permissions.IsGod</c> answers true for the agent. False
        /// registers the <c>_ =&gt; false</c> handler every rig in the pin's tests
        /// registers; true registers none, which is the bare scene's own answer
        /// (Scene.Permissions.cs 894).
        /// </summary>
        public bool God { get; init; }

        /// <summary>The agent the rule judges and the presence a door case seats.</summary>
        public UUID Who { get; init; } = Agent;

        /// <summary>The position the case hands the rule or the door.</summary>
        public required Vector3 At { get; init; }

        /// <summary>
        /// The <c>LocalTeleport</c> flags a door case passes. 8 is the bit 1957 tests
        /// to set <c>Flying</c>, so the gate at 1955 opens and 1993's stays shut.
        /// Unused by a rule case.
        /// </summary>
        public uint Flags { get; init; } = 8;

        /// <summary>
        /// The look vector a door case passes, which 1966-1973 may replace before
        /// 1988 sends it. Unused by a rule case.
        /// </summary>
        public Vector3 LookAt { get; init; } = Look;

        /// <summary>
        /// The bands the scene seeds. An empty array seeds no parcel at all, which is
        /// the <c>land is null</c> leg at 4610-4611.
        /// </summary>
        public Band[] Bands { get; init; } = AllClean();

        /// <summary>Whether the agent is on the estate's managers list (881, 912, 794).</summary>
        public bool EstateManager { get; init; }

        /// <summary>Whether the estate is tax-free (875, 906, 788), which turns every judgement off.</summary>
        public bool TaxFree { get; init; }
    }

    /// <summary>
    /// The twenty-six cases, in the order the recording runs them. The first six are
    /// the rule's own clamp; then the god, which is let through before the parcel is
    /// looked at and so is admitted over a banned parcel and over a region with none;
    /// then the no-parcel leg; then the ban and the access list, each with and
    /// without a free neighbour and each with the entry's other shapes; then the two
    /// remaining exemptions; and last the four door cases, which are the same rule
    /// seen through the door the row binds.
    /// </summary>
    private static readonly Case[] Cases =
    [
        // ── the clamp, 4595-4603 ────────────────────────────────────────
        // A position outside the region is narrowed to 0 and to RegionSize - 0.5, and
        // the narrowed value goes back through the `ref` parameters. Every band
        // admits, so the only thing these rows carry is the narrowing.
        new() { Kind = "rule", Name = "clamp-low-x", At = new(-50f, 128f, 0f) },
        new() { Kind = "rule", Name = "clamp-high-x", At = new(300f, 128f, 0f) },
        new() { Kind = "rule", Name = "clamp-low-y", At = new(128f, -50f, 0f) },
        new() { Kind = "rule", Name = "clamp-high-y", At = new(128f, 300f, 0f) },
        // The band between RegionSize - 0.5 and RegionSize does not narrow: 4598
        // tests `>= RegionInfo.RegionSizeX`, not `>= RegionSizeX - 0.5`, so 255.7
        // stands. This is the row that tells a port which side of the region its inset
        // is on.
        new() { Kind = "rule", Name = "clamp-band-kept", At = new(255.7f, 128f, 0f) },
        // The narrowing runs before the judgement and the `ref` parameters are the
        // caller's, so a refused call still hands back the narrowed value: 4611 and
        // 4637 return without touching them again.
        new()
        {
            Kind = "rule",
            Name = "clamp-then-refuse",
            At = new(-50f, 128f, 0f),
            Bands = AllSame(Banned((Agent, 0))),
        },

        // ── the god, 4606-4607 ──────────────────────────────────────────
        // Let through before the parcel is looked at, so a god over a banned parcel is
        // admitted and unmoved and the reason stays as 4605 left it.
        new()
        {
            Kind = "rule",
            Name = "god-banned",
            God = true,
            At = new(50f, 128f, 0f),
            Bands = AllSame(Banned((Agent, 0))),
        },
        // And before the null land check, so a god over a region with no parcels is
        // admitted too.
        new() { Kind = "rule", Name = "god-no-parcel", God = true, At = new(50f, 128f, 0f), Bands = [] },

        // ── the no-parcel leg, 4610-4611 ────────────────────────────────
        // No parcels at all: `AllParcels` is empty, the module answers null at
        // 1041-1042 and the rule refuses with the reason 4605 left - empty, not the
        // ban sentence and not the access-list one.
        new() { Kind = "rule", Name = "no-parcel", At = new(50f, 128f, 0f), Bands = [] },

        // ── the ban, with and without a free neighbour ──────────────────
        // West bans the agent and the two bands east of it admit, so
        // `GetNearestAllowedParcel` (6211-6248) ranks the middle band's centre against
        // the east's and the march inside the nearer one (179-318) moves the agent
        // onto it. The call succeeds.
        new()
        {
            Kind = "rule",
            Name = "banned-neighbour",
            At = new(50f, 128f, 0f),
            Bands = [West(Banned((Agent, 0))), Middle(Clean()), East(Clean())],
        },
        // The same ranking from the other side: the agent stands in the middle band,
        // which bans them, and the east band's centre is nearer than the west's, so the
        // move goes east and not west. A port that ranked in band order, or that took
        // the first parcel that admitted, moves west.
        new()
        {
            Kind = "rule",
            Name = "banned-neighbour-ranks-by-distance",
            At = new(150f, 128f, 0f),
            Bands = [West(Clean()), Middle(Banned((Agent, 0))), East(Clean())],
        },
        // Every parcel bans the agent, so the ranking answers null (6221-6226 finds
        // nothing that is neither) and the call refuses with the ban sentence (4630).
        new()
        {
            Kind = "rule",
            Name = "banned-no-neighbour",
            At = new(50f, 128f, 0f),
            Bands = AllSame(Banned((Agent, 0))),
        },
        // The ban's own three shapes: an expired row (898, `Expires == 0 || Expires >
        // now`), a row naming another agent (897), and the parcel's own owner, whom
        // 884-885 exempts whatever the list says.
        new()
        {
            Kind = "rule",
            Name = "ban-expired-row",
            At = new(50f, 128f, 0f),
            Bands = [West(Banned((Agent, 1))), Middle(Clean()), East(Clean())],
        },
        new()
        {
            Kind = "rule",
            Name = "ban-row-other-agent",
            At = new(50f, 128f, 0f),
            Bands = [West(Banned((Stranger, 0))), Middle(Clean()), East(Clean())],
        },
        new()
        {
            Kind = "rule",
            Name = "owner-exempt",
            At = new(50f, 128f, 0f),
            Bands =
            [
                new Band(0, 100, Agent, Banned((Agent, 0))),
                Middle(Clean()),
                East(Clean()),
            ],
        },

        // ── the access list ─────────────────────────────────────────────
        // The middle band is private and the agent is not on it, so
        // `IsRestrictedFromLand_inner` answers true at 956-960 - a presence that is
        // not an NPC is restricted - and the move goes to the nearer free band. Here
        // that is the west: 60 m against 118 m.
        new()
        {
            Kind = "rule",
            Name = "access-list-neighbour-west-closer",
            At = new(110f, 128f, 0f),
            Bands = [West(Clean()), Middle(Private()), East(Clean())],
        },
        // Every band private and no row for the agent: nothing admits, so the call
        // refuses with the access-list sentence (4634-4635) and not the ban one, which
        // 4628 would have chosen had the band banned instead.
        new()
        {
            Kind = "rule",
            Name = "access-list-refused",
            At = new(150f, 128f, 0f),
            Bands = AllSame(Private()),
        },
        // The agent on the middle band's access list, permanently: 952-953 answers and
        // the band admits, so nothing moves.
        new()
        {
            Kind = "rule",
            Name = "access-list-admitted",
            At = new(150f, 128f, 0f),
            Bands = [West(Clean()), Middle(PrivateFor(Agent)), East(Clean())],
        },
        // The same row with an expired stamp: 983's `Expires > now` fails, so the agent
        // is restricted after all and moves west as the first access-list case does.
        new()
        {
            Kind = "rule",
            Name = "access-list-expired-row",
            At = new(110f, 128f, 0f),
            Bands = [West(Clean()), Middle(PrivateExpired(Agent)), East(Clean())],
        },

        // ── the remaining exemptions ────────────────────────────────────
        // A tax-free estate turns every judgement off at 875, 906 and 788, so the
        // configuration `banned-no-neighbour` refuses admits here.
        new()
        {
            Kind = "rule",
            Name = "taxfree-exempt",
            TaxFree = true,
            At = new(50f, 128f, 0f),
            Bands = AllSame(Banned((Agent, 0))),
        },
        // On the estate's managers list, so 881 and 912 exempt the agent from a ban on
        // every band and nothing moves.
        new()
        {
            Kind = "rule",
            Name = "estate-manager-exempt",
            EstateManager = true,
            At = new(50f, 128f, 0f),
            Bands = AllSame(Banned((Agent, 0))),
        },

        // ── the door, ScenePresence.LocalTeleport 1909-2000 ─────────────
        // The same configurations as the rule rows above, seen through the door the
        // row's binding reaches. `flags` is 8, so the gate at 1955 opens: the position
        // is written at 1987, `SendLocalTeleport` goes out at 1988 with the `tpflags`
        // 1962-1964 built, and the momentum gate at 1993 stays shut.
        //
        // Refused: the rule answers false at 1940, the method returns at 1941 before
        // 1991's write, so the avatar stands where it stood and no packet goes out.
        //
        // The request is deliberately **not** over the seat. `door-moved`,
        // `door-god-banned` and `door-no-fly-bit` all ask for the seat's own X and Y,
        // so on those a handler that wrote the requested position and suppressed the
        // packet would answer the recording exactly; this one asks for (60, 140, 40)
        // from a seat at (50, 128, 2), so writing the request moves the avatar and the
        // recorded `end_x`/`end_y`/`end_z` refuse it. Both bands ban the agent, so the
        // answer is a refusal on either pair of coordinates and the row says the same
        // thing it said before, with a target the recording can tell apart.
        // `door-outside-region` asks off the seat too, at (300, 300, 40), but it is
        // admitted and narrowed to (255.9, 255.9, 40), so a handler that wrote the
        // request is caught by its own `end` and not by this row's.
        new()
        {
            Kind = "door",
            Name = "door-refused",
            At = new(60f, 140f, 40f),
            Bands = AllSame(Banned((Agent, 0))),
        },
        // Moved: west bans the agent, so 4618-4624 ranks and 4639-4643 narrows the
        // position onto the middle band's nearest point, the call succeeds, and the
        // avatar ends up there rather than where the script asked.
        new()
        {
            Kind = "door",
            Name = "door-moved",
            At = new(50f, 128f, 40f),
            Bands = [West(Banned((Agent, 0))), Middle(Clean()), East(Clean())],
        },
        // A god over a banned parcel: admitted at 4606-4607, unmoved, and the packet
        // still goes out - which is what tells this row apart from the refusal above,
        // where the position is the same and nothing is sent.
        new()
        {
            Kind = "door",
            Name = "door-god-banned",
            God = true,
            At = new(50f, 128f, 40f),
            Bands = AllSame(Banned((Agent, 0))),
        },
        // The fly bit is conditional. Flags 2 opens the same gate at 1955, so the
        // packet goes out and the avatar moves as `door-moved` does, but neither bit
        // 8 nor bit 16 is set, `Flying` is left where it was and the `tpflags` 1962-1964
        // builds carries `ViaLocation` alone. The look is `<0, 3, 4>` so that the leg
        // at 1966-1973 has something to do: Z is zeroed, the vector is normalised to
        // `<0, 1, 0>`, and 1970's `> 0.001` test on Y passes, so the packet carries
        // the normalised look and not the caller's.
        new()
        {
            Kind = "door",
            Name = "door-no-fly-bit",
            At = new(50f, 128f, 40f),
            Flags = 2,
            LookAt = new(0f, 3f, 4f),
            Bands = [West(Banned((Agent, 0))), Middle(Clean()), East(Clean())],
        },
        // Outside the region: the boundary clamp at 1914-1938 narrows 300 to 255.9 on
        // both axes, the rule's own narrowing at 4598 and 4602 does not bind on 255.9,
        // every band admits, and the avatar ends up at the narrowed position.
        new() { Kind = "door", Name = "door-outside-region", At = new(300f, 300f, 40f) },
    ];

    // ── The run ───────────────────────────────────────────────────────────────

    private static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine(
                "usage: LandRestrictionOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        try
        {
            // SceneHelpers loads the simulator service assemblies relative to the
            // working directory, as the local-teleport oracle's note explains; the
            // fixture path above is already absolute.
            Directory.SetCurrentDirectory(AppContext.BaseDirectory);
            string text = Capture(args[3]);
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "land-restriction.txt"), text, args[0]);
            Console.Out.Write(text);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    /// <summary>The scene and the land module the case's bands go through.</summary>
    private sealed record World(TestScene Scene, LandManagementModule Land);

    private static string Capture(string revision)
    {
        StringBuilder body = new();
        body.Append("# The land rule on a teleport inside the region: `Scene.TestLandRestrictions`\n");
        body.Append("# (Scene.cs 4593-4647) and the `ScenePresence.LocalTeleport` (ScenePresence.cs\n");
        body.Append("# 1909-2000) that calls it, at Pin10, over parcels seeded through the pin's own\n");
        body.Append("# `LandManagementModule`. One case per row, twenty-six rows.\n");
        body.Append("# Regenerate with `cargo xtask land-restriction generate`; verify with\n");
        body.Append("# `cargo xtask land-restriction verify`.\n");
        body.Append("# pin ").Append(revision).Append('\n');
        body.Append("# columns: kind name god in_x in_y allowed reason flags look_x look_y look_z start_x start_y start_z end_x end_y end_z\n");
        body.Append("# Every row carries seventeen fields, both kinds, in that order.\n");
        body.Append("# `kind` is `rule` or `door`. A `rule` row calls\n");
        body.Append("# `Scene.TestLandRestrictions(agentID, out reason, ref posX, ref posY)` directly and\n");
        body.Append("# records the rule's own answer: `allowed` is its return, `end_x`/`end_y` are the two\n");
        body.Append("# `ref` parameters after it - the narrowed position, which goes back to the caller\n");
        body.Append("# even when `allowed` is 0 because 4595-4603 runs before the judgement and 4611 and\n");
        body.Append("# 4637 return without touching them again - and `reason` is the hex of the UTF-8\n");
        body.Append("# bytes of its `out`, `-` where the reason is empty (4605 and 4645 both leave it\n");
        body.Append("# empty, so the `allowed` column is what tells the two apart). `flags`, `look_x`,\n");
        body.Append("# `look_y`, `look_z`, `start_x`, `start_y`, `start_z` and `end_z` are `-` on every\n");
        body.Append("# rule row: the rule reads and writes none of the eight, and its own signature has no\n");
        body.Append("# height in it at all.\n");
        body.Append("# A `door` row seats a presence with a real `TestClient`, puts it on\n");
        body.Append("# `start_x`/`start_y`/`start_z` and calls\n");
        body.Append("# `LocalTeleport(in_x, in_y, 40, zero, look, flags)`. `flags` is\n");
        body.Append("# the `tpflags` the pin's own `SendLocalTeleport` (1988) received, in decimal, or `-`\n");
        body.Append("# where no packet went out: 1941's return leaves the avatar unmoved and sends nothing,\n");
        body.Append("# so a `-` beside an unmoved avatar is a refusal and a number beside one is a god or\n");
        body.Append("# an allowed parcel. `look_x`/`look_y`/`look_z` are the look vector 1988 sent, which\n");
        body.Append("# 1966-1973 may have replaced before sending it, or three dashes where no packet went\n");
        body.Append("# out. `allowed` and `reason` are `-` on every door row, because\n");
        body.Append("# `LocalTeleport` takes the reason in a discarded `out` (1940) and records nothing of\n");
        body.Append("# the rule's answer; the rule row beside each door row carries the same configuration's\n");
        body.Append("# answer. `start_x`/`start_y`/`start_z` and `end_x`/`end_y`/`end_z` are the avatar's\n");
        body.Append("# position before and after the call, all three components each, read off\n");
        body.Append("# `OffsetPosition` (`m_pos`, 856-858). The height is recorded because the two legs part\n");
        body.Append("# company on it: 1941 returns before any write, so the one refused row keeps its seat's\n");
        body.Append("# 2, and an admitted row carries the height 1949-1953 left in it, which on these four is\n");
        body.Append("# the request's own 40. The limit that raises it is the flat ground at 20 m plus half\n");
        body.Append("# the avatar's height plus a tenth, and that is below 40 on all four, so 1953's `<` leaves\n");
        body.Append("# them alone: no row in this fixture witnesses the raise. The script-oracle's `crossing`\n");
        body.Append("# section asks 5 m over the same ground and its recording is the raised figure.\n");
        body.Append("# `door-refused` is the one row whose request is not over its seat, (60, 140, 40) from\n");
        body.Append("# (50, 128, 2), so those six figures also refuse a handler that wrote the requested\n");
        body.Append("# position and suppressed the packet.\n");
        body.Append("# The region is 256 m on both axes (`SceneHelpers.cs` 124 hands `Constants.RegionSize`\n");
        body.Append("# to `SetupScene`, which sets `RegionInfo.RegionSizeX/Y` at 149-150) and the ground is\n");
        body.Append("# flat at 20 m. Three bands cover it: west 0-100 m, middle 100-200 m, east 200-256 m,\n");
        body.Append("# each seeded through `LandManagementModule.AddLandObject` (739-746) with its bitmap\n");
        body.Append("# set through `SetLandBitmap` (1342-1346), which is what computes the centre point and\n");
        body.Append("# the two AABBs `GetNearestPoint` (179-318) reads. A band's seed is its\n");
        body.Append("# `LandData.Flags` and its access rows: `UseBanList` (0x400) with `AccessList.Ban` rows\n");
        body.Append("# bans the agents it names, `UseAccessList` (0x200) with no rows makes the band private\n");
        body.Append("# to everybody who is not its owner, a god or a group member, and an\n");
        body.Append("# `AccessList.Access` row admits the agent it names. An expiry of 0 is permanent and 1\n");
        body.Append("# is always past, so no row reads a clock. The estate is not tax-free and its owner is\n");
        body.Append("# nobody the cases name, except in the two rows that say so.\n");
        body.Append("# Every case builds its own scene, so a case is not affected by the one before it, and\n");
        body.Append("# its region is named `Land-<name>` because the access-list sentence carries the region\n");
        body.Append("# name (4634-4635).\n");

        for (int index = 0; index < Cases.Length; index++)
        {
            body.Append(RunCase(Cases[index], index));
            body.Append('\n');
        }
        return body.ToString();
    }

    private static string RunCase(Case c, int index)
    {
        World world = BuildScene(c, index);
        LandObject[] parcels = BuildBands(world, c);

        if (c.Kind == "rule")
        {
            // No presence, so nothing reads the rule between the bands going in and
            // the case's own rows being written on them.
            ApplySeeds(parcels, c);
            return RuleRow(world.Scene, c);
        }

        ScenePresence presence = Seat(world.Scene, c);
        ApplySeeds(parcels, c);
        return DoorRow(c, presence);
    }

    // ── The scene ─────────────────────────────────────────────────────────────

    private static World BuildScene(Case c, int index)
    {
        // One scene per case. The harness's grid service is one per `SceneHelpers`
        // and shared by every `SetupScene` call, so two regions at one coordinate
        // answer "Region overlaps another region" and two of one name answer
        // "Duplicate region name" (GridService.cs 245 and 319, reached through the
        // throw at Scene.cs 2424-2425). The case's slot in the array is its coordinate,
        // 300 m apart in X and a row per twenty, clear of the origin
        // `RegisterRegionWithGrid` reserves for HG links - the formula
        // `tools/access-list-oracle` takes for the same reason (2179-2189).
        TestScene scene = new SceneHelpers().SetupScene(
            "Land-" + c.Name,
            UUID.Random(),
            (uint)(1000 + 300 * (index % 20)),
            (uint)(1000 + 300 * (index / 20)));

        // The estate before any band, because `LandObject` captures
        // `m_regionInfo.EstateSettings` at its own construction (331, 353) and the
        // judgements read the captured reference. `SetupScene` put a random owner on
        // it at 158; 157 replaces it so that the estate-manager case names a UUID the
        // fixture carries.
        scene.RegionInfo.EstateSettings.EstateOwner = EstateOwner;
        if (c.EstateManager)
        {
            scene.RegionInfo.EstateSettings.AddEstateManager(c.Who);
        }
        scene.RegionInfo.EstateSettings.TaxFree = c.TaxFree;

        // The flat ground, over the PinHead island `LoadWorldMap` (2320-2382)
        // generated for the region. `Scene.Heightmap` is a public field on `SceneBase`
        // (150), so this is an assignment and not a subclass hook.
        scene.Heightmap = FlatTerrain();

        // The god leg, and the only handler on the fold. `IsGod` (Scene.Permissions.cs
        // 883-895) returns true when no handler is registered, so registering nothing
        // is the god case and `_ => false` is the other; a scene has one handler
        // either way, so the fold cannot be contradicted by a case that ran before it.
        if (!c.God)
        {
            scene.Permissions.OnIsAdministrator += _ => false;
        }

        var module = new LandManagementModule();

        // `Initialise` reads the three `[LandManagement]` keys through the pin's own
        // ini read (135-149) and takes its defaults when the section is absent, which
        // an empty `IniConfigSource` gives - the same source `SetupScene`'s own
        // 4-argument form passes at 119.
        module.Initialise(new IniConfigSource());

        // `AddRegion` is what replaces the `TestLandChannel` the setup installed with
        // the module (160), and it also wires the event hooks (162-179) and registers
        // the module's commands (181) - the console `SetupScene` put in place at 144 is
        // what `RegisterCommands` adds them to. `RegionLoaded` (184-190) resolves the
        // four optional interfaces and leaves the prim-count module null, which is what
        // makes `AddLandObject` skip `PrimCounts` (750-751).
        module.AddRegion(scene);
        module.RegionLoaded(scene);
        return new World(scene, module);
    }

    /// <summary>
    /// The three bands, each **clean**: <c>LandData.Flags</c> 0 and no access rows.
    /// The case's own flags and rows go on afterwards through <see cref="ApplySeeds"/>,
    /// which for a door row is after the presence has landed - see <see
    /// cref="RunCase"/>.
    /// </summary>
    private static LandObject[] BuildBands(World world, Case c)
    {
        var parcels = new LandObject[c.Bands.Length];
        for (int i = 0; i < c.Bands.Length; i++)
        {
            Band band = c.Bands[i];
            var land = new LandData
            {
                GlobalID = BandGlobals[i],
                LocalID = 0,
                Name = "Your Parcel",
                Description = "",
                OwnerID = band.Owner,
                GroupID = UUID.Zero,
                IsGroupOwned = false,
                Flags = 0u,
            };

            // `SetLandBitmap` and not the property, for the reason the header gives:
            // the setter (71-75) only stores the array and `ForceUpdateLandInfo`
            // (1188) is what computes the centre point and the AABBs the march reads.
            var parcel = new LandObject(land, world.Scene);
            parcel.SetLandBitmap(parcel.GetSquareLandBitmap(band.From, 0, band.To, RegionSize));

            // A null answer is the overlap test at 769-793, and the bands cannot
            // overlap: the spans are disjoint and together cover the region.
            if (world.Land.AddLandObject(parcel) is null)
            {
                throw new InvalidOperationException($"AddLandObject refused the band {band.From}-{band.To}");
            }
            parcels[i] = parcel;
        }
        return parcels;
    }

    /// <summary>
    /// The case's own flags and access rows, written onto the bands the presence has
    /// already landed on. This is the pin's own story anyway: the avatar is in the
    /// region and the ban or the access list is written under them.
    /// </summary>
    private static void ApplySeeds(LandObject[] parcels, Case c)
    {
        for (int i = 0; i < parcels.Length; i++)
        {
            LandObject parcel = parcels[i];
            parcel.LandData.Flags = c.Bands[i].Seed.Flags;
            foreach (Row row in c.Bands[i].Seed.Rows)
            {
                parcel.LandData.ParcelAccessList.Add(new LandAccessEntry
                {
                    AgentID = row.Agent,
                    Expires = row.Expires,
                    Flags = (AccessList)row.Entry,
                });
            }
        }
    }

    private static ScenePresence Seat(TestScene scene, Case c)
    {
        var circuit = SceneHelpers.GenerateAgentData(c.Who);
        var client = new DoorClient(circuit, scene);
        ScenePresence presence = SceneHelpers.AddScenePresence(scene, client, circuit);
        if (presence is null)
        {
            throw new InvalidOperationException($"case {c.Name}: the presence was not added");
        }

        // The physics actor is kept, and the header's door bullet carries why:
        // `Flying` (328-336) reads and writes through `PhysicsActor`, so an actor-free
        // presence would answer 16 for the `tpflags` 1962-1964 builds on every row and
        // the `IsFlying` bit would be unwitnessed. `EndCarry` (5651-5660) releases
        // nothing on this rig, which is the leg `docs/found/Q511c.md` records as having
        // no counterpart in Ferroan.
        presence.AbsolutePosition = SeatPosition;
        return presence;
    }

    private static ITerrainChannel FlatTerrain()
    {
        var channel = new TerrainChannel(RegionSize, RegionSize);
        for (int x = 0; x < channel.Width; x++)
        {
            for (int y = 0; y < channel.Height; y++)
            {
                channel[x, y] = TerrainHeight;
            }
        }
        return channel;
    }

    // ── The rows ──────────────────────────────────────────────────────────────

    /// <summary>
    /// One rule row. The tokens are joined rather than appended, because the two row
    /// kinds share one column order and one field count and a separator left out of a
    /// concatenation glues the last dash to the first figure - which is how a `-0`
    /// comes to stand for a narrowed X of `0` and a `-100.5` for a move to `100.5`.
    /// </summary>
    private static string RuleRow(TestScene scene, Case c)
    {
        float x = c.At.X;
        float y = c.At.Y;
        bool allowed = scene.TestLandRestrictions(c.Who, out string reason, ref x, ref y);

        // Eight dashes for the eight columns a rule row does not carry: the packet
        // flags, the three look components, the seat's three components and the height
        // after the call. The door rows beside these carry them, and the rule reads and
        // writes none of the eight. `TestLandRestrictions` has no height parameter at
        // all (`Scene.cs` 4593, `out string reason, ref float posX, ref float posY`),
        // so `end_z` is a dash beside the two `ref` parameters the rule does answer.
        return string.Join(' ', new[]
        {
            "rule", c.Name, c.God ? "1" : "0", Num(c.At.X), Num(c.At.Y),
            allowed ? "1" : "0", reason.Length == 0 ? "-" : Hex(reason),
            "-", "-", "-", "-", "-", "-", "-",
            Num(x), Num(y), "-",
        });
    }

    /// <summary>
    /// One door row. `allowed` and `reason` are dashes on every row of this kind,
    /// because `LocalTeleport` takes the reason into a discarded `out` at 1940 and
    /// records nothing of the rule's answer; the rule row beside it carries the same
    /// configuration's. `flags` is the `tpflags` 1962-1964 built and 1988 sent, or a
    /// dash where 1941's return sent nothing, and the three look components are the
    /// vector 1966-1973 may have replaced. The seat and the position after the call
    /// are recorded with all three components each. The height is the one figure the
    /// two legs part company on: 1941 returns before any write, so a refused row keeps
    /// its seat's, and an admitted row carries what 1949-1953 left in it.
    /// </summary>
    private static string DoorRow(Case c, ScenePresence presence)
    {
        Vector3 before = presence.OffsetPosition;
        presence.LocalTeleport(c.At, Vector3.Zero, c.LookAt, (int)c.Flags);
        Vector3 after = presence.OffsetPosition;

        List<string> tokens =
        [
            "door", c.Name, c.God ? "1" : "0", Num(c.At.X), Num(c.At.Y), "-", "-",
        ];

        List<(Vector3 Position, Vector3 LookAt, uint Flags)> sent =
            ((DoorClient)presence.ControllingClient).Sent;
        if (sent.Count == 0)
        {
            // No packet, so no flags and no look: 1941's return leaves the avatar
            // unmoved and sends nothing at all.
            tokens.AddRange(["-", "-", "-", "-"]);
        }
        else
        {
            (Vector3 Position, Vector3 LookAt, uint Flags) first = sent[0];
            tokens.Add(first.Flags.ToString(CultureInfo.InvariantCulture));
            tokens.Add(Num(first.LookAt.X));
            tokens.Add(Num(first.LookAt.Y));
            tokens.Add(Num(first.LookAt.Z));
        }

        tokens.Add(Num(before.X));
        tokens.Add(Num(before.Y));
        tokens.Add(Num(before.Z));
        tokens.Add(Num(after.X));
        tokens.Add(Num(after.Y));
        tokens.Add(Num(after.Z));
        return string.Join(' ', tokens);
    }

    /// <summary>
    /// A <c>TestClient</c> that records the local-teleport packet. The pin's own
    /// (Tests/OpenSim.Tests.Common/Mock/TestClient.cs 746-748) is a virtual empty
    /// body, so the <c>SendLocalTeleport</c> 1988 sends has to be caught by an
    /// override; the three arguments it carries are the position, the look and the
    /// <c>tpflags</c>, and the flags are the witness this row records.
    /// </summary>
    private sealed class DoorClient(AgentCircuitData circuit, Scene scene)
        : TestClient(circuit, scene)
    {
        public List<(Vector3 Position, Vector3 LookAt, uint Flags)> Sent { get; } = new();

        public override void SendLocalTeleport(Vector3 position, Vector3 lookAt, uint flags)
        {
            lock (Sent)
            {
                Sent.Add((position, lookAt, flags));
            }
        }
    }

    // ── Formatting ────────────────────────────────────────────────────────────

    /// <summary>The pin's own round-trippable float spelling, so a figure recorded
    /// here parses back to the same bits.</summary>
    private static string Num(float value)
        => value.ToString("R", CultureInfo.InvariantCulture);

    private static string Hex(string text)
        => Convert.ToHexString(Encoding.UTF8.GetBytes(text)).ToLowerInvariant();

    private static void Publish(string path, string text, string action)
    {
        if (action == "generate")
        {
            File.WriteAllText(path, text);
            return;
        }
        if (!File.Exists(path))
        {
            throw new InvalidOperationException("missing " + path);
        }
        string found = File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal);
        if (!string.Equals(found, text, StringComparison.Ordinal))
        {
            throw new InvalidOperationException(path + " does not match this pin");
        }
    }
}