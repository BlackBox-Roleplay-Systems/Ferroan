// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Telehub observations (P5.22, Q743) from the pinned methods at Pin10
// 7dbaf74dd6:
//   EstateManagementModule.HandleOnEstateManageTelehub (1573-1616) and its
//     SendTelehubInfo (2413-2443), which the handler reaches at 1614-1615
//   TelehubManager.Connect (48-54), Disconnect (57-65), AddSpawnPoint (68-81)
//     and RemoveSpawnPoint (84-91), each of which ends in `Save()` (RegionSettings
//     120-123) and so in the store write Ferroan's region worker performs
//   RegionSettings.SpawnPoint.SetLocation (38-56) and GetLocation (58-69), and
//     the RegionSettings TelehubObject, l_SpawnPoints, AddSpawnPoint,
//     RemoveSpawnPoint, SpawnPoints, ClearSpawnPoints and OnSave (481-517, 104)
//   Scene.GetSceneObjectGroup (5823-5826) and GetSceneObjectPart (5883-5886),
//     each of which forwards to SceneGraph (1228-1233, 1268-1287) and answers
//     null for a uuid or local id that is not in the graph
//   Scene.UnlinkSceneObject (2992-3015), whose `SceneGraph.DeleteSceneObject`
//     (540-606) removes the entity at 598 and marks the group deleted, so both
//     lookups above answer null afterwards
//   SceneObjectGroup.AbsolutePosition (931-934), GroupRotation (634-638), Name
//     (594-599) and UUID (2033-2036), each of which forwards to the root part,
//     and SceneObjectPart.AbsolutePosition (1367-1374), GroupPosition (873) and
//     RotationOffset (997)
//   LLClientView.SendTelehubInfo (6727-6742), whose `Utils.StringToBytes` call
//     (6731) is the object name the wire carries and whose five parameters are
//     the ones the recording names; and the (260) `telehub` case at 11273-11288,
//     which reads the command word at 11277, converts `param1` at 11280-11284
//     and invokes the handler at 11286
//
// Every command case runs the real handler over a real scene graph with a real
// group in it — a box root plus, for the cases that need one, a child prim
// linked in by the group's own `AddPart` (2907-2917) with the `ParentID` the
// private `SetPartAsNonRoot` (2879-2883) sets — and records the five arguments
// the viewer's `SendTelehubInfo` received, in the pin's order: the object id,
// the object name as both text and wire bytes, the position, the rotation and
// the spawn-point directions in list order. It also records the two
// `RegionSettings` columns the command left holding, the number of `Save()`
// calls the `TelehubManager` method made, and the exception type the handler
// threw when it threw one. Every conversion case calls the pin's own
// `SpawnPoint.SetLocation` and `GetLocation` over literal numbers, which is the
// only route to a non-degenerate spawn point that does not go through the
// handler (below).
//
// Three things the pin does that the recording names rather than smooths over
// are findings, and docs/found/Q743.md carries all three.
//
// First, `AddSpawnPoint` (78) measures `part.AbsolutePosition` — the handler's
// argument at 1602 — against `grp.AbsolutePosition` and `grp.GroupRotation`.
// For a root part those two positions are the same value: `AbsolutePosition`
// returns `GroupPosition` when `_parentID == 0` (1372) and the group's getter
// is `m_rootPart.GroupPosition` (934). So a spawn point added from the
// telehub's own root has a zero offset, the `offset.Normalize()` at 49 leaves
// it zero, and what is stored is `(yaw 0, pitch -0, distance 0)` whatever the
// viewer sent. The guard is OpenMetaverse's `Vector3.Normalize`'s own divisor
// check and not a line of `RegionSettings.cs`, and no libopenmetaverse source is
// on this host to read; the crate's `look_at.rs` cites it at `Vector3.cs`
// 816-845 and `tools/lookat-oracle` probes the library's own, so the port reuses
// that transcription and the recording witnesses the shape. `spawn-add-root-part`
// records exactly that, and `spawn-add-arm-part` records the same command over a
// linked child, where the offset is real.
//
// The frame the measurement runs in is the **stored** object's and not the
// addressed part's: `grp` at 73-75 is `GetSceneObjectGroup(TelehubObject)`, so
// every case above, which addresses a prim inside the telehub's own linkset, has
// the part's root and the telehub's root as one object and the two readings
// agree. `spawn-add-other-object`, `spawn-add-other-object-turned` and
// `spawn-add-other-object-child` address `Beacon`, a second unlinked group the
// rig builds for them, and there the two part company: a port measuring from the
// part's own linkset root stores a zero row for the first two and the offset
// inside the beacon's own linkset for the third.
//
// Second, `RegionSettings.RemoveSpawnPoint` (501-504) is `List.RemoveAt` with
// no bounds check and no range validation on the index the handler casts at
// 1607, so an index past the end throws `ArgumentOutOfRangeException` out of
// the handler — past the `SendTelehubInfo` at 1615, so the viewer is answered
// nothing — and into whatever the packet job queue does with it. The pin also
// reads `l_SpawnPoints` (503) without a lock while the frame thread may be
// writing it.
//
// Third, `SendTelehubInfo` (2418-2421) resolves the stored object and the
// group's presence in one condition and sends the zero block in the `else`, but
// `Disconnect` (57-65) clears the stored object only when it is not already
// zero. A telehub whose group is deleted from the graph while it is still
// stored therefore keeps answering a stored object id that resolves to nothing:
// `info-ui-after-removed` records the zero block, and `spawn-add-group-removed`
// records the same stored state on the command path: the deleted group makes
// the part read at 1599 answer null, the `return` at 1601 skips the reply, and
// `AddSpawnPoint`'s guards at 70-75 never run. `spawn-add-stale-hub` is the case
// that reaches the second of those two guards: its addressed part is the beacon,
// which is alive, so 1599 resolves and the pin stops at 73-75 instead — nothing
// stored, no save, and the reply still sent, because the handler reaches its
// `break` at 1603.

using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Estate;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;

namespace Ferroan.TelehubOracle;

static class Program
{
    static readonly UUID Agent = new("00000000-0000-4000-8000-000000000001");
    static readonly UUID Region = new("00000000-0000-4000-8000-0000000000A1");
    static readonly UUID Telehub = new("00000000-0000-4000-8000-0000000000A2");

    /// Where the telehub's root stands while the fixture is at rest, and where
    /// `After: "move"` carries it.
    static readonly Vector3 AtRest = new(64, 96, 30);
    static readonly Vector3 Moved = new(200.5f, 100.25f, 44.75f);
    /// The linked child's offset from the root. Its own `GroupPosition` is the
    /// root's, so `AbsolutePosition` (1373) adds this rotated by the group's
    /// rotation, which is what makes a spawn point added from the arm non-zero.
    static readonly Vector3 Arm = new(30, 0, 0);

    /// The second object the rig holds, and the only prims in the fixture that
    /// are **not** in the connected telehub's linkset. `AddSpawnPoint` (73-78)
    /// resolves the stored object and measures the addressed part's
    /// `AbsolutePosition` from **that** group's `AbsolutePosition` and
    /// `GroupRotation`, so a prim here is measured from the telehub at
    /// `AtRest` and not from its own root: the offset is `(30, -25, 12)` for the
    /// root and `(18, -17, 16)` for the child, against the `(0, 0, 0)` and
    /// `(-12, 8, 4)` a port measuring from the part's own linkset root stores.
    static readonly UUID Beacon = new("00000000-0000-4000-8000-0000000000A3");
    static readonly Vector3 BeaconAt = new(94, 71, 42);
    /// The child of that second object, whose own linkset root stands `(-12, 8,
    /// 4)` from it, so the child's offset from the telehub is `(18, -17, 16)`.
    static readonly Vector3 BeaconArm = new(-12, 8, 4);

    /// A yaw of 0.7 radians. `Group: "turned"` starts a connected telehub turned
    /// and `After: "turn"` turns one that was connected at rest.
    static readonly Quaternion Turned = Quaternion.CreateFromEulers(0, 0, 0.7f);

    /// The three rotations the conversion rows use, all built by the reference's own
    /// factory so every one of them is unit length and none is a hand-written
    /// quadruple. `CreateFromEulers` takes a roll, a pitch and a yaw in that order:
    /// `SpawnPoint.GetLocation` (60-61) builds its yaw from the third argument and
    /// its pitch from the second, and `JoltTestCommands.cs` 1231 names the first.
    static readonly Quaternion Pitched = Quaternion.CreateFromEulers(0, 0.7853982f, 0);
    static readonly Quaternion Combined = Quaternion.CreateFromEulers(0.4f, 0.9f, 1.2f);

    /// A local id no part in the fixture carries. `Scene.GetSceneObjectPart`
    /// (5883-5886) answers null through `SceneGraph.GetSceneObjectPart`
    /// (1268-1287), which is the handler's `part == null` return at 1585 and
    /// 1600.
    const uint AbsentPart = 987654;

    /// The invoice id `LLClientView` passes at 11286. The handler never reads it.
    static readonly UUID Invoice = new("00000000-0000-4000-8000-0000000000B1");

    /// The names and the region the fixture builds. They are constants rather than
    /// literals inside `Observe` so the `rig` block `Main` records can carry the
    /// same strings the replay reads them back as, and the two cannot drift.
    const string FixtureRegion = "Fixture";
    const string HubName = "telehub";
    const string ArmName = "arm";
    const string BeaconName = "beacon";
    const string BeaconArmName = "beacon-arm";

    /// One command case. `Part` names what `param1` is for `connect` and
    /// `spawnpoint add` — "root" is the telehub's own root part, "arm" the
    /// linked child, "beacon" and "beacon-child" the second object's root and
    /// its child, which build that object into the graph, "absent" a local id
    /// nothing answers — and `Index` is the `param1` `spawnpoint remove` reads
    /// as an int at 1607. `Group` says whether a group is in the graph and
    /// whether it starts turned; `Stored` whether `RegionSettings.TelehubObject`
    /// names the telehub before the command runs; `Prelude` the commands that
    /// run before the recorded one, whose own replies and saves are discarded;
    /// `After` the change made to the object between the prelude and the
    /// recorded command; and `SpawnPoints` the offsets the fixture seeds
    /// `l_SpawnPoints` with, which is the state a stored row would have produced.
    record Case(
        string Name,
        string Command,
        string Group = "none",
        string Stored = "nil",
        string Part = "root",
        uint Index = 0,
        string Prelude = "none",
        string After = "none",
        Offset[] SpawnPoints = null)
    {
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public Settings Settings { get; init; }
    }

    /// One conversion case: both directions of the pin's own spawn-point
    /// conversions over literal numbers. `SetLocation(Pos, Rot, Point)` produces
    /// `expected.set`, and `GetLocation(Pos, Rot)` of the literal
    /// `Yaw`/`Pitch`/`Distance` produces `expected.get`. The two are independent:
    /// the offsets `get` reads are not the ones `set` writes, so a case can
    /// record a direction and a distance the command cases never produce.
    record Conversion(
        string Name,
        float[] Pos,
        float[] Rot,
        float[] Point,
        float Yaw,
        float Pitch,
        float Distance);

    /// A stored spawn point as the fixture seeds it and as the recording
    /// reports it: the three public fields of `RegionSettings.SpawnPoint`
    /// (32-36), in their declared order.
    record Offset(float Yaw, float Pitch, float Distance);

    /// One `SendTelehubInfo` call, in the pin's parameter order (2429-2435 and
    /// 2439-2443). `ObjectNameBytes` is what `Utils.StringToBytes` made of the
    /// name, which is the bytes `LLClientView` writes into the packet (6731).
    record Info(
        string ObjectId,
        string ObjectName,
        byte[] ObjectNameBytes,
        float[] Pos,
        float[] Rot,
        float[][] SpawnPoints);

    /// The minimal configuration a `FixtureScene` needs. The estate module's
    /// `Initialise` (85-97) reads `Configs["EstateManagement"]` through a null
    /// check, so a config with no such section runs and the module's two
    /// ignore flags stay false; nothing in the telehub chain reads them.
    record Settings()
    {
        public IConfigSource Config()
        {
            var config = new IniConfigSource();
            config.AddConfig("Startup");
            return config;
        }
    }

    static readonly Case[] Cases =
    [
        // The two words that mutate nothing: `info ui` is the switch's empty
        // case (1579-1580) and an unknown word falls to `default` (1610-1611).
        // Both still reach the `SendTelehubInfo` at 1615, so the viewer is
        // answered even where nothing was stored.
        new("info-ui-no-telehub", "info ui"),
        new("unknown-word-no-telehub", "telehub status"),

        // The reply over a connected telehub with two stored offsets. Nothing is
        // written and no `Save()` runs; the reply turns each offset into a
        // direction against the origin with an identity rotation (2427), which
        // is the conversion the `conversions` block records.
        new("info-ui-connected", "info ui", Group: "rest", Stored: "hub",
            SpawnPoints: [new Offset(0, 0, 10), new Offset(1.5707964f, -0.7853982f, 3)]),

        // `connect` over a part nothing answers: the handler's `return` at 1586,
        // so no reply and no store.
        new("connect-null-part", "connect", Part: "absent"),

        // `connect` from the root part over a region with no telehub. The stored
        // object becomes the group's uuid and the list is cleared first
        // (TelehubManager 50), so this is the state the next cases read.
        new("connect-root-part", "connect", Group: "rest", Stored: "nil", Part: "root"),

        // `connect` from the linked child: `part.ParentGroup` (1588) is the same
        // group, so the stored object is the root's uuid and not the child's.
        new("connect-arm-part", "connect", Group: "rest", Stored: "nil", Part: "arm"),

        // `connect` over a region that already has one: the old telehub's spawn
        // points do not survive it (TelehubManager 50).
        new("connect-replaces", "connect", Group: "rest", Stored: "hub", Part: "root",
            SpawnPoints: [new Offset(0, 0, 10)]),

        // `delete` with no telehub: the guard at 59-60 returns before the save,
        // so no `Save()` runs and the reply still does.
        new("delete-no-telehub", "delete", Group: "rest", Stored: "nil"),

        // `delete` over a connected telehub: both columns go, one `Save()`.
        new("delete-connected", "delete", Group: "rest", Stored: "hub",
            SpawnPoints: [new Offset(0, 0, 10), new Offset(0, 0.5f, 4)]),

        // `delete` over a turned and moved telehub: the object's pose is not part
        // of the disconnect, so the reply is the zero block either way.
        new("delete-turned", "delete", Group: "turned", Stored: "hub",
            SpawnPoints: [new Offset(0, 0, 10)], After: "move"),

        // `spawnpoint add` with no telehub: the guard at 70-71 returns to the
        // handler's `break` at 1603, so nothing is stored, no `Save()` runs, and
        // the reply still does.
        new("spawn-add-no-telehub", "spawnpoint add", Group: "rest", Stored: "nil", Part: "root"),

        // `spawnpoint add` over a part nothing answers: the handler's `return` at
        // 1601 comes before the guard, so this one answers nothing.
        new("spawn-add-null-part", "spawnpoint add", Part: "absent"),

        // `spawnpoint add` from the telehub's own root. The reference frame and
        // the measured point are the same vector for a root part, so the stored
        // offset is a zero-length one whatever the object is doing
        // (docs/found/Q743.md).
        new("spawn-add-root-part", "spawnpoint add", Group: "rest", Stored: "hub", Part: "root"),

        // The same from the linked child, where the offset is real: 30 metres
        // along the group's +X at rest. A child's `GroupPosition` getter (894-895)
        // answers the **root's**, so `AbsolutePosition` (1372) is the root's
        // position plus the offset rotated by the root's `RotationOffset`, and
        // `GroupRotation` (634-638) is that same `RotationOffset`. The measured
        // point therefore differs from the reference frame by exactly the rotated
        // offset, and the conjugation at 47-48 gives the offset back unrotated.
        new("spawn-add-arm-part", "spawnpoint add", Group: "rest", Stored: "hub", Part: "arm"),
        new("spawn-add-arm-part-turned", "spawnpoint add", Group: "turned", Stored: "hub", Part: "arm"),

        // The same child under a group that moved after it was connected. This is
        // the case that separates the pin from a port measuring the child's **own**
        // stored position instead of the root's: `After: "move"` sets the root's
        // `GroupPosition` and nothing else, so a child position read from the child
        // itself is left behind by the root and the stored distance becomes the
        // distance from that stale point, while the pin stores the same 30 it
        // stores at rest. The recording answers 30.
        new("spawn-add-arm-part-moved", "spawnpoint add", Group: "rest", Stored: "hub", Part: "arm",
            After: "move"),

        // `spawnpoint add` from the arm of a telehub that was turned after it was
        // connected. The turn carries the arm's absolute position with it, and the
        // conjugation at 47-48 then cancels it exactly, so the stored direction is
        // the same (0, 0, 30) the at-rest case stores. What the turn does change is
        // the world point the reply reports: `GetLocation` rotates the stored
        // direction by the turned rotation and that product is not exact, so the
        // reported distance carries the rounding the stored column does not.
        new("spawn-add-arm-after-turn", "spawnpoint add", Group: "turned", Stored: "hub",
            Part: "arm", Prelude: "connect"),

        // The three cases that separate the pin from a port measuring the offset
        // from the addressed part's **own** linkset root. Every case above
        // addresses a prim inside the telehub's own linkset, where the part's
        // root and the connected telehub's root are one object and the two
        // readings agree; `AddSpawnPoint` (73-78) resolves the **stored** object
        // and measures from that group, so these address `Beacon`, a second
        // unlinked group in the same graph. A port reading the part's own root
        // stores `(0, 0, 0)` for the two that address the beacon's root and the
        // offset inside the beacon's own linkset for the one that addresses its
        // child; the pin stores the offset from the telehub in all three. The
        // turned case is what fixes the frame as the hub's and not the addressed
        // part's: the beacon carries no rotation of its own, so the yaw the
        // recording answers is the at-rest one minus the hub's.
        new("spawn-add-other-object", "spawnpoint add", Group: "rest", Stored: "hub",
            Part: "beacon"),
        new("spawn-add-other-object-turned", "spawnpoint add", Group: "turned", Stored: "hub",
            Part: "beacon"),
        new("spawn-add-other-object-child", "spawnpoint add", Group: "rest", Stored: "hub",
            Part: "beacon-child"),

        // `spawnpoint add` over a telehub that is stored but no longer in the
        // graph. `UnlinkSceneObject` marks the group deleted, so the part read
        // at 1599 answers null (`SceneGraph.cs` 1279-1280 requires
        // `!ParentGroup.IsDeleted`) and the `return` at 1601 skips the reply:
        // `AddSpawnPoint` and its guards at 70-75 never run, nothing is stored,
        // and the column keeps the removed id. Reading the part *before* the
        // telehub guards is what this case proves — guards first would find a
        // stored object, find no group behind it, and answer the zero block
        // where the pin answers nothing.
        new("spawn-add-group-removed", "spawnpoint add", Group: "rest", Stored: "nil",
            Part: "root", Prelude: "connect", After: "remove"),

        // `spawnpoint add` over a stored telehub whose group is gone, with the
        // addressed part alive. Removing the group leaves the column holding the
        // removed id (TB443), so 70's `IsZero()` is false and 73's
        // `GetSceneObjectGroup` answers null: the `return` at 75 is the pin's
        // group guard and not its nil one. Nothing is stored and no `Save()`
        // runs, but the handler still reaches its `break` at 1603, so the viewer
        // is answered. `spawn-add-group-removed` cannot show this, because its
        // addressed part is gone too and 1601 returns before `AddSpawnPoint`
        // runs at all.
        new("spawn-add-stale-hub", "spawnpoint add", Group: "rest", Stored: "hub",
            Part: "beacon", After: "remove"),

        // `spawnpoint remove` with no telehub: the guard at 86-87.
        new("spawn-remove-no-telehub", "spawnpoint remove", Group: "rest", Stored: "nil"),

        // The first and the last of two stored offsets, by list order.
        new("spawn-remove-first", "spawnpoint remove", Group: "rest", Stored: "hub", Index: 0,
            SpawnPoints: [new Offset(0, 0, 10), new Offset(1, 0, 4)]),
        new("spawn-remove-last", "spawnpoint remove", Group: "rest", Stored: "hub", Index: 1,
            SpawnPoints: [new Offset(0, 0, 10), new Offset(1, 0, 4)]),

        // The index the row names — "an index past the end". `RemoveSpawnPoint`
        // is `List.RemoveAt` (503) with no check, so this throws out of the
        // handler and the viewer is answered nothing.
        new("spawn-remove-past-end", "spawnpoint remove", Group: "rest", Stored: "hub", Index: 5,
            SpawnPoints: [new Offset(0, 0, 10)]),
        new("spawn-remove-equal-count", "spawnpoint remove", Group: "rest", Stored: "hub", Index: 1,
            SpawnPoints: [new Offset(0, 0, 10)]),
        new("spawn-remove-empty", "spawnpoint remove", Group: "rest", Stored: "hub", Index: 0),

        // A negative index. The handler casts the `uint` at 1607, so
        // `0xFFFFFFFF` arrives as -1 and `RemoveAt(-1)` throws.
        new("spawn-remove-negative", "spawnpoint remove", Group: "rest", Stored: "hub",
            Index: 0xFFFFFFFF, SpawnPoints: [new Offset(0, 0, 10)]),

        // The object moved, turned or removed after it was connected. The stored
        // offsets are untouched by all three, because a spawn point records the
        // pose it was added at and nothing re-reads the object afterwards.
        new("info-ui-after-moved", "info ui", Group: "rest", Stored: "nil", Part: "root",
            Prelude: "connect-add-arm", After: "move"),
        new("info-ui-after-turned", "info ui", Group: "rest", Stored: "nil", Part: "root",
            Prelude: "connect-add-arm", After: "turn"),
        new("info-ui-after-move-and-turn", "info ui", Group: "rest", Stored: "nil", Part: "root",
            Prelude: "connect-add-arm", After: "move-turn"),
        new("info-ui-after-removed", "info ui", Group: "rest", Stored: "nil", Part: "root",
            Prelude: "connect-add-arm", After: "remove"),
        new("spawn-add-after-turned", "spawnpoint add", Group: "rest", Stored: "nil",
            Part: "root", Prelude: "connect", After: "turn"),
    ];

    /// The conversion cases, fourteen in one direction and eleven in the other.
    ///
    /// The six `set-plus-*`, `set-minus-*`, `set-up` and `set-down` rows are the
    /// axis-aligned directions at an identity rotation. They fix the sign of each
    /// `Atan2` (52, 55) and, through the negation at 55, that an offset straight
    /// along an axis stores a pitch that is a **negative zero**; the fixture
    /// records that as `-0`, and the Rust replay compares bit patterns, so a
    /// transcription that drops the sign fails. `set-diagonal` is a
    /// non-axis-aligned offset at an identity rotation, which is what fixes the
    /// `Sqrt(x² + y²)` term at 55 against a plain length.
    ///
    /// `set-yawed`, `set-pitched` and `set-combined` put the same 30-metre offset
    /// under a yaw, a pitch and a combined rotation. `SetLocation` measures the
    /// offset in world space (42) and then conjugates it into the object's frame
    /// (47-48), so the stored yaw is the world yaw minus the object's; these three
    /// rows are what prove the conjugation runs on the offset and in that
    /// direction, rather than on the result or the other way round.
    ///
    /// `set-below-the-guard`, `set-zero-offset` and `set-quarter-the-guard` are
    /// the three offsets `Normalize()` refuses. The guard is on the length
    /// **squared** above `1e-6f`, so a 1e-4 offset is refused too, and
    /// `Distance` — taken at 43,
    /// before the normalisation at 49 — keeps the length it was given while the
    /// direction goes to zero. That disagreement between the two stored fields is
    /// the observation, and a port that normalised first would store a distance
    /// of zero instead.
    ///
    /// `set-quarter-the-guard` and `set-quadruple-the-guard` are the two rows the
    /// first recording did not have, and they are what pins the threshold rather
    /// than merely witnessing it: a 3-4-5 offset whose length squared is a
    /// quarter of `1e-6f` and one whose length squared is four times it, so the
    /// guard is answered from below and from above. Every other recorded offset
    /// has a length squared of 0, 1e-8 or at least 1, so without these two a
    /// port with any threshold in that whole gap answers the file identically.
    /// The second is the one that discriminates: it normalises to a yaw of about
    /// 0.927 while keeping its distance, and a port that raised the guard to
    /// 1e-3 would store a yaw of 0 on it.
    ///
    /// The five `get-plus-*`, `get-minus-*`, `get-up` and `get-down` rows are the
    /// axis-aligned directions back, at an identity rotation, and fix the order of
    /// the two `CreateFromEulers` quaternions at 60-61 against the `UnitX * p * y`
    /// product at 63. `get-yawed`, `get-pitched` and `get-combined` put those
    /// directions under a rotation, which is what fixes the forward `offset *= rot`
    /// at 66 as the inverse of the conjugation at 48. `get-negative-distance` is
    /// the distance a stored row can carry but `SetLocation` never produces, and
    /// the last two are zero distances: one the all-zero seed the root-part case
    /// stores, one a non-zero yaw and pitch under the combined rotation, which is
    /// what proves `pos + dir * 0` returns `pos` exactly rather than a signed
    /// zero or a NaN.
    static readonly Conversion[] Conversions =
    [
        new("set-plus-x", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 65, 96, 30 }, 0, 0, 0),
        new("set-plus-y", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 64, 97, 30 }, 0, 0, 0),
        new("set-minus-x", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 63, 96, 30 }, 0, 0, 0),
        new("set-minus-y", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 64, 95, 30 }, 0, 0, 0),
        new("set-up", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 64, 96, 33 }, 0, 0, 0),
        new("set-down", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 64, 96, 27 }, 0, 0, 0),
        new("set-diagonal", new float[] { 12.5f, -3.25f, 74 }, new float[] { 0, 0, 0, 1 },
            new float[] { 14.5f, -1.25f, 76.5f }, 0, 0, 0),
        new("set-yawed", new float[] { 64, 96, 30 },
            Quat(Turned), new float[] { 94, 96, 30 }, 0, 0, 12.5f),
        new("set-pitched", new float[] { 64, 96, 30 },
            Quat(Pitched), new float[] { 94, 96, 30 }, 0, 0, 8f),
        new("set-combined", new float[] { 200.5f, 100.25f, 44.75f },
            Quat(Combined), new float[] { 230.5f, 100.25f, 44.75f },
            0, 0, 0),
        new("set-below-the-guard", new float[] { 0, 0, 0 }, new float[] { 0, 0, 0, 1 },
            new float[] { 1e-4f, 0, 0 }, 0, 0, 0),
        new("set-zero-offset", new float[] { 64, 96, 30 }, Quat(Turned),
            new float[] { 64, 96, 30 }, 0, 0, 0),
        new("set-quarter-the-guard", new float[] { 0, 0, 0 }, new float[] { 0, 0, 0, 1 },
            new float[] { 3e-4f, 4e-4f, 0 }, 0, 0, 0),
        new("set-quadruple-the-guard", new float[] { 0, 0, 0 }, new float[] { 0, 0, 0, 1 },
            new float[] { 1.2e-3f, 1.6e-3f, 0 }, 0, 0, 0),
        new("get-plus-x", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 0, 0, 0 }, 0, 0, 10),
        new("get-plus-y", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 0, 0, 0 }, 1.5707964f, 0, 10),
        new("get-minus-x", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 0, 0, 0 }, 3.1415927f, 0, 10),
        new("get-up", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 0, 0, 0 }, 0, -1.5707964f, 10),
        new("get-down", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 0, 0, 0 }, 0, 0.7853982f, 10),
        new("get-yawed", new float[] { 64, 96, 30 }, Quat(Turned),
            new float[] { 0, 0, 0 }, 0, 0, 12.5f),
        new("get-pitched", new float[] { 12.5f, -3.25f, 74 },
            Quat(Pitched), new float[] { 0, 0, 0 },
            0.5235988f, -0.2617994f, 8f),
        new("get-combined", new float[] { 200.5f, 100.25f, 44.75f },
            Quat(Combined), new float[] { 0, 0, 0 },
            -1.0471976f, 0.5235988f, 30f),
        new("get-negative-distance", new float[] { 64, 96, 30 }, new float[] { 0, 0, 0, 1 },
            new float[] { 0, 0, 0 }, 0, 0, -10),
        new("get-zero-distance", new float[] { 64, 96, 30 }, Quat(Turned),
            new float[] { 0, 0, 0 }, 0, -0f, 0),
        new("get-degenerate", new float[] { 12.5f, -3.25f, 74 },
            Quat(Combined), new float[] { 0, 0, 0 },
            2f, -1f, 0),
    ];

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: TelehubOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        var rows = Cases.Select(input => new { input, expected = Observe(input) }).ToArray();
        var conversions = Conversions
            .Select(input => new { input, expected = ObserveConversion(input) }).ToArray();
        var options = new JsonSerializerOptions { WriteIndented = true, PropertyNamingPolicy = JsonNamingPolicy.CamelCase };
        options.Converters.Add(new FloatConverter());
        // The geometry and the identifiers every case is built from, recorded so a
        // replay reads the fixture's own numbers instead of restating them. The
        // quaternion is recorded as the four components `CreateFromEulers` produced
        // rather than as the angle, because the port rebuilds it from the wire's
        // packed form and has to start from the same four numbers.
        var rig = new
        {
            region_name = FixtureRegion,
            agent = Agent.ToString(),
            region = Region.ToString(),
            telehub = Telehub.ToString(),
            invoice = Invoice.ToString(),
            hub_name = HubName,
            arm_name = ArmName,
            absent_part = AbsentPart,
            at_rest = Vec(AtRest),
            moved = Vec(Moved),
            arm = Vec(Arm),
            beacon = Beacon.ToString(),
            beacon_name = BeaconName,
            beacon_arm_name = BeaconArmName,
            beacon_at = Vec(BeaconAt),
            beacon_arm = Vec(BeaconArm),
            turned = Quat(Turned),
        };
        string json = JsonSerializer
            .Serialize(new { revision = args[3], rig, cases = rows, conversions }, options)
            .ReplaceLineEndings("\n") + "\n";
        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"telehub: missing fixture {path}");
                return 1;
            }
            string stored = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (stored != json)
            {
                try
                {
                    using var observation = JsonDocument.Parse(json);
                    using var fixture = JsonDocument.Parse(stored);
                    string field = Difference(observation.RootElement, fixture.RootElement, "fixture");
                    Console.Error.WriteLine($"telehub: fixture differs at {field ?? "formatting or property order"}");
                }
                catch (JsonException error)
                {
                    Console.Error.WriteLine($"telehub: invalid fixture JSON at line {error.LineNumber}, byte {error.BytePositionInLine}");
                }
                return 1;
            }
        }
        Console.WriteLine($"telehub: {rows.Length} cases and {conversions.Length} conversions {args[0]} passed");
        return 0;
    }

    static string Difference(JsonElement observed, JsonElement stored, string path)
    {
        if (observed.ValueKind != stored.ValueKind) return path;
        if (observed.ValueKind == JsonValueKind.Object)
        {
            foreach (var field in observed.EnumerateObject())
            {
                string key = $"{path}.{field.Name}";
                if (!stored.TryGetProperty(field.Name, out var value)) return key;
                if (Difference(field.Value, value, key) is { } difference) return difference;
            }
            foreach (var field in stored.EnumerateObject())
                if (!observed.TryGetProperty(field.Name, out _)) return $"{path}.{field.Name} (extra)";
            return null;
        }
        if (path is "fixture.cases" or "fixture.conversions")
        {
            int index = 0;
            foreach (var row in observed.EnumerateArray())
            {
                string name = row.GetProperty("input").GetProperty("name").GetString();
                string key = $"{path.Split('.')[1]} {name}";
                if (index >= stored.GetArrayLength()) return $"{key} (missing)";
                if (Difference(row, stored[index++], key) is { } difference) return difference;
            }
            return index == stored.GetArrayLength() ? null : $"{path}[{index}] (extra)";
        }
        return JsonElement.DeepEquals(observed, stored) ? null : path;
    }

    /// Keeps the sign of a zero in the fixture, which the default writer loses.
    /// `System.Text.Json` prints `-0f` as `-0`, and a JSON reader that scans an
    /// integer first turns that back into `+0`. The pin's `SetLocation` (55)
    /// negates an `Atan2` of `+0` into a negative zero that the Rust port
    /// reproduces and compares by bit pattern, so a fixture that cannot tell the
    /// two apart witnesses nothing at all. Every other float the default writer
    /// prints round-trips exactly, so only this one value takes the raw path and
    /// the rest keep the writer's own indentation. `generate` and `verify` both
    /// write through this converter, so the two agree by construction.
    sealed class FloatConverter : JsonConverter<float>
    {
        public override float Read(ref Utf8JsonReader reader, Type typeToConvert,
            JsonSerializerOptions options) => reader.GetSingle();

        public override void Write(Utf8JsonWriter writer, float value, JsonSerializerOptions options)
        {
            if (value == 0f && BitConverter.SingleToInt32Bits(value) < 0)
            {
                writer.WriteRawValue("-0.0");
                return;
            }
            writer.WriteNumberValue(value);
        }
    }

    /// The lightweight scene constructor provides a real graph and permission
    /// event dispatcher, as the set-home and return oracles' do.
    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    static object Observe(Case c)
    {
        var config = (c.Settings ?? new Settings()).Config();
        var info = new RegionInfo { RegionName = FixtureRegion, RegionID = Region };
        var scene = new FixtureScene(info, config);
        var settings = scene.RegionInfo.RegionSettings;

        var infos = new List<Info>();
        int saves = 0;
        // The store write the pin makes through `Save()` (120-123) is what
        // Ferroan's region worker performs, so the count is recorded next to the
        // columns rather than inferred from them.
        settings.OnSave += _ => saves++;

        SceneObjectGroup hub = null;
        SceneObjectPart arm = null;
        if (c.Group is not "none")
        {
            hub = new SceneObjectGroup(Agent, AtRest,
                c.Group == "turned" ? Turned : Quaternion.Identity, PrimitiveBaseShape.CreateBox());
            // The fixed uuid per fixture, so the recording names the same box the
            // input does and the replay compares strings.
            hub.UUID = Telehub;
            hub.RootPart.Name = HubName;
            // The linked child the non-degenerate spawn points are added from.
            // `AddPart` (2907-2917) takes the part as it is and the group's own
            // local-id map then carries it, so the handler resolves it by local
            // id the way it resolves any prim a viewer clicked.
            arm = new SceneObjectPart(Agent, PrimitiveBaseShape.CreateBox(), AtRest,
                Quaternion.Identity, Arm);
            arm.Name = ArmName;
            hub.AddPart(arm);
            if (!scene.AddNewSceneObject(hub, false, false))
                throw new InvalidOperationException("the fixture telehub did not enter the graph");
            // The `ParentID` the private `SetPartAsNonRoot` (2879-2883) sets is
            // what makes `AbsolutePosition` (1373) add the offset instead of
            // returning the group position, and it names the root's local id,
            // which the graph assigns. So this runs after the group entered, the
            // order a link is formed in.
            arm.ParentID = hub.RootPart.LocalId;
        }
        // The second object, built only for the cases that address it: a group of
        // its own in the same graph, at `BeaconAt`, with a child of its own. It
        // is **not** linked to the telehub, which is the whole point — the pin's
        // `AddSpawnPoint` (73-78) resolves the stored object and measures from
        // that group, so a prim here is measured from the telehub and not from
        // the root of the linkset it stands in.
        SceneObjectGroup beacon = null;
        SceneObjectPart beaconArm = null;
        if (c.Part is "beacon" or "beacon-child")
        {
            beacon = new SceneObjectGroup(Agent, BeaconAt, Quaternion.Identity,
                PrimitiveBaseShape.CreateBox());
            beacon.UUID = Beacon;
            beacon.RootPart.Name = BeaconName;
            beaconArm = new SceneObjectPart(Agent, PrimitiveBaseShape.CreateBox(), BeaconAt,
                Quaternion.Identity, BeaconArm);
            beaconArm.Name = BeaconArmName;
            beacon.AddPart(beaconArm);
            if (!scene.AddNewSceneObject(beacon, false, false))
                throw new InvalidOperationException("the fixture's second object did not enter the graph");
            beaconArm.ParentID = beacon.RootPart.LocalId;
        }
        if (c.Stored is not "nil")
            settings.TelehubObject = Telehub;
        if (c.SpawnPoints is not null)
            foreach (var offset in c.SpawnPoints)
                settings.AddSpawnPoint(new SpawnPoint
                {
                    Yaw = offset.Yaw,
                    Pitch = offset.Pitch,
                    Distance = offset.Distance,
                });

        var module = new EstateManagementModule();
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);

        uint rootId = hub?.RootPart.LocalId ?? 0;
        uint armId = arm?.LocalId ?? 0;
        uint beaconId = beacon?.RootPart.LocalId ?? 0;
        uint beaconArmId = beaconArm?.LocalId ?? 0;
        // The prelude runs the same handler and is thrown away: its replies and
        // its saves are not part of what this case records.
        foreach (var (word, fromArm) in PreludeWords(c))
            module.HandleOnEstateManageTelehub(Client(infos), Invoice, Agent, word,
                fromArm ? armId : rootId);
        infos.Clear();
        saves = 0;

        if (hub is not null)
        {
            if (c.After is "move" or "move-turn")
                hub.RootPart.GroupPosition = Moved;
            if (c.After is "turn" or "move-turn")
                hub.RootPart.RotationOffset = Turned;
            if (c.After == "remove")
                // The same graph removal a delete performs (Scene.cs 2971), with
                // the database record kept: `SceneGraph.DeleteSceneObject` removes
                // the entity at 598 and the group is marked deleted, so both the
                // uuid and the local-id lookups answer null afterwards.
                scene.UnlinkSceneObject(hub, true);
        }

        uint param1 = c.Command == "spawnpoint remove" ? c.Index
            : c.Part == "arm" ? armId
            : c.Part == "beacon" ? beaconId
            : c.Part == "beacon-child" ? beaconArmId
            : c.Part == "absent" ? AbsentPart
            : rootId;

        string thrown = null;
        try
        {
            module.HandleOnEstateManageTelehub(Client(infos), Invoice, Agent, c.Command, param1);
        }
        catch (Exception error)
        {
            thrown = error.GetType().Name;
        }

        return new
        {
            replied = infos.Count > 0,
            infos,
            saves,
            telehub_object = settings.TelehubObject.ToString(),
            spawn_points = settings.l_SpawnPoints
                .Select(sp => new Offset(sp.Yaw, sp.Pitch, sp.Distance)).ToArray(),
            thrown,
        };
    }

    /// The commands a case runs before its recorded one, and for each whether it
    /// addresses the linked child rather than the root. `connect-add-arm` is the
    /// only prelude that leaves a spawn point the reply turns into a direction
    /// that is not the origin, because a spawn point added from the root has a
    /// zero offset (docs/found/Q743.md).
    static IEnumerable<(string Word, bool FromArm)> PreludeWords(Case c) => c.Prelude switch
    {
        "none" => [],
        "connect" => [("connect", false)],
        "connect-add-arm" => [("connect", false), ("spawnpoint add", true)],
        _ => throw new InvalidOperationException("unknown prelude: " + c.Prelude),
    };

    static object ObserveConversion(Conversion c)
    {
        var pos = Vec3(c.Pos);
        var rot = Quat(c.Rot);
        var point = Vec3(c.Point);
        var stored = new SpawnPoint { Yaw = c.Yaw, Pitch = c.Pitch, Distance = c.Distance };

        var set = new SpawnPoint();
        set.SetLocation(pos, rot, point);

        return new
        {
            set = new Offset(set.Yaw, set.Pitch, set.Distance),
            get = Vec(stored.GetLocation(pos, rot)),
        };
    }

    /// A fresh proxy per call, because the recording is per case and the prelude
    /// must not leave its replies in the list the recorded command appends to.
    static IClientAPI Client(List<Info> infos) => InputProxy.For<IClientAPI>((method, a) => method switch
    {
        "get_AgentId" => Agent,
        "SendTelehubInfo" => Record(infos, a),
        _ when method.StartsWith("add_", StringComparison.Ordinal) => null,
        _ => throw Unexpected(method),
    });

    static object Record(List<Info> infos, object[] a)
    {
        string name = (string)a[1];
        infos.Add(new Info(
            ((UUID)a[0]).ToString(),
            name,
            Utils.StringToBytes(name),
            Vec((Vector3)a[2]),
            Quat((Quaternion)a[3]),
            ((List<Vector3>)a[4]).Select(Vec).ToArray()));
        return null;
    }

    static Vector3 Vec3(float[] v) => new(v[0], v[1], v[2]);

    static Quaternion Quat(float[] v) => new(v[0], v[1], v[2], v[3]);

    static float[] Vec(Vector3 v) => [v.X, v.Y, v.Z];

    static float[] Quat(Quaternion q) => [q.X, q.Y, q.Z, q.W];

    static Exception Unexpected(string method) =>
        new InvalidOperationException("unexpected fixture input: " + method);
}

// Only viewer inputs are supplied. Unknown calls fail generation.
public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;
    public static T For<T>(Func<string, object[], object> read) where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }
    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}