// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// attach.txt: Q478's P4.G9.4 recording — llAttachToAvatar, llAttachToAvatarTemp,
// llDetachFromAvatar, llGetAttached, llGetAttachedList and the two
// llGetAttachedListFiltered overloads — six sections over three scripts and one
// harness shape. The row's five named cases are all here: the permission to
// attach (`granted`, `worn-hud` and `temp-granted`, where the grant is the
// wearer's own and the attach runs), a refusal (the permission gate in `fresh`
// and `temp-fresh`, 3917-3921 and 3950-3954, which is the recording's only
// shout and the whole of `fresh`'s three and `temp-fresh`'s two; the
// granter-is-not-the-owner gate in `other-granter`, silent at 3923; and the
// point above the pin's `LastValid` in `granted`), an object already worn (the
// second attach of `granted` and of `temp-granted`, both silent at 3925 and
// 3956), a point that does not exist (`granted`'s `BAD`, refused at
// `AttachmentsModule.cs` 671-675 with the pin's own warning and no say) and the
// attach event (the `ev` line of the three sections whose attach runs,
// `PhloxEngine.OnAttach` 1315-1319 posting the avatar's key text). Beside them
// the list reads run before and after the attach — eleven in `attach.lsl`, five
// in `attach-hud.lsl` and two in `attach-temp.lsl` — so an avatar's attached
// list is recorded with and without filters, for a key the region holds and for
// one it does not, and at both ends of the wear.
//
// `attach.lsl` carries four comments of its own, and those ride in the recorded
// text, so two of them name `granted` — the one section of the three that shares
// the script whose attach runs: the bad point's refusal at 671-675 and the
// already-worn refusal at 3925. In `fresh` and in `other-granter` the same lines
// refuse earlier, `fresh` at the permission gate, which says, and `other-granter`
// at 3923, which does not. The third, over the detach, holds under every grant,
// 4015 answering it before 4018 is reached, and the fourth describes the event
// the attach posts, which of the three only `granted` makes.
//
// The rig is the pin's own attach rig, the one `tools/attachments-oracle`'s
// `DetachRig`'s constructor (`Program.cs` 1968-2083) builds: `ChatModule` for the
// said lines, then `AttachmentsModule`, `BasicInventoryAccessModule` and
// `AvatarFactoryModule` through `SceneHelpers.SetupSceneModules`, with the
// `Modules:InventoryAccessModule` key `BasicInventoryAccessModule.Initialise`
// (InventoryAccessModule.cs 76-91) gates `m_Enabled` on. The wearer and a second
// agent are both logged in as root agents, and the wearer's inventory is seeded through
// `Scene.InventoryService.CreateUserInventory` the way the rig does, because the
// plain form asks for the copy (`LSLSystemAPI.cs` 3932 passes `addToInventory`
// true, and AttachmentsModule 725-726 then writes the row into the wearer's
// inventory, which reads a null folder without the seeding). The part is owned by
// the wearer and not by the harness's own prim owner, because 3923 and 4024 both
// compare the grant's granter to `m_host.OwnerID`. The grant is written onto the
// rezzed item after the rez and before the first pump — the load is posted, not
// run (`PhloxEngine.cs` 820-830), so state_entry sees it, the way the pin's own
// `ApiCallRig.Grant` writes it.
//
// Three scripts, because one group can be worn once: 3925 and 3956 refuse a
// second attach while the first holds, so the plain form's success, the temp
// form's success and the private-point attach cannot share a battery.
// - `attach.lsl` — the plain form's battery: the seven reads before any attach,
//   four of them the wearer's and three of a key no agent holds, the bad point,
//   the detach while nothing is worn, the attach, the four reads after it, the
//   second attach and the last read.
// - `attach-hud.lsl` — the same attach at `HUDCenter2`, whose battery is the
//   private-point rule alone: the plain list leaves the group out (5102), the
//   integer form keeps it at both its point 0 and its own point (5120 has no
//   private test), and the options form drops it as well, because 10359 tests
//   the private point before the point set. That is the one place the pin's own
//   comment at 5110 ("0 returns all, same as llGetAttachedList") is wrong about
//   its code, and the recording is the witness of the difference: one worn HUD,
//   four list reads, two answers.
// - `attach-temp.lsl` — the temp form's battery: the read and its list, the
//   attach, the read and its list again, the second attach, and the last read.
//
// What the recording does not carry, and why. The granted `llDetachFromAvatar`
// is not recorded: the batteries' one detach runs before the first attach, so
// the recording holds the not-worn detach only. Its tail — 4029's
// `DetachSingleAttachmentToInv`, Q571h's inventory form, landed and brought in
// by this row's merge and called by the handler with the wearer and the group's
// root — is held against the pin's text by
// `crates/ferroan-scene/src/frame/tests/attach_gates.rs`, and
// docs/found/Q478.md records it. The detach's two later gates never run at
// all: 4015's not-worn gate answers it in every section, before 4018's
// permission gate and before 4024's granter gate, and `fresh` — the one
// section whose detach holds no PERMISSION_ATTACH — is the witness that the
// order is the pin's, a port that ran 4018 first shouting a fourth time there. The
// child-agent branches are not recorded either: the plain list and the int
// filter answer `NOT FOUND` for a child agent (5095, 5113) and the options form
// answers `NOT ON REGION` (10347), and this rig has no child agent to wear
// anything. The seat gate (AttachmentsModule 619-626), the duplicate gate
// (681-691), the wear-replace selection (692-700) and the `MaxAgentAttachments`
// bound (703-707) are Q571c's, and `crates/ferroan-scene/src/frame/tests/attach.rs`
// holds them against the pin's text rather than against a recording.
//
// The recording's lines, per section: the engine, the script's hash, the part
// and its owner and position, the two agents and theirs, the grant the section
// ran under, the five point values the script's constants are built from, then
// every say on channel 0 and every DEBUG_CHANNEL shout as a `said` line in
// emission order — the pin's `ShoutError` (658-663) speaks
// `"Script error: " + text` on the debug channel, which is the text Ferroan's
// `script_error_shout` carries, so both channels are compared byte for byte and
// not merely counted — and the queue the run left. Each section's two counts are
// asserted here at record time, as the animation and inventory sets assert
// theirs.

using OpenSim.Region.CoreModules.Avatar.Attachments;
using OpenSim.Region.CoreModules.Avatar.AvatarFactory;
using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class AttachRecordingSet : RecordingSet
    {
        public override string Name => "attach";

        public override string Record(string revision, bool yengine) => RunAttach(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("attach.lsl", AttachScript),
                ("attach-hud.lsl", AttachHudScript),
                ("attach-temp.lsl", AttachTempScript),
            };
    }

    // The recording's fixed ids, none of them used by another set (the rule for
    // ids a recording names): the script's part, the wearer the grant hangs off
    // and the lists name, a second agent the wrong-granter section's granter is
    // and the lists name, and a key no agent holds for the three not-found
    // reads.
    private static readonly UUID AttachPart = new("00000000-0000-0000-0000-000047800001");
    private static readonly UUID AttachWearer = new("00000000-0000-0000-0000-000047800002");
    private static readonly UUID AttachOther = new("00000000-0000-0000-0000-000047800003");
    private static readonly UUID AttachMissing = new("00000000-0000-0000-0000-000047800009");
    private const string AttachPrimName = "Q478Prim";
    private static readonly Vector3 AttachPartAt = new(20.5f, 40f, 23f);
    private static readonly Vector3 AttachWearerAt = new(12.5f, 46f, 23f);
    private static readonly Vector3 AttachOtherAt = new(18.5f, 46f, 23f);

    // The five points the scripts' constants are built from, read off the
    // OpenMetaverse enum the pin links rather than copied (the enum is not in the
    // pin's source tree, which is why `crates/ferroan-scene/src/attachments.rs`
    // reads `LastValid` off the pin's bytes instead). `BAD` is one past the
    // bound 671-675 refuses, and it survives the mask at 632 (0x7f leaves 56
    // alone), so the refusal is the bound's and not the mask's.
    private static int AttachChest => (int)AttachmentPoint.Chest;
    private static int AttachLeftHand => (int)AttachmentPoint.LeftHand;
    private static int AttachHudPoint => (int)AttachmentPoint.HUDCenter2;
    private static int AttachLastValid => (int)AttachmentPoint.LastValid;
    private static int AttachBadPoint => AttachLastValid + 1;

    // The six sections, in recording order: the name, the script, the granter
    // written on the rezzed item, the mask, and the two counts the run must hold
    // — channel-0 says and DEBUG_CHANNEL shouts. The counts are the batteries'
    // own: the fixed lines, the attach event's line where the attach runs, and
    // one line plus one line per entry for every dump. `attach.lsl` dumps seven
    // times before the attach and four after it, and its three not-found reads
    // hold one entry in every section; `worn-hud`'s two integer filtered reads
    // hold one each and its options read holds none, 10359 testing the private
    // point before the point set. The bit is the pin's own constant
    // (SlConst.cs 211), not a copy of its value.
    private static readonly (string Name, string Script, UUID Granter, int Mask, int Said, int Errors)[]
        AttachSections =
        {
            ("fresh", AttachScript, UUID.Zero, 0, 20, 3),
            ("granted", AttachScript, AttachWearer, SlConst.PERMISSION_ATTACH, 23, 0),
            ("other-granter", AttachScript, AttachOther, SlConst.PERMISSION_ATTACH, 20, 0),
            ("worn-hud", AttachHudScript, AttachWearer, SlConst.PERMISSION_ATTACH, 11, 0),
            ("temp-fresh", AttachTempScript, UUID.Zero, 0, 6, 2),
            ("temp-granted", AttachTempScript, AttachWearer, SlConst.PERMISSION_ATTACH, 8, 0),
        };

    // One LSL list literal of the integer option pairs the options form walks
    // (10351-10353): the filter key 1 and a point, repeated.
    private static string OptionLiteral(params int[] points)
        => "[" + string.Join(", ", points.SelectMany(point => new[] { "1", point.ToString(CultureInfo.InvariantCulture) })) + "]";

    // The scripts' shared preamble: the three ids the reads name and the five
    // point values their arguments are built from, then the dump every list read
    // runs through. The dump says the list's length and
    // then each entry's index, its type and its text, so a list that answers the
    // wrong entries, the wrong order or the wrong sniff fails the compare; the
    // type line is Phlox's own report of the element, a string that parses as a
    // UUID answering `TYPE_KEY` 4 and any other text `TYPE_STRING` 3 — the sniff
    // at `LSLSystemAPI.cs` 16129, the two values at `SlConst.cs` 412 and 414 —
    // which is what tells the `NOT FOUND` row from a key row. The loop variable is
    // declared ahead of the loop: the pin's grammar takes an expression statement,
    // not a declaration, as a for-initializer (LSL.g4's forStmt).
    private static string AttachPreamble(string title)
    {
        var sb = new StringBuilder();
        sb.Append("// Q478 (P4.G9.4): the attach recording script, the ").Append(title)
            .Append(" battery.\n");
        sb.Append("// The constants are the recording's fixed ids and the OpenMetaverse\n");
        sb.Append("// attachment points the pin's run reads; BAD is one past AttachmentPoint.LastValid.\n");
        sb.Append("string WEARER = \"").Append(AttachWearer).Append("\";\n");
        sb.Append("string OTHER = \"").Append(AttachOther).Append("\";\n");
        sb.Append("string MISSING = \"").Append(AttachMissing).Append("\";\n");
        sb.Append("integer CHEST = ").Append(AttachChest).Append(";\n");
        sb.Append("integer LHAND = ").Append(AttachLeftHand).Append(";\n");
        sb.Append("integer HUD = ").Append(AttachHudPoint).Append(";\n");
        sb.Append("integer BAD = ").Append(AttachBadPoint).Append(";\n");
        sb.Append("integer LASTVALID = ").Append(AttachLastValid).Append(";\n");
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

    // The plain form's battery, and the one script three sections share under
    // three different grants, so the same three attaches refuse at three
    // different gates: `granted` owns the item and holds PERMISSION_ATTACH, so
    // its chest attach runs and only its bad point is refused, by the module at
    // 671-675; `fresh` holds neither, so all three of its attaches stop at
    // 3917-3921 and say; and `other-granter` holds the permission but not the
    // ownership, so all three stop at 3923 without a word. The seven reads
    // before the attach answer the same empty list in all three, the not-found
    // reads holding one entry each; the detach runs while nothing is worn, which
    // is the pin's 4015 gate and not its 4018 one; then the attach, the four
    // reads after it, and the second attach the already-worn gate refuses in
    // `granted` alone.
    private static string AttachScript
    {
        get
        {
            var sb = new StringBuilder(AttachPreamble("plain form"));
            sb.Append("default\n{\n");
            sb.Append("    attach(key id)\n    {\n");
            sb.Append("        // The event the pin posts from TriggerOnAttach (AttachmentsModule 743)\n");
            sb.Append("        // through PhloxEngine.OnAttach (1315-1319), carrying the wearer's key text.\n");
            sb.Append("        llSay(0, \"ev \" + (string)id);\n    }\n");
            sb.Append("    state_entry()\n    {\n");
            sb.Append("        llSay(0, \"a0 \" + (string)llGetAttached());\n");
            sb.Append("        dump(llGetAttachedList(WEARER), \"l0\");\n");
            sb.Append("        dump(llGetAttachedListFiltered(WEARER, 0), \"lf0\");\n");
            sb.Append("        dump(llGetAttachedListFiltered(WEARER, ")
                .Append(OptionLiteral(AttachChest, AttachLeftHand))
                .Append("), \"lfo\");\n");
            sb.Append("        dump(llGetAttachedList(OTHER), \"lo\");\n");
            sb.Append("        dump(llGetAttachedList(MISSING), \"nf0\");\n");
            sb.Append("        dump(llGetAttachedListFiltered(MISSING, 0), \"nf1\");\n");
            sb.Append("        dump(llGetAttachedListFiltered(MISSING, ")
                .Append(OptionLiteral(AttachChest))
                .Append("), \"nf2\");\n");
            sb.Append("        // The point above the pin's LastValid: 671-675 refuses it with the\n");
            sb.Append("        // module's own warning and no say, so a1 still answers 0 where a3 answers the\n");
            sb.Append("        // chest below.\n");
            sb.Append("        llAttachToAvatar(BAD);\n");
            sb.Append("        llSay(0, \"a1 \" + (string)llGetAttached());\n");
            sb.Append("        // The detach while nothing is worn: 4015's IsAttachment gate runs\n");
            sb.Append("        // before 4018's mask gate, so this is silent under every grant here.\n");
            sb.Append("        llDetachFromAvatar();\n");
            sb.Append("        llSay(0, \"a2 \" + (string)llGetAttached());\n");
            sb.Append("        llAttachToAvatar(CHEST);\n");
            sb.Append("        llSay(0, \"a3 \" + (string)llGetAttached());\n");
            sb.Append("        dump(llGetAttachedList(WEARER), \"l1\");\n");
            sb.Append("        dump(llGetAttachedListFiltered(WEARER, CHEST), \"lf1\");\n");
            sb.Append("        dump(llGetAttachedListFiltered(WEARER, LHAND), \"lf2\");\n");
            sb.Append("        // Already worn: 3925 refuses the second attach silently, and the\n");
            sb.Append("        // list below the point that holds nothing stays empty.\n");
            sb.Append("        llAttachToAvatar(CHEST);\n");
            sb.Append("        llSay(0, \"a4 \" + (string)llGetAttached());\n");
            sb.Append("        dump(llGetAttachedListFiltered(WEARER, ")
                .Append(OptionLiteral(AttachLeftHand))
                .Append("), \"lf3\");\n");
            sb.Append("        llSay(0, \"done\");\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // The private-point battery: the same grant and the same door, at
    // `HUDCenter2`. The group the attach wears sits in the range
    // `SceneObjectGroup.HasPrivateAttachmentPoint` (467-473) tests —
    // HUDCenter2 through HUDBottomRight — so the plain list leaves it out
    // (5102), the int filter keeps it at both point 0 and its own point (5120,
    // which tests no private point), and the options form leaves it out as well:
    // 10359's private test runs first, so a set naming the HUD never reaches the
    // point test. The four reads after the attach are the whole point of the
    // section: the plain list and the options form drop the HUD, and the two
    // integer forms keep it.
    private static string AttachHudScript
    {
        get
        {
            var sb = new StringBuilder(AttachPreamble("private point"));
            sb.Append("default\n{\n");
            sb.Append("    attach(key id)\n    {\n");
            sb.Append("        llSay(0, \"ev \" + (string)id);\n    }\n");
            sb.Append("    state_entry()\n    {\n");
            sb.Append("        llSay(0, \"h0 \" + (string)llGetAttached());\n");
            sb.Append("        dump(llGetAttachedList(WEARER), \"h0l\");\n");
            sb.Append("        llAttachToAvatar(HUD);\n");
            sb.Append("        llSay(0, \"h1 \" + (string)llGetAttached());\n");
            sb.Append("        dump(llGetAttachedList(WEARER), \"h1l\");\n");
            sb.Append("        dump(llGetAttachedListFiltered(WEARER, 0), \"h2\");\n");
            sb.Append("        dump(llGetAttachedListFiltered(WEARER, HUD), \"h3\");\n");
            sb.Append("        dump(llGetAttachedListFiltered(WEARER, ")
                .Append(OptionLiteral(AttachHudPoint, AttachChest))
                .Append("), \"h4\");\n");
            sb.Append("        llSay(0, \"done\");\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // The temp form's battery. 3968 passes `addToInventory` false, so nothing is
    // written into the wearer's inventory and the only state the attach leaves is
    // the worn group itself; the second call meets 3956's already-attached gate.
    private static string AttachTempScript
    {
        get
        {
            var sb = new StringBuilder(AttachPreamble("temp form"));
            sb.Append("default\n{\n");
            sb.Append("    attach(key id)\n    {\n");
            sb.Append("        llSay(0, \"ev \" + (string)id);\n    }\n");
            sb.Append("    state_entry()\n    {\n");
            sb.Append("        llSay(0, \"t0 \" + (string)llGetAttached());\n");
            sb.Append("        dump(llGetAttachedList(WEARER), \"t0l\");\n");
            sb.Append("        llAttachToAvatarTemp(CHEST);\n");
            sb.Append("        llSay(0, \"t1 \" + (string)llGetAttached());\n");
            sb.Append("        dump(llGetAttachedList(WEARER), \"t1l\");\n");
            sb.Append("        llAttachToAvatarTemp(CHEST);\n");
            sb.Append("        llSay(0, \"t2 \" + (string)llGetAttached());\n");
            sb.Append("        llSay(0, \"done\");\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The six sections, one harness each: the pin's attach rig with the wearer
    /// and a second agent logged in, the part owned by the wearer, the script
    /// rez'd into it and the section's grant written on the rezzed item before
    /// the first pump. Every section rezzes, settles on its last line and waits
    /// a fixed window for the attach event's line, and records the lines, the
    /// point values and the queue. The run fails loudly unless the script
    /// settled and held the section's two counts.
    /// </summary>
    private static string RunAttach(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "point chest " + AttachChest);
        Line(sb, "point lhand " + AttachLeftHand);
        Line(sb, "point hud " + AttachHudPoint);
        Line(sb, "point last-valid " + AttachLastValid);
        Line(sb, "point bad " + AttachBadPoint);
        // The two columns the script's own row carries. Ferroan's grant read
        // (`stored_scene.rs` 170-175) and the attach event's walk over the prim's
        // LSLText items (`scene_script_attach.rs` 118-122) both filter on the
        // asset type, and the region start offers a row by the inventory type
        // (`script_rez.rs` 860-865, Q450b's rule), so the replay writes both from
        // these lines and a mistranscribed constant on either side of the port
        // finds no script row and answers every section as a null item. The pin's
        // type table pairs the two columns at one row (`SLUtil.cs` 123 at Pin10)
        // and both spell 10, and `TaskInventoryItem.cs` 105-106 declares the two
        // columns.
        Line(sb, "atype lsltext " + (int)OpenMetaverse.AssetType.LSLText);
        Line(sb, "itype lsl " + (int)OpenMetaverse.InventoryType.LSL);

        foreach (var (name, script, granter, mask, wantSaid, wantErrors) in AttachSections)
        {
            using var h = AttachHarness(yengine);
            var wearer = Viewer(h, AttachWearer, AttachWearerAt);
            Viewer(h, AttachOther, AttachOtherAt);
            // The inventory the plain form's copy path writes into
            // (AttachmentsModule 725-726), seeded the way the pin's rig seeds it.
            h.Scene.InventoryService.CreateUserInventory(AttachWearer);
            Require(wearer != null, "the wearer is not in the scene");

            var part = new SceneObjectPart(AttachWearer, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = AttachPrimName,
                UUID = AttachPart,
                Scale = Vector3.One,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = AttachPartAt;

            UUID item = h.RezScriptInto(part, script);
            TaskInventoryItem self = part.Inventory.GetInventoryItem(item);
            Require(self != null, "the rezzed item is not the part's");
            self.PermsGranter = granter;
            self.PermsMask = mask;

            var tap = new EventTap(h, item);
            if (!tap.PumpUntil(() => h.SaidOn.Any(s => s.Message == "done"), Cap))
                // The harness's own Diagnose reads its Prim's inventory, not this
                // part's — the item lives here — so the part's own lookup rides
                // the throw beside the loader's compile errors.
                throw new InvalidOperationException(
                    "the attach script did not say done: " + h.Diagnose(item)
                    + $" partInv={(part.Inventory.GetInventoryItem(item) is null ? "MISSING" : "present")}"
                    + DiagnoseLoader(h.Loader, item));
            // A fixed window after it, so the attach event's line — posted from
            // TriggerOnAttach while state_entry was still running and delivered
            // once it finished — is recorded too.
            tap.PumpFor(TimeSpan.FromSeconds(2));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException("the attach script is " + h.RunStateOf(item));
            if (h.SaidOn.Count(s => s.Message == "done") != 1)
                throw new InvalidOperationException("the attach script ran state_entry more than once");
            int said = h.SaidOn.Count(s => s.Channel == 0);
            if (said != wantSaid)
                throw new InvalidOperationException(
                    $"the {name} run said {said} channel-0 lines, not {wantSaid}");
            int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
            if (errors != wantErrors)
                throw new InvalidOperationException(
                    $"the {name} run shouted {errors} times, not {wantErrors}");

            var sp = h.Scene.GetScenePresence(AttachWearer);
            Require(sp != null, "the wearer is not in the scene after the run");

            string hash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script)));
            Line(sb, "section " + name);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + hash);
            Line(sb, "part " + AttachPart + " owner " + AttachWearer + " at " + V(AttachPartAt));
            Line(sb, "wearer " + AttachWearer + " at " + V(AttachWearerAt));
            Line(sb, "other " + AttachOther + " at " + V(AttachOtherAt));
            Line(sb, "grant " + granter + " " + mask);
            foreach (var (channel, message) in h.SaidOn)
            {
                if (channel != 0 && channel != DebugChannel)
                    throw new InvalidOperationException(
                        "the attach script said on channel " + channel);
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            }
            Line(sb, "queue " + tap.Queue().Count);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for every section: the chat throttle's config and the
    /// `Modules:InventoryAccessModule` key the inventory module gates on, the
    /// ChatModule that records every llSay and every DEBUG_CHANNEL shout, and
    /// the pin's attach stack — the attachments module the row's calls reach
    /// through, the inventory access module its copy path needs and the avatar
    /// factory the scene holds one of, as `tools/attachments-oracle`'s
    /// DetachRig and the `npc-movement` set's rig both install it.
    /// </summary>
    private static SchedulerHarness AttachHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                cfg.AddConfig("Modules").Set("InventoryAccessModule", "BasicInventoryAccessModule");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(
            h.Scene, h.Config,
            new ChatModule(), new AttachmentsModule(), new BasicInventoryAccessModule(),
            new AvatarFactoryModule());
        Require(
            h.Scene.RequestModuleInterface<IAttachmentsModule>() != null,
            "the attach rig registered the attachments module and it does not resolve");
        Require(
            h.Scene.RequestModuleInterface<IInventoryAccessModule>() != null,
            "the attach rig registered the inventory access module and it does not resolve");
        return h;
    }
}
