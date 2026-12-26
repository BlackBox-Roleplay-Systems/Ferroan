// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// detected-identity.txt: Q493's P4.G11.1 detected identity row — the eight
// `llDetected*` identity getters (`LSLSystemAPI.cs` 5214-5217, 5222-5246,
// 5247, 5265-5275 and 21714-21725 at Pin10 7dbaf74dd6) over the detect record
// `GetDetect` (5196-5199) reads and `InvalidDetect()` (5207-5214) answers for
// an index past the count. Two runs, each on its own harness, its own prim and
// its own item: an avatar's touch through the scene's own grab path, and a
// collision with two objects the scene holds.
//
// The file's lines read:
//
//   pin <revision>            the revision the run recorded at.
//   engine <name>             the engine every section ran on.
//   script <name> <sha256>    each script's source hash, tied to the .lsl.
//   toucher <id> at <pos>     the avatar the touch section grabs with.
//   section <name>            a run's own body, below.
//   prim <uuid> owner <id> at <pos> host-group <uuid>
//                             the run's prim, its owner, its place and the
//                             group `m_host.GroupID` (5228) reads.
//   collider <i> <uuid> name <name> owner <id> group <uuid> link <n> rezzer <uuid>
//                             the collider the collision posts carry, in the
//                             order the post carries them, with the rezzer the
//                             pin's own lookup answers for its key: the part
//                             the scene holds (`GetSceneObjectPart`,
//                             `SceneGraph.cs` 1316-1336) and its
//                             `ParentGroup.RezzerID`, the root part's
//                             (`SceneObjectGroup.cs` 2055-2059), or the zero
//                             key where the scene holds no such part or the
//                             part has no group (`LSLSystemAPI.cs` 5271-5274).
//                             `IdentityRezzerOf` measures the pair off the
//                             scene, because the post carries no rezzer.
//   event <TYPE> ran|dropped  the tap's trace.
//   detect <TYPE> <count>     the array the event was posted with; 0 is the
//                             engine's empty array and `null` its absence.
//   record <i> key <k> owner <o> group <g> type <t> linknum <n> name <hex>
//              damage <a> <dt> <od>
//                             one record's identity fields. The name is hex
//                             because an avatar's is two names with a space
//                             between them (`Helpers.cs` 200) and a space
//                             would split a whitespace-separated line; the
//                             damage triple is `DetectVariables`' own three
//                             (`DetectVariables.cs` 306-310), zero outside a
//                             damage event, which is what tells the empty list
//                             `llDetectedDamage` answers at 21720 from a list
//                             of three zeroes.
//   said <channel> <hex>      one chat line the script made, hex-encoded.
//   queue <n>                 what the tap's queue holds when the section ends.
//
// The two cases the row names are told apart by more than one field, which is
// what keeps a wrong implementation from matching: the touch's name is the
// avatar's two names and its key, owner and group the toucher's, while the
// collision's are the collider's; the collision's first record is a child part,
// so its link number is 1 and not 0; its two colliders stand in two different
// groups against one host group, so `llDetectedGroup` answers 1 and 0 in one
// run; the first collider's linkset has a rezzer and the second's another, so
// `llDetectedRezzer` answers two different non-nil keys where the touch — an
// agent's key, no part under it — answers the nil key; and `llDetectedDamage`
// answers the empty list in every section, the record's three damage fields
// being zero there. The sensor-hit case the row also names needs Q242's sensors
// and is recorded as pending in docs/found/Q493.md, not here.
//
// The Rust compare is crates/ferroan-scene/src/frame/tests/
// detected_identity_replay.rs.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class DetectedIdentitySet : RecordingSet
    {
        public override string Name => "detected-identity";

        public override string Record(string revision, bool yengine) =>
            RunDetectedIdentity(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("detected-identity.lsl", DetectedIdentityScript) };
    }

    // ── The row's own ids, none of them another set's ────────────────────────

    /// The avatar the touch section grabs with. The scene knows it as a
    /// presence, so `BuildTouchDetectParams` takes the `Populate` path
    /// (`PhloxEngine.cs` 1171-1174) and the record's key and owner are its
    /// agent id (`Helpers.cs` 202).
    private static readonly UUID IdentityToucherId = new("00000000-0000-0000-0000-000000007777");
    private static readonly Vector3 IdentityToucherAt = new(12.5f, 45f, 23f);

    // Each section's own prim uuid and its own script item, so no two sections
    // share the asset the loader's bytecode cache is keyed on.
    private static readonly UUID IdentityPrimTouch = new("00000000-0000-0000-0000-000000004931");
    private static readonly UUID IdentityPrimCollide = new("00000000-0000-0000-0000-000000004932");
    private static readonly Vector3 IdentityPrimAt = new(12.5f, 40f, 23f);

    // The collision's two colliders, both parts the scene holds, so
    // `Populate(scene, obj)` runs its object branch (`Helpers.cs` 285-303) and
    // the record carries what physics reported. The first is a child of a
    // two-part linkset, which is what gives the run a non-zero link number and
    // a group's rezzer to read.
    private static readonly UUID IdentityColliderRoot = new("00000000-0000-0000-0000-000000004933");
    private static readonly UUID IdentityColliderChild = new("00000000-0000-0000-0000-000000004934");
    private static readonly UUID IdentityOtherRoot = new("00000000-0000-0000-0000-000000004935");
    private const string IdentityColliderName = "ColliderBox";
    private const string IdentityColliderChildName = "ColliderChild";
    private const string IdentityOtherName = "OtherBox";
    private static readonly UUID IdentityColliderOwner = new("00000000-0000-0000-0000-000000009995");
    private static readonly UUID IdentityOtherOwner = new("00000000-0000-0000-0000-000000009996");
    private static readonly UUID IdentityGroup = new("00000000-0000-0000-0000-000000009991");
    private static readonly UUID IdentityOtherGroup = new("00000000-0000-0000-0000-000000009992");
    private static readonly UUID IdentityRezzer = new("00000000-0000-0000-0000-000000009993");
    private static readonly UUID IdentityOtherRezzer = new("00000000-0000-0000-0000-000000009994");

    // The first collider's child part's own rezzer, which is not its linkset's.
    // The pin's `SceneObjectGroup.RezzerID` setter writes the root part only
    // (`SceneObjectGroup.cs` 2055-2059, `set { m_rootPart.RezzerID = value; }`),
    // so a child's own `RezzerID` can differ from the one its group answers, and
    // the body reads the group's (`LSLSystemAPI.cs` 5271-5274, through
    // `ParentGroup.RezzerID`). The recording carries the linkset's; a handler
    // answering the part the record's key found would answer this one instead,
    // which is what tells the two readings apart.
    private static readonly UUID IdentityColliderChildRezzer =
        new("00000000-0000-0000-0000-000000009997");
    private static readonly Vector3 IdentityColliderAt = new(20f, 40f, 23f);
    private static readonly Vector3 IdentityOtherAt = new(30f, 40f, 23f);

    /// The one script both sections run: `state_entry` reads the eight before
    /// any event has carried a detect array, which is the pin's
    /// `RunningEvent`-without-`DetectVars` state and `GetDetect`'s invalid
    /// record, and each event reads them at the record it was posted with and
    /// then one index past the count.
    ///
    /// The reader is a global function and not a state member, because the
    /// engine's own grammar puts user functions at global scope: `globalStmt`
    /// is `varDecl | funcDef | stateDef` and `stateBlockContent` is `eventDef`
    /// alone (`Source/InWorldz.Phlox/grammar/LSL.g4` 38-41, 49-59, at Pin10
    /// 7dbaf74dd6), so a declaration inside a state is parsed as an event and
    /// refused as `Unknown LSL event`. `Variables.cs`'s `report` is the same
    /// shape. The call inside it reads the running event's array whatever the
    /// depth, since `GetDetect` reads `ScriptState.RunningEvent`.
    ///
    /// The three `key` reads are cast and the five that are not, because
    /// Ferroan's engine refuses `string + key` and the pin's does not: the bare
    /// form stops the run with `Invalid operator: string + key` on each of the
    /// three lines, and the cast changes no answer, since a key concatenated
    /// into a string is the key's text either way. The gap is the engine's and
    /// not this row's, and docs/found/Q493.md carries it with the measurement.
    //
    // Named `DetectedIdentityScript`, not `IdentityScript`: every set is one
    // `partial class Program`, and Q495's `Sets/IdentityGetters.cs` 313 holds a
    // `IdentityScript(...)` method there, so the bare name is CS0102. Q810.
    private const string DetectedIdentityScript =
        "IdentityRead(string tag, integer n)\n"
        + "{\n"
        + "    llSay(0, tag + \" name \" + llDetectedName(n));\n"
        + "    llSay(0, tag + \" key \" + (string)llDetectedKey(n));\n"
        + "    llSay(0, tag + \" owner \" + (string)llDetectedOwner(n));\n"
        + "    llSay(0, tag + \" type \" + (string)llDetectedType(n));\n"
        + "    llSay(0, tag + \" group \" + (string)llDetectedGroup(n));\n"
        + "    llSay(0, tag + \" linknum \" + (string)llDetectedLinkNumber(n));\n"
        + "    llSay(0, tag + \" rezzer \" + (string)llDetectedRezzer(n));\n"
        + "    list dmg = llDetectedDamage(n);\n"
        + "    integer dn = llGetListLength(dmg);\n"
        + "    llSay(0, tag + \" damage n \" + (string)dn);\n"
        + "    if (dn > 0)\n"
        + "    {\n"
        + "        llSay(0, tag + \" damage 0 \" + (string)llList2Float(dmg, 0));\n"
        + "        llSay(0, tag + \" damage 1 \" + (string)llList2Integer(dmg, 1));\n"
        + "        llSay(0, tag + \" damage 2 \" + (string)llList2Float(dmg, 2));\n"
        + "    }\n"
        + "}\n"
        + "\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        IdentityRead(\"start\", 0);\n"
        + "    }\n"
        + "    touch_start(integer num_detected)\n"
        + "    {\n"
        + "        llSay(0, \"touch n \" + (string)num_detected);\n"
        + "        IdentityRead(\"touch\", 0);\n"
        + "        IdentityRead(\"far\", 1);\n"
        + "    }\n"
        + "    collision_start(integer num_detected)\n"
        + "    {\n"
        + "        llSay(0, \"collide n \" + (string)num_detected);\n"
        + "        IdentityRead(\"collide\", 0);\n"
        + "        IdentityRead(\"one\", 1);\n"
        + "        IdentityRead(\"far\", 2);\n"
        + "    }\n"
        + "}\n";

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunDetectedIdentity(string revision, bool yengine)
    {
        using var touch = DetectedIdentityHarness(yengine);
        string touched = RunIdentityTouchSection(touch);
        using var collide = DetectedIdentityHarness(yengine);
        string collided = RunIdentityCollisionSection(collide);
        Require(touch.Engine.Name == collide.Engine.Name,
            "the detected-identity sections ran on different engines");
        Require(collide.Engine.Name == "InWorldz.Phlox",
            "the detected-identity run engine is " + collide.Engine.Name);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + collide.Engine.Name);
        Line(sb, "script identity "
             + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(DetectedIdentityScript))));
        Line(sb, "toucher " + IdentityToucherId + " at " + V(IdentityToucherAt));
        sb.Append(touched);
        sb.Append(collided);
        return sb.ToString();
    }

    /// A harness for the identity run: the chat throttle off, as the touch and
    /// pose runs' are.
    ///
    /// Named `DetectedIdentityHarness`, not `IdentityHarness`: every set is one
    /// `partial class Program`, and Q495's `Sets/IdentityGetters.cs` 439 holds
    /// an `IdentityHarness(bool)` method there, so the bare name is CS0111.
    /// Q810.
    private static SchedulerHarness DetectedIdentityHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"),
            withYEngine: yengine);
        RequireEngines(h, yengine);
        return h;
    }

    /// A prim of the run, at the place its record line names and with the group
    /// `m_host.GroupID` reads.
    private static SceneObjectPart IdentityPrim(SchedulerHarness h, UUID uuid)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "Prim",
            UUID = uuid,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = IdentityPrimAt;
        if (Vector3.Distance(group.AbsolutePosition, IdentityPrimAt) > 0.01f)
        {
            throw new InvalidOperationException(
                "the prim is at " + V(group.AbsolutePosition) + ", not " + V(IdentityPrimAt));
        }
        return part;
    }

    /// Rez the one script and pump its `state_entry`, which is the section's
    /// first nine says and the row's one reading that runs before any event has
    /// carried a detect array.
    private static (UUID Item, EventTap Tap) IdentityStart(SchedulerHarness h, SceneObjectPart part)
    {
        UUID item = h.RezScriptInto(part, DetectedIdentityScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY)
                               && h.RunStateOf(item) == "Waiting", Cap))
        {
            throw new InvalidOperationException(
                "the identity script did not finish state_entry: " + IdentityFailure(h, part, item));
        }
        return (item, tap);
    }

    /// <summary>
    /// Everything the harness's own diagnose leaves out, for the row author when
    /// a load never lands: whether a load was posted for this item at all and what
    /// its compile said, and whether the scene and the part's inventory hold the
    /// part and the item.
    /// </summary>
    private static string IdentityFailure(SchedulerHarness h, SceneObjectPart part, UUID item)
        => h.Diagnose(item)
           + DiagnoseLoader(h.Loader, item)
           + $" localId={part.LocalId}"
           + $" byLocal={(h.Scene.GetSceneObjectPart(part.LocalId) is null ? "null" : "held")}"
           + $" byUuid={(h.Scene.GetSceneObjectPart(part.UUID) is null ? "null" : "held")}"
           + $" parent={(part.ParentGroup is null ? "null" : "held")}"
           + $" inv={(part.Inventory is null
                      ? "null"
                      : part.Inventory.GetInventoryItem(item) is null ? "no-item" : "item")}"
           + $" status={h.StatusOf(item)}";

    /// The touch section: an avatar grabs the prim through the scene's own
    /// grab path, so the engine builds the detect record itself
    /// (`BuildTouchDetectParams` and `ConvertDetectParams`, `PhloxEngine.cs`
    /// 1168-1186 and 2477-2510).
    private static string RunIdentityTouchSection(SchedulerHarness h)
    {
        SceneObjectPart part = IdentityPrim(h, IdentityPrimTouch);
        // The host's group is the zero key here, which is what the touch
        // record's own group is — the harness's mock client answers
        // `ActiveGroupId` unconditionally and its setter is empty
        // (`Tests/OpenSim.Tests.Common/Mock/TestClient.cs` 409-413) — so
        // `llDetectedGroup` answers 1 in this section and 0 and 1 in the
        // collision's, and the comparison is measured both ways.
        part.GroupID = UUID.Zero;

        var presence = SceneHelpers.AddScenePresence(h.Scene, IdentityToucherId);
        presence.AbsolutePosition = IdentityToucherAt;
        if (Vector3.Distance(presence.AbsolutePosition, IdentityToucherAt) > 0.01f)
        {
            throw new InvalidOperationException(
                "toucher " + IdentityToucherId + " is at " + V(presence.AbsolutePosition)
                + ", not " + V(IdentityToucherAt));
        }
        var toucher = (TestClient)presence.ControllingClient;

        var (item, tap) = IdentityStart(h, part);
        var surface = new SurfaceTouchEventArgs
        {
            FaceIndex = 2,
            STCoord = new Vector3(0.25f, 0.75f, 0f),
            UVCoord = new Vector3(0.5f, 0.25f, 0f),
        };
        h.Scene.EventManager.TriggerObjectGrab(
            part.LocalId, part.LocalId, Vector3.Zero, toucher, surface);
        LanesDrained(h.Engine);
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.TOUCH_START)
                               && h.RunStateOf(item) == "Waiting", Cap))
        {
            throw new InvalidOperationException(
                "the touch did not finish: " + IdentityFailure(h, part, item));
        }
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        if (h.RunStateOf(item) != "Waiting")
        {
            throw new InvalidOperationException("the identity script is " + h.RunStateOf(item));
        }
        return IdentityBody(h, tap, "touch", part, null);
    }

    /// The collision section: two colliders the scene holds, posted through the
    /// region's own collision trigger, so `FilteredColliders` builds one record
    /// per collider (`PhloxEngine.cs` 1257-1276) and the post carries two.
    private static string RunIdentityCollisionSection(SchedulerHarness h)
    {
        SceneObjectPart part = IdentityPrim(h, IdentityPrimCollide);
        part.GroupID = IdentityGroup;

        // The first collider: a child of a two-part linkset, owned by one agent
        // and rezzed by another, in the host's own group.
        SceneObjectGroup first = IdentityLinkset(
            h, IdentityColliderRoot, IdentityColliderChild, IdentityColliderName,
            IdentityColliderChildName, IdentityColliderOwner, IdentityRezzer,
            IdentityColliderChildRezzer, IdentityGroup, IdentityColliderAt);
        // The second: a single part, another owner, another rezzer and another
        // group, which is what answers 0 where the first answers 1.
        SceneObjectPart other = IdentitySingle(
            h, IdentityOtherRoot, IdentityOtherName, IdentityOtherOwner, IdentityOtherRezzer,
            IdentityOtherGroup, IdentityOtherAt);

        var (item, tap) = IdentityStart(h, part);
        ColliderArgs args = IdentityColliders(first, other);
        h.Scene.EventManager.TriggerScriptCollidingStart(part.LocalId, args);
        LanesDrained(h.Engine);
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.COLLISION_START)
                               && h.RunStateOf(item) == "Waiting", Cap))
        {
            throw new InvalidOperationException(
                "the collision did not finish: " + IdentityFailure(h, part, item));
        }
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        if (h.RunStateOf(item) != "Waiting")
        {
            throw new InvalidOperationException("the identity script is " + h.RunStateOf(item));
        }
        return IdentityBody(h, tap, "collision", part, args);
    }

    /// A two-part linkset the scene holds, with a group of its own, the root's
    /// rezzer and the child's own — the two are not the same, which is what
    /// tells the pin's `ParentGroup.RezzerID` read from the part's own. Both are
    /// set after the link, because linking can carry the root's across.
    private static SceneObjectGroup IdentityLinkset(
        SchedulerHarness h, UUID rootUuid, UUID childUuid, string rootName, string childName,
        UUID owner, UUID rezzer, UUID childRezzer, UUID group, Vector3 at)
    {
        var root = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = rootName,
            UUID = rootUuid,
            Scale = Vector3.One,
        };
        var child = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = childName,
            UUID = childUuid,
            Scale = Vector3.One,
        };
        var groupObject = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(groupObject, false);
        groupObject.AbsolutePosition = at;
        var childGroup = new SceneObjectGroup(child);
        h.Scene.AddNewSceneObject(childGroup, false);
        groupObject.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        root.GroupID = group;
        root.RezzerID = rezzer;
        child.GroupID = group;
        child.RezzerID = childRezzer;
        Require(child.RezzerID != groupObject.RezzerID,
            "the child's own rezzer is its linkset's, so the recording cannot tell the two reads apart");
        Require(groupObject.RezzerID == rezzer,
            "the linkset does not answer the root's rezzer");
        return groupObject;
    }

    /// A single-part object the scene holds, with a rezzer and a group of its own.
    private static SceneObjectPart IdentitySingle(
        SchedulerHarness h, UUID uuid, string name, UUID owner, UUID rezzer, UUID group, Vector3 at)
    {
        var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
            Scale = Vector3.One,
        };
        var groupObject = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(groupObject, false);
        groupObject.AbsolutePosition = at;
        part.GroupID = group;
        part.RezzerID = rezzer;
        return part;
    }

    /// The collider arguments the trigger carries, in the order the post carries
    /// them: the linkset's child first, so the run's link number is 1 and not 0,
    /// and the single part second.
    private static ColliderArgs IdentityColliders(SceneObjectGroup first, SceneObjectPart other)
    {
        var args = new ColliderArgs();
        args.Colliders.Add(new DetectedObject
        {
            keyUUID = IdentityColliderChild,
            ownerUUID = IdentityColliderOwner,
            groupUUID = IdentityGroup,
            posVector = IdentityColliderAt,
            rotQuat = Quaternion.Identity,
            velVector = Vector3.Zero,
            nameStr = IdentityColliderChildName,
            colliderType = 0,
            linkNumber = 1,
        });
        args.Colliders.Add(new DetectedObject
        {
            keyUUID = other.UUID,
            ownerUUID = IdentityOtherOwner,
            groupUUID = IdentityOtherGroup,
            posVector = IdentityOtherAt,
            rotQuat = Quaternion.Identity,
            velVector = Vector3.Zero,
            nameStr = IdentityOtherName,
            colliderType = 0,
            linkNumber = 0,
        });
        return args;
    }

    /// <summary>
    /// The rezzer the scene answers for a key, through the pin's own lookup:
    /// `World?.GetSceneObjectPart(detKey)` and its `ParentGroup.RezzerID`,
    /// which is the root part's (`SceneObjectGroup.cs` 2055-2059), and the zero
    /// key when the scene holds no such part or the part has no group
    /// (`LSLSystemAPI.cs` 5271-5274).
    /// </summary>
    private static string IdentityRezzerOf(SchedulerHarness h, UUID key)
    {
        SceneObjectPart part = h.Scene.GetSceneObjectPart(key);
        return part?.ParentGroup != null
            ? part.ParentGroup.RezzerID.ToString()
            : UUID.Zero.ToString();
    }

    /// One section's body: its prim line, its events, the records they were
    /// posted with, and every say the run made.
    private static string IdentityBody(
        SchedulerHarness h, EventTap tap, string section, SceneObjectPart part, ColliderArgs colliders)
    {
        var sb = new StringBuilder();
        Line(sb, "section " + section);
        // The host's own group, measured off the part the script belongs to and
        // not off the constant the run set: `m_host.GroupID` (5228) is what
        // `llDetectedGroup` compares the record's group with.
        Line(sb, "prim " + part.UUID + " owner " + part.OwnerID + " at " + V(part.AbsolutePosition)
             + " host-group " + part.GroupID);
        if (colliders != null)
        {
            for (int i = 0; i < colliders.Colliders.Count; i++)
            {
                DetectedObject collider = colliders.Colliders[i];
                Line(sb, "collider " + i + " " + collider.keyUUID + " name " + collider.nameStr
                     + " owner " + collider.ownerUUID + " group " + collider.groupUUID
                     + " link " + collider.linkNumber
                     + " rezzer " + IdentityRezzerOf(h, collider.keyUUID));
            }
        }
        foreach (string e in tap.Log) Line(sb, "event " + e);
        foreach (Done done in tap.Dones)
        {
            // An absent array and the engine's empty array are different
            // states, as the detect set's own comment says; never write one as
            // the other.
            string count = done.Evt.DetectVars == null
                ? "null"
                : done.Evt.DetectVars.Length.ToString(CultureInfo.InvariantCulture);
            Line(sb, "detect " + done.Type + " " + count);
            DetectVariables[] vars = done.Evt.DetectVars ?? Array.Empty<DetectVariables>();
            for (int i = 0; i < vars.Length; i++)
            {
                DetectVariables v = vars[i];
                Line(sb, "record " + i
                     + " key " + (v.Key ?? "(null)")
                     + " owner " + (v.Owner ?? "(null)")
                     + " group " + (v.Group ?? "(null)")
                     + " type " + v.Type
                     + " linknum " + v.LinkNumber
                     + " name " + Hex(Encoding.UTF8.GetBytes(v.Name ?? string.Empty))
                     + " damage " + F(v.Damage) + " " + v.DamageType
                     + " " + F(v.OriginalDamage));
            }
        }
        foreach (var (channel, message) in h.SaidOn)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }
}