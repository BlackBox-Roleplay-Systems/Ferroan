// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Records what the pinned ArchiveReadRequest.LoadObjects does to a scene, so
// Ferroan's oar/objects.rs can be compared against the reference's own output
// rather than against a reading of its source.
//
// The oracle builds each object with the pin's SceneObjectPart and
// SceneObjectGroup, writes it with SceneObjectSerializer.ToXml2Format, and hands
// the resulting XML2 strings to LoadObjects, which is protected and is reached by
// reflection the way tools/oar-owners-oracle reaches ModifySceneObject. The scene
// is a FixtureScene over Scene(RegionInfo), the constructor a bare region uses.
//
// LoadObjects gives every part a fresh random uuid (SceneObjectGroup.ResetIDs), so
// no recorded uuid can repeat between two runs. What the fixture records is
// therefore the pin's own observable state with the random ids replaced by
// relations and by the ids the archive carried: SceneObjectPart.ResetIDs keeps no
// old uuid, but TaskInventoryItem.ResetIDs stores the archived id in OldItemID, so
// an item's new id maps back exactly, and parts map back by their order, which
// both parsers read out of the same document. The counters are the pin's own log
// lines, captured through LoggerProvider.LoggerFactory, which ArchiveReadRequest's
// static m_log resolves lazily and therefore picks up once this program sets it.

using System.Reflection;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
// TarArchiveWriter and ArchiveConstants, the pin's own tar writer and the member
// path constants, which is what the DearchiveRegion observation feeds the request.
using OpenSim.Framework.Serialization;
using OpenSim.Region.CoreModules.World.Archiver;
using OpenSim.Region.CoreModules.World.Serialiser;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.Framework.Scenes.Serialization;
using OpenSim.Services.Interfaces;

namespace Ferroan.OarObjectsOracle;

static class Program
{
    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID EstateOwner = Id("e1");
    /// <summary>
    /// A second known account. No case passes `--default-user`, so the request's
    /// constructor takes the estate owner as the default and this one is only ever
    /// a row the user account service can answer with.
    /// </summary>
    static readonly UUID DefaultUser = Id("d1");
    static readonly UUID Local1 = Id("a1");
    static readonly UUID Stranger1 = Id("b1");
    static readonly UUID Stranger2 = Id("b2");
    static readonly UUID Stranger3 = Id("b3");
    static readonly UUID Group1 = Id("f1");
    /// <summary>A telehub id no member of the archive carries, for the missing-telehub case.</summary>
    static readonly UUID MissingTelehub = Id("deaf");

    /// <summary>
    /// The <see cref="Case.TelehubObject"/> value that seeds <see cref="MissingTelehub"/>
    /// instead of an object's own archived root.
    /// </summary>
    const string TelehubMissing = "no-such-object";

    // Accounts the user account service holds in Scope. Stranger1 to Stranger3 are
    // deliberately absent, so an object they own is an owner the target grid does
    // not know.
    static readonly UUID[] Users = [EstateOwner, DefaultUser, Local1];
    static readonly UUID[] Groups = [Group1];

    /// <summary>The region every case loads into.</summary>
    const uint RegionSize = 256;

    /// <summary>
    /// The member name that stands for a document <c>FromXml2Format</c> answers no
    /// group for.
    /// </summary>
    const string Unreadable = "unreadable-member";

    /// <summary>
    /// What that member holds. It is not well-formed XML, so the reader's own catch
    /// takes it and returns null, which is what <c>LoadObjects</c> then
    /// dereferences. The fixture records it so the Rust side loads the same bytes.
    /// </summary>
    const string UnreadableXml = "<not well-formed xml";

    /// <summary>
    /// The rotation the pin builds with its own OpenMetaverse library, in degrees,
    /// converted exactly as <c>LoadObjects</c> converts it: a double
    /// <c>MathF.PI * degrees / 180f</c> cast to float, then
    /// <c>Quaternion.CreateFromAxisAngle(0, 0, 1, radians)</c>.
    /// </summary>
    static Quaternion ZRotation(float degrees)
    {
        double radians = MathF.PI * degrees / 180f;
        return Quaternion.CreateFromAxisAngle(0, 0, 1, (float)radians);
    }

    sealed record Case(
        string Name,
        string[] Members,
        bool Merge = false,
        bool MergeReplace = false,
        float Rotation = 0f,
        Vector3 Displacement = default,
        Vector3? BoundingOrigin = null,
        Vector3? BoundingSize = null,
        /// <summary>
        /// The object whose archived root id the case seeds as the live telehub, by
        /// name rather than by uuid, so the seed cannot drift from the document it
        /// names. <see cref="MissingTelehub"/> is the name for an id no member
        /// carries, which is what the missing-telehub case needs.
        /// </summary>
        string TelehubObject = null,
        SpawnPoint[] SpawnPoints = null,
        string[] SeedLive = null,
        bool LookupAliases = false,
        bool NoDefaultUser = false);

    static readonly Case[] Cases =
    [
        // The baseline: every object, no options, an empty scene.
        new("plain", ["linkset", "telehub", "unknown-owner", "north", "west", "centre"]),
        // The rotation branch on its own, at 90 degrees about the incoming
        // region's centre, on an object away from that centre and on a linkset
        // whose root already carries a rotation, so the product is visible.
        new("rotation-90", ["centre", "linkset"], Rotation: 90f),
        // All three placement rules in one load, as the row asks: a non-zero
        // rotation, a bounding cube and a displacement.
        new("rotation-bounding-displacement", ["centre", "linkset", "north"],
            Rotation: 45f,
            BoundingOrigin: new Vector3(0, 0, -100),
            BoundingSize: new Vector3(256, 256, 51_100),
            Displacement: new Vector3(-100, 0, 0)),
        // The bounding cube alone, sized so that one member falls outside it.
        new("bounding-cube-skips", ["north", "centre"],
            BoundingOrigin: new Vector3(0, 0, -100),
            BoundingSize: new Vector3(128, 128, 51_100)),
        // The displacement clip alone: one member leaves the region and is
        // skipped, the other stays inside.
        new("displacement-clip", ["north", "west"], Displacement: new Vector3(-100, 0, 0)),
        // A merge over an object the scene already holds: the member is skipped
        // and the live object survives.
        new("merge-skip", ["linkset", "centre"], Merge: true, SeedLive: ["linkset"]),
        // The same load with --mergeReplaceObjects: the live object is deleted
        // and the archived one takes its place, which is the case where the pin's
        // ignoredObjects subtraction goes negative.
        new("merge-replace", ["linkset", "centre"], Merge: true, MergeReplace: true,
            SeedLive: ["linkset"]),
        // Two members carrying the same archived id. The collision test reads the
        // archived id and the placement keys on the new one, so both place.
        new("merge-duplicate-archived-id", ["linkset", "linkset"], Merge: true),
        // A telehub object: the live telehub id is an archived root, so the load
        // takes the live id, saves the region settings once, and points the
        // telehub at the placed object.
        new("telehub", ["telehub", "centre"], TelehubObject: "telehub",
            SpawnPoints: [new SpawnPoint { Yaw = 0.5f, Pitch = 0.25f, Distance = 12f }]),
        // A telehub no loaded object matches: the pin warns, zeroes the telehub
        // and clears the spawn points with no save.
        new("telehub-missing", ["centre"], TelehubObject: TelehubMissing,
            SpawnPoints: [new SpawnPoint { Yaw = 0.5f, Pitch = 0.25f, Distance = 12f }]),
        // An owner, a creator and a last owner the grid does not know, so
        // ModifySceneObject's rewrite has something to fall back on.
        new("unknown-owner", ["unknown-owner"]),
        // An unreadable member in the middle of the archive. The load ends there
        // and the object placed before it stays placed.
        new("unreadable-in-the-middle", ["centre", Unreadable, "linkset"]),
        // The same under --merge, where the null is dereferenced one line earlier.
        new("unreadable-under-merge", ["centre", Unreadable, "linkset"], Merge: true),
    ];

    static SceneObjectPart Part(UUID uuid, string name, Vector3 position, Quaternion rotation,
        Vector3 offset, UUID owner, UUID creator, string creatorData, UUID lastOwner, UUID group)
    {
        return new SceneObjectPart(owner, PrimitiveBaseShape.CreateBox(), position, rotation, offset)
        {
            UUID = uuid,
            Name = name,
            CreatorID = creator,
            CreatorData = creatorData ?? string.Empty,
            OwnerID = owner,
            LastOwnerID = lastOwner,
            GroupID = group,
            // The constructor reads the clock. A fixed date keeps the fixture repeatable.
            CreationDate = 1700000000,
        };
    }

    static void Item(SceneObjectPart part, UUID itemId, string name, InventoryType invType, UUID owner,
        UUID creator, UUID group)
    {
        part.TaskInventory.Add(itemId, new TaskInventoryItem
        {
            ItemID = itemId,
            Name = name,
            AssetID = Id("ab" + itemId.ToString()[^4..]),
            Type = (int)invType,
            InvType = (int)invType,
            CreatorID = creator,
            CreatorData = string.Empty,
            OwnerID = owner,
            LastOwnerID = owner,
            GroupID = group,
            ParentPartID = part.UUID,
            ParentID = part.UUID,
            CreationDate = 1700000000,
        });
    }

    /// <summary>
    /// The six documents every case loads from, in the order the object map names
    /// them: a three-part linkset whose root carries a script and a notecard, a
    /// telehub, an object the grid does not know the owner of, and three single
    /// parts placed so the rotation, bounding and displacement rules each have an
    /// object to act on.
    /// </summary>
    static Dictionary<string, string> ObjectXml()
    {
        var objects = new Dictionary<string, string>();

        var root = Part(Id("1001"), "linkset", new Vector3(80, 80, 25), Quaternion.Identity,
            Vector3.Zero, Local1, Local1, null, Local1, Group1);
        Item(root, Id("2001"), "script", InventoryType.LSL, Local1, Local1, Group1);
        Item(root, Id("2002"), "note", InventoryType.Notecard, Local1, Local1, Group1);
        var linkset = new SceneObjectGroup(root);
        var child1 = Part(Id("1002"), "linkset-1", new Vector3(80, 80, 25), Quaternion.Identity,
            Vector3.UnitX, Local1, Local1, null, Local1, Group1);
        var child2 = Part(Id("1003"), "linkset-2", new Vector3(80, 80, 25), Quaternion.Identity,
            Vector3.UnitY, Local1, Local1, null, Local1, Group1);
        Item(child2, Id("2003"), "child-script", InventoryType.LSL, Stranger1, Local1, UnknownGroup());
        linkset.AddPart(child1);
        linkset.AddPart(child2);
        objects["linkset"] = SceneObjectSerializer.ToXml2Format(linkset);

        objects["telehub"] = SceneObjectSerializer.ToXml2Format(new SceneObjectGroup(Part(
            Id("1004"), "telehub", new Vector3(128, 128, 30), ZRotation(90), Vector3.Zero,
            EstateOwner, EstateOwner, null, EstateOwner, UUID.Zero)));

        objects["unknown-owner"] = SceneObjectSerializer.ToXml2Format(new SceneObjectGroup(Part(
            Id("1005"), "unknown-owner", new Vector3(32, 200, 22), Quaternion.Identity, Vector3.Zero,
            Stranger1, Stranger2, "http://hg.example:8002;No Slash", Stranger3, UnknownGroup())));

        objects["north"] = Single(Id("1006"), "north", new Vector3(200, 128, 22));
        objects["west"] = Single(Id("1007"), "west", new Vector3(24, 200, 22));
        objects["centre"] = SceneObjectSerializer.ToXml2Format(new SceneObjectGroup(Part(
            Id("1008"), "centre", new Vector3(64, 64, 22), ZRotation(45), Vector3.Zero,
            Local1, Local1, null, Local1, Group1)));

        return objects;
    }

    static string Single(UUID uuid, string name, Vector3 position) =>
        SceneObjectSerializer.ToXml2Format(new SceneObjectGroup(
            Part(uuid, name, position, Quaternion.Identity, Vector3.Zero, Local1, Local1, null,
                Local1, Group1)));

    static UUID UnknownGroup() => Id("f9");

    sealed class FixtureScene(RegionInfo info) : Scene(info)
    {
        protected override IConfigSource GetConfig() => new IniConfigSource();
    }

    /// <summary>
    /// A bare region with the modules a load reads off it, and a list the service
    /// proxies record into. Both observations use it: the direct <c>LoadObjects</c>
    /// run and the <c>DearchiveRegion</c> run below reach the same code through two
    /// different callers, and a scene that answered differently for one of them
    /// would make the two records incomparable.
    /// </summary>
    static FixtureScene NewScene(RegionInfo info, List<string> calls)
    {
        var scene = new FixtureScene(info);

        // LoadObjects reads every document through IRegionSerialiserModule rather
        // than calling SceneObjectSerializer directly, so a scene without the
        // module dereferences a null serialiser and the first member throws before
        // it is placed. The pin's own module delegates to
        // SceneXmlLoader.DeserializeGroupFromXml2, which is
        // SceneObjectSerializer.FromXml2Format, so this registers the reference's
        // reader and not a second one.
        scene.RegisterModuleInterface<IRegionSerialiserModule>(new SerialiserModule());
        // The owner rewrite LoadObjects runs needs these. A service a case does not
        // exercise is still registered, because the request's constructor reads
        // IGroupsModule and IAssetService off the scene whatever the options say.
        scene.RegisterModuleInterface<IAssetService>(InputProxy.For<IAssetService>((m, _) => throw Unexpected(m)));
        // A merge replace takes the colliding object's row with it:
        // Scene.DeleteSceneObject resolves SimulationDataService, which throws when
        // no module answers, and calls RemoveObject. Recording that call is the
        // evidence the replace went through the store and not only out of the scene
        // graph. Any other method on the interface is a call this case did not plan
        // for, and is refused by name rather than answered with a null a value type
        // would turn into a confusing throw.
        scene.RegisterModuleInterface<ISimulationDataService>(InputProxy.For<ISimulationDataService>((m, a) =>
        {
            if (m != "RemoveObject") throw Unexpected($"ISimulationDataService.{m}");
            calls.Add($"SimulationDataService.RemoveObject {a[0]} {a[1]}");
            return null;
        }));
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
        {
            if (m != "GetUserAccount" || a.Length != 2 || a[1] is not UUID id) throw Unexpected(m);
            if ((UUID)a[0] != Scope) throw new InvalidOperationException($"GetUserAccount scope {a[0]}");
            calls.Add($"GetUserAccount {id}");
            return Users.Contains(id) ? new UserAccount { PrincipalID = id, ScopeID = Scope } : null;
        }));
        scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
        {
            if (m != "GetGroupRecord" || a[0] is not UUID id) throw Unexpected(m);
            calls.Add($"GetGroupRecord {id}");
            return Groups.Contains(id) ? new GroupRecord { GroupID = id, GroupName = "group" } : null;
        }));
        scene.RegisterModuleInterface<IUserManagement>(InputProxy.For<IUserManagement>((m, a) =>
        {
            if (m != "AddCreatorUser") throw Unexpected(m);
            calls.Add($"AddCreatorUser {a[0]} {a[1]}");
            return null;
        }));

        return scene;
    }

    /// <summary>
    /// The region <see cref="RegionInfo"/> starts every case with. The
    /// <c>DearchiveRegion</c> observation passes its own name so that two scenes
    /// never share the <c>(RegionID, RegionName)</c> key
    /// <c>SceneManager</c> holds them under: <c>RegionInfo</c> defaults
    /// <c>RegionID</c> to <c>UUID.Zero</c>, so the name is what tells them apart.
    /// </summary>
    static RegionInfo NewRegionInfo(string regionName)
    {
        var info = new RegionInfo
        {
            RegionName = regionName,
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
        };
        info.EstateSettings.EstateOwner = EstateOwner;
        return info;
    }

    /// <summary>
    /// What <c>FromXml2Format</c> read out of one document before any load touched
    /// it: the parts in document order with their link numbers, and each part's
    /// task inventory in order. Ferroan's own reader has to agree with this, or the
    /// positional id fold the stored-row compare runs on has nothing to stand on.
    /// </summary>
    static object ArchivedView(string xml)
    {
        var group = SceneObjectSerializer.FromXml2Format(xml)
            ?? throw new InvalidOperationException("the object XML did not load");
        return new
        {
            parts = group.Parts.Select(part => new
            {
                uuid = part.UUID.ToString(),
                name = part.Name,
                linkNum = part.LinkNum,
                // The serial as the pin's own parse leaves it, which is the
                // document's `InventorySerial` plus the two steps that parse takes:
                // the `Items` setter (`SceneObjectPartInventory.cs` 86-98, reached
                // from `SceneObjectPart.TaskInventory` at 653-663 and
                // `ProcessTaskInventory` at `SceneObjectSerializer.cs` 654-657) and
                // `ResetObjectID` (206-227), which the `UUID` element's setter calls
                // at `SceneObjectPart.cs` 686. A part with no items keeps the
                // document's value, because both step behind a count-zero return.
                inventorySerial = part.InventorySerial,
                groupPosition = D3(part.GroupPosition),
                rotation = D4(part.RotationOffset),
                items = part.TaskInventory.Values.Select(item => new
                {
                    itemId = item.ItemID.ToString(),
                    name = item.Name,
                    invType = item.InvType,
                }).ToArray(),
            }).ToArray(),
        };
    }

    static double[] D3(Vector3 v) => [(double)v.X, (double)v.Y, (double)v.Z];
    static double[] D4(Quaternion q) => [(double)q.X, (double)q.Y, (double)q.Z, (double)q.W];

    static object Observe(Case c, Dictionary<string, string> xml, string emptyArchive)
    {
        Capture.Lines.Clear();
        var calls = new List<string>();

        var info = NewRegionInfo("Fixture");
        var scene = NewScene(info, calls);

        // The live state the load reads: a telehub, spawn points, and group entities
        // whose roots a merge collision test can find.
        // The telehub is named by the object it stands for, so the seed is that
        // document's archived root and cannot drift from it; the sentinel names an
        // id no member of the archive carries, which is the missing-telehub case.
        UUID? telehubSeed = null;
        if (c.TelehubObject == TelehubMissing) telehubSeed = MissingTelehub;
        else if (c.TelehubObject is not null)
        {
            var named = SceneObjectSerializer.FromXml2Format(xml[c.TelehubObject])
                ?? throw new InvalidOperationException($"{c.TelehubObject} did not load");
            telehubSeed = named.UUID;
        }
        if (telehubSeed.HasValue) info.RegionSettings.TelehubObject = telehubSeed.Value;
        if (c.SpawnPoints is not null) info.RegionSettings.l_SpawnPoints.AddRange(c.SpawnPoints);
        int saves = 0;
        info.RegionSettings.OnSave += _ => saves++;

        var seeded = new List<UUID>();
        if (c.SeedLive is not null)
        {
            foreach (string name in c.SeedLive)
            {
                var group = SceneObjectSerializer.FromXml2Format(xml[name])
                    ?? throw new InvalidOperationException($"{name} did not load");
                if (!scene.AddRestoredSceneObject(group, false, false))
                    throw new InvalidOperationException($"{name} was not added to the scene");
                seeded.Add(group.UUID);
            }
        }

        var members = new List<string>();
        foreach (string name in c.Members)
            members.Add(name == Unreadable ? UnreadableXml : xml[name]);

        var options = Options(c);

        // The console path: ArchiverModule.DearchiveRegion(string, Guid, options).
        var request = new ArchiveReadRequest(scene, emptyArchive, Guid.Empty, options);
        var loadObjects = typeof(ArchiveReadRequest)
                .GetMethod("LoadObjects", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("LoadObjects not found");

        var placed = new List<SceneObjectGroup>();
        string abortType = null;
        string abortMessage = null;
        try
        {
            loadObjects.Invoke(request, [scene, members, placed]);
        }
        catch (TargetInvocationException invoked) when (invoked.InnerException is not null)
        {
            // FromXml2Format answers null for a member that does not parse and
            // LoadObjects dereferences it, so the run ends here with the objects
            // already placed in the scene and in `placed`. The type and the message
            // are recorded apart because Ferroan's abort text wraps the message in
            // DearchiveRegion's catch, which this tool does not call.
            abortType = invoked.InnerException.GetType().Name;
            abortMessage = invoked.InnerException.Message;
        }

        var logs = Capture.Archiver();
        var records = placed.Select(group => new
        {
            // No uuid here. The group's root and every item's id are the ones
            // ResetIDs drew at random, so recording them would make two runs of the
            // same input disagree and `verify` could never pass. What the fixture
            // records instead is the relation each one folds through: the object's
            // name, which is the root part's and survives the reset, and each item's
            // `oldItemId`, the archived id TaskInventoryItem.ResetIDs keeps.
            name = group.Name,
            parts = group.Parts.Select(part => new
            {
                name = part.Name,
                linkNum = part.LinkNum,
                // The serial the placed part carries, which is the archived view's
                // value plus the two increments `SceneObjectPart.ResetIDs` takes on
                // a part that holds items — the uuid assignment's `ResetObjectID`
                // at `SceneObjectPartInventory.cs` 225, run from the property setter
                // at `SceneObjectPart.cs` 686, and `ResetInventoryIDs` at 201 — and
                // plus nothing when it holds none, every increment sitting behind a
                // count-zero return at 215-219 and 171-175. The viewer reads this
                // one: `RequestInventoryFile` (1529-1533) answers serial 0 with an
                // empty task inventory and returns before it looks at the items, so
                // a placed part that kept the document's 0 would answer a viewer,
                // and a later save, as a part with no inventory.
                inventorySerial = part.InventorySerial,
                groupPosition = D3(part.GroupPosition),
                offsetPosition = D3(part.OffsetPosition),
                rotation = D4(part.RotationOffset),
                scale = D3(part.Shape.Scale),
                localIdIsNonZero = part.LocalId != 0,
                ownerId = part.OwnerID.ToString(),
                creatorId = part.CreatorID.ToString(),
                lastOwnerId = part.LastOwnerID.ToString(),
                groupId = part.GroupID.ToString(),
                items = part.TaskInventory.Values.Select(item => new
                {
                    // TaskInventoryItem.ResetIDs keeps the archived id here, so an
                    // item's new id maps back to the document it came from exactly.
                    oldItemId = item.OldItemID.ToString(),
                    name = item.Name,
                    invType = item.InvType,
                    assetId = item.AssetID.ToString(),
                    parentIsPartRoot = item.ParentPartID == part.UUID && item.ParentID == part.UUID,
                }).ToArray(),
            }).ToArray(),
        }).ToArray();

        UUID telehubAfter = info.RegionSettings.TelehubObject;
        var survivors = seeded.Where(id => scene.Entities.ContainsKey(id)).ToArray();

        return new
        {
            input = new
            {
                name = c.Name,
                members = c.Members,
                merge = c.Merge,
                mergeReplaceObjects = c.MergeReplace,
                rotation = (double)c.Rotation,
                displacement = D3(c.Displacement),
                boundingOrigin = c.BoundingOrigin is null ? null : D3(c.BoundingOrigin.Value),
                boundingSize = c.BoundingSize is null ? null : D3(c.BoundingSize.Value),
                telehub = telehubSeed?.ToString(),
                telehubObject = c.TelehubObject,
                spawnPoints = (c.SpawnPoints ?? []).Select(point => new
                {
                    yaw = (double)point.Yaw,
                    pitch = (double)point.Pitch,
                    distance = (double)point.Distance,
                }).ToArray(),
                seedLive = c.SeedLive ?? [],
                lookupAliases = c.LookupAliases,
                noDefaultUser = c.NoDefaultUser,
            },
            expected = new
            {
                abortType,
                abortMessage,
                // The quaternion the pin builds with its own OpenMetaverse library
                // for this case's --rotation, so a port that computes the same axis
                // angle in f32 is compared against the library rather than against
                // another copy of the formula.
                rotationQuaternion = c.Rotation == 0f ? null : D4(ZRotation(c.Rotation)),
                loaded = placed.Count,
                // The pin logs mergeskip one way or the other: "Replaced" under
                // --mergeReplaceObjects and "Skipped ... that already existed in the
                // scene" under --merge alone. Neither line is written when nothing
                // collided, so for a run that reaches the tail null means no
                // collision rather than a missing count. It does not mean that for
                // the two `unreadable-*` cases: the throw leaves the loop before the
                // tail at 791-808, so those two are null because no line was written
                // at all. The recording carries no figure for them, `ignored`
                // included — 792 computes that subtraction inside the same tail —
                // and neither number can be read off the request afterwards, because
                // both are locals of `LoadObjects` and not fields.
                mergeskip = LoggedNumber(logs, "Replaced ") ?? LoggedNumber(logs, "Skipped "),
                ignored = LoggedNumber(logs, "Ignored "),
                logs,
                calls,
                telehub = new
                {
                    isZeroAfter = telehubAfter == UUID.Zero,
                    isAPlacedRoot = placed.Any(group => group.UUID == telehubAfter),
                    saves,
                    spawnPointsAfter = info.RegionSettings.l_SpawnPoints.Count,
                },
                entityCount = scene.Entities.Count,
                seedSurvivors = survivors.Select(id => id.ToString()).ToArray(),
                placed = records,
                // The same abort driven through the caller the console uses, so the
                // fixture carries the text DearchiveRegion's catch writes and not
                // only the exception message under it. Null on the eleven cases that
                // place every member: the abort is what this row has to witness, and
                // the rest of DearchiveRegion — the clear, the settings, the terrain
                // and the assets — is Q384's driver, not this row's.
                dearchive = abortType is null ? null : DearchiveObserve(c, xml),
            },
        };
    }

    /// <summary>
    /// The abort driven through <c>ArchiveReadRequest.DearchiveRegion</c>, the
    /// method the console's own <c>ArchiverModule.DearchiveRegion</c> overloads
    /// call, so the fixture records the text its catch writes rather than the
    /// pin's exception message alone.
    ///
    /// The archive is written with the pin's own <c>TarArchiveWriter</c> and handed
    /// to the <c>ArchiveReadRequest(Scene, Stream, Guid, options)</c> constructor
    /// that <c>ArchiverModule.DearchiveRegion(Stream, Guid, options)</c> uses.
    /// <c>DearchiveRegion(false)</c> then runs: the argument is false because the
    /// script start is a <c>WorkManager</c> thread this tool must not leave
    /// running, and it sits after the catch, so nothing the abort decides is
    /// skipped by it.
    ///
    /// The control file is the single-region form, so <c>GetRegionFromPath</c>
    /// (DearchiveScenesGroup.cs 195-226, single-region branch 200-205) takes its
    /// scene from <c>m_newId2region</c>
    /// rather than from the member's path. <c>SetSimulatorScenes</c> fills that map
    /// from <c>SceneManager.Instance</c>, so the scene is registered for the run and
    /// taken out of that list again afterwards by region id alone —
    /// <c>SceneManager.CloseScene</c> would also run <c>Scene.Close</c>, and this
    /// tool has no use for a scene teardown.
    /// </summary>
    static object DearchiveObserve(Case c, Dictionary<string, string> xml)
    {
        var calls = new List<string>();
        // Its own name, so the run's own "Loading region" line says which case it
        // belongs to and the two dearchive scenes cannot collide in the list
        // SceneManager holds: RegionInfo leaves RegionID at UUID.Zero, so the name
        // is the only key that tells them apart.
        var info = NewRegionInfo("Fixture-" + c.Name);
        var scene = NewScene(info, calls);

        // What the catch fires. It answers TriggerOarFileLoaded with an empty list
        // and the message it accumulated, and then returns, so the list length and
        // the message are the two things a port has to reproduce.
        var fired = new List<(int Scenes, string Message)>();
        scene.EventManager.OnOarFileLoaded += (_, loadedScenes, message) =>
            fired.Add((loadedScenes.Count, message));

        var entries = new List<string>();
        byte[] archive;
        var buffer = new KeepOpenStream();
        {
            var writer = new TarArchiveWriter(buffer);
            writer.WriteFile(ArchiveConstants.CONTROL_FILE_PATH, ControlFile());
            foreach (string name in c.Members)
            {
                // The reader tests only the `objects/` prefix (475-479), so the
                // name after it is this tool's and not the pin's: the pin's own
                // writer names a member from the object's name, uuid and position,
                // and the unreadable member has no object to name itself from.
                string path = $"objects/{entries.Count:00}-{name}.xml";
                entries.Add(path);
                writer.WriteFile(path, name == Unreadable ? UnreadableXml : xml[name]);
            }
            // Close writes the two zero blocks that end the archive and then closes
            // the stream, which is why the stream outlives it.
            writer.Close();
            archive = buffer.ToArray();
        }

        Capture.Lines.Clear();
        var request = new ArchiveReadRequest(scene, new MemoryStream(archive), Guid.Empty, Options(c));
        try
        {
            // The scene has to be in the simulator's list before the control file
            // is read, because FindAndLoadControlFile builds that list from it.
            SceneManager.Instance.Add(scene);
            request.DearchiveRegion(false);
        }
        finally
        {
            Unregister(scene);
        }

        string[] logs = Capture.Archiver();
        return new
        {
            // The archive as written, so a reader can see what produced the lines.
            controlFile = ControlFile(),
            entries = entries.ToArray(),
            // Every [ARCHIVER] line the run wrote, in order.
            logs,
            // The catch's own line, verbatim, or null when the run wrote none. This
            // is the text the abort assertion compares against.
            catchLog = logs.FirstOrDefault(line => line.StartsWith(CatchPrefix, StringComparison.Ordinal)),
            // What the catch appended to m_errorMessage, which is a protected field
            // with no accessor, and what it fired.
            errorMessage = ErrorMessage(request),
            oarFileLoaded = fired.Select(eventFired => new
            {
                scenes = eventFired.Scenes,
                message = eventFired.Message,
            }).ToArray(),
            // The owner rewrite's own lookups, which the member placed before the
            // throw made. Recorded so the abort is seen to happen after a real
            // placement and not instead of one.
            calls = calls.ToArray(),
            // What the scene holds afterwards: the member placed before the throw,
            // which the abort leaves in place.
            entitiesAfter = scene.Entities.Count,
            // Whether the tail ran. An abort must not reach it, so false is the
            // expectation; it is read out of `logs` here and the test reads the
            // same fact out of them again, so the named boolean cannot drift from
            // the lines it was taken from.
            tailRan = logs.Any(line => line.StartsWith("[ARCHIVER]: Loaded ", StringComparison.Ordinal)),
        };
    }

    /// <summary>
    /// The prefix <c>DearchiveRegion</c>'s catch writes before the exception's own
    /// message (ArchiveReadRequest.cs 572). It is a constant here only so the
    /// captured line can be found among the run's other lines; the fixture records
    /// the whole line, and the assertion compares against that.
    /// </summary>
    const string CatchPrefix = "[ARCHIVER]: Error loading parcels or objects :";

    /// <summary>
    /// The single-region control file. <c>LoadControlFile</c> (1298-1386) reads the
    /// two version attributes, and with no <c>row</c> element leaves
    /// <c>MultiRegionFormat</c> false, which is what makes
    /// <c>GetRegionFromPath</c> hand every member to the one scene.
    /// </summary>
    static string ControlFile() =>
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n" +
        "<archive major_version=\"1\" minor_version=\"0\">\n" +
        "  <datetime>1700000000</datetime>\n" +
        "  <id>00000000-0000-0000-0000-000000000000</id>\n" +
        "</archive>\n";

    /// <summary>
    /// The console options one case turns on, in the spelling
    /// <c>ArchiveReadRequest</c>'s constructors read. Both observations build their
    /// request from this one function, so the direct <c>LoadObjects</c> run and the
    /// <c>DearchiveRegion</c> run cannot drift apart on an option.
    /// </summary>
    static Dictionary<string, object> Options(Case c)
    {
        var options = new Dictionary<string, object>();
        if (c.Merge) options["merge"] = null;
        if (c.MergeReplace) options["mReplaceObjects"] = null;
        if (c.LookupAliases) options["lookup-aliases"] = null;
        if (c.NoDefaultUser) options["no-defaultuser"] = null;
        if (c.Displacement != Vector3.Zero) options["displacement"] = c.Displacement;
        if (c.Rotation != 0f) options["rotation"] = c.Rotation;
        if (c.BoundingOrigin.HasValue) options["bounding-origin"] = c.BoundingOrigin.Value;
        if (c.BoundingSize.HasValue) options["bounding-size"] = c.BoundingSize.Value;
        return options;
    }

    /// <summary>
    /// <c>m_errorMessage</c> after the run. The catch appends the exception's
    /// message to it (573), so it is the text the load reports onward, and it is
    /// protected with no accessor.
    /// </summary>
    static string ErrorMessage(ArchiveReadRequest request)
    {
        var field = typeof(ArchiveReadRequest).GetField("m_errorMessage",
            BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("ArchiveReadRequest.m_errorMessage not found");
        return (string)field.GetValue(request) ?? string.Empty;
    }

    /// <summary>
    /// Takes one scene out of <c>SceneManager</c>'s list without closing it. The
    /// field is private and the store is an internal type, so both are reached
    /// through the runtime type; <c>Remove(UUID)</c> is the overload
    /// <c>SceneManager.CloseScene</c> calls before its own teardown.
    /// </summary>
    static void Unregister(Scene scene)
    {
        var field = typeof(SceneManager).GetField("m_localScenes",
            BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("SceneManager.m_localScenes not found");
        object store = field.GetValue(SceneManager.Instance)
            ?? throw new InvalidOperationException("SceneManager holds no scene store");
        var remove = store.GetType().GetMethod("Remove", [typeof(UUID)])
            ?? throw new InvalidOperationException("the scene store has no Remove(UUID)");
        remove.Invoke(store, [scene.RegionInfo.RegionID]);
    }

    /// <summary>
    /// A memory stream the tar writer cannot close out from under the reader.
    /// <c>TarArchiveWriter.Close</c> writes the archive's two zero blocks and then
    /// closes the stream it was given, and the bytes are only complete after that,
    /// so the close is swallowed and the stream stays readable.
    /// </summary>
    sealed class KeepOpenStream : MemoryStream
    {
        protected override void Dispose(bool disposing)
        {
        }
    }

    /// <summary>
    /// The number the pin logged after one word, or null when it logged no line
    /// carrying it. <c>ignoredObjects</c> is a subtraction the pin computes in int
    /// and writes only when it is positive, so a merge-replace load leaves it
    /// unwritten rather than zero, and null is the honest record of that.
    /// </summary>
    static int? LoggedNumber(string[] logs, string word)
    {
        foreach (string line in logs)
        {
            int at = line.IndexOf(word, StringComparison.Ordinal);
            if (at < 0) continue;
            string rest = line[(at + word.Length)..].TrimStart();
            int end = 0;
            while (end < rest.Length && char.IsDigit(rest[end])) end++;
            return end > 0 ? int.Parse(rest[..end]) : null;
        }
        return null;
    }

    static Exception Unexpected(string method) => new InvalidOperationException($"unexpected service call {method}");

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: OarObjectsOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string path = Path.GetFullPath(Path.Combine(args[1], "load.json"));
        // ArchiveReadRequest's m_log is a static DeferredLogger, which binds to
        // whatever LoggerProvider.LoggerFactory is when it first logs. Setting it
        // before the first request is what makes the tail counts capturable.
        LoggerProvider.LoggerFactory = new Capture();

        string emptyArchive = Path.Combine(Path.GetTempPath(), $"ferroan-oar-objects-{Environment.ProcessId}.oar");
        File.WriteAllBytes(emptyArchive, []);
        string json;
        int count;
        try
        {
            var xml = ObjectXml();
            var archived = xml.ToDictionary(pair => pair.Key, pair => (object)ArchivedView(pair.Value));
            var rows = Cases.Select(input => Observe(input, xml, emptyArchive)).ToArray();
            count = rows.Length;
            var fixture = new
            {
                revision = args[3],
                scope = Scope.ToString(),
                estateOwner = EstateOwner.ToString(),
                users = Users.Select(id => id.ToString()).ToArray(),
                groups = Groups.Select(id => id.ToString()).ToArray(),
                regionSize = (int)RegionSize,
                unreadable = Unreadable,
                unreadableXml = UnreadableXml,
                objects = xml,
                archived,
                cases = rows,
            };
            var options = new JsonSerializerOptions { WriteIndented = true, PropertyNamingPolicy = JsonNamingPolicy.CamelCase };
            json = JsonSerializer.Serialize(fixture, options).ReplaceLineEndings("\n") + "\n";
        }
        finally
        {
            File.Delete(emptyArchive);
        }

        // The log filter is the fixture's only source of counters, so an empty one
        // would leave every count null and the compare vacuous. Name the categories
        // the run produced, on stderr and out of the fixture.
        foreach (string category in Capture.Categories().Order(StringComparer.Ordinal))
            Console.Error.WriteLine($"oar-objects: logged under {category}");

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"oar-objects: missing fixture {path}");
                return 1;
            }
            string stored = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (stored != json)
            {
                Console.Error.WriteLine("oar-objects: fixture differs from the Pin10 observation");
                return 1;
            }
        }
        Console.WriteLine($"oar-objects: {count} cases {args[0]} passed");
        return 0;
    }
}

/// <summary>
/// Collects every log line the pin writes while <c>LoadObjects</c> runs. The
/// factory is set on <c>LoggerProvider</c> before the first request, and
/// <c>ArchiveReadRequest</c>'s logger binds to it lazily, so the lines arrive here
/// without the oracle touching the request's own logging.
/// </summary>
sealed class Capture : ILoggerFactory
{
    public static readonly List<(string Category, string Line)> Lines = new();

    /// <summary>
    /// Every category that ever logged, across every case. <see cref="Lines"/> is
    /// cleared per case, so this is what the stderr diagnostic reads: a category the
    /// archiver filter misses shows up here even when the last case never hit it.
    /// </summary>
    public static readonly SortedSet<string> Seen = new(StringComparer.Ordinal);

    public void AddProvider(ILoggerProvider provider)
    {
    }

    public ILogger CreateLogger(string categoryName) => new Logger(categoryName);

    public void Dispose()
    {
    }

    /// <summary>The lines from the archiver, in order, which is what the fixture records.</summary>
    public static string[] Archiver() => Lines
        .Where(line => line.Category.Contains("ArchiveReadRequest", StringComparison.Ordinal))
        .Select(line => line.Line)
        .ToArray();

    public static IEnumerable<string> Categories() => Seen;

    sealed class Logger(string category) : ILogger
    {
        public IDisposable BeginScope<TState>(TState state) => new Scope();

        public bool IsEnabled(LogLevel logLevel) => true;

        public void Log<TState>(LogLevel logLevel, EventId eventId, TState state, Exception exception,
            Func<TState, Exception, string> formatter)
        {
            Seen.Add(category);
            Lines.Add((category, formatter(state, exception)));
        }

        sealed class Scope : IDisposable
        {
            public void Dispose()
            {
            }
        }
    }
}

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
