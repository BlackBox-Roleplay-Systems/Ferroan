// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// identity-getters.txt: P4.G12.1 (queue Q495) "Names, keys and link numbers" —
// the fifteen identity getters and the name and description setters, recorded
// against a real Phlox engine on the Tranquillity pin.
//
// The row's oracle is what the brief asks for: a root and a child prim, a
// two-prim linkset with a sitting avatar, and a name and a description past
// their caps. Five sections, one harness and one scene each:
//
//   solo    one unlinked prim, its creator distinct from its owner and its
//           script's inventory name distinct from its part name, so a getter
//           that read the wrong field answers wrong text. Both link tables'
//           single-prim legs are here, and they do not agree: llGetLinkName's
//           Halcyon table (9454-9455) names the prim for 0 and LINK_THIS and
//           answers the zero key's text for 1, 2, LINK_SET and
//           LINK_ALL_CHILDREN — the two the pin's own test names
//           (LinksetNameNumberBreakTests.cs 90-100) — while llGetLinkKey's
//           GetLinkParts selection answers the prim's key for LINK_THIS, 0, 1
//           and LINK_SET, each of those selecting exactly one prim, and the
//           zero key for 2 and for LINK_ALL_CHILDREN, which in a one-prim
//           group selects no prim but the root.
//           The three key-addressing reads' miss arms are here too, because this
//           is the one section whose keys are not all parts of the scene:
//           llGetObjectPrimCount at the stranger, at the zero key and at a text
//           that is not a UUID — 11371's TryParse arm answering 0 and the part
//           lookup answering the same for a key no scene holds — and
//           llGetOwnerKey and llGetObjectLinkKey at the same text, 4297 and 9422
//           both answering the zero key. The `objectdetails` set records the same
//           `(key)"not-a-key"` cast for two of its own reads, so the script
//           compiles at the pin and whatever the three answer is the pin's.
//   linkset the same two-prim linkset with the script in the ROOT. The root's
//           half of llGetLinkName's Halcyon table (9456-9460): LINK_THIS and
//           LINK_ROOT name the root, 0 answers the zero key's text and every
//           negative number names link 2 — which is why LINK_SET, LINK_ALL_OTHERS
//           and LINK_ALL_CHILDREN all answer the child's name here, and why
//           llGetLinkKey answers the zero key for all three (GetLinkParts
//           selects two prims and GetLinkSitters none).
//   child   the same linkset with the script in the CHILD, which is what makes
//           llGetKey, llGetObjectName, llGetScriptName and llGetLinkNumber
//           prove they read the calling prim and not the root: the child
//           answers its own UUID, its own name, link number 2, and its half of
//           the table (9461-9464) names the root for 0, LINK_ROOT and every
//           negative number. Its `script` case is the one that proves
//           llGetScriptName's half of the same leg: GetInventorySelf (527-555)
//           reads the calling part's own task inventory under the script's item
//           id, and the root holds no such row, so a handler that resolved the
//           item through the group answers the empty text here. The solo
//           section is the only other one that calls the name, and its script
//           sits in the root, where both resolutions answer `script1`; this is
//           therefore the only section whose script is not in the root, and
//           without its case the leg has no witness anywhere in the set.
//   seated  the two-prim linkset with one avatar seated on the child, through
//           the scene's own sit request (SeatedAvatarLinkTests.cs 54-59). A
//           seated avatar takes the link number after the last prim
//           (GetLinkSitters 7103-7108), so llGetNumberOfPrims answers 3 — the
//           prims plus the sitter, Halcyon's LinkCount (1842-1846) — while
//           llGetObjectPrimCount still answers 2, the two functions' one
//           difference; llGetLinkKey(3) and llGetLinkName(3) answer the sitter's
//           key and its "Ann Sitter" name; link 4 answers the zero key's text;
//           and llGetLinkKey(LINK_ALL_OTHERS) answers the zero key, because
//           that selector takes one prim and one sitter and the body asks for
//           exactly one target in total. A port that never consulted the
//           sitting list answers 2, the child's key and the zero key's text
//           throughout, so the section tells the two apart on four lines.
//   caps    the name and the description past their caps, written and read
//           back: 100 characters cut to 63, 70 two-byte characters cut to 63
//           (which is what pins CapPrimName's count as UTF-16 units and not
//           bytes — a byte cut answers 31 characters), 200 bytes cut to 127,
//           and the pin's own split-character case (PrimParamsFaceAndValidationTests.cs
//           225-236: 126 one-byte characters, one two-byte character and one
//           more, 129 bytes, answering the 126 because the cut walks back over
//           the two-byte character's continuation byte). The section also
//           records the part's two stored fields after the run, as hex, so the
//           replay ties the read-back to the store and not only to the script.
//
// How the lines read: `pin`, then per section `section`, `engine`, `script`
// (the SHA-256 of that section's LSL source), `prim` (the part the script is
// in and the group's position), the `said` lines the script made — one per
// case, hex UTF-8, channel 0 — and `queue`. The caps section adds `stored-name`
// and `stored-desc` after its said lines, the part's own two fields as the run
// left them.
//
// Every key the recording names is a pinned constant in the 495 block, and the
// run asserts each one against the id it actually seated. The sitter's key and
// name are pinned the same way: the presence is created from a fixed agent id
// and a fixed first and last name, so neither moves between runs. The rezzed
// item and its asset are the harness's own random pair (SchedulerHarness.cs
// 311-319), which no line of the recording carries; the script's inventory name
// is the harness's `script<counter>` and each section rezzes exactly one, so
// llGetScriptName answers `script1` in every section, which the run asserts.
//
// What the recording cannot carry, and docs/found/Q495.md records: the pin
// orders a group's seated avatars by the order they sat and this section seats
// one, so the sitter's index is 0 either way and the two orders agree. A second
// sitter would need Ferroan's frame to keep a sit order it does not keep.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class IdentityGettersSet : RecordingSet
    {
        public override string Name => "identity-getters";

        public override string Record(string revision, bool yengine) =>
            RunIdentityGetters(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("identity-getters.lsl", SoloScript),
                ("identity-getters-linkset.lsl", IdentityLinksetScript),
                ("identity-getters-child.lsl", IdentityChildScript),
                ("identity-getters-seated.lsl", SeatedScript),
                ("identity-getters-caps.lsl", CapsScript),
                ("identity-getters-cases.txt", SectionedIdentityCasesText()),
            };
    }

    // ── The pinned ids ───────────────────────────────────────────────────────
    //
    // The 495 block, nothing else in the tool using it. The solo prim, the
    // linkset's two prims, the seated avatar and the two keys the row's
    // address-taken cases need — a creator that is not the owner, and a stranger
    // that is in no scene.

    private static readonly UUID SoloId = new("00000000-0000-0000-0000-000049500001");
    private static readonly UUID IdentityRootId = new("00000000-0000-0000-0000-000049500002");
    private static readonly UUID IdentityChildId = new("00000000-0000-0000-0000-000049500003");
    private static readonly UUID SitterId = new("00000000-0000-0000-0000-000049500004");
    private static readonly UUID CreatorId = new("00000000-0000-0000-0000-000049500005");
    private static readonly UUID StrangerId = new("00000000-0000-0000-0000-000049500006");

    /// <summary>The zero key's text, `UUID.Zero.ToString()`, as a literal.</summary>
    private const string IdentityZeroKey = "00000000-0000-0000-0000-000000000000";

    /// <summary>The sitter's name, `ScenePresence.Name`'s "firstname lastname"
    /// format (ScenePresence.cs 1200-1202).</summary>
    private const string SitterFirst = "Ann";
    private const string SitterLast = "Sitter";

    private const string SoloName = "IdentitySolo";
    private const string SoloDesc = "Solo description, distinct from the root's";
    private const string RootName = "IdentityRoot";
    private const string RootDesc = "Root description of the two-prim linkset";
    private const string ChildName = "IdentityChild";
    private const string ChildDesc = "Child description of the two-prim linkset";

    private static readonly Vector3 SoloAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 IdentityRootAt = new(20f, 40f, 23f);
    private static readonly Vector3 ChildOffset = new(2f, 0f, 0f);

    // ── The case tables ──────────────────────────────────────────────────────
    //
    // One table per section, every entry a write statement (empty for a plain
    // read) and the expression the case says. The script and the case file are
    // both built from it, so the two cannot drift.

    private static readonly (string Name, string Write, string Expr)[] SoloCases =
    {
        ("key", "", "(string)llGetKey()"),
        ("owner", "", "(string)llGetOwner()"),
        ("creator", "", "(string)llGetCreator()"),
        ("name", "", "llGetObjectName()"),
        ("desc", "", "llGetObjectDesc()"),
        ("script", "", "llGetScriptName()"),
        ("linknumber", "", "(string)llGetLinkNumber()"),
        ("prims", "", "(string)llGetNumberOfPrims()"),
        ("primcount", "", "(string)llGetObjectPrimCount(llGetKey())"),
        ("primcount_stranger", "", $"(string)llGetObjectPrimCount((key)\"{StrangerId}\")"),
        ("primcount_zero", "", $"(string)llGetObjectPrimCount((key)\"{IdentityZeroKey}\")"),
        ("primcount_unparseable", "", "(string)llGetObjectPrimCount((key)\"not-a-key\")"),
        ("linkkey_this", "", "(string)llGetLinkKey(LINK_THIS)"),
        ("linkkey_0", "", "(string)llGetLinkKey(0)"),
        ("linkkey_1", "", "(string)llGetLinkKey(1)"),
        ("linkkey_2", "", "(string)llGetLinkKey(2)"),
        ("linkkey_set", "", "(string)llGetLinkKey(LINK_SET)"),
        ("linkkey_children", "", "(string)llGetLinkKey(LINK_ALL_CHILDREN)"),
        ("linkname_this", "", "llGetLinkName(LINK_THIS)"),
        ("linkname_0", "", "llGetLinkName(0)"),
        ("linkname_1", "", "llGetLinkName(1)"),
        ("linkname_2", "", "llGetLinkName(2)"),
        ("linkname_set", "", "llGetLinkName(LINK_SET)"),
        ("linkname_children", "", "llGetLinkName(LINK_ALL_CHILDREN)"),
        ("objlinkkey_root0", "", $"(string)llGetObjectLinkKey((key)\"{SoloId}\", 0)"),
        ("objlinkkey_root1", "", $"(string)llGetObjectLinkKey((key)\"{SoloId}\", 1)"),
        ("objlinkkey_2", "", $"(string)llGetObjectLinkKey((key)\"{SoloId}\", 2)"),
        ("objlinkkey_stranger", "", $"(string)llGetObjectLinkKey((key)\"{StrangerId}\", 1)"),
        ("objlinkkey_zero", "", $"(string)llGetObjectLinkKey((key)\"{IdentityZeroKey}\", 1)"),
        ("objlinkkey_unparseable", "", "(string)llGetObjectLinkKey((key)\"not-a-key\", 1)"),
        ("ownerkey_self", "", $"(string)llGetOwnerKey((key)\"{SoloId}\")"),
        ("ownerkey_stranger", "", $"(string)llGetOwnerKey((key)\"{StrangerId}\")"),
        ("ownerkey_zero", "", $"(string)llGetOwnerKey((key)\"{IdentityZeroKey}\")"),
        ("ownerkey_sitter", "", $"(string)llGetOwnerKey((key)\"{SitterId}\")"),
        ("ownerkey_unparseable", "", "(string)llGetOwnerKey((key)\"not-a-key\")"),
    };

    private static readonly (string Name, string Write, string Expr)[] IdentityLinksetCases =
    {
        ("key", "", "(string)llGetKey()"),
        ("name", "", "llGetObjectName()"),
        ("linknumber", "", "(string)llGetLinkNumber()"),
        ("prims", "", "(string)llGetNumberOfPrims()"),
        ("primcount", "", "(string)llGetObjectPrimCount(llGetKey())"),
        ("childkey", "", "(string)llGetLinkKey(2)"),
        ("childname", "", "llGetLinkName(2)"),
        ("linkname_this", "", "llGetLinkName(LINK_THIS)"),
        ("linkname_root", "", "llGetLinkName(LINK_ROOT)"),
        ("linkname_0", "", "llGetLinkName(0)"),
        ("linkname_3", "", "llGetLinkName(3)"),
        ("linkname_set", "", "llGetLinkName(LINK_SET)"),
        ("linkname_others", "", "llGetLinkName(LINK_ALL_OTHERS)"),
        ("linkname_children", "", "llGetLinkName(LINK_ALL_CHILDREN)"),
        ("linkkey_this", "", "(string)llGetLinkKey(LINK_THIS)"),
        ("linkkey_0", "", "(string)llGetLinkKey(0)"),
        ("linkkey_1", "", "(string)llGetLinkKey(1)"),
        ("linkkey_set", "", "(string)llGetLinkKey(LINK_SET)"),
        ("linkkey_others", "", "(string)llGetLinkKey(LINK_ALL_OTHERS)"),
        ("linkkey_children", "", "(string)llGetLinkKey(LINK_ALL_CHILDREN)"),
        ("objlinkkey_0", "", $"(string)llGetObjectLinkKey((key)\"{IdentityRootId}\", 0)"),
        ("objlinkkey_1", "", $"(string)llGetObjectLinkKey((key)\"{IdentityRootId}\", 1)"),
        ("objlinkkey_2", "", $"(string)llGetObjectLinkKey((key)\"{IdentityRootId}\", 2)"),
        ("objlinkkey_3", "", $"(string)llGetObjectLinkKey((key)\"{IdentityRootId}\", 3)"),
        ("objlinkkey_child", "", $"(string)llGetObjectLinkKey((key)\"{IdentityChildId}\", 2)"),
        ("ownerkey_root", "", $"(string)llGetOwnerKey((key)\"{IdentityRootId}\")"),
        ("ownerkey_child", "", $"(string)llGetOwnerKey((key)\"{IdentityChildId}\")"),
    };

    private static readonly (string Name, string Write, string Expr)[] IdentityChildCases =
    {
        ("key", "", "(string)llGetKey()"),
        ("name", "", "llGetObjectName()"),
        ("desc", "", "llGetObjectDesc()"),
        ("script", "", "llGetScriptName()"),
        ("linknumber", "", "(string)llGetLinkNumber()"),
        ("prims", "", "(string)llGetNumberOfPrims()"),
        ("linkname_this", "", "llGetLinkName(LINK_THIS)"),
        ("linkname_0", "", "llGetLinkName(0)"),
        ("linkname_1", "", "llGetLinkName(LINK_ROOT)"),
        ("linkname_set", "", "llGetLinkName(LINK_SET)"),
        ("linkname_children", "", "llGetLinkName(LINK_ALL_CHILDREN)"),
        ("linkname_2", "", "llGetLinkName(2)"),
        ("linkname_3", "", "llGetLinkName(3)"),
        ("linkkey_this", "", "(string)llGetLinkKey(LINK_THIS)"),
        ("linkkey_0", "", "(string)llGetLinkKey(0)"),
        ("linkkey_1", "", "(string)llGetLinkKey(1)"),
        ("linkkey_set", "", "(string)llGetLinkKey(LINK_SET)"),
        ("objlinkkey_1", "", $"(string)llGetObjectLinkKey((key)\"{IdentityChildId}\", 1)"),
        ("objlinkkey_2", "", $"(string)llGetObjectLinkKey((key)\"{IdentityChildId}\", 2)"),
    };

    private static readonly (string Name, string Write, string Expr)[] SeatedCases =
    {
        ("prims", "", "(string)llGetNumberOfPrims()"),
        ("primcount", "", "(string)llGetObjectPrimCount(llGetKey())"),
        ("sitter_key", "", "(string)llGetLinkKey(3)"),
        ("sitter_name", "", "llGetLinkName(3)"),
        ("past_sitter_key", "", "(string)llGetLinkKey(4)"),
        ("past_sitter_name", "", "llGetLinkName(4)"),
        ("set_key", "", "(string)llGetLinkKey(LINK_SET)"),
        ("others_key", "", "(string)llGetLinkKey(LINK_ALL_OTHERS)"),
        ("others_name", "", "llGetLinkName(LINK_ALL_OTHERS)"),
        ("sitter_ownerkey", "", $"(string)llGetOwnerKey((key)\"{SitterId}\")"),
        ("child_primcount", "", $"(string)llGetObjectPrimCount((key)\"{IdentityChildId}\")"),
    };

    // The caps. `LongName`/`WideName`/`LongDesc`/`SplitDesc` are the four
    // arguments past their caps; the last two writes leave the part with a
    // short name and an empty description, so the stored fields the section
    // records are simple and the cuts are visible in the said lines.
    private static readonly string LongName = new('n', 100);
    private static readonly string WideName = new('é', 70);
    private static readonly string LongDesc = new('d', 200);
    // 126 one-byte characters, one two-byte character and one more: 129 UTF-8
    // bytes, so the pin's cut at 127 lands inside the two-byte character and
    // walks back over its continuation byte to 126.
    private static readonly string SplitDesc = string.Concat(new string('d', 126), "é", "x");

    private static readonly (string Name, string Write, string Expr)[] CapsCases =
    {
        (
            "name_ascii",
            $"llSetObjectName(\"{LongName}\");",
            "llGetObjectName()"),
        (
            "name_wide",
            $"llSetObjectName(\"{WideName}\");",
            "llGetObjectName()"),
        (
            "name_exact",
            $"llSetObjectName(\"{new string('n', 63)}\");",
            "llGetObjectName()"),
        (
            "desc_ascii",
            $"llSetObjectDesc(\"{LongDesc}\");",
            "llGetObjectDesc()"),
        (
            "desc_split",
            $"llSetObjectDesc(\"{SplitDesc}\");",
            "llGetObjectDesc()"),
        (
            "desc_empty",
            "llSetObjectDesc(\"\");",
            "llGetObjectDesc()"),
        ("name_short", "llSetObjectName(\"Renamed\");", "llGetObjectName()"),
        ("name_empty", "llSetObjectName(\"\");", "llGetObjectName()"),
    };

    // ── The scripts and the case file ────────────────────────────────────────

    private static string IdentityScript((string Name, string Write, string Expr)[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, write, expr) in cases)
        {
            if (write.Length != 0)
                sb.Append("        ").Append(write).Append('\n');
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    private static string SoloScript => IdentityScript(SoloCases);
    private static string IdentityLinksetScript => IdentityScript(IdentityLinksetCases);
    private static string IdentityChildScript => IdentityScript(IdentityChildCases);
    private static string SeatedScript => IdentityScript(SeatedCases);
    private static string CapsScript => IdentityScript(CapsCases);

    private static string SectionedIdentityCasesText()
    {
        var sb = new StringBuilder();
        void All(string section, (string Name, string Write, string Expr)[] cases)
        {
            foreach (var (name, write, expr) in cases)
                sb.Append(section).Append('\t').Append(name).Append('\t')
                    .Append(write).Append('\t').Append(expr).Append('\n');
        }
        All("solo", SoloCases);
        All("linkset", IdentityLinksetCases);
        All("child", IdentityChildCases);
        All("seated", SeatedCases);
        All("caps", CapsCases);
        return sb.ToString();
    }

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunIdentityGetters(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── solo: one unlinked prim, its creator not its owner ──
        using (var h = IdentityHarness(yengine))
        {
            var part = AddIdentityPrim(h, SoloName, SoloId, SoloDesc, SoloAt, CreatorId);
            Require(
                h.Scene.GetSceneObjectPart(part.LocalId) != null,
                "the scene does not resolve the solo part at local id " + part.LocalId);
            Require(
                part.CreatorID == CreatorId && part.OwnerID == Owner,
                "the solo part's creator or owner is not the pinned pair");
            IdentityWriteSection(
                sb, h, "solo", SoloScript, part,
                () => RunIdentityScript(h, part, SoloScript, SoloCases.Length));
        }

        // ── linkset: the script in the root ──
        using (var h = IdentityHarness(yengine))
        {
            var (root, child) = AddIdentityLinkset(h, RootDesc, ChildDesc);
            IdentityWriteSection(
                sb, h, "linkset", IdentityLinksetScript, root,
                () => RunIdentityScript(h, root, IdentityLinksetScript, IdentityLinksetCases.Length));
            Require(
                child.ParentGroup == root.ParentGroup && root.ParentGroup.PrimCount == 2,
                "the linkset is not two prims in one group");
        }

        // ── child: the same linkset, the script in the child ──
        using (var h = IdentityHarness(yengine))
        {
            var (root, child) = AddIdentityLinkset(h, RootDesc, ChildDesc);
            IdentityWriteSection(
                sb, h, "child", IdentityChildScript, child,
                () => RunIdentityScript(h, child, IdentityChildScript, IdentityChildCases.Length));
            Require(
                root.LinkNum == 1 && child.LinkNum == 2,
                "the link numbers are not 1 and 2: root " + root.LinkNum + ", child "
                    + child.LinkNum);
        }

        // ── seated: the two-prim linkset with one avatar on the child ──
        using (var h = IdentityHarness(yengine))
        {
            var (root, child) = AddIdentityLinkset(h, RootDesc, ChildDesc);
            var sitter = SeatIdentityAvatar(h, child);
            Require(
                root.ParentGroup.GetSittingAvatarsCount() == 1,
                "the group holds " + root.ParentGroup.GetSittingAvatarsCount() + " sitters, not 1");
            Require(
                sitter.Name == SitterFirst + " " + SitterLast,
                "the seated presence is named '" + sitter.Name + "'");
            IdentityWriteSection(
                sb, h, "seated", SeatedScript, root,
                () => RunIdentityScript(h, root, SeatedScript, SeatedCases.Length));
        }

        // ── caps: the name and the description past their caps ──
        using (var h = IdentityHarness(yengine))
        {
            var part = AddIdentityPrim(h, SoloName, SoloId, SoloDesc, SoloAt, CreatorId);
            var result = RunIdentityScript(h, part, CapsScript, CapsCases.Length);
            IdentityWriteSection(sb, h, "caps", CapsScript, part, () => result);
            // The part's own two fields after the run, so the replay ties the
            // script's read-back to the store. `Name` is the pin's uncapped
            // large name (SceneObjectPart.cs 692-698) and `Description` the
            // 127-byte field its setter cut (1152-1158). Both are empty after
            // the run: the section's last name write is the empty one and its
            // sixth case is `desc_empty`, and the pin stores an empty value as
            // null and reads it back as the empty string (697, 1154). The two
            // empty lines are hex like every other text in the recording, so no
            // reader has to guess where a trailing space belongs — and the
            // fixture's prim carries a non-empty name and description to begin
            // with, so an empty recorded field still says the writes landed.
            Line(sb, "stored-name " + Hex(Encoding.UTF8.GetBytes(part.Name)));
            Line(sb, "stored-desc " + Hex(Encoding.UTF8.GetBytes(part.Description)));
        }

        return sb.ToString();
    }

    /// <summary>A harness for one section: the chat throttle's config and the
    /// ChatModule that records every llSay.</summary>
    private static SchedulerHarness IdentityHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.AddConfig("Chat"),
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>One prim in the scene with a pinned name, key, description and
    /// creator, at the position the section places it at.</summary>
    private static SceneObjectPart AddIdentityPrim(
        SchedulerHarness h, string name, UUID uuid, string desc, Vector3 at, UUID creator)
    {
        var part = new SceneObjectPart(
            Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
            Description = desc,
            Scale = Vector3.One,
        };
        // The creator is not the owner: the rez constructor sets
        // `RezzerID = LastOwnerID = CreatorID = OwnerID` (SceneObjectPart.cs
        // 486), and no transfer writes CreatorID, so a part whose creator is
        // pinned elsewhere is the only way llGetCreator answers something other
        // than llGetOwner.
        part.CreatorID = creator;
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        return part;
    }

    /// <summary>The two-prim linkset every link section uses: the root and the
    /// child, linked, at 1 and 2, the child at an offset from the root.</summary>
    private static (SceneObjectPart Root, SceneObjectPart Child) AddIdentityLinkset(
        SchedulerHarness h, string rootDesc, string childDesc)
    {
        var root = AddIdentityPrim(h, RootName, IdentityRootId, rootDesc, IdentityRootAt, Owner);
        var child = AddIdentityPrim(h, ChildName, IdentityChildId, childDesc, IdentityRootAt + ChildOffset, Owner);
        root.ParentGroup.LinkToGroup(child.ParentGroup);
        Require(
            child.ParentGroup == root.ParentGroup && root.ParentGroup.PrimCount == 2,
            "the linkset is not two prims in one group: " + root.ParentGroup.PrimCount);
        Require(
            root.LinkNum == 1 && child.LinkNum == 2,
            "the link numbers are not 1 and 2: root " + root.LinkNum + ", child " + child.LinkNum);
        Require(
            h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        return (root, child);
    }

    /// <summary>Seat an avatar on <paramref name="part"/> through the scene's
    /// own sit request, the way the pin's own seated-avatar test does
    /// (SeatedAvatarLinkTests.cs 54-59), from a pinned agent id and name.</summary>
    private static ScenePresence SeatIdentityAvatar(SchedulerHarness h, SceneObjectPart part)
    {
        var data = SceneHelpers.GenerateAgentData(SitterId);
        data.firstname = SitterFirst;
        data.lastname = SitterLast;
        var sitter = SceneHelpers.AddScenePresence(h.Scene, data);
        sitter.AbsolutePosition = part.AbsolutePosition + new Vector3(1f, 1f, 0f);
        sitter.HandleAgentRequestSit(sitter.ControllingClient, sitter.UUID, part.UUID, Vector3.Zero);
        Require(sitter.ParentID != 0, sitter.Name + " did not sit on " + part.UUID);
        Require(
            sitter.UUID == SitterId,
            "the seated presence is " + sitter.UUID + ", not the pinned " + SitterId);
        return sitter;
    }

    /// <summary>One section's header, its prim line, its said lines and its
    /// queue. <paramref name="run"/> does the section's own run.</summary>
    private static void IdentityWriteSection(
        StringBuilder sb, SchedulerHarness h, string section, string script, SceneObjectPart part,
        Func<(List<(int Channel, string Message)> Said, int Queue)> run)
    {
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "prim " + part.UUID + " at " + V(part.ParentGroup.AbsolutePosition));
        var result = run();
        foreach (var (channel, message) in result.Said)
        {
            if (channel != 0)
                throw new InvalidOperationException(
                    "the identity-getters script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + result.Queue);
    }

    /// <summary>One section's run: rez <paramref name="script"/> into
    /// <paramref name="part"/>, pump until it said every case and waits, and
    /// return the lines and the queue.</summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunIdentityScript(
        SchedulerHarness h, SceneObjectPart part, string script, int count)
    {
        Require(
            h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part at local id " + part.LocalId);
        UUID item = h.RezScriptInto(part, script);
        var entry = part.Inventory.GetInventoryItem(item);
        Require(entry != null, "the rezzed item is not in the part's inventory");
        // The harness names every script it rezzes `script<counter>` over the
        // harness's own sequence (SchedulerHarness.cs 311-319), and each section
        // rezzes exactly one, so llGetScriptName answers `script1` here. Asserted
        // rather than recorded, so a harness change fails the run with this
        // message instead of moving a byte of the recording.
        Require(
            entry.Name == "script1",
            "the rezzed item is named '" + entry.Name + "', not script1");
        Require(
            entry.Type == 10,
            "the rezzed item's type is " + entry.Type + ", not the LSLText 10 llGetScriptName reads");
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= count && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the identity-getters script did not say every case: " + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException(
                "the identity-getters script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != count)
            throw new InvalidOperationException(
                $"the identity-getters run said {h.SaidOn.Count} lines, not {count}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }
}