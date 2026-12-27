// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// local-teleports.txt: Q511c's (P4.G14.1c) thirteen `osLocalTeleportAgent` runs
// on the pin's engine, one section per case, each on its own harness and its
// own script.
//
// The binding is `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13122-13130 at
// Pin10 `7dbaf74dd6`: `public void osLocalTeleportAgent(string agent, Vector3
// position, Vector3 velocity, Vector3 lookat, int flags)`, four guards and then
// `World.RequestLocalTeleport(presence, position, velocity, lookat, flags)` at
// 13129, which is `Scene.cs` 5365-5369 and forwards to `ScenePresence.
// LocalTeleport` (`ScenePresence.cs` 1909-2000). The Phlox half of the
// declaration is `InWorldz.Phlox/Types/Defaults.cs` 5753-5759 — a key, three
// vectors and an integer, table index 809 — the marshalling is
// `InWorldz.Phlox/Glue/SyscallShim.cs` 8309-8317, which pops five operands in
// reverse so the last declared argument comes off the stack first, and the
// interface method is `InWorldz.Phlox/Glue/ISystemAPI.cs` 614. So the subject
// of this recording is the crossing: whether all five arguments reach
// `LocalTeleport` in the order the declaration names, and what each of the
// four guards at 13125-13128 does to the calls that do not.
//
// **No land module is registered here, and that is deliberate.** The harness's
// land channel is `TestLandChannel`, whose every `GetLandObject` overload answers
// a fresh "NO LAND" parcel owned by nobody and not group-owned
// (`Tests/OpenSim.Tests.Common/Mock/TestLandChannel.cs` 78-83 and 110-112, the
// constructor `LandObject.cs` 339-376 giving it `LandData.OwnerID = UUID.Zero`
// (366), a default `LandData` whose `Flags` is therefore 0 (361-362) and
// `IsGroupOwned = false` (370)), so `IsBannedFromLand` and `IsRestrictedFromLand`
// are both false on it — the ban list is off in `IsBannedFromLand_inner` because
// `Flags & UseBanList` is 0 (`LandObject.cs` 890-902), and the estate's two deny
// flags read false through `EstateSettings.cs` 155-159, 235-240 and 307-308,
// which leave `IsRestrictedFromLand_inner`'s `adults` and `anonymous` both false
// (`LandObject.cs` 921-947) — and `TestLandRestrictions` (`Scene.cs` 4593-4647)
// therefore admits every agent and never moves one. The parcel is built per call
// (353 reads the estate settings' reference), so the estate leg below is the one
// at call time and not the one the harness started with. The rule is recorded by
// its own oracle instead:
// `tools/land-restriction-oracle` builds twenty-six cases over a real
// `LandManagementModule`, the clamp on both edges, the god, the ban with a free
// neighbour and without one, the expired ban row and the access list, and
// `cargo xtask land-restriction generate|verify` re-runs all of them against
// Ferroan. What this set adds is the door: the four legs of the binding and the
// move and the packet the pin leaves on a presence the rule admits.
//
// Every section reads nine things:
//
// - `region` and `part`, the scene's geometry and the host the script runs in.
//   `OsslAgentTeleportAllowed` (`LSLSystemAPI.cs` 4500-4503) reads
//   `m_host.OwnerID`, `OsslItem.PermsGranter` and `OsslLandOwnerAllows`
//   (12606-12617), which reads the land's owner (12611), the estate
//   (12612-12613) and the host's group tag (12614-12616), and answers **true**
//   when there is no land at all (12610). The rig names the part's owner and
//   group, because the harness builds the part with `UUID.Random()` as its owner
//   (`SchedulerHarness.cs` 118) and leaves its group at the field's default; both
//   are recorded so the leg that admitted a section is readable.
// - `call`, the five arguments the script passes, in the declaration's order,
//   as the key's text and then the three vectors and the integer.
// - `terrain`, the flat ground the rig fills the heightmap with, which is what
//   `LocalTeleport`'s Z raise at 1949-1953 reads through
//   `Scene.GetGroundHeight` (`Scene.cs` 6128-6131).
// - `camera` and the presence's own `Lookat` (`ScenePresence.cs` 644 and
//   648-656, the normalised X and Y of `CameraAtAxis`): 1966 takes that axis as
//   the look before either leg runs, so the packet's look is only readable
//   against it, and it is read **before** the call because `StandUp` at
//   1943-1944 runs before 1966 and could move it. The rig sets `CameraAtAxis` to
//   `<1, 0, 0>` after seating, which is why every section's own look is
//   `<0, 1, 0>` or `<1, 0, 0>` rather than whatever the circuit data carried.
// - `seat`, the same five facts read **before** the call: the position the
//   presence's getter answers, and `Flying`, `IsSitting`, `IsDeleted` and
//   `IsInTransit` as the login and the rig left them. 1957-1960 only ever
//   *writes* `Flying`, and it writes it under bit 8 or bit 16, so a section
//   carrying neither leaves it where the seat had it and its `tpflags` follows the
//   seat rather than the call. Read beside the `avatar` line below, the pair is
//   what tells a section that cleared the flag from one that never had it.
// - `land` and `estate`, what the two judgements and the estate leg answered:
//   the parcel's name, owner and group ownership, `IsBannedFromLand`,
//   `IsRestrictedFromLand` and `IsEitherBannedOrRestricted` for the section's
//   target, and the estate owner. `TestLandRestrictions` tests the first two
//   (`Scene.cs` 4613-4614) while `GetNearestAllowedParcel` tests the third
//   (`Scene.cs` 6210-6214, which forwards to 6216-6248, through
//   `LandObject.cs` 786-802), and the two are not the same test: the third also
//   exempts a tax-free region, an administrator and the parcel's own owner. The
//   estate owner is the leg that admits here, because `IsEstateManagerOrOwner`
//   (`EstateSettings.cs` 376-379) is the exemption and the harness otherwise
//   gives the estate a random owner (`SceneHelpers.cs` 157-158).
// - `avatar`, the same five facts read **after** the run settled: the position,
//   `Flying` (`ScenePresence.cs` 328-336, which reads and writes through
//   `PhysicsActor` and so is real on a seat that holds one), `IsSitting` (1020),
//   `IsDeleted` (`EntityBase.cs` 90) and `IsInTransit` (1120).
// - `packet`, one line per `IClientAPI.SendLocalTeleport` the seat's client
//   received, in the order it received them: the position, the look and the
//   `tpflags` 1962-1964 built, which is `TeleportFlags.ViaLocation` (`Constants.cs`
//   122, `1 << 4`) with `IsFlying` (140, `1 << 13`) added when `Flying` reads true
//   at 1963. `TestClient.SendLocalTeleport`
//   (`Tests/OpenSim.Tests.Common/Mock/TestClient.cs` 746-748) is a virtual
//   empty body and records nothing, so the seat is a subclass that does.
// - `said`, `run-state` and `status`: the marker a finished run says, the state
//   the script settled on, and the kill text where the engine stopped it.
//
// **There is no `wake` line and no frozen clock, and that is a fact about this
// binding rather than an omission.** Q511's six bodies sleep 500 ms or 5000 ms
// on a refused gate and hand a far leg to `Util.FireAndForget`
// (`Teleports.cs`'s own header), so that recording freezes `InWorldz.Phlox.
// Util.Clock` to read the sleep exactly. None of `osLocalTeleportAgent`'s five
// exits sleeps: 13125, 13127 and 13128 each `return`, and 13129's call runs
// `LocalTeleport` inline on the calling thread, which writes the position, sends
// the packet and returns. A body that ran nothing and a body that was refused
// both say their marker at once, so the state and the marker are the whole
// witness and there is no sleep for a clock to witness.
//
// The thirteen sections are the crossing and the four guards. `crossing` and
// `gate-severe` are the same call under the shipped ceiling and under Severe,
// which is the witness that the body carries no `OsslCheck` — its own comment at
// 13122 says it is ungated upstream, and unlike the six Q511 bodies nothing here
// reads `OSFunctionThreatLevel`. `look-request`, `look-velocity` and
// `look-seated-velocity` are the two look legs at 1968-1985: the first carries
// bit 2 and a look whose Z is dropped and whose X and Y are normalised, the
// second carries bit 4 with bit 1 and so takes the *caller's* velocity, and the
// third carries bit 4 without bit 1 and so takes the presence's own `m_velocity`
// (`EntityBase.cs` 112, zero on a fresh seat), which is why its packet's look is
// the camera axis and not a direction. `no-fly-bit` carries bit 16 alone, the
// leg at 1959 that clears `Flying`, and `no-packet` carries 0, which leaves
// `(flags & 0x1e)` at 1955 shut so the avatar moves at 1991 and no packet goes
// out. `outside-high` and `outside-low` are the narrowing at 1914-1938: the
// first asks for X 300 with a velocity whose X points out and is therefore
// zeroed, the second for X -20 with a velocity whose X points in and is kept,
// and both carry bits 4 and 1 so the narrowed velocity reaches the packet's look
// where it can be read. The last four are the guards: an avatar the region does
// not hold, a key that is not a key, a seated avatar marked in transit by the
// rig, and a target the estate does not admit.
//
// Two things about the guards are worth recording, because both differ from the
// neighbouring body they resemble. The presence test at 13127 is
// `presence == null || presence.IsDeleted || presence.IsInTransit` and does **not**
// test `IsChildAgent`, which `OsslTeleportTarget` does at 4511 for
// `osTeleportAgent`: a child agent is moved by this call and refused by that one.
// And the permission leg at 13128 passes `presence.AbsolutePosition` — where the
// avatar already stands — and not the `position` the call asked for, so the land
// rule `OsslAgentTeleportAllowed` reaches reads the seat and never the target.
// Both are the pin's, both are reproduced, and `docs/found/Q511c.md` records the
// second beside Ferroan's own arm.
//
// `local-teleports-*.lsl` are the thirteen scripts, one per section, each behind
// its own asset and item id because the loader's bytecode cache is a file keyed
// on the asset id under a folder every harness of this assembly shares
// (`README.md`'s set rule); `local-teleports.sha256` covers the recording alone.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    /// <summary>Q511c's recording set: the `osLocalTeleportAgent` binding.</summary>
    private sealed class LocalTeleportsSet : RecordingSet
    {
        public override string Name => "local-teleports";

        public override string Record(string revision, bool yengine) => LtRun(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            LtSections.Select(c => ($"local-teleports-{c.Slug}.lsl", LtScript(c))).ToArray();
    }

    // ── The row's fixed ids, geometry and rig facts ─────────────────────────

    /// <summary>
    /// The part's owner, the avatar moved and the stranger, as
    /// `Uuid::from_u128` spells the same numbers the two Rust readers of this
    /// row use — `crates/ferroan-scene/src/frame/tests/land_restriction_replay.rs`
    /// and `tools/land-restriction-oracle/Program.cs` 169-174 — so one avatar
    /// has one name across the three oracles of the row. The stranger is never
    /// seated: it is the estate owner that refuses, and the target the region
    /// does not hold.
    /// </summary>
    private static readonly UUID LtHost = new("00000000-0000-4000-8000-00000511c003");
    private static readonly UUID LtAgent = new("00000000-0000-4000-8000-00000511c001");
    private static readonly UUID LtStranger = new("00000000-0000-4000-8000-00000511c002");

    /// <summary>
    /// The part's group, which `OsslLandOwnerAllows`'s last conjunct reads off the
    /// host at 12616. The harness leaves it at the field's default, so it is named
    /// here and recorded rather than left to whatever the default happens to be.
    /// </summary>
    private static readonly UUID LtGroup = new("00000000-0000-4000-8000-00000511c004");

    /// <summary>
    /// The asset and item id blocks, one pair per section: the loader's bytecode
    /// cache is a file keyed on the asset id, so a section that rez'd on an
    /// earlier section's key would start the earlier section's compiled script.
    /// Neither block collides with the two other sets that name their own
    /// (`Teleports.cs`'s `0x511_0010`/`0x511_0100` and `TeleportThrottle.cs`'s
    /// `0x482d_0100`/`0x482d_0200`).
    /// </summary>
    private const ulong LtAssetBase = 0x511c_1000;
    private const ulong LtItemBase = 0x511c_2000;

    /// <summary>
    /// The region size the rig leaves at the harness's own
    /// `Constants.RegionSize` (`SceneHelpers.cs` 122-125), and the position the
    /// avatar is seated at. Both are recorded rather than assumed, because the
    /// narrowing at 1914-1938 subtracts from the size and the Z raise at
    /// 1949-1953 adds to the ground.
    /// </summary>
    private const uint LtRegionSize = 256;
    private static readonly Vector3 LtSeatAt = new(128f, 128f, 25f);

    /// <summary>
    /// The flat ground the rig fills the heightmap with, and the camera axis it
    /// sets. The ground is what 1950 reads; the axis is what 1966 takes as the
    /// look before either leg runs, and it is set after seating because
    /// `ScenePresence` fills `CameraAtAxis` from the circuit data at 3052-3053.
    /// </summary>
    private const float LtGround = 20.0f;
    private static readonly Vector3 LtCameraAt = new(1f, 0f, 0f);

    /// <summary>The two stances: no `[OSSL]` key at all, and Severe.</summary>
    private static readonly string[] LtShipped = Array.Empty<string>();
    private static readonly string[] LtSevere = new[] { "OSFunctionThreatLevel = Severe" };

    /// <summary>
    /// A key that is not a key: `UUID.TryParse` at 13125 refuses it and the body
    /// returns before the scene is looked at.
    /// </summary>
    private const string LtBadKey = "not-a-key";

    /// <summary>The marker a finished run says.</summary>
    private const string LtMarker = "done";

    /// <summary>How long one section waits for the state its body leaves.</summary>
    private static readonly TimeSpan LtCap = TimeSpan.FromSeconds(60);

    /// <summary>One section: its file stem, its stance, the estate owner, the
    /// key the script passes, the three vectors, the integer and whether the rig
    /// marks the seated avatar in transit before the call.</summary>
    private sealed record LtSection(
        string Slug, string[] Stance, UUID Estate, string Key,
        Vector3 Pos, Vector3 Vel, Vector3 Look, int Flags, bool InTransit);

    /// <summary>One vector as the LSL literal its script carries.</summary>
    private static string LtLsl(Vector3 v)
        => "<" + LtNum(v.X) + ", " + LtNum(v.Y) + ", " + LtNum(v.Z) + ">";

    /// <summary>
    /// One component, invariant so the fixture's text does not move with the
    /// build machine's culture. `0.0##` keeps the trailing zero a vector
    /// literal reads as written.
    /// </summary>
    private static string LtNum(float f) => f.ToString("0.0##", CultureInfo.InvariantCulture);

    /// <summary>One boolean as the fixture's word.</summary>
    private static string LtBool(bool b) => b ? "true" : "false";

    /// <summary>
    /// The thirteen sections, in the order the recording runs them: the crossing
    /// twice, once under each stance; the three look legs; the no-fly bit and the
    /// shut gate; the two narrowings; then the four guards.
    /// </summary>
    private static readonly LtSection[] LtSections =
    {
        // The whole call crosses: a key, three vectors and an integer, in the
        // declaration's order. The position's Z is 5, below the ground limit the
        // rig's flat terrain puts at `LtGround` plus half the avatar's height
        // plus a tenth, so 1952-1953 raises it and the recorded position is the
        // raised one. Bit 8 sets `Flying`, so the packet carries `ViaLocation`
        // and `IsFlying` together; neither bit 2 nor bit 4 is set, so the look
        // in the packet is the camera axis 1966 took and not the `<0, 1, 0>` the
        // script asked for. Bit 1 is not set, so 1993-1997 leaves the momentum
        // alone and the `<1, -2, 3>` is only witnessed as an argument that
        // arrived.
        new("crossing", LtShipped, LtHost, LtAgent.ToString(),
            new(40f, 60f, 5f), new(1f, -2f, 3f), new(0f, 1f, 0f), 8, false),

        // The identical call under Severe. The body carries no `OsslCheck`
        // (13122's own comment), so nothing reads the ceiling and every figure
        // this section records is the one `crossing` records. A port that put a
        // gate on the arm would kill this script and say nothing here.
        new("gate-severe", LtSevere, LtHost, LtAgent.ToString(),
            new(40f, 60f, 5f), new(1f, -2f, 3f), new(0f, 1f, 0f), 8, false),

        // Bit 2, the look leg at 1968-1974: the caller's `<0, 3, 4>` has its Z
        // dropped, is normalised to `<0, 1, 0>` and passes the 0.001 test, so the
        // packet carries north and not the camera's east. Bits 8 and 16 are both
        // off, so 1957-1960 never writes `Flying` and the packet's `IsFlying` bit
        // follows the seat: the `seat` line says what the login left and the
        // `avatar` line what the run left, and a section that changed neither is
        // the one that witnesses the leg leaving it alone.
        new("look-request", LtShipped, LtHost, LtAgent.ToString(),
            new(70f, 80f, 30f), new(0f, 0f, 0f), new(0f, 3f, 4f), 2, false),

        // Bit 4 with bit 1, the leg at 1975-1985: `newlookat` takes the caller's
        // velocity `<0, -2, 0>` rather than the look it was given, is zeroed in Z
        // and normalised, so the packet carries south. This is the half of the
        // pair that witnesses `newvel` reaching the leg.
        new("look-velocity", LtShipped, LtHost, LtAgent.ToString(),
            new(90f, 100f, 30f), new(0f, -2f, 0f), new(1f, 0f, 0f), 5, false),

        // Bit 4 without bit 1: the leg takes `m_velocity`, the presence's own,
        // which on a fresh seat is zero (`EntityBase.cs` 112), so 1982 normalises
        // nothing and the 0.001 test at 1983 fails and the packet carries the
        // camera axis. Read beside `look-velocity` — the same velocity argument,
        // the same call, one bit apart, and two different looks — the pair is
        // what tells a port that took `newvel` on both arms from the pin's
        // `if` at 1977. Bit 1 is off here too, so the momentum leg stays shut and
        // the `<0, -2, 0>` never reaches the presence.
        new("look-seated-velocity", LtShipped, LtHost, LtAgent.ToString(),
            new(90f, 100f, 30f), new(0f, -2f, 0f), new(1f, 0f, 0f), 4, false),

        // Bit 16 alone, the leg at 1959 that clears `Flying`, and 1955's gate
        // `(flags & 0x1e)` is open because 16 is one of 30's bits, so the packet
        // still goes out — carrying `ViaLocation` only, because 1960 has made
        // `Flying` false by the time 1963 reads it. The `seat` line is what makes
        // this decisive rather than merely consistent: if the login left the avatar
        // flying, the pair witnesses 1960 clearing it; if it did not, the pair
        // witnesses the leg leaving it alone and `crossing` above is the only
        // section that sets the flag.
        new("no-fly-bit", LtShipped, LtHost, LtAgent.ToString(),
            new(110f, 120f, 30f), new(0f, 0f, 0f), new(1f, 0f, 0f), 16, false),

        // Flags 0: `(0 & 0x1e)` is 0, so 1955's gate is shut and the else at
        // 1990-1991 runs — the position is written and **no packet is sent**. The
        // avatar moves and the recording carries no `packet` line, which is the
        // whole witness. Bit 1 is off, so the momentum leg stays shut too.
        new("no-packet", LtShipped, LtHost, LtAgent.ToString(),
            new(130f, 140f, 30f), new(1f, -2f, 3f), new(1f, 0f, 0f), 0, false),

        // X 300 is past `RegionSizeX`, so 1921-1925 narrows it to 255.9 and
        // zeroes the velocity's X, which points out; Y 60 is inside and its
        // velocity component is kept. Bits 4 and 1 are on, so the narrowed
        // `<0, -2, 0>` is what the look leg normalises and the packet's look is
        // south: the narrowing of the velocity is therefore readable, where on a
        // call without those bits it would not be. Z 300 is above the ground
        // limit and is not raised.
        new("outside-high", LtShipped, LtHost, LtAgent.ToString(),
            new(300f, 60f, 30f), new(5f, -2f, 0f), new(1f, 0f, 0f), 5, false),

        // X -20 is at or below zero, so 1914-1919 narrows it to 0.1 and leaves
        // the velocity's X alone, because 1917 tests `< 0` and 5 is not. The
        // packet's look is the normalised `<5, 2, 0>` — a direction the call never
        // asked for as a look — which is the other half of the narrowing's rule:
        // a component pointing back into the region survives the edge.
        new("outside-low", LtShipped, LtHost, LtAgent.ToString(),
            new(-20f, 60f, 30f), new(5f, 2f, 0f), new(1f, 0f, 0f), 5, false),

        // Guard 2's first half, 13127: `World.GetScenePresence` answers null for
        // a key the region holds no presence for, and the body returns. The
        // seated avatar does not move, which is the witness that the call went
        // nowhere rather than somewhere else.
        new("unseated", LtShipped, LtHost, LtStranger.ToString(),
            new(40f, 60f, 5f), new(1f, -2f, 3f), new(0f, 1f, 0f), 8, false),

        // Guard 1, 13125: `UUID.TryParse` refuses `not-a-key` and the body
        // returns before the scene is consulted at all.
        new("bad-key", LtShipped, LtHost, LtBadKey,
            new(40f, 60f, 5f), new(1f, -2f, 3f), new(0f, 1f, 0f), 8, false),

        // Guard 2's second half, 13127: the presence is there, seated and not
        // deleted, and the rig has marked it in transit — `IsInTransit` has a
        // public setter (`ScenePresence.cs` 1120-1133), which is the only way to
        // reach this leg without starting a crossing. The setter is not a plain
        // assignment: 1124-1130 also raises or clears `AGENT_CONTROL_FLY` on the
        // agent's control flags from `Flying`, so the rig's write touches more
        // than the flag the guard reads, and the `seat` line is what says what the
        // login left. Ferroan cannot mirror the leg exactly, because its circuit
        // owns the flag and the seat rather than the frame; `docs/found/Q511c.md`
        // records the divergence.
        new("in-transit", LtShipped, LtHost, LtAgent.ToString(),
            new(40f, 60f, 5f), new(1f, -2f, 3f), new(0f, 1f, 0f), 8, true),

        // Guard 3, 13128. `OsslAgentTeleportAllowed(agentId, presence.
        // AbsolutePosition)` (4500-4503) has three conjuncts and this section is
        // built so that all three are false: the part's owner is not the target,
        // the item grants nothing to the target, and `OsslLandOwnerAllows`
        // (12606-12617) finds a parcel owned by `UUID.Zero` rather than by the
        // part (12611), an estate owned by a stranger (12612-12613, through
        // `IsEstateManagerOrOwner` at `EstateSettings.cs` 376-379) and land that
        // is not group-owned, which answers false at 12614 before the group
        // conjunct at 12616 is reached. Note the position the leg is handed: the
        // **seat's**, not the `position` the call asked for, so the land rule here
        // reads where the avatar stands and never where it was sent. Unlike the
        // six Q511 bodies this one does not sleep 500 ms on the refusal, so
        // `run-state` and `said` are the only trace it leaves, and an `avatar`
        // line that did not move is the whole witness.
        new("permission-refused", LtShipped, LtStranger, LtAgent.ToString(),
            new(40f, 60f, 5f), new(1f, -2f, 3f), new(0f, 1f, 0f), 8, false),
    };

    /// <summary>One section's script: the call, then the marker a finished run says.</summary>
    private static string LtScript(LtSection section) => ""
        + "default {\n"
        + "    state_entry() {\n"
        + "        osLocalTeleportAgent(\"" + section.Key + "\", " + LtLsl(section.Pos) + ", "
        + LtLsl(section.Vel) + ", " + LtLsl(section.Look) + ", "
        + section.Flags.ToString(CultureInfo.InvariantCulture) + ");\n"
        + "        llSay(0, \"" + LtMarker + "\");\n"
        + "    }\n"
        + "}\n";

    // ── The run ─────────────────────────────────────────────────────────────

    /// <summary>
    /// The whole recording. No clock is frozen, because no leg of this body
    /// sleeps and no leg hands its work to a pool thread: 13125-13128 return and
    /// 13129 runs `LocalTeleport` inline. `Teleports.cs` freezes the clock for a
    /// wake read this recording has nothing to make.
    /// </summary>
    private static string LtRun(string revision, bool yengine)
    {
        LtSection[] sections = LtSections;
        var runs = new (string Engine, string Body)[sections.Length];
        for (int i = 0; i < sections.Length; i++)
            runs[i] = LtSectionRun(sections[i], i, yengine);

        string engine = runs[0].Engine;
        foreach ((string ran, string _) in runs)
            Require(ran == engine, "the local-teleport sections ran on different engines");
        Require(engine == "InWorldz.Phlox", "the local-teleports run engine is " + engine);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        for (int i = 0; i < sections.Length; i++)
        {
            Line(sb, "script local-teleports-" + sections[i].Slug + ".lsl "
                + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(LtScript(sections[i])))));
        }

        foreach ((string _, string body) in runs) sb.Append(body);
        return sb.ToString();
    }

    /// <summary>
    /// One section: a harness carrying the stance, the scene's size and the
    /// ground pinned, the host and the estate named, the avatar seated behind a
    /// client that records the packet, the camera axis set, the script rez'd
    /// under its own asset and item id, and the nine reads above taken after the
    /// run has settled.
    /// </summary>
    private static (string Engine, string Body) LtSectionRun(
        LtSection section,
        int index,
        bool yengine)
    {
        var h = LtHarness(yengine, section.Stance);
        try
        {
            // The size the narrowing subtracts from. The harness already builds
            // its region at `Constants.RegionSize` (`SceneHelpers.cs` 122-125);
            // it is set again so the recording's figure is the rig's and not the
            // constant's.
            h.Scene.RegionInfo.RegionSizeX = LtRegionSize;
            h.Scene.RegionInfo.RegionSizeY = LtRegionSize;

            // The host `OsslAgentTeleportAllowed` reads. The harness builds the
            // part with `UUID.Random()` as its owner (`SchedulerHarness.cs` 118)
            // and leaves its group at the field's default, so both are named here
            // and both are recorded below.
            h.Prim.OwnerID = LtHost;
            h.Prim.GroupID = LtGroup;

            // The estate leg of `OsslLandOwnerAllows`. `SetupScene` gives the
            // estate a random owner (`SceneHelpers.cs` 157-158), so on the bare
            // harness no section would be admitted; naming the part's owner as
            // the estate owner is the leg the pin's own rig stands on
            // (`EstateSettings.IsEstateManagerOrOwner` 376-379). The last
            // section puts a stranger there instead, which is the only way this
            // harness can refuse.
            h.Scene.RegionInfo.EstateSettings.EstateOwner = section.Estate;

            // The ground 1950 reads through `Scene.GetGroundHeight`.
            LtFillGround(h.Scene);

            // The seat, behind a client that records the packet 1988 sends.
            LtClient client = LtSeat(h.Scene, LtAgent, LtSeatAt);
            ScenePresence presence = h.Scene.GetScenePresence(LtAgent);
            Require(presence is not null, "the " + section.Slug + " section's avatar was not seated");

            // The camera axis 1966 takes the look from, set after seating because
            // `ScenePresence` fills it from the circuit data at 3052-3053.
            presence.CameraAtAxis = LtCameraAt;

            // Guard 2's second half, reached only from here: the seat is not in
            // transit when it is seated, and starting a crossing is not a rig
            // action.
            if (section.InTransit)
                presence.IsInTransit = true;

            // What the login and the rig left, read before the call. 1957-1960
            // only ever writes `Flying`, and only under bit 8 or bit 16, so a
            // section carrying neither leaves it where this line found it and the
            // packet's `IsFlying` bit follows the seat rather than the call.
            string seat = LtFactsOf(presence);

            // 1966 reads `Lookat` during the call, and `StandUp` at 1943-1944 runs
            // before it, so the camera is read here rather than after the run: the
            // packet's look is only decidable against the axis 1966 actually saw.
            string camera = V(presence.CameraAtAxis) + " " + V(presence.Lookat);

            UUID item = h.RezScript(LtScript(section), LtAssetFor(index), LtItemFor(index));

            // A killed section never says its marker and one that ran says it at
            // once, because no leg sleeps. Settle on whichever of the two the
            // body leaves.
            bool settled = LtPump(
                h,
                () => h.RunStateOf(item) == "Killed" || h.Said.Contains(LtMarker),
                LtCap);
            Require(settled, "the " + section.Slug + " section's script never settled: "
                + h.RunStateOf(item));

            // Anything the move left queued — the terse update 1999 raises, the
            // physics the seat holds — lands before the reads below.
            h.PumpFor(TimeSpan.FromMilliseconds(200));

            string state = h.RunStateOf(item);
            (Vector3 Position, Vector3 LookAt, uint Flags)[] sent;
            lock (client.Sent) sent = client.Sent.ToArray();

            var sb = new StringBuilder();
            Line(sb, "section " + section.Slug);
            Line(sb, "engine " + h.Engine.Name);
            foreach (string stance in section.Stance) Line(sb, "ossl " + stance);

            OpenSim.Framework.RegionInfo region = h.Scene.RegionInfo;
            Line(sb, "region " + region.RegionName + " " + region.RegionHandle
                + " " + region.WorldLocX + " " + region.WorldLocY
                + " " + region.RegionSizeX + " " + region.RegionSizeY
                + " " + region.ScopeID);
            Line(sb, "part " + h.Prim.OwnerID + " " + h.Prim.GroupID
                + " " + V(h.Prim.ParentGroup.AbsolutePosition));
            Line(sb, "call " + section.Key + " " + V(section.Pos) + " " + V(section.Vel)
                + " " + V(section.Look) + " " + section.Flags.ToString(CultureInfo.InvariantCulture));
            Line(sb, "terrain " + LtGround.ToString("R", CultureInfo.InvariantCulture));
            Line(sb, "camera " + camera);
            Line(sb, "seat " + seat);

            OpenSim.Framework.ILandObject land = h.Scene.LandChannel?.GetLandObject(LtSeatAt);
            Line(sb, "land " + (land is null
                ? "none"
                : land.LandData.Name + " " + land.LandData.OwnerID + " "
                    + (land.LandData.IsGroupOwned ? "group-owned" : "not-group-owned") + " "
                    + LtBool(land.IsBannedFromLand(LtAgent)) + " "
                    + LtBool(land.IsRestrictedFromLand(LtAgent)) + " "
                    + LtBool(land.IsEitherBannedOrRestricted(LtAgent))));
            Line(sb, "estate " + h.Scene.RegionInfo.EstateSettings.EstateOwner);

            foreach (UUID who in new[] { LtAgent, LtStranger })
                Line(sb, "avatar " + who + " " + LtAvatarOf(h, who));

            foreach ((Vector3 position, Vector3 lookAt, uint flags) in sent)
                Line(sb, "packet " + V(position) + " " + V(lookAt) + " " + flags);

            foreach ((int channel, string message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));

            Line(sb, "run-state " + state);
            Line(sb, "status " + h.StatusOf(item));
            Require(
                state == "Killed" || h.Said.Contains(LtMarker),
                "the " + section.Slug + " section's script neither finished nor was killed");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            h.Dispose();
        }
    }

    /// <summary>
    /// A harness for one local-teleport section: the ChatModule that records
    /// every llSay, as the teleport and the speed sections', and the section's
    /// `[OSSL]` lines added before the engine reads them. An empty stance adds no
    /// key at all, which is the shipped ceiling.
    /// </summary>
    private static SchedulerHarness LtHarness(bool yengine, string[] stance)
    {
        var h = new SchedulerHarness(cfg =>
        {
            cfg.AddConfig("Chat");
            if (stance.Length > 0)
            {
                cfg.AddConfig("OSSL");
                foreach (string line in stance)
                {
                    int eq = line.IndexOf('=');
                    Require(eq > 0, "a stance line has no key: " + line);
                    cfg.Configs["OSSL"].Set(line[..eq].Trim(), line[(eq + 1)..].Trim());
                }
            }
        }, withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        Require(h.Engine.Name == "InWorldz.Phlox", "the engine is " + h.Engine.Name);
        return h;
    }

    /// <summary>
    /// A seat whose client records the packet. `SceneHelpers.AddScenePresence`'s
    /// three-argument overload (`SceneHelpers.cs` 543-561) is the one that takes
    /// a client, and the shared `Viewer` helper at `Program.cs` 397-403 goes
    /// through the two-argument one at 520-523, which builds a plain `TestClient`
    /// and so cannot be reused: `TestClient.SendLocalTeleport`
    /// (`Tests/OpenSim.Tests.Common/Mock/TestClient.cs` 746-748) is a virtual
    /// empty body, so the position, the look and the `tpflags` 1988 sends are
    /// visible only to an override. The seat keeps the physics actor the login
    /// sequence gives it, which is what makes `Flying` (328-336) readable at all.
    /// </summary>
    private static LtClient LtSeat(Scene scene, UUID who, Vector3 at)
    {
        AgentCircuitData circuit = SceneHelpers.GenerateAgentData(who);
        var client = new LtClient(circuit, scene);
        ScenePresence presence = SceneHelpers.AddScenePresence(scene, client, circuit);
        Require(presence is not null, "the avatar " + who + " was not added");
        presence.AbsolutePosition = at;
        if (Vector3.Distance(presence.AbsolutePosition, at) > 0.01f)
        {
            throw new InvalidOperationException(
                "avatar " + who + " is at " + presence.AbsolutePosition + ", not " + at);
        }

        return client;
    }

    /// <summary>
    /// The flat ground under every section, as `Position.cs`'s `FillGround` does
    /// for its own. `Scene.GetGroundHeight` (`Scene.cs` 6128-6131) reads
    /// `Heightmap` with no null test, and the harness fills it through
    /// `LoadWorldMap` (`SceneHelpers.cs` 204) rather than leaving it to the
    /// section.
    /// </summary>
    private static void LtFillGround(Scene scene)
    {
        var map = scene.Heightmap;
        Require(map is not null, "the harness scene has no heightmap");
        for (int x = 0; x < map.Width; x++)
            for (int y = 0; y < map.Height; y++)
                map[x, y] = LtGround;
    }

    /// <summary>One seated or unseated avatar, or `none` where the region holds none.</summary>
    private static string LtAvatarOf(SchedulerHarness h, UUID who)
    {
        ScenePresence sp = h.Scene.GetScenePresence(who);
        return sp is null ? "none" : LtFactsOf(sp);
    }

    /// <summary>
    /// The five facts about one presence the header names, in order: the position
    /// its getter answers — the physics actor's while one is held
    /// (`ScenePresence.cs` 788-790) — then `Flying`, `IsSitting`, `IsDeleted` and
    /// `IsInTransit`. The `seat` line and the `avatar` line are this one string
    /// read either side of the call, so the two are comparable field for field.
    /// </summary>
    private static string LtFactsOf(ScenePresence presence)
        => V(presence.AbsolutePosition) + " " + LtBool(presence.Flying) + " "
            + LtBool(presence.IsSitting) + " " + LtBool(presence.IsDeleted) + " "
            + LtBool(presence.IsInTransit);

    /// <summary>Pump until `done`, or the cap runs out.</summary>
    private static bool LtPump(SchedulerHarness h, Func<bool> done, TimeSpan cap)
    {
        DateTime until = DateTime.UtcNow + cap;
        while (!done())
        {
            if (DateTime.UtcNow >= until) return false;
            if (!h.PumpOnceBusy()) Thread.Sleep(1);
        }

        return true;
    }

    private static UUID LtAssetFor(int index)
        => new($"00000000-0000-4000-8000-{(LtAssetBase + (ulong)index):x12}");

    private static UUID LtItemFor(int index)
        => new($"00000000-0000-4000-8000-{(LtItemBase + (ulong)index):x12}");

    /// <summary>
    /// A seat's client, recording every `SendLocalTeleport` the scene asks it
    /// for. `TestClient`'s own body is empty
    /// (`Tests/OpenSim.Tests.Common/Mock/TestClient.cs` 746-748), so without this
    /// the packet 1988 sends leaves no trace and the `tpflags` 1962-1964 builds,
    /// the look 1966-1985 chose and the position 1987 wrote are all unwitnessed.
    /// The lock is the one `TestClient.TeleportFailedReasons` takes at 726-727:
    /// the scene can send from a thread the pump is not on.
    /// </summary>
    private sealed class LtClient(AgentCircuitData circuit, Scene scene)
        : TestClient(circuit, scene)
    {
        public List<(Vector3 Position, Vector3 LookAt, uint Flags)> Sent { get; } = new();

        public override void SendLocalTeleport(Vector3 position, Vector3 lookAt, uint flags)
        {
            lock (Sent) Sent.Add((position, lookAt, flags));
        }
    }
}