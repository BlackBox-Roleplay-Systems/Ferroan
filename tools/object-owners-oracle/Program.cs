// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q655 (P5.12c): the parcel object-owner reply, observed from the pinned land
// module, permissions module and client stack. The row names these C# sites;
// every case here drives the pin's own packet handler on a real scene with a
// real land channel, real parcels, real scene object groups and a real client
// circuit, then records what the circuit was sent.
//
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (8630 the registration table entry, doasync; 10951-10955
//      HandleParcelObjectOwnersRequest; 6975-7007 SendLandObjectOwners, with
//      the OnlineStatus literal at 6991 and the IsGroupOwned rule at 6993;
//      12895-12902 and 12928-12971 OutPacket)
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (1711-1727 ClientOnParcelObjectOwnerRequest, the gate at 1722 and the
//      trigger at 1725; 1195-1211 EventManagerOnParcelPrimCountUpdate, whose
//      1205 test is `IsDeleted` and `IsAttachment` and whose 1202 walk reads
//      m_scene.Entities; 1125-1133 ResetOverMeRecords; 1136-1144
//      EventManagerOnParcelPrimCountAdd; 1146-1154
//      EventManagerOnObjectBeingRemovedFromScene; 1157-1192
//      FinalizeLandPrimCountUpdate; 739-828 AddLandObject; 972-975 and
//      1029-1055 GetLandObject; 327-333 AllParcels)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (1792-1840 SendLandObjectOwners, the second gate at 1794, the tally at
//      1811-1822 and the group rule at 1828-1829; 1993-2014 the over-me record; 323-376 the two
//      constructors)
//   Source/OpenSim.Region.CoreModules/World/Land/PrimCountModule.cs
//     (167-172 AddObject, whose two filters are 169-170 for an attachment and
//      171-172 for TemporaryOnRez; the recount at 1205 shares the first and
//      not the second)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (1405-1411 CanEditParcelProperties; 1138-1153
//      GenericParcelOwnerPermission; 617-632 IsAdministrator; 674-680
//      IsEstateManager; 530-544 IsGroupMember)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (620-624 PrimCount; 688-693 and 2062-2067 GroupID and OwnerID over the
//      root part; 931-934 AbsolutePosition; 319-331 IsAttachment)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (2923-2983 DeleteSceneObject, the two-arg overload at 2923 forwarding to
//      the three-arg one at 2934 and the removal trigger at 2971-2974;
//      2992-3015 UnlinkSceneObject, which leaves the scene graph and sets
//      IsDeleted at 3009 — the mark 1205 re-tests)
//   Source/OpenSim.Framework/EstateSettings.cs (362-369 AddEstateManager,
//     376-379 IsEstateManagerOrOwner)
//   Source/OpenSim.Framework/Constants.cs (46 RegionSize, 56 LandUnit)
//   libopenmetaverse OpenMetaverse/_Packets_.cs (ParcelObjectOwnersRequestPacket
//     and ParcelObjectOwnersReplyPacket). The line ranges of those two classes
//     are not cited: no libopenmetaverse checkout is on this machine, so they
//     cannot be checked here, and the wire facts they carry are checkable in
//     this repository instead — crates/ferroan-protocol/message_template.msg
//     templates 56 and 57 give the request's two Single blocks and the reply's
//     22-byte Data block (16 OwnerID, 1 IsGroupOwned, 4 Count, 1 OnlineStatus),
//     and fixtures/oracle/packet/ParcelObjectOwnersRequest.bin and
//     ParcelObjectOwnersReply.bin pin both messages' bytes, round-tripped by
//     crates/ferroan-protocol/tests/oracle_fixtures.rs.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//
// The handler is registered doasync (LLClientView.cs 8630), and
// ProcessInPacket would queue it on the per-client job engine, so each case
// invokes the private static HandleParcelObjectOwnersRequest through
// reflection with a real decoded packet, as the object-sale oracle does. The
// handler, the module event, the land list lookup, the gate, the recount, the
// tally and the packet are all the pin's own code.
//
// What the recording holds, per case:
//   world   the parcels and objects the case built, and the memberships the
//           groups proxy answers, so a reader can see what the tally walked.
//           An object row carries `deleted` when the case deleted it after the
//           build, which is how the two cases below reach the recount's
//           `!IsDeleted` (LandManagementModule.cs 1205).
//   observed.parcels
//           every parcel the land channel holds after the build, with the local
//           id AddLandObject assigned and the owner, group id and group-owned
//           bit the gate and the reply read.
//   observed.sent and observed.packets
//           whether the circuit was sent anything after the request, and every
//           packet with its throttle category. An admitted caller's is one
//           ParcelObjectOwnersReply on Task; a refused caller's is nothing.
//   observed.blocks
//           the reply's Data blocks in the pin's own order, each with the four
//           fields LLClientView.cs 6988-6994 writes.
//   observed.stray
//           any IGroupsModule call the gate did not ask for, which stays empty.
//
// The packet's bytes are not recorded. TestLLUDPServer.SendPacket overrides the
// base without calling it (TestLLUDPServer.cs 62-67), so the server never
// serialises or zero-encodes the packet; the wire form of message 57 is
// fixtures/oracle/packet/ParcelObjectOwnersReply.bin, generated from
// libopenmetaverse at the revision above.
//
// Determinism comes from the same quiet harness the other scene oracles use:
// ClientStackHelpers.AddUdpServer never calls Start() and SceneHelpers.SetupScene
// never starts the heartbeat, and Util.FireAndForgetMethod is RegressionTest for
// the run so a FireAndForget the pin makes runs on this thread.

using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Extensions.Logging;
using Microsoft.Extensions.Logging.Abstractions;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.ObjectOwnersOracle;

/// <summary>
/// Observations of LandManagementModule.ClientOnParcelObjectOwnerRequest,
/// LandObject.SendLandObjectOwners and LLClientView.SendLandObjectOwners at
/// the pinned revision.
/// </summary>
static class Program
{
    static readonly UUID RegionId = new("65500000-0000-4000-8000-000000000001");

    /// <summary>
    /// The agents a case names. The estate owner is also an administrator:
    /// [Startup] region_owner_is_god is true for every case, and
    /// IsAdministrator's estate-owner rule (PermissionsModule.cs 622-623) then answers
    /// true for the estate owner and false for an estate manager, which is what
    /// separates the TB233 case from the administrator case.
    /// </summary>
    static readonly Dictionary<string, UUID> Agents = new(StringComparer.Ordinal)
    {
        ["parcel_owner"] = new("65500000-0000-4000-8000-0000000000aa"),
        ["resident"] = new("65500000-0000-4000-8000-0000000000ab"),
        ["estate_owner"] = new("65500000-0000-4000-8000-0000000000ac"),
        ["estate_manager"] = new("65500000-0000-4000-8000-0000000000ad"),
        ["group"] = new("65500000-0000-4000-8000-0000000000ae"),
        ["group_member"] = new("65500000-0000-4000-8000-0000000000af"),
        ["weak_member"] = new("65500000-0000-4000-8000-0000000000b0"),
        ["outsider"] = new("65500000-0000-4000-8000-0000000000b1"),
    };

    /// <summary>The group id the memberships and the deeded objects carry.</summary>
    static readonly UUID GroupId = Agents["group"];

    /// <summary>
    /// `GroupPowers.LandOptions`, the power `ClientOnParcelObjectOwnerRequest`
    /// asks for (`LandManagementModule.cs` 1722). Read from the pinned library
    /// the module itself names, not transcribed: a membership recorded under a
    /// different bit than the gate asks for would answer the wrong question
    /// and still record something.
    /// </summary>
    static ulong LandOptions => (ulong)GroupPowers.LandOptions;

    /// <summary>The object uuid tails a run hands out.</summary>
    static int stored;

    static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    static int Main(string[] args)
    {
        if (args.Length < 2 || (args[0] != "generate" && args[0] != "verify"))
        {
            Console.Error.WriteLine(
                "usage: ObjectOwnersOracle generate|verify <fixtures/object-owners> --revision <sha>");
            return 2;
        }
        string revision = Revision(args);
        string directory = Path.GetFullPath(args[1]);
        Directory.CreateDirectory(directory);
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        // The handler runs on the client's job engine; the regression mode
        // invokes a FireAndForget on this thread, the mode the pin's own scene
        // tests set.
        var previousFire = Util.FireAndForgetMethod;
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        // A failure inside the pin's client stack is silent otherwise: the
        // modules and the UDP server log through LoggerProvider's factory,
        // which defaults to a null one, and LLUDPServer.HandleUseCircuitCode
        // catches everything and logs the exception there (1714-1723). Records
        // at Information and above go to stderr and never into the fixture.
        var previousLogging = LoggerProvider.LoggerFactory;
        LoggerProvider.LoggerFactory = new StderrFactory();
        try
        {
            return Run(args, directory, revision);
        }
        finally
        {
            LoggerProvider.LoggerFactory = previousLogging;
            Util.FireAndForgetMethod = previousFire;
        }
    }

    static int Run(string[] args, string directory, string revision)
    {
        JsonArray cases = Observe();
        string text = cases.ToJsonString(Json) + "\n";
        string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text)))
            .ToLowerInvariant();
        string casesPath = Path.Combine(directory, "cases.json");
        string digestPath = Path.Combine(directory, "digest.txt");
        if (args[0] == "generate")
        {
            File.WriteAllText(casesPath, text);
            File.WriteAllText(digestPath, digest + "\n");
            File.WriteAllText(Path.Combine(directory, "revision.txt"), revision + "\n");
            Console.WriteLine($"object-owners: {cases.Count} cases, digest {digest}");
            return 0;
        }
        string storedText = File.ReadAllText(casesPath);
        string storedDigest = File.ReadAllText(digestPath).Trim();
        if (storedText != text || storedDigest != digest)
        {
            Console.Error.WriteLine("object-owners: fixture does not match this revision");
            return 1;
        }
        string storedRevision = File.Exists(Path.Combine(directory, "revision.txt"))
            ? File.ReadAllText(Path.Combine(directory, "revision.txt")).Trim()
            : "";
        if (storedRevision != revision)
        {
            Console.Error.WriteLine("object-owners: revision.txt does not match");
            return 1;
        }
        Console.WriteLine($"object-owners: {cases.Count} cases match");
        return 0;
    }

    static string Revision(string[] args)
    {
        for (int i = 0; i < args.Length - 1; i++)
        {
            if (args[i] == "--revision")
                return args[i + 1];
        }
        return "";
    }

    // ---------------------------------------------------------------- cases

    /// <summary>
    /// The four parcels every case builds, in the order AddLandObject takes
    /// them, so the local ids are 1 to 4 and a reader can tell them apart. The
    /// strip north of plain is left unowned: an object there has no parcel, and
    /// the pin's cell lookup indexes m_landList with the cell's zero and lets
    /// the KeyNotFoundException through its IndexOutOfRange catch
    /// (LandManagementModule.cs 1044-1048), so no case places one.
    /// </summary>
    static JsonArray Parcels() =>
        new()
        {
            Parcel("west", "parcel_owner", null, false, 0, 0, 128, 128),
            Parcel("east", "resident", null, false, 128, 0, 256, 128),
            Parcel("club", "group", "group", true, 0, 128, 128, 256),
            Parcel("plain", "parcel_owner", null, false, 128, 128, 256, 192),
        };

    static JsonObject Parcel(
        string name, string owner, string group, bool groupOwned,
        int x0, int y0, int x1, int y1) =>
        new()
        {
            ["name"] = name,
            ["owner"] = owner,
            ["group"] = group,
            ["group_owned"] = groupOwned,
            ["rect"] = new JsonArray { x0, y0, x1, y1 },
        };

    static JsonObject Obj(
        string name, string owner, string group, int parts, int x, int y,
        bool attachment = false, bool temporary = false, bool deleted = false)
    {
        var row = new JsonObject
        {
            ["name"] = name,
            ["owner"] = owner,
            ["group"] = group,
            ["parts"] = parts,
            ["at"] = new JsonArray { x, y },
        };
        if (attachment)
            row["attachment"] = true;
        if (temporary)
            row["temporary"] = true;
        if (deleted)
            row["deleted"] = true;
        return row;
    }

    static JsonObject Member(string member, ulong powers) =>
        new()
        {
            ["group"] = "group",
            ["member"] = member,
            ["powers"] = powers.ToString(),
        };

    /// <summary>
    /// The agent table, in a fixed order so the recording does not depend on
    /// the dictionary's enumeration. A replay installs these same ids.
    /// </summary>
    static JsonObject AgentsJson()
    {
        var row = new JsonObject();
        foreach (string name in new[]
        {
            "parcel_owner", "resident", "estate_owner", "estate_manager",
            "group", "group_member", "weak_member", "outsider",
        })
        {
            row[name] = Agents[name].ToString();
        }
        return row;
    }

    /// <summary>
    /// The two [Startup] keys every world sets. `serverside_object_permissions`
    /// leaves the module's bypass off so the gate is live, and
    /// `region_owner_is_god` makes the estate owner an administrator
    /// (PermissionsModule.cs 164) while `region_manager_is_god` stays at its
    /// false default (165), which is what makes the estate-manager case a
    /// refusal rather than an administrator's.
    /// </summary>
    static JsonObject SettingsJson() =>
        new()
        {
            ["serverside_object_permissions"] = true,
            ["region_owner_is_god"] = true,
            ["region_manager_is_god"] = false,
        };

    /// <summary>
    /// A case's world spec: the four fixture parcels, the case's objects and
    /// the case's memberships. [`World`] builds the region from it.
    /// </summary>
    static JsonArray Spec(JsonArray objects, params JsonObject[] memberships)
    {
        var members = new JsonArray();
        foreach (var row in memberships)
            members.Add(row);
        return new JsonArray { Parcels(), objects, members };
    }

    static JsonArray Observe()
    {
        var cases = new JsonArray();

        // ---- the gate (LandManagementModule.cs 1722, TB233) ------------------

        // The parcel owner is admitted by GenericParcelOwnerPermission's first
        // rule (PermissionsModule.cs 1140-1141). Two owners over the parcel,
        // one of them a linkset, so the tally and the block order both show.
        cases.Add(Case("owner-admitted", "parcel_owner", "west",
            Spec(new JsonArray
            {
                Obj("a", "resident", null, 1, 64, 64),
                Obj("b", "outsider", null, 2, 32, 96),
            })));

        // An ordinary visitor: not the owner, no membership, not an
        // administrator. Silence.
        cases.Add(Case("visitor-refused", "resident", "west",
            Spec(new JsonArray { Obj("a", "resident", null, 1, 64, 64) })));

        // TB233. An estate manager is admitted by IsEstateManager (674-680),
        // but CanEditParcelProperties passes false for allowEstateManager
        // (1410), so GenericParcelOwnerPermission's third rule (1146-1147)
        // never fires and the caller is refused. The call site asked for true
        // (LandManagementModule.cs 1722), and the object's own tally is never
        // reached: the trigger at 1725 does not run either.
        cases.Add(Case("estate-manager-refused", "estate_manager", "west",
            Spec(new JsonArray { Obj("a", "resident", null, 1, 64, 64) })));

        // The estate owner is an administrator under region_owner_is_god, so
        // IsAdministrator's estate-owner rule (622-623) admits them without the
        // estate-manager rule the helper drops.
        cases.Add(Case("estate-owner-admitted-as-administrator", "estate_owner", "west",
            Spec(new JsonArray { Obj("a", "resident", null, 1, 64, 64) })));

        // A membership on a parcel that is not group-owned does not admit: the
        // second rule (1143-1144) reads IsGroupOwned first.
        cases.Add(Case("group-member-on-ungrouped-parcel-refused", "group_member", "plain",
            Spec(new JsonArray { Obj("a", "outsider", null, 1, 160, 160) },
                Member("group_member", LandOptions))));

        // ---- the group-owned parcel (1143-1144) ------------------------------

        cases.Add(Case("group-member-admitted", "group_member", "club",
            Spec(new JsonArray { Obj("a", "outsider", null, 1, 64, 192) },
                Member("group_member", LandOptions))));

        // A member whose held powers lack LandOptions: IsGroupMember (530-544)
        // needs every asked bit.
        cases.Add(Case("group-member-without-power-refused", "weak_member", "club",
            Spec(new JsonArray { Obj("a", "outsider", null, 1, 64, 192) },
                Member("weak_member", 0))));

        // No membership row at all.
        cases.Add(Case("group-outsider-refused", "outsider", "club",
            Spec(new JsonArray { Obj("a", "outsider", null, 1, 64, 192) },
                Member("group_member", LandOptions))));

        // ---- the local id (1716-1717) ----------------------------------------

        // m_landList.TryGetValue's false branch: silence, and no recount.
        cases.Add(Case("unknown-local-id", "parcel_owner", 999,
            Spec(new JsonArray { Obj("a", "resident", null, 1, 64, 64) })));

        // ---- the tally (LandObject.cs 1796-1830) -----------------------------

        // An admitted caller over a parcel with nothing on it still gets the
        // packet, with no blocks (6999-7003). The resident asks for their own
        // east while the only object is over west, so the gate admits and the
        // tally is empty; this is the one case that separates that from the
        // refusals above, which send nothing at all.
        cases.Add(Case("empty-parcel-replies-with-no-blocks", "resident", "east",
            Spec(new JsonArray { Obj("a", "outsider", null, 1, 64, 64) })));

        // One parcel's request carries only that parcel's owners: the object
        // over east is not counted here.
        cases.Add(Case("only-the-asked-parcel", "parcel_owner", "west",
            Spec(new JsonArray
            {
                Obj("a", "resident", null, 1, 64, 64),
                Obj("b", "outsider", null, 3, 192, 64),
            })));

        // A linkset counts once, at its root, with its part count.
        cases.Add(Case("linkset-counts-its-parts", "parcel_owner", "west",
            Spec(new JsonArray { Obj("a", "resident", null, 3, 64, 64) })));

        // One owner with two objects sums them (1811-1822).
        cases.Add(Case("one-owner-summed", "parcel_owner", "west",
            Spec(new JsonArray
            {
                Obj("a", "resident", null, 1, 64, 64),
                Obj("b", "resident", null, 4, 32, 32),
            })));

        // The recount's filter is not PrimCountModule's: a group whose root
        // carries TemporaryOnRez is kept here (1205 tests only IsDeleted
        // and IsAttachment) and dropped by AddObject (PrimCountModule.cs
        // 169-172).
        cases.Add(Case("temporary-on-rez-counted", "parcel_owner", "west",
            Spec(new JsonArray
            {
                Obj("a", "resident", null, 1, 64, 64, temporary: true),
                Obj("b", "outsider", null, 1, 32, 96),
            })));

        // An attachment is not counted (1205), although the add-time hook that
        // ran when it entered the scene has no such test (1136-1144): the
        // recount the request triggers is what removes it.
        cases.Add(Case("attachment-excluded", "parcel_owner", "west",
            Spec(new JsonArray
            {
                Obj("a", "resident", null, 1, 64, 64, attachment: true),
                Obj("b", "outsider", null, 2, 32, 96),
            })));

        // An object outside the region has no parcel, on both halves of
        // GetLandObject's bounds rule (1031-1039), which the float wrapper at
        // 972-975 feeds with `(int)` truncation — so x = 300 is over the region
        // and x = -1 is under it, and neither ever indexes a cell. The add at
        // 1140-1143 skips a null land object.
        cases.Add(Case("off-region-excluded", "parcel_owner", "west",
            Spec(new JsonArray
            {
                Obj("a", "resident", null, 1, 64, 64),
                Obj("b", "outsider", null, 5, 300, 64),
                Obj("c", "outsider", null, 3, -1, 64),
            })));

        // ---- the recount's `!IsDeleted` (LandManagementModule.cs 1205) -------

        // A delete takes the group out of the recount, and the caller deletes
        // one of their own two: the pin's walk reads m_scene.Entities (1202),
        // where UnlinkSceneObject (Scene.cs 2992-3015) has taken the group out
        // and marked it IsDeleted (3009), and TriggerObjectBeingRemovedFromScene
        // (2971-2974) has already dropped it from every parcel's primsOverMe
        // (LandManagementModule.cs 1146-1154); 1205 re-tests the mark. The
        // survivor's row holds one prim and not three and the stranger's row is
        // untouched, so a recount that kept the deleted group answers three.
        cases.Add(Case("deleted-object-leaves-the-tally", "parcel_owner", "west",
            Spec(new JsonArray
            {
                Obj("a", "parcel_owner", null, 2, 64, 64, deleted: true),
                Obj("b", "parcel_owner", null, 1, 32, 96),
                Obj("c", "resident", null, 1, 96, 32),
            })));

        // The delete of the parcel's only object leaves the admitted caller the
        // packet with no blocks (6999-7003), the shape a parcel that was never
        // occupied has always had: the recount refills primsOverMe from the
        // scene, so a parcel whose object is gone is empty and not refused.
        cases.Add(Case("deleted-object-leaves-an-empty-parcel", "parcel_owner", "west",
            Spec(new JsonArray
            {
                Obj("a", "parcel_owner", null, 1, 64, 64, deleted: true),
            })));

        // ---- IsGroupOwned (LLClientView.cs 6993) -----------------------------

        // An object deeded to its own owner: the owner id joins groups
        // (LandObject.cs 1828-1829) and the block's bit is true even though the
        // parcel's own group id is nil.
        cases.Add(Case("deeded-object-sets-the-group-bit", "parcel_owner", "west",
            Spec(new JsonArray
            {
                Obj("a", "group", "group", 1, 64, 64),
                Obj("b", "resident", null, 1, 32, 96),
            })));

        // An object whose owner is not its group and whose parcel has no group:
        // neither half of the rule fires, so the bit is false.
        cases.Add(Case("ordinary-object-leaves-the-group-bit-false", "parcel_owner", "west",
            Spec(new JsonArray { Obj("a", "resident", "group", 1, 64, 64) })));

        // The parcel's own group id is the owner id of every object on it, so
        // the first half of the rule (6993) fires for both.
        cases.Add(Case("group-owned-parcel-sets-the-group-bit", "group", "club",
            Spec(new JsonArray
            {
                Obj("a", "group", "group", 1, 64, 192),
                Obj("b", "resident", null, 2, 32, 224),
            })));

        return cases;
    }

    /// <summary>
    /// Build one case's world, run the request and record what the circuit was
    /// sent. A fresh scene per case, as the object-sale oracle does: the land
    /// list, the parcels and the over-me records are all scene state, and a case
    /// that reused a world would read the previous case's objects.
    /// </summary>
    static JsonObject Case(string name, string caller, object parcel, JsonArray world)
    {
        var parcels = (JsonArray)world[0];
        var objects = (JsonArray)world[1];
        var members = (JsonArray)world[2];

        var built = new World(caller, members);
        foreach (var row in parcels)
            built.AddParcel(row!.AsObject());
        foreach (var row in objects)
            built.AddObject(row!.AsObject());
        // The deletes run after every add of the case, in the table's order, and
        // what they send to the circuit is not this case's subject: the sent
        // packets are cleared again here, as the constructor cleared them before
        // the build.
        built.DeleteFlagged(objects);
        built.ClearSent();

        int localId = parcel is string byName
            ? built.LocalId(byName)
            : Convert.ToInt32(parcel);

        var observed = built.Request(localId);
        return new JsonObject
        {
            ["name"] = name,
            ["caller"] = caller,
            ["requested_local_id"] = localId,
            ["world"] = new JsonObject
            {
                ["agents"] = AgentsJson(),
                ["settings"] = SettingsJson(),
                ["parcels"] = (JsonArray)parcels.DeepClone(),
                ["objects"] = (JsonArray)objects.DeepClone(),
                ["members"] = (JsonArray)members.DeepClone(),
            },
            ["observed"] = observed,
        };
    }

    /// <summary>
    /// One region, one caller, the four fixture parcels, the real land and
    /// permissions modules and a real client circuit.
    /// </summary>
    sealed class World
    {
        public Scene Scene { get; }
        public LLClientView Client { get; }

        readonly TestLLUDPServer server;
        readonly LandManagementModule land;
        readonly UUID callerSession;
        readonly Dictionary<string, ulong> memberships = new(StringComparer.Ordinal);
        readonly List<string> stray = new();
        readonly Dictionary<string, int> localIds = new(StringComparer.Ordinal);
        readonly Dictionary<string, SceneObjectGroup> added = new(StringComparer.Ordinal);

        public World(string caller, JsonArray members)
        {
            var config = new IniConfigSource();
            // serverside_object_permissions stays at its true default, so the
            // module's bypass is off and the gate is live (PermissionsModule.cs
            // 158). region_owner_is_god makes the estate owner an administrator
            // (164) and leaves region_manager_is_god at its false default (165),
            // which is what makes the estate-manager case a refusal. One
            // section: Nini refuses a second AddConfig of the same name.
            var startup = config.AddConfig("Startup");
            startup.Set("serverside_object_permissions", "true");
            startup.Set("region_owner_is_god", "true");

            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene("OwnersFixture", RegionId, 1000, 1000, config);
            Scene.RegionInfo.EstateSettings.EstateOwner = Agents["estate_owner"];
            Scene.RegionInfo.EstateSettings.AddEstateManager(Agents["estate_manager"]);

            foreach (var row in members)
            {
                var member = row!.AsObject();
                memberships[member["member"]!.GetValue<string>()] =
                    Convert.ToUInt64(member["powers"]!.GetValue<string>());
            }

            // Three overloads run before a case is asked anything, and the
            // proxy answers each: IsGroupMember (PermissionsModule.cs 535)
            // reads the two-key one and a row answers the held powers, an
            // absence answering null, which is the no-membership case; the
            // presence constructor's RefreshGroupMembership reads the one-key
            // array (LLClientView.cs 13206) and the active membership (13218),
            // and both run inside ScenePresence's constructor before the
            // circuit is handed back. Any other call is recorded, not answered,
            // so a stray query shows in the fixture.
            Scene.RegisterModuleInterface<IGroupsModule>(
                InputProxy.For<IGroupsModule>((method, args) =>
                {
                    int count = args?.Length ?? 0;
                    switch (method, count)
                    {
                        case ("GetMembershipData", 2):
                            if ((UUID)args[0] != GroupId)
                                return null;
                            foreach (var (member, powers) in memberships)
                            {
                                if (Agents[member] != (UUID)args[1])
                                    continue;
                                return new GroupMembershipData { GroupPowers = powers };
                            }
                            return null;
                        case ("GetMembershipData", 1):
                            {
                                var held = new List<GroupMembershipData>();
                                foreach (var (member, powers) in memberships)
                                {
                                    if (Agents[member] != (UUID)args[0])
                                        continue;
                                    held.Add(new GroupMembershipData
                                    {
                                        GroupID = GroupId,
                                        GroupPowers = powers,
                                    });
                                }
                                return held.ToArray();
                            }
                        case ("GetActiveMembershipData", 1):
                            foreach (var (member, powers) in memberships)
                            {
                                if (Agents[member] != (UUID)args[0])
                                    continue;
                                return new GroupMembershipData
                                {
                                    GroupID = GroupId,
                                    GroupPowers = powers,
                                };
                            }
                            return null;
                        default:
                            stray.Add(method + "/" + count);
                            return null;
                    }
                }));

            land = new LandManagementModule();
            // AddRegion takes the land channel (160) and subscribes OnNewClient
            // (173), so it runs before the circuit below; the permissions
            // module's AddRegion wires the permission event the gate reads, and
            // both run before the parcels, whose constructors read
            // scene.Permissions (LandObject.cs 327, 350). The prim count module
            // is what a region always carries and what the land module asks for
            // in RegionLoaded (188): without it AddLandObject leaves every
            // parcel's PrimCounts null (750-751) and the recount's own
            // FinalizeLandPrimCountUpdate faults reading it (1184), which the
            // event manager swallows and continues past. SetupSceneModules runs
            // every AddRegion before every RegionLoaded, so the interface is
            // registered by the time the land module looks for it.
            SceneHelpers.SetupSceneModules(
                Scene, config, land, new DefaultPermissionsModule(), new PrimCountModule());
            if (Scene.RequestModuleInterface<IPermissionsModule>() is not DefaultPermissionsModule)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");
            if (Scene.RequestModuleInterface<IPrimCountModule>() is not PrimCountModule)
                throw new InvalidOperationException("PrimCountModule did not register");
            if (Scene.LandChannel is not LandManagementModule)
                throw new InvalidOperationException("LandManagementModule did not take the land channel");

            server = ClientStackHelpers.AddUdpServer(Scene);
            (Client, callerSession) = ClientFor(caller);
            // The circuit's own sends and the login's own groups queries are
            // not this case's subject.
            ClearSent();
            stray.Clear();
        }

        /// <summary>
        /// Drop what the circuit was sent. The login's own packets and a case's
        /// own build and delete both send, and neither is what a case records.
        /// </summary>
        public void ClearSent()
        {
            server.PacketsSent.Clear();
            server.CategoriesSent.Clear();
        }

        public int LocalId(string name) =>
            localIds.TryGetValue(name, out int id)
                ? id
                : throw new InvalidOperationException("the world holds no parcel " + name);

        public void AddParcel(JsonObject row)
        {
            string name = row["name"]!.GetValue<string>();
            string owner = row["owner"]!.GetValue<string>();
            bool groupOwned = row["group_owned"]!.GetValue<bool>();
            var rect = row["rect"]!.AsArray();
            int x0 = rect[0]!.GetValue<int>();
            int y0 = rect[1]!.GetValue<int>();
            int x1 = rect[2]!.GetValue<int>();
            int y1 = rect[3]!.GetValue<int>();

            // The group-owned constructor (LandObject.cs 339-376) sets OwnerID
            // to the id it is given and GroupID to the same id when the parcel
            // is group owned, which is how group land is stored.
            var parcel = new LandObject(groupOwned ? GroupId : Agents[owner], groupOwned, Scene);
            parcel.LandData.Name = name;
            string group = Name(row, "group");
            if (group is not null)
                parcel.LandData.GroupID = Agents[group];
            parcel.SetLandBitmap(Bitmap(x0, y0, x1, y1));
            if (land.AddLandObject(parcel) is null)
                throw new InvalidOperationException("the land channel refused parcel " + name);
            localIds[name] = parcel.LandData.LocalID;
        }

        /// <summary>
        /// A cell bitmap in metres, the size AddLandObject compares against
        /// m_landIDList (759-764): a mismatch is logged and the cells are
        /// skipped, which would leave the parcel in the list and unreachable.
        /// </summary>
        static bool[,] Bitmap(int x0, int y0, int x1, int y1)
        {
            int cells = (int)Constants.RegionSize / Constants.LandUnit;
            var bitmap = new bool[cells, cells];
            for (int x = x0; x < x1; x += Constants.LandUnit)
            {
                for (int y = y0; y < y1; y += Constants.LandUnit)
                {
                    if (x < 0 || y < 0 || x >= Constants.RegionSize || y >= Constants.RegionSize)
                        throw new InvalidOperationException("the rectangle leaves the region");
                    bitmap[x / Constants.LandUnit, y / Constants.LandUnit] = true;
                }
            }
            return bitmap;
        }

        public void AddObject(JsonObject row)
        {
            string owner = row["owner"]!.GetValue<string>();
            string name = row["name"]!.GetValue<string>();
            int parts = row["parts"]!.GetValue<int>();
            var at = row["at"]!.AsArray();
            float x = at[0]!.GetValue<int>();
            float y = at[1]!.GetValue<int>();

            var group = SceneHelpers.CreateSceneObject(parts, Agents[owner], name + "-", 0x655000 + stored);
            stored += parts + 1;
            group.Name = name;
            // The position is set before the group joins the scene, so the
            // AbsolutePosition setter (SceneObjectGroup.cs 931-955) has no scene
            // to divert a crossing to and stores the vector on the root part,
            // which is what AbsolutePosition reads (934).
            group.AbsolutePosition = new Vector3(x, y, 25);
            string deeded = Name(row, "group");
            if (deeded is not null)
                group.GroupID = Agents[deeded];
            if (Boolean(row, "temporary"))
                group.RootPart.Flags |= PrimFlags.TemporaryOnRez;
            if (Boolean(row, "attachment"))
                group.IsAttachment = true;
            if (!Scene.AddNewSceneObject(group, false))
                throw new InvalidOperationException("the scene refused object " + name);
            added[name] = group;
        }

        /// <summary>
        /// Delete every object of the case's table that carries `deleted`, in
        /// the table's order, after every object of the case is in the scene.
        /// </summary>
        public void DeleteFlagged(JsonArray objects)
        {
            foreach (var row in objects)
            {
                var spec = row!.AsObject();
                if (Boolean(spec, "deleted"))
                    DeleteObject(spec["name"]!.GetValue<string>());
            }
        }

        /// <summary>
        /// The viewer's delete of one added object, after every object of the
        /// case is in the scene: <c>Scene.DeleteSceneObject</c> (Scene.cs
        /// 2923-2983), which is what the deRez and return paths end at. It runs
        /// <c>UnlinkSceneObject</c> (2992-3015), so the group leaves the scene
        /// graph the recount walks (LandManagementModule.cs 1202) and is marked
        /// <c>IsDeleted</c> (3009), and <c>TriggerObjectBeingRemovedFromScene</c>
        /// (2971-2974), whose handler drops it from every parcel's
        /// <c>primsOverMe</c> (1146-1154). The packets it sends are the circuit's
        /// own and <c>Case</c> clears them before the request.
        /// </summary>
        public void DeleteObject(string name)
        {
            if (!added.TryGetValue(name, out SceneObjectGroup? group))
                throw new InvalidOperationException("the world holds no object " + name);
            Scene.DeleteSceneObject(group, true);
        }

        /// <summary>
        /// An optional string field. A row that sets one to null stores the JSON
        /// null, and a row that omits it stores nothing; both answer null here,
        /// which is the field's absence.
        /// </summary>
        static string Name(JsonObject row, string key) =>
            row[key] is JsonValue value && value.GetValueKind() != JsonValueKind.Null
                ? value.GetValue<string>()
                : null;

        /// <summary>An optional flag, false when the row omits it.</summary>
        static bool Boolean(JsonObject row, string key) =>
            row[key] is JsonValue value && value.GetValue<bool>();

        /// <summary>
        /// One ParcelObjectOwnersRequest through the pin's own handler, and
        /// what the circuit was sent after it.
        /// </summary>
        public JsonObject Request(int localId)
        {
            var packet = (ParcelObjectOwnersRequestPacket)
                PacketPool.Instance.GetPacket(PacketType.ParcelObjectOwnersRequest);
            packet.AgentData.AgentID = Client.AgentId;
            packet.AgentData.SessionID = callerSession;
            packet.ParcelData.LocalID = localId;

            var handler = typeof(LLClientView).GetMethod(
                "HandleParcelObjectOwnersRequest", BindingFlags.NonPublic | BindingFlags.Static);
            if (handler is null)
                throw new InvalidOperationException(
                    "LLClientView.HandleParcelObjectOwnersRequest is missing");
            handler.Invoke(null, new object[] { Client, packet });

            var parcels = new JsonArray();
            foreach (var entry in land.AllParcels())
            {
                var data = entry.LandData;
                parcels.Add(new JsonObject
                {
                    ["local_id"] = data.LocalID,
                    ["name"] = data.Name,
                    ["owner"] = data.OwnerID.ToString(),
                    ["group"] = data.GroupID.IsZero() ? null : data.GroupID.ToString(),
                    ["group_owned"] = data.IsGroupOwned,
                });
            }

            var packets = new JsonArray();
            var blocks = new JsonArray();
            for (int i = 0; i < server.PacketsSent.Count; i++)
            {
                var sent = server.PacketsSent[i];
                string category = i < server.CategoriesSent.Count
                    ? server.CategoriesSent[i].ToString()
                    : "unknown";
                var row = new JsonObject
                {
                    ["kind"] = sent.Type.ToString(),
                    ["category"] = category,
                };
                if (sent is ParcelObjectOwnersReplyPacket reply)
                {
                    row["count"] = reply.Data.Length;
                    foreach (var block in reply.Data)
                    {
                        blocks.Add(new JsonObject
                        {
                            ["owner"] = block.OwnerID.ToString(),
                            ["is_group_owned"] = block.IsGroupOwned,
                            ["count"] = block.Count,
                            ["online_status"] = block.OnlineStatus,
                        });
                    }
                }
                packets.Add(row);
            }

            server.PacketsSent.Clear();
            server.CategoriesSent.Clear();

            return new JsonObject
            {
                ["parcels"] = parcels,
                ["sent"] = packets.Count > 0,
                ["packets"] = packets,
                ["blocks"] = blocks,
                ["stray"] = new JsonArray(stray.Select(call => (JsonNode)call).ToArray()),
            };
        }

        /// <summary>
        /// ClientStackHelpers.AddChildClient with a distinct remote endpoint,
        /// because the UDP server keys a client by that endpoint. The land
        /// module subscribes the parcel events through OnNewClient
        /// (LandManagementModule.cs 173, 214), so the module is registered by
        /// the time this runs.
        /// </summary>
        (LLClientView, UUID) ClientFor(string caller)
        {
            UUID agent = Agents[caller];
            // A session of its own, fixed for the run: the handler reads it
            // from the packet (LLClientView.cs 10953) and the circuit data
            // carries the same pair.
            UUID session = new UUID("65500000-0000-4000-8000-000000001e55");
            uint code = (uint)++circuitCounter;
            var endpoint = new IPEndPoint(IPAddress.Loopback, 39110 + (int)(code % 500));
            var packet = new UseCircuitCodePacket
            {
                CircuitCode = new UseCircuitCodePacket.CircuitCodeBlock
                {
                    Code = code,
                    ID = agent,
                    SessionID = session,
                },
            };
            var bytes = packet.ToBytes();
            var buffer = new UDPPacketBuffer(endpoint);
            buffer.DataLength = bytes.Length;
            Buffer.BlockCopy(bytes, 0, buffer.Data, 0, bytes.Length);
            var data = new AgentCircuitData { AgentID = agent, SessionID = session };
            Scene.AuthenticateHandler.AddNewCircuit(code, data);
            server.PacketReceived(buffer);
            var presence = Scene.GetScenePresence(agent);
            if (presence is null)
                throw new InvalidOperationException("the circuit created no presence for " + caller);
            if (presence.ControllingClient is not LLClientView client)
                throw new InvalidOperationException(
                    "the circuit has no LLClientView; presence " + presence.UUID
                    + " holds " + (presence.ControllingClient?.GetType().FullName ?? "null"));
            client.IsActive = true;
            return (client, session);
        }

        static int circuitCounter;
    }
}

/// <summary>
/// A DispatchProxy over one interface: only the calls the case supplies are
/// answered, and every other method name is reported to the caller. The pin has
/// no such type; each oracle carries its own.
/// </summary>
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

/// <summary>
/// Writes the pin's own log records to stderr. The host's factory is not built
/// here and <see cref="LoggerProvider"/>'s default is a null one, so without
/// this a failure the harness swallows leaves no trace at all — which is how a
/// circuit that never reaches a presence arrives as a bare "no presence".
/// Information and above only: a scene setup is verbose at Debug.
/// </summary>
sealed class StderrFactory : ILoggerFactory
{
    public void AddProvider(ILoggerProvider provider)
    {
    }

    public ILogger CreateLogger(string categoryName) => new StderrLogger(categoryName);

    public void Dispose()
    {
    }
}

sealed class StderrLogger : ILogger, IDisposable
{
    readonly string category;

    public StderrLogger(string category) => this.category = category;

    public IDisposable BeginScope<TState>(TState state) => this;

    public bool IsEnabled(LogLevel logLevel) => logLevel >= LogLevel.Information;

    public void Log<TState>(
        LogLevel logLevel,
        EventId eventId,
        TState state,
        Exception exception,
        Func<TState, Exception, string> formatter)
    {
        if (!IsEnabled(logLevel))
            return;
        Console.Error.WriteLine($"[{category}] {formatter(state, exception)}");
        if (exception is not null)
            Console.Error.WriteLine(exception);
    }

    public void Dispose()
    {
    }
}