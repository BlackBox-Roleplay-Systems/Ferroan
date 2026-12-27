// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// ossl-attach.txt: Q512's P4.G14.2 recording — the seven `os` attachment calls
// this row delivers, `osForceAttachToAvatar`, `osForceDetachFromAvatar`,
// `osForceDropAttachment`, `osForceDropAttachmentAt`, `osDropAttachment`,
// `osDropAttachmentAt` and `osGetNumberOfAttachments`. The two
// `osForceAttach…FromInventory` names are not here: they need
// `World.MoveTaskInventoryItem` (`Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs`
// 2127), which has no Ferroan counterpart, and the rez they feed is the
// region's own inventory worker, so no script call can hold its answer.
//
// The pin's bodies, all at `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` Pin10
// 7dbaf74dd6: 12954-12963 the force attach (High, `AttachObject` with
// `addToInventory: true` and `append: true`), 13016-13024 the force detach
// (High, `DetachSingleAttachmentToInv` on the group's `AttachedAvatar`),
// 13027-13034 the force drop and 13037-13044 the force drop at (High,
// `DetachSingleAttachmentToGround` on the group's `OwnerID`), 13369-13377 and
// 13380-13388 the two `osDrop*` (Moderate, the same drop behind a
// `PERMISSION_ATTACH` test that shouts and returns), and 14009-14023 the count
// (Moderate, a strided point/count pair list). The module side is
// `Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`:
// `DetachSingleAttachmentToGround` 818-824 for the two-argument form whose
// 2.5 m offset is at 820-822, and 826-904 for the four-argument form (the
// `AttachedAvatar` guard 839, the temp refusal 844-846, the `LastAttachPoint`
// write 863 and the resume of the scripts at 897-900),
// `DetachSingleAttachmentToInv` 916-976 and
// `UpdateDetachedObject` 1242-1277.
//
// Three stances of the gate, and the recording has to hold all three because
// they answer with three different texts. The harness builds its own
// `IniConfigSource`, so the shipped `osslDefaultEnable.ini` is not loaded here
// and a section that sets no `[OSSL]` key gets the gate's own default:
// `AllowOSFunctions` true and `OSFunctionThreatLevel` VeryLow (`OsslGate.cs`
// 93-108). Fourteen sections run the stance a shipped region reads instead —
// `OsslShippedStance` below, the file's own keys, which `RegionServer.ini.example`
// 1379 includes — because that is the configuration a shipped region runs, and it
// answers these seven with two texts and not with the default's threat level:
// six estate-token refusals and one `false` line's "disabled in region
// configuration" (`OsslGate.cs` 213). Each of the fourteen carries an attachment
// present and absent, because a gate refusal throws (`OsslGate.Check` 121-128
// wraps `Test`'s reason in a `VMException`) and the script stops, so a state test
// placed ahead of the check would say `done` in the absent half and damage the
// object in the worn half where the pin kills it either way. The other two
// sections carry one key each, which ties each text to the line that produced it
// rather than to ten at once: an estate-token line, refused because the test
// scene's estate owner is a random UUID no agent holds
// (`Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs` 157-158), and a `false`
// line, which is `functionControl == 0`. The threat level's text is the one no
// shipped section reaches, the file giving every one of the seven an `Allow_`
// line the gate answers on and never tests the level for;
// `fixtures/ossl-gate/cases.txt` carries that branch from the same pin under a
// placeholder name.
//
// The ten allowed sections then run the behaviour with `Allow_<fn> = true`,
// which is `AllowedControlFlags.ALL` and short-circuits both tests. They are
// what tells apart the calls the row has to keep distinct: the force attach's
// point 0 falling back to the left hand and the already-attached test at 12961
// answering silently before the point is used, so this set's out-of-range point
// reaches no refusal and Q478's `attach.txt` is its witness; the `osDrop*`
// permission shout landing before the
// attachment test, so it shouts while nothing is worn too; both drops answering
// nothing and moving nothing when the grant holds the permission and no object
// is worn, which no shipped section can show because the gate stops the script
// before either test; the plain drop landing 2.5 m along the wearer's +X with an
// identity rotation and the drop-at landing exactly where the script said with
// exactly the rotation it said; the temp attachment the module refuses at
// 844-846; the force detach stopping the script where the `osDrop*` resume it;
// and the count's strided pairs, its empty list for an avatar that is not here,
// and its reading of a float and of texts, a hex one included, as integers.
//
// The rig wears with `silent: true` so no rig wear posts an attach event ahead
// of the script's own first say, and it disarms the avatar factory's
// appearance-save timer the way `tools/attachments-oracle`'s DetachRig does
// (Program.cs 2063-2077): a wear with `addToInventory: true` queues a save, and
// this scene has no avatar-service module, so the save would die on a
// thread-pool thread. The wear's own inventory item is generated by the pin's
// copy path with a random id, so `fromitem` is recorded by role — `set` or
// `zero` — and never as a value, the rule DetachRig states at 2394.
//
// The script's own item and asset ids are pinned per section instead, in this
// row's block, because the kill shout the sixteen gate sections record spells
// the asset key and a random one would make the recording differ on every run.
// That is the one value in the recording a reader cannot see: no line names it,
// and the replay reads it back out of the shout it compares.
//
// The recording's lines, per section: the engine, the `[OSSL]` keys the section
// ran under or `(shipped)`, the script's hash, the part and its owner and
// position, the two agents and theirs, the grant the section ran under, the
// wear the rig made before the run, every say on channel 0 and every
// DEBUG_CHANNEL shout as a `said` line in emission order, the wearer's worn
// count, the group's own facts or `group gone`, the run state, its status,
// whether it is still on the run queue and the queue the run left. The group's
// facts are the only witness of where a dropped object landed and with which
// rotation: a `said` line cannot see them, so the four drop sections would
// otherwise record nothing that distinguishes a drop from a refusal.

using OpenSim.Region.CoreModules.Avatar.Attachments;
using OpenSim.Region.CoreModules.Avatar.AvatarFactory;
using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class OsslAttachRecordingSet : RecordingSet
    {
        public override string Name => "ossl-attach";

        public override string Record(string revision, bool yengine) => RunOsslAttach(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("ossl-attach-force-attach.lsl", OsslForceAttachScript),
                ("ossl-attach-force-detach.lsl", OsslForceDetachScript),
                ("ossl-attach-force-drop.lsl", OsslForceDropScript),
                ("ossl-attach-force-drop-at.lsl", OsslForceDropAtScript),
                ("ossl-attach-drop.lsl", OsslDropScript),
                ("ossl-attach-drop-at.lsl", OsslDropAtScript),
                ("ossl-attach-count.lsl", OsslCountScript),
                ("ossl-attach-allow.lsl", OsslAllowAttachScript),
                ("ossl-attach-drop-ground.lsl", OsslDropGroundScript),
                ("ossl-attach-drop-at-allowed.lsl", OsslDropAtAllowedScript),
                ("ossl-attach-drop-noperm.lsl", OsslDropNoPermScript),
                ("ossl-attach-drop-temp.lsl", OsslDropTempScript),
                ("ossl-attach-drop-absent.lsl", OsslDropAbsentScript),
                ("ossl-attach-detach-absent.lsl", OsslDetachAbsentScript),
                ("ossl-attach-detach-present.lsl", OsslDetachPresentScript),
            };
    }

    // The recording's fixed ids, none of them used by another set: the script's
    // part, the wearer the grant and the count name, a second agent the count's
    // not-here read names, the inventory item id the wear's copy path stands in
    // for in the one section that records a from-item wear by role, and a key no
    // agent holds for the count's not-here read.
    private static readonly UUID OsslPart = new("00000000-0000-0000-0000-000051200001");
    private static readonly UUID OsslWearer = new("00000000-0000-0000-0000-000051200002");
    private static readonly UUID OsslOther = new("00000000-0000-0000-0000-000051200003");
    private static readonly UUID OsslMissing = new("00000000-0000-0000-0000-000051200004");
    private const string OsslPrimName = "Q512Prim";
    private static readonly Vector3 OsslPartAt = new(20.5f, 40f, 23f);
    private static readonly Vector3 OsslWearerAt = new(12.5f, 46f, 23f);
    private static readonly Vector3 OsslOtherAt = new(18.5f, 46f, 23f);

    // The drop-at section's absolute place and rotation. Every component is a
    // binary fraction, so the position the module writes at 874 and the rotation
    // at 877 round-trip through the recording's own words — decimal for the
    // position, hex bits for the rotation — and through an `f32` on the Rust side
    // without a last-bit disagreement. The rotation is 180 degrees about X and is
    // not the identity, which is what 875's test reads: an identity rotation
    // leaves the group's own rotation alone.
    private const string OsslDropAtText = "<31.25, 12.5, 24.75>";
    private const string OsslDropRotText = "<1, 0, 0, 0>";
    private static readonly Vector3 OsslDropAt = new(31.25f, 12.5f, 24.75f);

    // The four points the scripts' constants are built from, read off the
    // OpenMetaverse enum the pin links rather than copied, as Q478's set does.
    // `BAD` is one past the bound the module refuses at 671-675, which no
    // section reaches: the already-attached test at 12961 answers first.
    private static int OsslChest => (int)AttachmentPoint.Chest;
    private static int OsslLeftHand => (int)AttachmentPoint.LeftHand;
    private static int OsslLastValid => (int)AttachmentPoint.LastValid;
    private static int OsslBadPoint => OsslLastValid + 1;

    /// <summary>
    /// The wear the rig makes before the run, and how the run is allowed to end.
    /// `Temp` wears with `addToInventory: false`, the shape the module's temp
    /// guard at 844-846 and the inventory detach's nil branch at 929-947 both
    /// read; `Inventory` wears the way `osForceAttachToAvatar` itself does.
    /// </summary>
    private enum OsslWear
    {
        None,
        Inventory,
        Temp,
    }

    /// <summary>
    /// How a section ends. `Stopped` is the gate's `VMException`, `Said` is the
    /// script reaching its last `llSay(0, "done")` and holding, and `Gone` is the
    /// module taking the group and its scripts out of the scene — where the
    /// script still finishes the event that was running, so the says are recorded
    /// and the run state is not.
    /// </summary>
    private enum OsslEnd
    {
        Stopped,
        Said,
        Gone,
    }

    /// <param name="Check">
    /// The one fact about the run the recording does not itself pin down, so the
    /// section cannot quietly record a refusal where a landing was meant: the
    /// drop sections assert the object left the wearer or stayed on it, and the
    /// drop-at section asserts where it landed. A section without one records
    /// whatever the pin did.
    /// </param>
    private sealed record OsslSection(
        string Name,
        string Script,
        string[] Ossl,
        UUID Granter,
        int Mask,
        OsslWear Wear,
        OsslEnd End,
        Action<OsslRig> Check = null);

    /// <summary>The `[OSSL]` key that lets one call through the gate.</summary>
    private static string OsslAllow(string function) => "Allow_" + function + " = true";

    /// <summary>
    /// The `[OSSL]` stance a shipped region reads, which the fourteen
    /// `shipped-*` sections carry and an empty section does not.
    /// `RegionServer.ini.example` 1379 includes
    /// `config-include/osslDefaultEnable.ini`, so a shipped region reads those
    /// keys and a region with no `[OSSL]` section reads the gate's defaults
    /// instead, and for these seven calls the two differ: the shipped file sets
    /// `Allow_osForceDetachFromAvatar = false` at 210, which the gate answers
    /// with "disabled in region configuration" rather than with the threat level
    /// the default stance produces, and it gives the other six the estate form
    /// instead of nothing, which the gate answers on the tokens and not on the
    /// level. The `${OSSL|osslParcelO}` prefix the six carry is a Nini variable
    /// the gate never expands — it reads the raw value and splits it on commas
    /// (OsslGate.cs 138-205) — so what the shipped line means is the estate form,
    /// and that is what a shipped case writes, as Q541's does at
    /// ForcedLink.cs 444-448. The three keys the gate honours for every function
    /// (11, 23 and 33) are written beside them so the recorded stance is the
    /// file's and not the gate's default; `AllowMODFunctions` and
    /// `AllowLightShareFunctions` (16 and 20) are not, because no `os*` call
    /// reads them.
    /// </summary>
    private static string[] OsslShippedStance =>
    [
        "AllowOSFunctions = true",
        "PermissionErrorToOwner = false",
        "OSFunctionThreatLevel = VeryLow",
        // osslDefaultEnable.ini 131, 132, 140, 156, 160, 161 and 210, in the
        // file's own order.
        "Allow_osDropAttachment = ESTATE_MANAGER,ESTATE_OWNER",
        "Allow_osDropAttachmentAt = ESTATE_MANAGER,ESTATE_OWNER",
        "Allow_osGetNumberOfAttachments = ESTATE_MANAGER,ESTATE_OWNER",
        "Allow_osForceAttachToAvatar = ESTATE_MANAGER,ESTATE_OWNER",
        "Allow_osForceDropAttachment = ESTATE_MANAGER,ESTATE_OWNER",
        "Allow_osForceDropAttachmentAt = ESTATE_MANAGER,ESTATE_OWNER",
        "Allow_osForceDetachFromAvatar = false",
    ];

    private static IEnumerable<OsslSection> OsslSections()
    {
        // The shipped stance, every call with an attachment absent and with one
        // present. The worn half wears silently and without an inventory item,
        // so what differs between the two halves is the module's `IsAttachment`
        // and nothing else. Both halves carry `OsslShippedStance` and not an empty
        // section: an empty section leaves the gate on its own defaults, which is
        // a configuration no shipped region runs and which answers
        // `osForceDetachFromAvatar` with the threat level rather than with the
        // disabled text the file's `false` produces.
        foreach ((string name, string script) in new[]
        {
            ("force-attach", OsslForceAttachScript),
            ("force-detach", OsslForceDetachScript),
            ("force-drop", OsslForceDropScript),
            ("force-drop-at", OsslForceDropAtScript),
            ("drop", OsslDropScript),
            ("drop-at", OsslDropAtScript),
            ("count", OsslCountScript),
        })
        {
            yield return new OsslSection(
                "shipped-" + name + "-absent", script, OsslShippedStance, UUID.Zero, 0, OsslWear.None,
                OsslEnd.Stopped);
            yield return new OsslSection(
                "shipped-" + name + "-worn", script, OsslShippedStance, UUID.Zero, 0, OsslWear.Temp,
                OsslEnd.Stopped);
        }

        // The two texts the shipped ini produces for these names on their own,
        // one key each: an estate-token line, refused because the test scene's
        // estate owner is a random UUID, and a `false` line, which is the pin's
        // zero control flags. `OsslShippedStance` carries both among its ten, and these
        // two keep each text tied to the one key that produces it.
        yield return new OsslSection(
            "stance-estate-token", OsslForceAttachScript,
            ["Allow_osForceAttachToAvatar = ESTATE_MANAGER,ESTATE_OWNER"],
            UUID.Zero, 0, OsslWear.None, OsslEnd.Stopped);
        yield return new OsslSection(
            "stance-disabled", OsslForceDetachScript,
            ["Allow_osForceDetachFromAvatar = false"],
            UUID.Zero, 0, OsslWear.None, OsslEnd.Stopped);

        // The allowed sections. `osForceAttachToAvatar` is named in every one
        // whose script wears its own object, and the `osDrop*` pair is the only
        // place the item's own permission mask is read.
        yield return new OsslSection(
            "allow-attach", OsslAllowAttachScript,
            [OsslAllow("osForceAttachToAvatar")],
            OsslWearer, 0, OsslWear.None, OsslEnd.Said);
        yield return new OsslSection(
            "allow-drop-ground", OsslDropGroundScript,
            [OsslAllow("osForceAttachToAvatar"), OsslAllow("osForceDropAttachment")],
            OsslWearer, 0, OsslWear.None, OsslEnd.Said,
            rig =>
            {
                Require(rig.Wearer.GetAttachmentsCount() == 0, "the plain drop left the object worn");
                Require(rig.Group.FromItemID.IsZero(), "the plain drop left the group's inventory item set");
                Require(
                    rig.Group.AttachmentPoint == 0,
                    "the plain drop left the group attached at " + rig.Group.AttachmentPoint);
            });
        yield return new OsslSection(
            "allow-drop-at", OsslDropAtAllowedScript,
            [OsslAllow("osForceAttachToAvatar"), OsslAllow("osDropAttachmentAt")],
            OsslWearer, SlConst.PERMISSION_ATTACH, OsslWear.None, OsslEnd.Said,
            rig =>
            {
                Require(
                    Vector3.Distance(rig.Group.AbsolutePosition, OsslDropAt) < 0.001f,
                    "the drop at landed at " + V(rig.Group.AbsolutePosition) + ", not at " + V(OsslDropAt));
                Quaternion rot = rig.Group.GroupRotation;
                Require(
                    rot.X == 1f && rot.Y == 0f && rot.Z == 0f && rot.W == 0f,
                    "the drop at left the rotation " + RotBits(rot));
            });
        yield return new OsslSection(
            "allow-drop-noperm", OsslDropNoPermScript,
            [OsslAllow("osForceAttachToAvatar"), OsslAllow("osDropAttachment"), OsslAllow("osDropAttachmentAt")],
            OsslWearer, 0, OsslWear.None, OsslEnd.Said,
            rig =>
            {
                Require(
                    rig.Wearer.GetAttachmentsCount() == 1,
                    "a refused drop took the object off the wearer");
                Require(!rig.Group.FromItemID.IsZero(), "a refused drop cleared the inventory item");
            });
        yield return new OsslSection(
            "allow-drop-temp", OsslDropTempScript,
            [OsslAllow("osForceDropAttachment")],
            OsslWearer, 0, OsslWear.Temp, OsslEnd.Said,
            rig =>
            {
                Require(
                    rig.Wearer.GetAttachmentsCount() == 1,
                    "the temp drop took the object off the wearer");
                Require(
                    rig.Group.AttachmentPoint == (uint)OsslChest,
                    "the temp drop moved the group to point " + rig.Group.AttachmentPoint);
            });
        yield return new OsslSection(
            "allow-drop-absent", OsslDropAbsentScript,
            [OsslAllow("osDropAttachment"), OsslAllow("osDropAttachmentAt")],
            OsslWearer, SlConst.PERMISSION_ATTACH, OsslWear.None, OsslEnd.Said,
            rig =>
            {
                Require(
                    rig.Wearer.GetAttachmentsCount() == 0,
                    "a drop with nothing worn put the object on the wearer");
                Require(
                    rig.Group.AttachmentPoint == 0,
                    "a drop with nothing worn attached the group at " + rig.Group.AttachmentPoint);
                Require(
                    Vector3.Distance(rig.Group.AbsolutePosition, OsslPartAt) < 0.001f,
                    "a drop with nothing worn moved the group to " + V(rig.Group.AbsolutePosition));
            });
        yield return new OsslSection(
            "allow-detach-absent", OsslDetachAbsentScript,
            [OsslAllow("osForceDetachFromAvatar")],
            OsslWearer, 0, OsslWear.None, OsslEnd.Said);
        yield return new OsslSection(
            "allow-detach-present", OsslDetachPresentScript,
            [OsslAllow("osForceDetachFromAvatar")],
            OsslWearer, 0, OsslWear.Temp, OsslEnd.Gone);
        yield return new OsslSection(
            "allow-count", OsslCountScript,
            [OsslAllow("osGetNumberOfAttachments")],
            OsslWearer, 0, OsslWear.None, OsslEnd.Said);
        yield return new OsslSection(
            "allow-count-worn", OsslCountScript,
            [OsslAllow("osGetNumberOfAttachments")],
            OsslWearer, 0, OsslWear.Inventory, OsslEnd.Said);
    }

    private static string RunOsslAttach(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "point chest " + OsslChest);
        Line(sb, "point lhand " + OsslLeftHand);
        Line(sb, "point last-valid " + OsslLastValid);
        Line(sb, "point bad " + OsslBadPoint);
        Line(sb, "drop-at " + OsslDropAtText + " " + OsslDropRotText);
        // The two columns the script's own row carries, as Q478's set records
        // them: the replay writes both from these lines and a mistranscribed
        // constant on either side of the port finds no script row and answers
        // every section as a null item.
        Line(sb, "atype lsltext " + (int)OpenMetaverse.AssetType.LSLText);
        Line(sb, "itype lsl " + (int)OpenMetaverse.InventoryType.LSL);
        Line(sb, "perm attach " + SlConst.PERMISSION_ATTACH);
        Line(sb, "wearer " + OsslWearer + " at " + V(OsslWearerAt));
        Line(sb, "other " + OsslOther + " at " + V(OsslOtherAt));
        Line(sb, "missing " + OsslMissing);

        // The index is the section's position in the recording's order, and it
        // picks the two ids the rez below pins.
        int index = 0;
        foreach (OsslSection section in OsslSections())
        {
            using OsslRig rig = OsslBuildRig(yengine, section, index);
            WriteOsslSection(sb, rig, section);
            index++;
        }

        return sb.ToString();
    }

    // ── The scripts ──────────────────────────────────────────────────────────

    /// <summary>
    /// The shared preamble: the four ids and points the scripts name, the drop's
    /// absolute place and rotation, and the dump every list read runs through.
    /// The dump says the list's length and then each entry's index, its type and
    /// its text, so a list that answers the wrong entries, the wrong order or the
    /// wrong sniff fails the compare — the same dump Q478's set uses, for the
    /// same reason.
    /// </summary>
    private static string OsslPreamble(string title)
    {
        var sb = new StringBuilder();
        sb.Append("// Q512 (P4.G14.2): the os attachment recording script, the ").Append(title)
            .Append(" battery.\n");
        sb.Append("string WEARER = \"").Append(OsslWearer).Append("\";\n");
        sb.Append("string OTHER = \"").Append(OsslOther).Append("\";\n");
        sb.Append("string MISSING = \"").Append(OsslMissing).Append("\";\n");
        sb.Append("integer CHEST = ").Append(OsslChest).Append(";\n");
        sb.Append("integer LHAND = ").Append(OsslLeftHand).Append(";\n");
        sb.Append("integer BAD = ").Append(OsslBadPoint).Append(";\n");
        sb.Append("\n");
        sb.Append("integer dump(list l, string tag)\n{\n");
        sb.Append("    integer n = llGetListLength(l);\n");
        sb.Append("    integer i;\n");
        sb.Append("    llSay(0, tag + \" n \" + (string)n);\n");
        sb.Append("    for (i = 0; i < n; i++)\n");
        sb.Append("        llSay(0, tag + \" e\" + (string)i + \" t\" + (string)llGetListEntryType(l, i) + \" \" + (string)llList2String(l, i));\n");
        sb.Append("    return n;\n}\n\n");
        return sb.ToString();
    }

    /// <summary>
    /// One shipped section's script: the call with its own arguments and then a
    /// say the gate's refusal never lets through. The say is the witness — a
    /// gate that ran after a state or argument test would let it through in one
    /// of the two halves.
    /// </summary>
    private static string OsslShipped(string title, string call)
        => OsslPreamble(title) + "default\n{\n    state_entry()\n    {\n        " + call
         + "\n        llSay(0, \"done\");\n    }\n}\n";

    private static string OsslForceAttachScript
        => OsslShipped("force attach", "osForceAttachToAvatar(CHEST);");

    private static string OsslForceDetachScript
        => OsslShipped("force detach", "osForceDetachFromAvatar();");

    private static string OsslForceDropScript
        => OsslShipped("force drop", "osForceDropAttachment();");

    private static string OsslForceDropAtScript
        => OsslShipped("force drop at", "osForceDropAttachmentAt(" + OsslDropAtText + ", " + OsslDropRotText + ");");

    private static string OsslDropScript
        => OsslShipped("drop", "osDropAttachment();");

    private static string OsslDropAtScript
        => OsslShipped("drop at", "osDropAttachmentAt(" + OsslDropAtText + ", " + OsslDropRotText + ");");

    private static string OsslCountScript => OsslPreamble("count") + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        // The strided pair list: the point asked for, then its count. A point named twice is\n"
        + "        // answered twice, and a point at or below zero is appended and answered 0. An agent\n"
        + "        // who is here and holds nothing answers the point and 0; an agent no one holds, and\n"
        + "        // an empty point list, each answer the empty list, which is a different answer.\n"
        + "        dump(osGetNumberOfAttachments(WEARER, [CHEST, CHEST, LHAND, 0, -1]), \"c1\");\n"
        + "        dump(osGetNumberOfAttachments(OTHER, [CHEST]), \"c2\");\n"
        + "        dump(osGetNumberOfAttachments(MISSING, [CHEST]), \"c3\");\n"
        + "        dump(osGetNumberOfAttachments(WEARER, []), \"c4\");\n"
        + "        // The entry reader, `LSLList.GetLSLIntegerItem` (LSLList.cs 414-435), which the\n"
        + "        // engine's own port calls and not the OpenSim module's `listObjToInt`: a float\n"
        + "        // truncates toward zero, a text goes through `Util.Encoding.CastToInt` — a hex\n"
        + "        // prefix and a number with trailing junk both read — and an unparseable text\n"
        + "        // answers 0. Every entry carries its pair: the module a port might read instead\n"
        + "        // skips a float and an unparseable text alike, and for c6 answers two lines where\n"
        + "        // the pin answers six, and for c5 none where the pin answers four.\n"
        + "        dump(osGetNumberOfAttachments(WEARER, [1.7, -2.5]), \"c5\");\n"
        + "        dump(osGetNumberOfAttachments(WEARER, [\"42\", \"abc\", \"0x10\"]), \"c6\");\n"
        + "        llSay(0, \"done\");\n    }\n}\n";

    /// <summary>
    /// The allowed attach battery: the point 0 fallback to the left hand, and the
    /// already-attached refusal at 12961, which answers before the point is used,
    /// so the script's one-past-the-bound call reaches no refusal of the module's
    /// at 671-675. Both are silent, and the grant holds no PERMISSION_ATTACH,
    /// which is what tells the force attach apart from `llAttachToAvatar`, the
    /// call Q478 records. The script attaches itself, so its own wear is what
    /// `fromitem set` and `last 5` name at the end of the section.
    /// </summary>
    private static string OsslAllowAttachScript => OsslPreamble("force attach, allowed") + "default\n{\n"
        + "    attach(key id)\n    {\n        // The event the pin posts from TriggerOnAttach through the\n"
        + "        // engine's OnAttach, carrying the wearer's key text.\n"
        + "        llSay(0, \"ev \" + (string)id);\n    }\n"
        + "    state_entry()\n    {\n"
        + "        llSay(0, \"s0 \" + (string)llGetAttached());\n"
        + "        // Point 0: the module's fallback reads the shape's stored point, finds none, and the\n"
        + "        // left hand is where 664-669 lands a group with neither.\n"
        + "        osForceAttachToAvatar(0);\n"
        + "        llSay(0, \"s1 \" + (string)llGetAttached());\n"
        + "        // Already worn: 12961 refuses the second attach silently, as llAttachToAvatar does.\n"
        + "        osForceAttachToAvatar(CHEST);\n"
        + "        llSay(0, \"s2 \" + (string)llGetAttached());\n"
        + "        // One past the bound, and already worn besides: 12961 answers before the\n"
        + "        // module's own 671-675 refusal is reached.\n"
        + "        osForceAttachToAvatar(BAD);\n"
        + "        llSay(0, \"s3 \" + (string)llGetAttached());\n"
        + "        llSay(0, \"done\");\n    }\n}\n";

    /// <summary>
    /// The plain force drop, with the object worn by the script itself so the
    /// wear's own inventory item is what 845's guard reads. Where it lands is the
    /// recording's whole point: 820-822 puts it 2.5 m along the wearer's +X with
    /// an identity rotation, and the group's facts are the only lines that can
    /// see it.
    /// </summary>
    private static string OsslDropGroundScript => OsslPreamble("force drop, allowed") + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llSay(0, \"s0 \" + (string)llGetAttached());\n"
        + "        osForceAttachToAvatar(CHEST);\n"
        + "        llSay(0, \"s1 \" + (string)llGetAttached());\n"
        + "        osForceDropAttachment();\n"
        + "        llSay(0, \"s2 \" + (string)llGetAttached());\n"
        + "        llSay(0, \"done\");\n    }\n}\n";

    /// <summary>
    /// The `osDropAttachmentAt` with the permission it reads: the group lands at
    /// the script's absolute place and takes the script's rotation, 874-877, the
    /// rotation being applied only because 875's test finds it is not the
    /// identity.
    /// </summary>
    private static string OsslDropAtAllowedScript => OsslPreamble("drop at, allowed") + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        osForceAttachToAvatar(CHEST);\n"
        + "        osDropAttachmentAt(" + OsslDropAtText + ", " + OsslDropRotText + ");\n"
        + "        llSay(0, \"done\");\n    }\n}\n";

    /// <summary>
    /// The two `osDrop*` with no PERMISSION_ATTACH on the item: 13372 and 13383
    /// shout and return, and the shout runs before the `IsAttachment` test at
    /// 13373 and 13384, so it lands while the object is worn and would land while
    /// nothing is worn too. The object stays worn, which the group's facts record.
    /// </summary>
    private static string OsslDropNoPermScript => OsslPreamble("drop without the permission") + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        osForceAttachToAvatar(CHEST);\n"
        + "        osDropAttachment();\n"
        + "        llSay(0, \"s1 \" + (string)llGetAttached());\n"
        + "        osDropAttachmentAt(" + OsslDropAtText + ", " + OsslDropRotText + ");\n"
        + "        llSay(0, \"s2 \" + (string)llGetAttached());\n"
        + "        llSay(0, \"done\");\n    }\n}\n";

    /// <summary>
    /// The force drop on a temp attachment: the wear carried no inventory item, so
    /// 844-846 refuses and the object stays worn. The force attach itself needs no
    /// permission, which is why this section grants it none and still wears the
    /// object through the rig instead.
    /// </summary>
    private static string OsslDropTempScript => OsslPreamble("force drop on a temp attachment") + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llSay(0, \"s0 \" + (string)llGetAttached());\n"
        + "        osForceDropAttachment();\n"
        + "        llSay(0, \"s1 \" + (string)llGetAttached());\n"
        + "        llSay(0, \"done\");\n    }\n}\n";

    /// <summary>
    /// Both drops while nothing is worn, under a grant that holds the attach
    /// permission. The permission test at `OSSL_Api.cs` 4590 and 4604 passes, the
    /// module resolves, and `AttachmentsModule.cs` 839's `AttachedAvatar` test
    /// returns with the group where it was and with no say — so this is the only
    /// section that tells a silent refusal apart from a drop that rezzed the
    /// object at the wearer's feet or shouted about a permission, and the shipped
    /// sections cannot, because the gate stops the script before either.
    /// </summary>
    private static string OsslDropAbsentScript => OsslPreamble("both drops, nothing worn") + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llSay(0, \"s0 \" + (string)llGetAttached());\n"
        + "        osDropAttachment();\n"
        + "        llSay(0, \"s1 \" + (string)llGetAttached());\n"
        + "        osDropAttachmentAt(" + OsslDropAtText + ", " + OsslDropRotText + ");\n"
        + "        llSay(0, \"s2 \" + (string)llGetAttached());\n"
        + "        llSay(0, \"done\");\n    }\n}\n";

    /// <summary>
    /// The force detach while nothing is worn: 13019's `IsAttachment` test
    /// returns and the script goes on, which is the half of this call the
    /// allowed sections can record with the object still in the scene.
    /// </summary>
    private static string OsslDetachAbsentScript => OsslPreamble("force detach, nothing worn") + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        osForceDetachFromAvatar();\n"
        + "        llSay(0, \"s0 \" + (string)llGetAttached());\n"
        + "        llSay(0, \"done\");\n    }\n}\n";

    /// <summary>
    /// The force detach while the object is worn. The wear carried no inventory
    /// item, so the module takes its temp branch — `FromItemID` zero, 932-949 —
    /// which deletes the object and unloads its scripts inside the call. The
    /// script reads `llGetAttached()` after the call and says one line more, and
    /// whether the line after an unload is delivered belongs to the engine's
    /// timing and not to this row: the section records the says it got and
    /// demands only what is certain, the object gone from the scene and the
    /// interpreter gone with it.
    /// </summary>
    private static string OsslDetachPresentScript => OsslPreamble("force detach, worn") + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        osForceDetachFromAvatar();\n"
        + "        llSay(0, \"after \" + (string)llGetAttached());\n"
        + "        llSay(0, \"done\");\n    }\n}\n";

    // ── The rig ──────────────────────────────────────────────────────────────

    private sealed class OsslRig : IDisposable
    {
        public SchedulerHarness Harness;
        public OsslSection Section;
        public SceneObjectPart Part;
        public SceneObjectGroup Group;
        public UUID Item;
        public ScenePresence Wearer;

        public void Dispose()
        {
            Harness?.Dispose();
            Harness = null;
        }
    }

    /// <summary>
    /// One section's scene: the pin's attach stack as Q478's set installs it, the
    /// section's `[OSSL]` keys, the two agents, the part owned by the wearer, the
    /// script rez'd into it with the section's grant written on the rezzed item,
    /// and the wear the section asks for. Built fresh per section, so no section
    /// sees another's presence, group, queue or timer.
    /// </summary>
    private static OsslRig OsslBuildRig(bool yengine, OsslSection section, int index)
    {
        var rig = new OsslRig { Section = section };
        var attachments = new AttachmentsModule();
        var factory = new AvatarFactoryModule();
        rig.Harness = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                cfg.AddConfig("Modules").Set("InventoryAccessModule", "BasicInventoryAccessModule");
                if (section.Ossl.Length > 0)
                {
                    // `IConfig.Set` answers nothing, so each key is its own
                    // statement, as Q418's creation set writes them.
                    IConfig ossl = cfg.AddConfig("OSSL");
                    foreach (string key in section.Ossl)
                    {
                        int at = key.IndexOf('=');
                        ossl.Set(key.Substring(0, at).Trim(), key.Substring(at + 1).Trim());
                    }
                }
            },
            withYEngine: yengine);
        RequireEngines(rig.Harness, yengine);
        SceneHelpers.SetupSceneModules(
            rig.Harness.Scene, rig.Harness.Config,
            new ChatModule(), attachments, new BasicInventoryAccessModule(), factory);
        Require(
            rig.Harness.Scene.RequestModuleInterface<IAttachmentsModule>() != null,
            "the attach rig registered the attachments module and it does not resolve");
        OsslDisarmSaveTimer(factory);

        // The inventory the wear's copy path writes into and the drop deletes
        // from, seeded the way the pin's rig seeds it.
        rig.Harness.Scene.InventoryService.CreateUserInventory(OsslWearer);
        Require(Viewer(rig.Harness, OsslWearer, OsslWearerAt) != null, "the wearer is not in the scene");
        rig.Wearer = rig.Harness.Scene.GetScenePresence(OsslWearer);
        Require(rig.Wearer != null, "the wearer's presence does not resolve");
        Viewer(rig.Harness, OsslOther, OsslOtherAt);

        rig.Part = new SceneObjectPart(OsslWearer, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = OsslPrimName,
            UUID = OsslPart,
            Scale = Vector3.One,
        };
        rig.Group = new SceneObjectGroup(rig.Part);
        rig.Harness.Scene.AddNewSceneObject(rig.Group, false);
        rig.Group.AbsolutePosition = OsslPartAt;

        rig.Item = OsslRezScript(rig, section, index);
        TaskInventoryItem self = rig.Part.Inventory.GetInventoryItem(rig.Item);
        Require(self != null, "the rezzed item is not the part's");
        self.PermsGranter = section.Granter;
        self.PermsMask = section.Mask;

        if (section.Wear != OsslWear.None)
        {
            Require(
                attachments.AttachObject(
                    rig.Wearer, rig.Group, (uint)OsslChest, true,
                    section.Wear == OsslWear.Inventory, false, UUID.Zero),
                "the rig's own wear did not take");
        }

        return rig;
    }

    /// <summary>
    /// The section's script into its own part, with both ids pinned.
    ///
    /// The harness's `RezScriptInto` (`Tests/InWorldz.Phlox.Tests/
    /// SchedulerHarness.cs` 311-319) is the only form that reaches a part other
    /// than the harness's own prim, and it randoms the item and the asset
    /// (`TaskInventoryHelpers.AddScript`'s two-uuid overload, the same one its
    /// own three-argument `RezScript` at 255-267 takes pinned). The asset is the
    /// key the kill shout spells —
    /// `Script {asset} encountered a problem and was stopped: {reason}`
    /// (`Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs` 3475) — and
    /// sixteen sections here record one, so a random key makes the recording
    /// differ on every run and its digest match nothing a second run writes.
    /// Every other set that records a kill shout pins its keys; `OsslHealth.cs`
    /// 538-546 pins the two its gate sections run on and asserts the row came up
    /// on the asset it asked for.
    ///
    /// The two steps are the harness's own and not a second way to rez:
    /// `AddScript` stores the asset and writes the row, and `OnRezScript` is the
    /// region's handler the harness reflects onto
    /// (`SchedulerHarness.cs` 315-317, the same invocation).
    /// </summary>
    private static UUID OsslRezScript(OsslRig rig, OsslSection section, int index)
    {
        UUID item = OsslId(0x100, index);
        UUID asset = OsslId(0x200, index);
        TaskInventoryItem row = TaskInventoryHelpers.AddScript(
            rig.Harness.Scene.AssetService, rig.Part, item, asset,
            "script" + (index + 1), section.Script);
        Require(
            row is not null && row.ItemID == item && row.AssetID == asset,
            "the pinned script row did not land in the part's inventory");
        MethodInfo rez = rig.Harness.Engine.GetType().GetMethod(
            "OnRezScript", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(rez is not null, "the engine carries no OnRezScript to rez through");
        rez!.Invoke(
            rig.Harness.Engine,
            new object[] { rig.Part.LocalId, item, section.Script, 0, false, rig.Harness.Engine.Name, 0 });
        return item;
    }

    /// <summary>
    /// One id in this row's block, `step` apart per pair and `index` along it:
    /// the 26 sections take `0x51200100`-`0x51200119` for items and
    /// `0x51200200`-`0x51200219` for assets, clear of the four ids the head
    /// records. A pair per section and not per source because the engine's state
    /// manager keys on the item id and drops the row when the asset does not
    /// match (`SchedulerHarness.cs` 250-254), and two sections running one source
    /// must not share either half.
    /// </summary>
    private static UUID OsslId(int step, int index)
    {
        Require(
            index is >= 0 and < 64,
            "the set rezzed more sections than its id block holds: " + index);
        return new("00000000-0000-0000-0000-" + (0x5120_0000L + step + index).ToString("x12"));
    }

    /// <summary>
    /// Stop the avatar factory's appearance-save timer. A wear with
    /// `addToInventory: true` queues a save and the factory arms a 500 ms timer
    /// from `RegionLoaded`; this scene has no avatar-service module, so
    /// `Scene.AvatarService` answers null and the save would die on a
    /// thread-pool thread. `QueueAppearanceSave`'s own `Start` restarts a timer
    /// whose interval is now `int.MaxValue`, so nothing comes due during a run.
    /// </summary>
    private static void OsslDisarmSaveTimer(AvatarFactoryModule factory)
    {
        System.Reflection.FieldInfo field = typeof(AvatarFactoryModule)
            .GetField("m_updateTimer", BindingFlags.Instance | BindingFlags.NonPublic);
        Require(field != null, "the avatar factory has no update timer to disarm");
        System.Timers.Timer timer = (System.Timers.Timer)field!.GetValue(factory);
        timer.Stop();
        timer.Interval = int.MaxValue;
    }

    /// <summary>
    /// What a failed section's run looked like: which section, where the part's
    /// own inventory lookup stands — the harness's <c>Diagnose</c> reads its own
    /// prim, and this set's item lives in the section's part — how long the
    /// section's source is, and what the loader makes of the compile. A section
    /// whose script never loaded, never compiled and never ran says which of the
    /// three it was, which the harness's own fields alone do not.
    /// </summary>
    private static string OsslFail(SchedulerHarness h, OsslRig rig, UUID item, string what)
        => rig.Section.Name + ": " + what + ": " + h.Diagnose(item)
           + $" partInv={OsslPartInv(rig, item)}"
           + $" source={rig.Section.Script.Length}"
           + DiagnoseLoader(h.Loader, item);

    /// <summary>
    /// Where the section's item stands in its own part. The harness's Diagnose
    /// reads its own prim, and this set's item lives in the section's part; a
    /// section whose module took the object out of the scene took the part's
    /// inventory with it, and that reads as `gone` rather than throwing over the
    /// failure it was called to explain.
    /// </summary>
    private static string OsslPartInv(OsslRig rig, UUID item)
    {
        SceneObjectPart part = rig.Part;
        if (part is null)
            return "no part";
        if (part.Inventory is null)
            return "no inventory";
        return part.Inventory.GetInventoryItem(item) is null ? "MISSING" : "present";
    }

    // ── The recording ────────────────────────────────────────────────────────

    private static void WriteOsslSection(StringBuilder sb, OsslRig rig, OsslSection section)
    {
        SchedulerHarness h = rig.Harness;
        UUID item = rig.Item;
        var tap = new EventTap(h, item);

        if (section.End == OsslEnd.Stopped)
        {
            Require(
                tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap),
                OsslFail(h, rig, item, "the script was not stopped by the gate"));
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            string status = h.StatusOf(item);
            Require(
                status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                OsslFail(h, rig, item, "the stopped script's status is " + status));
            Require(!h.IsOnRunQueue(item), OsslFail(h, rig, item, "the stopped script is still on the run queue"));
        }
        else if (section.End == OsslEnd.Said)
        {
            Require(
                tap.PumpUntil(() => h.SaidOn.Any(s => s.Message == "done"), Cap),
                OsslFail(h, rig, item, "the script did not reach its last say"));
            // A fixed window after it, so the attach event's line — posted while
            // state_entry was still running and delivered once it finished — and
            // any late line are recorded too.
            tap.PumpFor(TimeSpan.FromSeconds(2));
            Require(
                h.RunStateOf(item) == "Waiting",
                OsslFail(h, rig, item, "the script is " + h.RunStateOf(item) + ", not Waiting"));
            Require(
                h.SaidOn.Count(s => s.Message == "done") == 1,
                OsslFail(h, rig, item, "the script ran state_entry more than once"));
        }
        else
        {
            // The module took the object out of the scene and its script with it.
            // What the script said on the way out is recorded and not required:
            // the unload lands inside the call, so a say after it may or may not
            // be delivered, and the two halves that are certain — the object gone
            // from the scene and the interpreter gone with it — are what the
            // section demands. A port that detached without taking the script, or
            // took the script without taking the object, answers neither.
            Require(
                tap.PumpUntil(() => h.Scene.GetSceneObjectGroup(OsslPart) is null, Cap),
                OsslFail(h, rig, item, "the module left the object in the scene"));
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            Require(
                h.InterpreterFor(item) is null,
                OsslFail(h, rig, item, "the module left the script loaded"));
        }

        // The section's own fact, read while the scene is still as the run left
        // it and before anything is written, so a section that recorded a refusal
        // where a landing was meant fails here and not in the compare.
        section.Check?.Invoke(rig);

        Line(sb, "section " + section.Name);
        Line(sb, "engine " + h.Engine.Name);
        if (section.Ossl.Length == 0)
        {
            Line(sb, "ossl (shipped)");
        }
        else
        {
            foreach (string key in section.Ossl)
                Line(sb, "ossl " + key);
        }
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(section.Script))));
        Line(sb, "part " + OsslPart + " owner " + OsslWearer + " at " + V(OsslPartAt) + " name " + OsslPrimName);
        Line(sb, "grant " + section.Granter + " " + section.Mask);
        Line(sb, "pre-wear " + OsslWearName(section.Wear));
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel != 0 && channel != DebugChannel)
                throw new InvalidOperationException("the script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "worn " + rig.Wearer.GetAttachmentsCount());
        SceneObjectGroup group = h.Scene.GetSceneObjectGroup(OsslPart);
        if (group is null)
        {
            Line(sb, "group gone");
        }
        else
        {
            Line(sb, "group att " + group.AttachmentPoint.ToString(CultureInfo.InvariantCulture)
                + " avatar " + group.AttachedAvatar
                + " pos " + V(group.AbsolutePosition)
                + " rot " + RotBits(group.GroupRotation)
                + " last " + ((int)group.RootPart.Shape.LastAttachPoint).ToString(CultureInfo.InvariantCulture)
                + " fromitem " + (group.FromItemID.IsZero() ? "zero" : "set"));
        }
        if (section.End == OsslEnd.Gone)
        {
            Line(sb, "script gone");
        }
        else
        {
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "status " + h.StatusOf(item));
            Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
            // The tap reads a run queue off the interpreter, and the section whose
            // module took the script out of the scene has none left to read; the
            // line above says the same thing without one.
            Line(sb, "queue " + tap.Queue().Count);
        }
    }

    private static string OsslWearName(OsslWear wear) => wear switch
    {
        OsslWear.Inventory => "inventory",
        OsslWear.Temp => "temp",
        _ => "none",
    };
}