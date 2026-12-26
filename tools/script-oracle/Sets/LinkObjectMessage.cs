// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// link-object-message.txt: Q371's recording (P4.F3.7), seven sections.
//
// - root-sender: a three-prim linkset — the root at link 1 holding the sender,
//   the child at link 2 holding two receiver scripts whose names sort against
//   their rez order, the child at link 3 holding one more. The sender's
//   state_entry fires fourteen llMessageLinked calls in a fixed order, each
//   marker said on channel 0 before the call, and every receiver says what its
//   handler got on a channel of its own. The cases are the row's link-number
//   table: LINK_THIS, LINK_SET, LINK_ALL_OTHERS, LINK_ALL_CHILDREN, 0,
//   LINK_ROOT, link 2, link 3, a number past the last prim, an unknown negative
//   number, a NULL_KEY id, an empty str beside it, and a pair of messages to
//   one prim in call order. The sender hears its own message (LINK_THIS,
//   LINK_SET, 0 and LINK_ROOT all select its own prim, and the pin's call has
//   no self-filter), the two messages to one prim stay in call order per
//   script, and the per-channel grouping keeps the recording byte-stable
//   across the pool order the pin's per-prim lanes leave open between prims.
// - child-sender: the same linkset with the sender in the child at link 2.
//   LINK_ALL_OTHERS and LINK_ALL_CHILDREN select different prim sets from a
//   child sender — the root's receiver hears "others" and not "children", the
//   sibling hears "children" and not "others" — which is what tells the two
//   filters apart; the cases the root sender could not. The sender's own
//   handler lines carry link number 2, the child's: Phlox sends m_host.LinkNum
//   as it is, and this row reproduces that form. YEngine writes 0 only when
//   the group's PrimCount == 1 (LSL_Api.cs 5815-5817), so on this three-prim
//   linkset the child's 2 is the same on both engines: the recorded line pins
//   Phlox's form and is not the line the two engines divide on — the
//   divergence docs/found/Q371.md records lives in the single-prim object,
//   and this fixture has no unlinked section.
// - walk: a two-prim linkset and one message to the child, whose two scripts
//   are named so the alphabetical order is the reverse of the rez order. The
//   recording carries the two receivers' lines in the raw order the run left
//   them, and the run asserts the first-walked script's line precedes the
//   second's: the walk inside the prim is the task-inventory clone's order
//   (PhloxEngine.DrainPrimLane, PhloxEngine.cs 2022-2043), not a sort by name.
//   Within one prim the delivery chain is ordered — one lane, its posts in
//   call order, the scheduler's pending queue FIFO, the run queue added in that
//   order — so the pair is deterministic where the cross-prim order is not,
//   and this section is where the walk's order is recorded.
// - id-text: the same three-prim linkset and one receiver in the child at
//   link 2, running the five id forms the delivery must tell apart: NULL_KEY,
//   a raw text key ("token"), the empty text, a 32-character spelling and a
//   capitals spelling — the four the engine's strict parse refuses and the
//   fifth the zero key. Every case fires at the child, the sender has no
//   handler, and the receiver says what its handler got — the id's text —
//   beside whether the delivered id is the zero key. The equality probe is
//   the representation's: the pin's delivery hands the handler the engine's
//   string-to-key cast, a userdata whose NULL_KEY text compresses back to the
//   zero key (eq=1), while a plain string in the slot would answer 0 to
//   `id == NULL_KEY` (a key against userdata is never equal); the four
//   uncompressed texts cross whole (eq=0), the lines a delivery that
//   coalesced a refused spelling to the zero key, re-rendered a parsed key
//   canonically, or pushed a plain string could not write. Q371's FIX round
//   added this section: the earlier recording passed only canonical dashed
//   keys and NULL_KEY, so the id-text path the pin's body coalesces only a
//   null for (LSLSystemAPI.cs 3082) was never reached.
// - os-shipped: the shipped stance, no `[OSSL]` key, so the gate's threat
//   maximum is its own default VeryLow (OsslGate.cs 93-107) and
//   osMessageObject — OsslCheck(TlLow, ...) at LSLSystemAPI.cs 13049 — is
//   refused and the script stops. The target prim and its two dataserver
//   scripts are installed anyway, so a refusal that came from a missing object
//   instead of from the gate would say something else and fail.
// - os-body: `Allow_osMessageObject = true`, and the body's three cases: a
//   found prim (the dataserver event with the sender prim's key and the
//   message, to both scripts of the target prim, in the walk's order), an
//   invalid key (the shout and the script going on), and a missing key (the
//   not-found shout naming the parsed key, and the script going on).
//   ShoutError does not sleep, so the sender survives all three.
// - os-owner-line: `Allow_osMessageObject = <owner A's key>` — the shipped
//   line's estate form needs world data this harness does not carry, so the
//   row's "one allowed owner and one refused owner" runs as the OWNERUUID
//   grant (OsslGate.cs 217-218): the script in owner A's prim is allowed and
//   its dataserver lands, the script in owner B's prim is refused with
//   `osMessageObject permission denied` inside the gate's wrap and stops.
//
// The scripts are link-object-message-*.lsl. The os sections' gated senders
// carry one asset key each (the stop's shout names the item's asset, as
// creation.txt's does), the other scripts draw random keys; every key here is
// pinned to a value no other set uses. The 50 ms back-pressure
// (LSLSystemAPI.cs 305-323) is P4.23/Q275's recording, not this row's: every
// queue here stays far under 52 of 64, so no call sleeps, and the row leaves
// the sleep to that one.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class LinkObjectMessageSet : RecordingSet
    {
        public override string Name => "link-object-message";

        public override string Record(string revision, bool yengine) => RunLinkObjectMessage(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("link-object-message-root.lsl", RootSenderScript),
                ("link-object-message-first.lsl", LomFirstScript),
                ("link-object-message-second.lsl", LomSecondScript),
                ("link-object-message-third.lsl", ThirdScript),
                ("link-object-message-csender.lsl", ChildSenderScript),
                ("link-object-message-croot.lsl", ChildRootScript),
                ("link-object-message-csib.lsl", ChildSibScript),
                ("link-object-message-cthird.lsl", ChildThirdScript),
                ("link-object-message-walk-sender.lsl", WalkSenderScript),
                ("link-object-message-walk-zeta.lsl", WalkZetaScript),
                ("link-object-message-walk-alpha.lsl", WalkAlphaScript),
                ("link-object-message-id-sender.lsl", IdSenderScript),
                ("link-object-message-id-recv.lsl", IdRecvScript),
                ("link-object-message-os-gated.lsl", OsGatedScript),
                ("link-object-message-os-body.lsl", OsBodyScript),
                ("link-object-message-os-oa.lsl", OsOwnerAScript),
                ("link-object-message-os-ob.lsl", OsOwnerBScript),
                ("link-object-message-os-zd.lsl", OsZdScript),
                ("link-object-message-os-ad.lsl", OsAdScript),
            };
    }

    // ── The pinned ids ───────────────────────────────────────────────────────

    // The linkset's prims, the os sections' prims and the keys the scripts
    // pass. Every one is pinned to this row's block (00000371…) so no other
    // set's recording names it; the item ids are drawn by the harness and the
    // recording carries none of them.
    private static readonly UUID RootPrim = new("00000000-0000-0000-0000-000003710001");
    private static readonly UUID ChildA = new("00000000-0000-0000-0000-000003710002");
    private static readonly UUID ChildB = new("00000000-0000-0000-0000-000003710003");
    private static readonly UUID OsSenderPrim = new("00000000-0000-0000-0000-000003710004");
    private static readonly UUID OsTargetPrim = new("00000000-0000-0000-0000-000003710005");
    private static readonly UUID OwnerAPrim = new("00000000-0000-0000-0000-000003710006");
    private static readonly UUID OwnerBPrim = new("00000000-0000-0000-0000-000003710007");

    // The owners the os-owner-line section's grant names: owner A's prim is
    // allowed, owner B's is refused.
    private static readonly UUID OwnerA = new("00000000-0000-0000-0000-00000371a001");
    private static readonly UUID OwnerB = new("00000000-0000-0000-0000-00000371b001");

    // The id the link-message cases send, and the missing key the os-body
    // section aims at.
    private static readonly UUID SentKey = new("00000000-0000-0000-0000-00000371c001");
    private static readonly UUID LomMissingKey = new("00000000-0000-0000-0000-00000371000f");

    // One asset key per gated sender: the stop's shout names the item's asset
    // id ("Script <asset> encountered a problem and was stopped: …"), so each
    // section's gated script carries its own key and the replay carries the
    // recorded key on its own item.
    private static readonly UUID OsShippedAsset = new("00000000-0000-0000-0000-00000371d001");
    private static readonly UUID OsBodyAsset = new("00000000-0000-0000-0000-00000371d002");
    private static readonly UUID OsOwnerAAsset = new("00000000-0000-0000-0000-00000371d003");
    private static readonly UUID OsOwnerBAsset = new("00000000-0000-0000-0000-00000371d004");

    // The channels: the sender always says on 0, each receiver on a channel of
    // its own so the per-channel groups are the scripts' own streams, and the
    // gate's stop shout rides DEBUG_CHANNEL (SlConst.cs 77).
    private const int ChSender = 0;
    private const int ChFirst = 101;
    private const int ChSecond = 102;
    private const int ChThird = 103;
    private const int ChDebug = 2147483647;

    // The gate's texts, as the pin throws them: `Test`'s bare reason
    // (OsslGate.cs 208-241) inside `Check`'s wrap (121-128), which is the form
    // both the status's `terminated=` and the stop's shout carry — creation.txt's
    // own lines say so — and the body's two shouts (LSLSystemAPI.cs 13050,
    // 13052), which `ShoutError` prefixes (658-662) and does not wrap.
    private const string OsShippedRefusal =
        "OSSL Permission Error: osMessageObject permission denied.  Allowed threat level is VeryLow but function threat level is Low";
    private const string OsOwnerRefusal = "OSSL Permission Error: osMessageObject permission denied";
    private const string OsInvalidKeyShout =
        "osMessageObject() cannot send messages to objects with invalid UUIDs";
    private const string OsShoutWrap = "Script error: ";

    // The fixed places the sections build at. The root's place carries the
    // row's own name: Link.cs defines a `RootAt` of the same value at this
    // class's level, and a set's recording should not move with another set's
    // constant.
    private static readonly Vector3 LomRootAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 ChildAAt = new(14.5f, 40f, 23f);
    private static readonly Vector3 ChildBAt = new(16.5f, 40f, 23f);
    private static readonly Vector3 TargetAt = new(20f, 40f, 23f);
    private static readonly Vector3 SenderAt = new(24f, 40f, 23f);
    private static readonly Vector3 OwnerBAt = new(28f, 40f, 23f);

    // ── The scripts ──────────────────────────────────────────────────────────

    // The root-sender section's cases: the row's link-number table plus the
    // two parameter cases and the call-order pair. The table is the script's
    // source and the recorder's expectation together, so the two cannot drift.
    private static readonly (string Name, string Selector, int Num, string Str, string Id)[] RootCases =
    {
        ("this", "LINK_THIS", 101, "s", "KEY"),
        ("set", "LINK_SET", 102, "s", "KEY"),
        ("others", "LINK_ALL_OTHERS", 103, "s", "KEY"),
        ("children", "LINK_ALL_CHILDREN", 104, "s", "KEY"),
        ("zero", "0", 105, "s", "KEY"),
        ("rootlink", "LINK_ROOT", 106, "s", "KEY"),
        ("link2", "2", 107, "s", "KEY"),
        ("link3", "3", 108, "s", "KEY"),
        ("past", "4", 109, "s", "KEY"),
        ("unknown", "-5", 110, "s", "KEY"),
        ("nullkey", "2", 111, "text", "NULL_KEY"),
        ("emptys", "2", 112, "", "NULL_KEY"),
        ("order1", "2", 201, "first", "NULL_KEY"),
        ("order2", "2", 202, "second", "NULL_KEY"),
    };

    private static string RootSenderScript => CaseScript("sender", RootCases);

    // One case script: the markers and the calls from the table, in order, on
    // the sender's channel, with the handler beside them.
    private static string CaseScript(string tag, (string Name, string Selector, int Num, string Str, string Id)[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("// Q371's link-message cases: the sender's state_entry fires them in order.\n");
        sb.Append("default\n{\n    state_entry()\n    {\n");
        sb.Append($"        llSay({ChSender}, \"{tag} entry\");\n");
        foreach (var (name, selector, num, str, id) in cases)
        {
            sb.Append($"        llSay({ChSender}, \"fire {name} {selector} {num}\");\n");
            string idArg = id == "KEY" ? $"\"{SentKey}\"" : id;
            sb.Append($"        llMessageLinked({selector}, {num}, \"{str}\", {idArg});\n");
        }
        sb.Append($"        llSay({ChSender}, \"{tag} fired\");\n");
        sb.Append("    }\n");
        sb.Append("    link_message(integer sender_num, integer num, string str, key id)\n    {\n");
        sb.Append($"        llSay({ChSender}, \"{tag} got \" + (string)sender_num + \" \" + (string)num + \" \" + str + \" \" + (string)id);\n");
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // A receiver: one script per channel, saying its entry and what its handler
    // got on the channel of its own.
    private static string ReceiverScript(string tag, int channel) =>
        "default\n{\n"
        + "    state_entry()\n    {\n"
        + $"        llSay({channel}, \"{tag} entry\");\n"
        + "    }\n"
        + "    link_message(integer sender_num, integer num, string str, key id)\n    {\n"
        + $"        llSay({channel}, \"{tag} got \" + (string)sender_num + \" \" + (string)num + \" \" + str + \" \" + (string)id);\n"
        + "    }\n"
        + "}\n";

    private static string LomFirstScript => ReceiverScript("first", ChFirst);
    private static string LomSecondScript => ReceiverScript("second", ChSecond);
    private static string ThirdScript => ReceiverScript("third", ChThird);

    // The child-sender section's cases: from a child sender the two "all"
    // filters select different prim sets, which is what tells them apart.
    private static readonly (string Name, string Selector, int Num, string Str, string Id)[] LomChildCases =
    {
        ("this", "LINK_THIS", 301, "s", "KEY"),
        ("others", "LINK_ALL_OTHERS", 302, "s", "KEY"),
        ("children", "LINK_ALL_CHILDREN", 303, "s", "KEY"),
        ("set", "LINK_SET", 304, "s", "KEY"),
    };

    private static string ChildSenderScript => CaseScript("sender", LomChildCases);
    private static string ChildRootScript => ReceiverScript("root", ChFirst);
    private static string ChildSibScript => ReceiverScript("sib", ChSecond);
    private static string ChildThirdScript => ReceiverScript("third", ChThird);

    // The walk section's sender: one message to the child at link 2, no
    // handler of its own (the child is the only target, and its two scripts
    // carry the walk's evidence).
    private const string WalkSenderScript =
        "// Q371's walk section: one message to the child at link 2.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llSay(0, \"walk fire 2 999\");\n"
        + "        llMessageLinked(2, 999, \"walk\", NULL_KEY);\n"
        + "        llSay(0, \"walk fired\");\n"
        + "    }\n"
        + "}\n";

    private static string WalkZetaScript => ReceiverScript("zeta", ChFirst);
    private static string WalkAlphaScript => ReceiverScript("alpha", ChSecond);

    // The id-text section's cases (Q371's FIX round): the five id forms the
    // delivery must tell apart. The Id column is the LSL source as it fires —
    // `NULL_KEY` and the quoted texts are the script's own argument forms —
    // and the four quoted ones are the texts the engine's strict parse
    // refuses: a raw text key, the empty text, a 32-character spelling (the
    // dashed form's length it is not) and a capitals spelling (the parse
    // reads capitals as non-canonical). Each fires at the child at link 2,
    // which holds the receiver alone; the numbers continue the row's blocks.
    private static readonly (string Name, string Selector, int Num, string Str, string Id)[] IdTextCases =
    {
        ("nullkey", "2", 401, "p", "NULL_KEY"),
        ("tokentext", "2", 402, "p", "\"token\""),
        ("emptyid", "2", 403, "p", "\"\""),
        ("nodashid", "2", 404, "p", "\"0000000000000000000000000000c001\""),
        ("upperid", "2", 405, "p", "\"00000000-0000-0000-0000-00000371C001\""),
    };

    // The id-text section's sender: the table's five calls in order, each
    // marker said on channel 0 before the call, and no handler — the child is
    // the only target and the sender hears nothing.
    private static string IdSenderScript
    {
        get
        {
            var sb = new StringBuilder();
            sb.Append("// Q371's id-text section: the five id forms the delivery\n");
            sb.Append("// must tell apart, in call order, to the child at link 2.\n");
            sb.Append("default\n{\n    state_entry()\n    {\n");
            sb.Append($"        llSay({ChSender}, \"sender entry\");\n");
            foreach (var (name, selector, num, str, id) in IdTextCases)
            {
                sb.Append($"        llSay({ChSender}, \"fire {name} {selector} {num}\");\n");
                sb.Append($"        llMessageLinked({selector}, {num}, \"{str}\", {id});\n");
            }
            sb.Append($"        llSay({ChSender}, \"sender fired\");\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // The id-text section's receiver: one script in the child at link 2,
    // saying what its handler got — the id's text — beside whether the
    // delivered id is the zero key. The equality probe is the
    // representation's: the pin's delivery hands the handler the engine's
    // string-to-key cast, a userdata, and NULL_KEY's text compresses back to
    // the zero key (eq=1); a plain Lua string in the slot would answer 0 to
    // `id == NULL_KEY` — a key against userdata is never equal — so the 401
    // line is a line a string push could not write, and the four uncompressed
    // texts crossing whole (eq=0) are the lines a delivery that coalesced a
    // refused spelling to the zero key or re-rendered a parsed key
    // canonically could not write.
    private static string IdRecvScript =>
        "// Q371's id-text section: the receiver says what its handler got and\n"
        + "// whether the delivered id is the zero key.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + $"        llSay({ChFirst}, \"recv entry\");\n"
        + "    }\n"
        + "    link_message(integer sender_num, integer num, string str, key id)\n    {\n"
        + "        string eq = \"0\";\n"
        + "        if (id == NULL_KEY)\n        {\n            eq = \"1\";\n        }\n"
        + $"        llSay({ChFirst}, \"recv got \" + (string)sender_num + \" \" + (string)num + \" \" + str + \" \" + (string)id + \" eq=\" + eq);\n"
        + "    }\n}\n";

    // The os sections' scripts. The gated sender says a marker before the
    // call, so the recording carries the line that ran beside the stop; the
    // body sender runs the three cases in order and survives all of them
    // (ShoutError does not sleep). The two dataserver receivers sit in the
    // target prim, named so the walk's order is again the reverse of the
    // alphabetical order, each with no state_entry: its only line is the
    // dataserver's, so its silence in the refusal section is a fact about the
    // post and nothing else.
    private static readonly string OsGatedScript =
        "// Q371's os-shipped section: the gate's refusal stops this script.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llSay(0, \"os entry\");\n"
        + "        llSay(0, \"before\");\n"
        + $"        osMessageObject(\"{OsTargetPrim}\", \"hello\");\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n"
        + "}\n";

    private static readonly string OsBodyScript =
        "// Q371's os-body section: the found prim, the invalid key and the\n"
        + "// missing key, in that order; the script goes on through both shouts.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llSay(0, \"os entry\");\n"
        + "        llSay(0, \"good fire\");\n"
        + $"        osMessageObject(\"{OsTargetPrim}\", \"hello ds\");\n"
        + "        llSay(0, \"good done\");\n"
        + "        llSay(0, \"bad fire\");\n"
        + "        osMessageObject(\"not-a-uuid\", \"x\");\n"
        + "        llSay(0, \"bad done\");\n"
        + "        llSay(0, \"missing fire\");\n"
        + $"        osMessageObject(\"{LomMissingKey}\", \"x\");\n"
        + "        llSay(0, \"missing done\");\n"
        + "    }\n"
        + "}\n";

    private static string OwnerScript(string tag) =>
        "// Q371's os-owner-line section: the grant names owner A's key, so this\n"
        + "// script runs under whichever owner's prim it sits in.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + $"        llSay(0, \"{tag} entry\");\n"
        + $"        osMessageObject(\"{OsTargetPrim}\", \"owner ds\");\n"
        + $"        llSay(0, \"{tag} done\");\n"
        + "    }\n"
        + "}\n";

    private static string OsOwnerAScript => OwnerScript("oa");
    private static string OsOwnerBScript => OwnerScript("ob");

    private static string DsScript(string tag, int channel) =>
        "default\n{\n"
        + "    dataserver(key query_id, string text)\n    {\n"
        + $"        llSay({channel}, \"{tag} ds \" + (string)query_id + \" \" + text);\n"
        + "    }\n"
        + "}\n";

    private static string OsZdScript => DsScript("zd", ChFirst);
    private static string OsAdScript => DsScript("ad", ChSecond);

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunLinkObjectMessage(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunRootSender(sb, yengine);
        RunChildSender(sb, yengine);
        RunWalk(sb, yengine);
        RunIdText(sb, yengine);
        RunOsShipped(sb, yengine);
        RunOsBody(sb, yengine);
        RunOsOwnerLine(sb, yengine);
        return sb.ToString();
    }

    // ── The linkset ──────────────────────────────────────────────────────────

    // The three-prim linkset every link-message section runs on, linked the
    // way the region's own link path does (SceneObjectGroup.LinkPartsToGroup):
    // each child's group leaves the scene and its part joins the root's, the
    // root taking link 1 and the children links 2 and 3 in the order they are
    // linked. The link empties each child group's own part list
    // (`objectGroup.m_parts.Clear()`), so this hands back the three parts
    // themselves and the runs rez into those.
    private static (SceneObjectPart Root, SceneObjectPart ChildA, SceneObjectPart ChildB) BuildLinkset(SchedulerHarness h)
    {
        var root = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "Root",
            UUID = RootPrim,
            Scale = Vector3.One,
        };
        var rootGroup = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(rootGroup, false);
        rootGroup.AbsolutePosition = LomRootAt;

        var childA = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "ChildA",
            UUID = ChildA,
            Scale = Vector3.One,
        };
        var childAGroup = new SceneObjectGroup(childA);
        h.Scene.AddNewSceneObject(childAGroup, false);
        childAGroup.AbsolutePosition = ChildAAt;

        var childB = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "ChildB",
            UUID = ChildB,
            Scale = Vector3.One,
        };
        var childBGroup = new SceneObjectGroup(childB);
        h.Scene.AddNewSceneObject(childBGroup, false);
        childBGroup.AbsolutePosition = ChildBAt;

        rootGroup.LinkToGroup(childAGroup);
        rootGroup.LinkToGroup(childBGroup);
        if (rootGroup.PrimCount != 3 || rootGroup.RootPart != root
            || root.LinkNum != 1 || childA.LinkNum != 2 || childB.LinkNum != 3)
            throw new InvalidOperationException(
                "the linkset is not three prims at links 1, 2 and 3: " + rootGroup.PrimCount
                + " prims, root link " + root.LinkNum + ", childA link " + childA.LinkNum
                + ", childB link " + childB.LinkNum);
        return (root, childA, childB);
    }

    // One standalone prim as its own group, at a fixed place. An unlinked
    // part keeps link number 0 (SceneObjectGroup sets 1 only when a second
    // part joins), which the recording's prim lines carry.
    private static SceneObjectPart Standalone(SchedulerHarness h, UUID id, UUID owner, string name, Vector3 at)
    {
        var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = id,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        return part;
    }

    // Rez one script into a part and pump it to a settled state — Waiting for
    // a script that survives, Killed for one the gate stops — one script at a
    // time, so their entries and stops run in a fixed order (the walk
    // section's order claim and the sender-last sequences both read on it).
    // The settled predicate is the shared `Settled` in Program.cs.
    private static UUID RezSettled(SchedulerHarness h, SceneObjectPart part, string source, string what)
    {
        UUID item = h.RezScriptInto(part, source);
        if (!h.PumpUntil(() => Settled(h, item), Cap))
            throw new InvalidOperationException("the " + what + " script did not settle: " + h.Diagnose(item));
        return item;
    }

    // Rez one script with a pinned asset key. The stop sections' gated senders
    // carry these: the harness's own RezScriptInto draws the asset key, and
    // the stop's shout names it.
    private static UUID RezAssetSettled(SchedulerHarness h, SceneObjectPart part, string source, UUID asset, string what)
    {
        var item = TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, part, UUID.Random(), asset, "lomscript", source);
        var rez = h.Engine.GetType().GetMethod("OnRezScript", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(rez != null, "the harness has no OnRezScript");
        rez!.Invoke(h.Engine, new object[] { part.LocalId, item.ItemID, source, 0, false, h.Engine.Name, 0 });
        UUID id = item.ItemID;
        if (!h.PumpUntil(() => Settled(h, id), Cap))
            throw new InvalidOperationException("the " + what + " script did not settle: " + h.Diagnose(id));
        return id;
    }

    // Pump until every listed item has settled and the run has said at least
    // `lines` lines, then wait for the engine's object posts to reach the
    // scheduler (Program.LanesDrained) and hold a fixed quiet window, so a
    // line that comes late is recorded too and the assertions below are read
    // at the settled run.
    private static void Settle(SchedulerHarness h, IReadOnlyList<UUID> items, int lines)
    {
        bool AllSettled() => items.All(item => h.RunStateOf(item) is "Waiting" or "Killed");
        if (!h.PumpUntil(() => AllSettled() && h.SaidOn.Count >= lines, Cap))
            throw new InvalidOperationException(
                "the run did not settle: said=" + h.SaidOn.Count + " of " + lines
                + ", states=" + string.Join(",", items.Select(i => h.RunStateOf(i))));
        LanesDrained(h.Engine);
        h.PumpFor(TimeSpan.FromMilliseconds(500));
    }

    // ── The recording lines ──────────────────────────────────────────────────

    private static void WriteScripts(StringBuilder sb, params (string Tag, string Source)[] scripts)
    {
        foreach (var (tag, source) in scripts)
            Line(sb, "script " + tag + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
    }

    private static void WritePrim(StringBuilder sb, string which, UUID id, UUID owner, Vector3 at, int link)
        => Line(sb, "prim " + which + " " + id + " owner " + owner + " at " + V(at) + " link " + link);

    // The said lines grouped by channel — channels ascending, the group's own
    // lines in time order. Every channel belongs to one script, so the groups
    // are the scripts' own streams and the file does not claim an order the
    // pin's pool lanes leave open between prims.
    private static void WriteSaidGroups(StringBuilder sb, SchedulerHarness h)
    {
        var said = h.SaidOn;
        foreach (int channel in said.Select(s => s.Channel).Distinct().OrderBy(c => c))
            foreach (var (ch, message) in said.Where(s => s.Channel == channel))
                Line(sb, "said " + ch + " " + Hex(Encoding.UTF8.GetBytes(message)));
    }

    // The listed channels' lines in the raw time order the run left them, for
    // the sections whose within-prim delivery order is the evidence (the walk
    // claim). The caller has asserted what the order means before this runs.
    private static void WriteWalk(StringBuilder sb, SchedulerHarness h, params int[] channels)
    {
        var said = h.SaidOn;
        foreach (var (channel, message) in said.Where(s => channels.Contains(s.Channel)))
            Line(sb, "walk " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
    }

    private static void WriteTail(StringBuilder sb, SchedulerHarness h, params (string Tag, UUID Item)[] items)
    {
        foreach (var (tag, item) in items)
        {
            Line(sb, "state " + tag + " " + h.RunStateOf(item));
            Line(sb, "status " + tag + " " + h.StatusOf(item));
            Line(sb, "on-run-queue " + tag + " " + (h.IsOnRunQueue(item) ? "true" : "false"));
        }
    }

    private static void WriteSection(StringBuilder sb, SchedulerHarness h, string name, string ossl)
    {
        Line(sb, "section " + name);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "ossl " + ossl);
    }

    // ── root-sender ──────────────────────────────────────────────────────────

    private static void RunRootSender(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        var (root, childA, childB) = BuildLinkset(h);

        // The receivers first, so every script they can receive from exists
        // and has settled when the sender's state_entry fires; "first" before
        // "second", the order the child's walk reads. Both sit in the child at
        // link 2.
        UUID firstItem = RezSettled(h, childA, LomFirstScript, "first");
        UUID secondItem = RezSettled(h, childA, LomSecondScript, "second");
        UUID thirdItem = RezSettled(h, childB, ThirdScript, "third");

        // The sender last, in the root.
        UUID senderItem = RezSettled(h, root, RootSenderScript, "sender");

        // The fourteen cases' receipt, from the table: the sender hears the
        // four cases that select its own prim; "first" and "second" hear the
        // eight that select theirs; "third" hears the four that select its own
        // or every prim. The lines: the sender's entry, its fourteen markers,
        // its fired marker and its four handler lines; each receiver's entry
        // and its handler lines.
        int senderGots = RootCases.Count(c => c.Selector is "LINK_THIS" or "LINK_SET" or "0" or "LINK_ROOT");
        int childAGots = RootCases.Count(c => c.Selector is "LINK_SET" or "LINK_ALL_OTHERS" or "LINK_ALL_CHILDREN" or "2");
        int childBGots = RootCases.Count(c => c.Selector is "LINK_SET" or "LINK_ALL_OTHERS" or "LINK_ALL_CHILDREN" or "3");
        Require(senderGots == 4 && childAGots == 8 && childBGots == 4,
            $"the case table's receipt counts moved: {senderGots}/{childAGots}/{childBGots}");
        int lines = (2 + RootCases.Length + senderGots)
            + (1 + childAGots) + (1 + childAGots) + (1 + childBGots);
        Settle(h, new[] { senderItem, firstItem, secondItem, thirdItem }, lines);
        Require(lines == 43, $"the root-sender line count moved to {lines}");

        // Every script Waiting — none of these cases stops a script — and the
        // queues empty, which the status lines carry.
        Require(h.RunStateOf(senderItem) == "Waiting" && h.RunStateOf(firstItem) == "Waiting"
            && h.RunStateOf(secondItem) == "Waiting" && h.RunStateOf(thirdItem) == "Waiting",
            "a script is not Waiting after the window");
        var said = h.SaidOn.ToArray();

        // The sender's stream: the entry, the fourteen markers in fire order,
        // the fired marker, then its own handler lines — the four
        // self-selecting cases in post order, each carrying the sender's link
        // number (1, the root's), the case's num, its str and its id.
        string[] senderLines = LinesOn(said, ChSender);
        Require(senderLines.Length == 2 + RootCases.Length + senderGots,
            $"the sender said {senderLines.Length} lines, the table says {2 + RootCases.Length + senderGots}");
        Require(senderLines[0] == "sender entry", "the sender's first line is not its entry");
        for (int i = 0; i < RootCases.Length; i++)
        {
            var (name, selector, num, _, _) = RootCases[i];
            Require(senderLines[1 + i] == $"fire {name} {selector} {num}",
                $"the sender's case {i} marker is {senderLines[1 + i]}, not fire {name} {selector} {num}");
        }
        Require(senderLines[1 + RootCases.Length] == "sender fired",
            "the sender's fired marker is not where the table puts it");
        string[] senderGot = senderLines.Skip(2 + RootCases.Length).ToArray();
        Require(senderGot.Select(NumOf).SequenceEqual(new[] { "101", "102", "105", "106" }),
            "the sender's own handler lines are not the four self-selecting cases in order: "
                + string.Join(" | ", senderGot));
        Require(senderGot.All(g => g.Contains("sender got 1 ")),
            "a sender handler line is not from the root's link number");

        // Each receiver's stream: its entry, then the cases the table gives it
        // select, in fire order — which is also call order for the pair at the
        // end, the two messages to one prim staying in it per script.
        foreach (var (tag, channel, wantNums) in new[]
        {
            ("first", ChFirst, new[] { "102", "103", "104", "107", "111", "112", "201", "202" }),
            ("second", ChSecond, new[] { "102", "103", "104", "107", "111", "112", "201", "202" }),
            ("third", ChThird, new[] { "102", "103", "104", "108" }),
        })
        {
            string[] own = LinesOn(said, channel);
            Require(own.Length == wantNums.Length + 1,
                $"{tag} said {own.Length} lines, the table says {wantNums.Length + 1}");
            Require(own[0] == $"{tag} entry", $"{tag}'s first line is not its entry");
            Require(own.Skip(1).Select(NumOf).SequenceEqual(wantNums),
                $"{tag}'s handler lines are not the cases the table gives: " + string.Join(" | ", own));
            Require(own.Skip(1).All(g => g.Contains($"{tag} got 1 ")),
                $"{tag} heard a sender other than the root");
        }

        // The NULL_KEY and empty-str cases as the handlers read them: the zero
        // key's text and the empty string, in both of the child's scripts —
        // the pair at 201/202 carries the call order inside each stream.
        foreach (var (tag, channel) in new[] { ("first", ChFirst), ("second", ChSecond) })
        {
            string[] own = LinesOn(said, channel);
            Require(own.Contains($"{tag} got 1 111 text {UUID.Zero}"),
                $"{tag}'s null-key line is not the zero key's text: {string.Join(" | ", own)}");
            Require(own.Contains($"{tag} got 1 112  {UUID.Zero}"),
                $"{tag}'s empty-str line does not carry the empty str: {string.Join(" | ", own)}");
            int at201 = Array.FindIndex(own, l => l.Contains(" 201 "));
            int at202 = Array.FindIndex(own, l => l.Contains(" 202 "));
            Require(at201 >= 0 && at202 > at201,
                $"{tag}'s two messages to the prim are not in call order");
        }

        WriteSection(sb, h, "root-sender", "(shipped)");
        WriteScripts(sb,
            ("sender", RootSenderScript),
            ("first", LomFirstScript),
            ("second", LomSecondScript),
            ("third", ThirdScript));
        WritePrim(sb, "root", RootPrim, Owner, LomRootAt, root.LinkNum);
        WritePrim(sb, "childa", ChildA, Owner, ChildAAt, childA.LinkNum);
        WritePrim(sb, "childb", ChildB, Owner, ChildBAt, childB.LinkNum);
        WriteSaidGroups(sb, h);
        WriteTail(sb, h, ("sender", senderItem), ("first", firstItem), ("second", secondItem), ("third", thirdItem));
    }

    // ── child-sender ─────────────────────────────────────────────────────────

    private static void RunChildSender(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        var (root, childA, childB) = BuildLinkset(h);

        // The receivers first: the root's, the sibling's in the child at link
        // 2 and the second child's; the sender last, in the child beside the
        // sibling — rez'd after it, so the sibling is first in the child's
        // inventory.
        UUID rootItem = RezSettled(h, root, ChildRootScript, "root");
        UUID sibItem = RezSettled(h, childA, ChildSibScript, "sib");
        UUID thirdItem = RezSettled(h, childB, ChildThirdScript, "third");
        UUID senderItem = RezSettled(h, childA, ChildSenderScript, "sender");

        // From a child sender the two "all" filters select different sets:
        // "others" takes the root and the second child, "children" takes the
        // sibling and the second child — the root hears "others" and not
        // "children", the sibling the reverse, and both hear "set". The sender
        // hears its own message in the three cases that select its own prim.
        // The lines: the sender's entry, its four markers, its fired marker and
        // its three handler lines; each receiver's entry and its handler lines.
        int senderGots = 3;
        int rootGots = 2;
        int sibGots = 3;
        int thirdGots = 3;
        int lines = (2 + LomChildCases.Length + senderGots)
            + (1 + rootGots) + (1 + sibGots) + (1 + thirdGots);
        Settle(h, new[] { senderItem, rootItem, sibItem, thirdItem }, lines);
        Require(lines == 20, $"the child-sender line count moved to {lines}");

        Require(h.RunStateOf(senderItem) == "Waiting" && h.RunStateOf(rootItem) == "Waiting"
            && h.RunStateOf(sibItem) == "Waiting" && h.RunStateOf(thirdItem) == "Waiting",
            "a script is not Waiting after the window");
        var said = h.SaidOn.ToArray();

        // The sender's stream carries the markers; its handler lines carry the
        // child's link number — Phlox sends m_host.LinkNum as it is, and 2 is
        // what the child at link 2 sends.
        string[] senderLines = LinesOn(said, ChSender);
        Require(senderLines.Length == 2 + LomChildCases.Length + senderGots,
            $"the sender said {senderLines.Length} lines, the table says {2 + LomChildCases.Length + senderGots}");
        Require(senderLines[0] == "sender entry", "the sender's first line is not its entry");
        for (int i = 0; i < LomChildCases.Length; i++)
        {
            var (name, selector, num, _, _) = LomChildCases[i];
            Require(senderLines[1 + i] == $"fire {name} {selector} {num}",
                $"the sender's case {i} marker is {senderLines[1 + i]}");
        }
        Require(senderLines[1 + LomChildCases.Length] == "sender fired",
            "the sender's fired marker is not where the table puts it");
        string[] senderGot = senderLines.Skip(2 + LomChildCases.Length).ToArray();
        Require(senderGot.Select(NumOf).SequenceEqual(new[] { "301", "303", "304" }),
            "the sender's own handler lines are not this, children and set: " + string.Join(" | ", senderGot));
        Require(senderGot.All(g => g.Contains("sender got 2 ")),
            "a sender handler line is not from the child's link number");

        foreach (var (tag, channel, wantNums) in new[]
        {
            ("root", ChFirst, new[] { "302", "304" }),
            ("sib", ChSecond, new[] { "301", "303", "304" }),
            ("third", ChThird, new[] { "302", "303", "304" }),
        })
        {
            string[] own = LinesOn(said, channel);
            Require(own.Length == wantNums.Length + 1,
                $"{tag} said {own.Length} lines, the table says {wantNums.Length + 1}");
            Require(own[0] == $"{tag} entry", $"{tag}'s first line is not its entry");
            Require(own.Skip(1).Select(NumOf).SequenceEqual(wantNums),
                $"{tag}'s handler lines are not the cases the table gives: " + string.Join(" | ", own));
            Require(own.Skip(1).All(g => g.Contains($"{tag} got 2 ")),
                $"{tag} heard a sender other than the child at link 2");
        }

        WriteSection(sb, h, "child-sender", "(shipped)");
        WriteScripts(sb,
            ("sender", ChildSenderScript),
            ("root", ChildRootScript),
            ("sib", ChildSibScript),
            ("third", ChildThirdScript));
        WritePrim(sb, "root", RootPrim, Owner, LomRootAt, root.LinkNum);
        WritePrim(sb, "childa", ChildA, Owner, ChildAAt, childA.LinkNum);
        WritePrim(sb, "childb", ChildB, Owner, ChildBAt, childB.LinkNum);
        WriteSaidGroups(sb, h);
        WriteTail(sb, h, ("sender", senderItem), ("root", rootItem), ("sib", sibItem), ("third", thirdItem));
    }

    // ── walk ─────────────────────────────────────────────────────────────────

    private static void RunWalk(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        var (root, childA, _) = BuildLinkset(h);

        // The two receivers in the child, zeta rez'd before alpha so the rez
        // order is the reverse of the alphabetical order, then the sender in
        // the root.
        UUID zetaItem = RezSettled(h, childA, WalkZetaScript, "zeta");
        UUID alphaItem = RezSettled(h, childA, WalkAlphaScript, "alpha");
        UUID senderItem = RezSettled(h, root, WalkSenderScript, "sender");

        // The lines: the sender's two markers, each receiver's entry and got
        // line.
        Settle(h, new[] { senderItem, zetaItem, alphaItem }, 6);
        Require(h.RunStateOf(senderItem) == "Waiting" && h.RunStateOf(zetaItem) == "Waiting"
            && h.RunStateOf(alphaItem) == "Waiting", "a script is not Waiting after the window");

        // The walk's claim: inside one prim the delivery chain is ordered, so
        // the first-walked script's line precedes the second's in the raw
        // stream. The assertion runs before the recording, and verify re-runs
        // it: a walk that sorted by name, or that posted in another order,
        // fails here instead of recording a different file.
        var said = h.SaidOn.ToArray();
        int zetaGot = Array.FindIndex(said, s => s.Channel == ChFirst && s.Message.Contains("zeta got"));
        int alphaGot = Array.FindIndex(said, s => s.Channel == ChSecond && s.Message.Contains("alpha got"));
        Require(zetaGot >= 0 && alphaGot > zetaGot,
            $"the child's walk is not the rez order: zeta at {zetaGot}, alpha at {alphaGot}");
        Require(said[zetaGot].Message == $"zeta got 1 999 walk {UUID.Zero}",
            "the zeta line is not the message with the zero key: " + said[zetaGot].Message);
        Require(said[alphaGot].Message == $"alpha got 1 999 walk {UUID.Zero}",
            "the alpha line is not the message with the zero key: " + said[alphaGot].Message);

        WriteSection(sb, h, "walk", "(shipped)");
        WriteScripts(sb,
            ("sender", WalkSenderScript),
            ("zeta", WalkZetaScript),
            ("alpha", WalkAlphaScript));
        WritePrim(sb, "root", RootPrim, Owner, LomRootAt, root.LinkNum);
        WritePrim(sb, "childa", ChildA, Owner, ChildAAt, childA.LinkNum);
        WriteSaidGroups(sb, h);
        WriteWalk(sb, h, ChFirst, ChSecond);
        WriteTail(sb, h, ("sender", senderItem), ("zeta", zetaItem), ("alpha", alphaItem));
    }

    // ── id-text ──────────────────────────────────────────────────────────────

    // Q371's FIX round's section: the id forms the earlier recording never
    // reached. The pin's body coalesces only a null id
    // (`id ?? UUID.Zero.ToString()`, LSLSystemAPI.cs 3082) and delivers the
    // script's own key text; the engine's delivery cast compresses the
    // canonical spelling and keeps every other text as the LSL-mode key. The
    // five cases are the table's, the receiver's lines asserted whole below:
    // the zero key's text with eq=1, and the four refused texts crossing
    // whole with eq=0 — a delivery that coalesced, re-rendered or string-pushed
    // any of them fails this run instead of recording a different file, and
    // verify re-runs the assertions.
    private static void RunIdText(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        var (root, childA, childB) = BuildLinkset(h);

        // The receiver first in the child at link 2, the sender last in the
        // root, the way the link sections run.
        UUID recvItem = RezSettled(h, childA, IdRecvScript, "recv");
        UUID senderItem = RezSettled(h, root, IdSenderScript, "sender");

        // The lines: the sender's entry, its five markers and its fired
        // marker; the receiver's entry and its five got lines.
        Settle(h, new[] { senderItem, recvItem }, 13);
        Require(h.RunStateOf(senderItem) == "Waiting" && h.RunStateOf(recvItem) == "Waiting",
            "a script is not Waiting after the window");
        var said = h.SaidOn.ToArray();

        // The sender's stream: the entry, the five markers in fire order and
        // the fired marker. The sender has no handler and hears nothing — the
        // child is the only target.
        string[] senderLines = LinesOn(said, ChSender);
        Require(senderLines.Length == 2 + IdTextCases.Length,
            $"the sender said {senderLines.Length} lines, the table says {2 + IdTextCases.Length}");
        Require(senderLines[0] == "sender entry", "the sender's first line is not its entry");
        for (int i = 0; i < IdTextCases.Length; i++)
        {
            var (name, selector, num, _, _) = IdTextCases[i];
            Require(senderLines[1 + i] == $"fire {name} {selector} {num}",
                $"the sender's case {i} marker is {senderLines[1 + i]}, not fire {name} {selector} {num}");
        }
        Require(senderLines[1 + IdTextCases.Length] == "sender fired",
            "the sender's fired marker is not where the table puts it");

        // The receiver's stream: its entry, then the five cases' lines in
        // fire order, each whole. The zero key's line is the zero key's text
        // with the probe's 1; the four texts the engine does not compress
        // cross as the script wrote them, each with the probe's 0.
        string[] recvLines = LinesOn(said, ChFirst);
        Require(recvLines.Length == 1 + IdTextCases.Length,
            $"the receiver said {recvLines.Length} lines, the table says {1 + IdTextCases.Length}");
        Require(recvLines[0] == "recv entry", "the receiver's first line is not its entry");
        Require(recvLines.Skip(1).Select(NumOf).SequenceEqual(
                new[] { "401", "402", "403", "404", "405" }),
            "the receiver's handler lines are not the five cases in fire order: "
                + string.Join(" | ", recvLines));
        Require(recvLines[1] == $"recv got 1 401 p {UUID.Zero} eq=1",
            "the zero key's line is not the zero key's text with eq=1: " + recvLines[1]);
        Require(recvLines[2] == "recv got 1 402 p token eq=0",
            "the token id did not cross as the script's own text: " + recvLines[2]);
        Require(recvLines[3] == "recv got 1 403 p  eq=0",
            "the empty id did not cross as the empty text: " + recvLines[3]);
        Require(recvLines[4] == "recv got 1 404 p 0000000000000000000000000000c001 eq=0",
            "the 32-character id did not cross as its own text: " + recvLines[4]);
        Require(recvLines[5] == "recv got 1 405 p 00000000-0000-0000-0000-00000371C001 eq=0",
            "the capitals id did not cross as its own text: " + recvLines[5]);

        WriteSection(sb, h, "id-text", "(shipped)");
        WriteScripts(sb,
            ("sender", IdSenderScript),
            ("recv", IdRecvScript));
        WritePrim(sb, "root", RootPrim, Owner, LomRootAt, root.LinkNum);
        WritePrim(sb, "childa", ChildA, Owner, ChildAAt, childA.LinkNum);
        WritePrim(sb, "childb", ChildB, Owner, ChildBAt, childB.LinkNum);
        WriteSaidGroups(sb, h);
        WriteTail(sb, h, ("sender", senderItem), ("recv", recvItem));
    }

    // ── the os sections ──────────────────────────────────────────────────────

    private static void RunOsShipped(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        var target = Standalone(h, OsTargetPrim, Owner, "Target", TargetAt);
        UUID zd = RezSettled(h, target, OsZdScript, "zd");
        UUID ad = RezSettled(h, target, OsAdScript, "ad");
        var sender = Standalone(h, OsSenderPrim, Owner, "OsSender", SenderAt);

        UUID gated = RezAssetSettled(h, sender, OsGatedScript, OsShippedAsset, "gated");
        Require(h.RunStateOf(gated) == "Killed",
            "the shipped stance did not stop the gated script: " + h.StatusOf(gated));
        // The lines: the sender's two markers, the stop's shout, and nothing
        // from the target's scripts.
        Settle(h, new[] { gated, zd, ad }, 3);

        // The stop is the gate's at the shipped stance: the threat maximum is
        // its own default VeryLow and the function is Low (OsslGate.cs
        // 93-107, 208-212), inside Check's wrap (121-128).
        string status = h.StatusOf(gated);
        Require(status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
            "the stopped script's status is " + status);
        Require(status.Contains("terminated=" + OsShippedRefusal),
            "the stopped script's reason is not the gate's threat refusal: " + status);
        Require(!h.IsOnRunQueue(gated), "the stopped script is still on the run queue");
        var said = h.SaidOn.ToArray();
        Require(string.Join("\n", LinesOn(said, ChSender)) == "os entry\nbefore",
            "the sender's lines are not the two that ran before the call: "
                + string.Join(" | ", LinesOn(said, ChSender)));
        string[] shouts = LinesOn(said, ChDebug);
        Require(shouts.Length == 1 && shouts[0].EndsWith("stopped: " + OsShippedRefusal),
            "the stop's shout is not the gate's refusal: " + string.Join(" | ", shouts));
        Require(shouts[0].Contains(OsShippedAsset.ToString()),
            "the stop's shout does not name the gated script's asset");
        Require(LinesOn(said, ChFirst).Length == 0 && LinesOn(said, ChSecond).Length == 0,
            "a target script spoke inside the refusal section");

        WriteSection(sb, h, "os-shipped", "(shipped)");
        WriteScripts(sb, ("gated", OsGatedScript), ("zd", OsZdScript), ("ad", OsAdScript));
        WritePrim(sb, "osender", OsSenderPrim, Owner, SenderAt, sender.LinkNum);
        WritePrim(sb, "target", OsTargetPrim, Owner, TargetAt, target.LinkNum);
        WriteSaidGroups(sb, h);
        WriteTail(sb, h, ("gated", gated), ("zd", zd), ("ad", ad));
    }

    private static void RunOsBody(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                var ossl = cfg.AddConfig("OSSL");
                ossl.Set("Allow_osMessageObject", "true");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        var target = Standalone(h, OsTargetPrim, Owner, "Target", TargetAt);
        UUID zd = RezSettled(h, target, OsZdScript, "zd");
        UUID ad = RezSettled(h, target, OsAdScript, "ad");
        var sender = Standalone(h, OsSenderPrim, Owner, "OsSender", SenderAt);

        UUID body = RezAssetSettled(h, sender, OsBodyScript, OsBodyAsset, "body");
        // The script goes on through both shouts: ShoutError does not sleep and
        // the body returns (LSLSystemAPI.cs 13050, 13052). The lines: the
        // sender's seven markers, the two ds lines and the two shouts.
        Settle(h, new[] { body, zd, ad }, 11);
        Require(h.RunStateOf(body) == "Waiting",
            "the body script did not survive its three cases: " + h.StatusOf(body));

        var said = h.SaidOn.ToArray();
        Require(string.Join("\n", LinesOn(said, ChSender))
                == string.Join("\n", new[]
                {
                    "os entry", "good fire", "good done", "bad fire", "bad done", "missing fire", "missing done",
                }),
            "the sender's lines are not the three cases' markers in order: "
                + string.Join(" | ", LinesOn(said, ChSender)));

        // The found prim's dataserver: the sender prim's key and the message,
        // to both scripts of the target prim. The walk's order is the claim:
        // zd was rez'd first, and inside one prim the delivery chain is
        // ordered, so its line precedes ad's in the raw stream.
        int zdDs = Array.FindIndex(said, s => s.Channel == ChFirst && s.Message.Contains("zd ds"));
        int adDs = Array.FindIndex(said, s => s.Channel == ChSecond && s.Message.Contains("ad ds"));
        Require(zdDs >= 0 && adDs > zdDs, $"the target's walk is not the rez order: zd at {zdDs}, ad at {adDs}");
        Require(said[zdDs].Message == $"zd ds {OsSenderPrim} hello ds",
            "the zd dataserver line is not the sender's key and the message: " + said[zdDs].Message);
        Require(said[adDs].Message == $"ad ds {OsSenderPrim} hello ds",
            "the ad dataserver line is not the sender's key and the message: " + said[adDs].Message);

        // The two refusals, as shouts on DEBUG_CHANNEL, the script going on.
        string[] shouts = LinesOn(said, ChDebug);
        Require(shouts.Length == 2, $"the run shouted {shouts.Length} times, not twice: " + string.Join(" | ", shouts));
        Require(shouts[0] == OsShoutWrap + OsInvalidKeyShout,
            "the invalid key's shout is not the pin's line: " + shouts[0]);
        Require(shouts[1] == OsShoutWrap + $"osMessageObject() cannot send message to {LomMissingKey}, object was not found in scene.",
            "the missing key's shout is not the pin's line: " + shouts[1]);

        WriteSection(sb, h, "os-body", "Allow_osMessageObject = true");
        WriteScripts(sb, ("body", OsBodyScript), ("zd", OsZdScript), ("ad", OsAdScript));
        WritePrim(sb, "osender", OsSenderPrim, Owner, SenderAt, sender.LinkNum);
        WritePrim(sb, "target", OsTargetPrim, Owner, TargetAt, target.LinkNum);
        WriteSaidGroups(sb, h);
        WriteWalk(sb, h, ChFirst, ChSecond);
        WriteTail(sb, h, ("body", body), ("zd", zd), ("ad", ad));
    }

    private static void RunOsOwnerLine(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                var ossl = cfg.AddConfig("OSSL");
                ossl.Set("Allow_osMessageObject", OwnerA.ToString());
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        var target = Standalone(h, OsTargetPrim, Owner, "Target", TargetAt);
        UUID zd = RezSettled(h, target, OsZdScript, "zd");
        UUID ad = RezSettled(h, target, OsAdScript, "ad");
        var primA = Standalone(h, OwnerAPrim, OwnerA, "OwnerA", SenderAt);
        var primB = Standalone(h, OwnerBPrim, OwnerB, "OwnerB", OwnerBAt);

        // Owner A's script first: allowed, its dataserver lands and the script
        // goes on. The lines: its two markers and the two ds lines.
        UUID oa = RezAssetSettled(h, primA, OsOwnerAScript, OsOwnerAAsset, "oa");
        Require(h.RunStateOf(oa) == "Waiting", "the allowed script did not go on: " + h.StatusOf(oa));
        Settle(h, new[] { oa, zd, ad }, 4);
        Require(string.Join("\n", LinesOn(h.SaidOn.ToArray(), ChSender)) == "oa entry\noa done",
            "the allowed script's lines are not its markers: "
                + string.Join(" | ", LinesOn(h.SaidOn.ToArray(), ChSender)));
        var said = h.SaidOn.ToArray();
        int zdDs = Array.FindIndex(said, s => s.Channel == ChFirst && s.Message.Contains("zd ds"));
        int adDs = Array.FindIndex(said, s => s.Channel == ChSecond && s.Message.Contains("ad ds"));
        Require(zdDs >= 0 && adDs > zdDs, $"the target's walk is not the rez order: zd at {zdDs}, ad at {adDs}");
        Require(said[zdDs].Message == $"zd ds {OwnerAPrim} owner ds",
            "the allowed call's dataserver does not name owner A's prim: " + said[zdDs].Message);
        Require(said[adDs].Message == $"ad ds {OwnerAPrim} owner ds",
            "the allowed call's dataserver does not name owner A's prim: " + said[adDs].Message);

        // Then owner B's: the grant names owner A, and the OWNERUUID test reads
        // the host's owner (OsslGate.cs 217-218), so the call is refused with
        // the bare reason and the script stops. Its entry line runs beside
        // owner A's; nothing of its own follows.
        UUID ob = RezAssetSettled(h, primB, OsOwnerBScript, OsOwnerBAsset, "ob");
        Require(h.RunStateOf(ob) == "Killed", "the refused script was not stopped: " + h.StatusOf(ob));
        Settle(h, new[] { ob, zd, ad }, 0);
        string status = h.StatusOf(ob);
        Require(status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
            "the refused script's status is " + status);
        Require(status.Contains("terminated=" + OsOwnerRefusal),
            "the refused script's reason is not the grant's refusal: " + status);
        Require(!h.IsOnRunQueue(ob), "the refused script is still on the run queue");
        said = h.SaidOn.ToArray();
        Require(string.Join("\n", LinesOn(said, ChSender)) == "oa entry\noa done\nob entry",
            "the sender lines are not owner A's markers and owner B's entry: "
                + string.Join(" | ", LinesOn(said, ChSender)));
        string[] shouts = LinesOn(said, ChDebug);
        Require(shouts.Length == 1 && shouts[0].EndsWith("stopped: " + OsOwnerRefusal),
            "the refusal's shout is not the gate's: " + string.Join(" | ", shouts));
        Require(shouts[0].Contains(OsOwnerBAsset.ToString()),
            "the refusal's shout does not name the refused script's asset");

        WriteSection(sb, h, "os-owner-line", "Allow_osMessageObject = " + OwnerA);
        WriteScripts(sb, ("oa", OsOwnerAScript), ("ob", OsOwnerBScript), ("zd", OsZdScript), ("ad", OsAdScript));
        WritePrim(sb, "ownera", OwnerAPrim, OwnerA, SenderAt, primA.LinkNum);
        WritePrim(sb, "ownerb", OwnerBPrim, OwnerB, OwnerBAt, primB.LinkNum);
        WritePrim(sb, "target", OsTargetPrim, Owner, TargetAt, target.LinkNum);
        WriteSaidGroups(sb, h);
        WriteWalk(sb, h, ChFirst, ChSecond);
        WriteTail(sb, h, ("oa", oa), ("ob", ob), ("zd", zd), ("ad", ad));
    }

    // ── Small readers over the said stream ───────────────────────────────────

    private static string[] LinesOn((int Channel, string Message)[] said, int channel)
        => said.Where(s => s.Channel == channel).Select(s => s.Message).ToArray();

    /// <summary>The num of a "<tag> got <sender> <num> …" line.</summary>
    private static string NumOf(string line)
    {
        string[] words = line.Split(' ');
        return words.Length >= 4 ? words[3] : "?";
    }
}