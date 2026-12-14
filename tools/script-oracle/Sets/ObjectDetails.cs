// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// objectdetails.txt: Q496's recording (the G12.2 object-details row) of
// llGetBoundingBox, llGetGeometricCenter, llGetObjectPermMask,
// llSetObjectPermMask and llGetObjectDetails at the pin. Seven sections, one
// harness each:
//
// - object: a solo prim with a scale that is not the default and five masks
//   set to five different values. Every matchable llGetObjectDetails code on
//   its own line, then the order, the Convert.ToInt32 skip rule, the three
//   keys that answer the empty list, the bounding box and the geometric
//   centre, the five mask readings, the two indices the default arm answers 0
//   for, and the set the gate refuses.
// - linkset: a root and a child, the script in the child, the child scaled,
//   offset and turned unlike the root, and the root turned by a turn of its
//   own that the child's does not commute with. The group's box and centre are
//   the child's own answers too, both being group-level, and the recording
//   carries the root's and the child's owner mask, so a read of the wrong part
//   fails the compare — the pin's llGetObjectPermMask reads m_host's own five
//   fields (LSLSystemAPI.cs 11618-11631), not the root's. The child's
//   OBJECT_POS and OBJECT_ROT are the two the root's turn moves, and the
//   section carries one flag pair on top of them: Phantom on the root and
//   TemporaryOnRez on the child, so llGetObjectDetails asked about the child
//   answers 1 and 0 off the root's bits and a reader of the addressed part's
//   own bits answers 0 and 1.
// - avatar: a standing presence. Its details and its bounding box, the box
//   being the pin's fixed one built from the appearance height
//   (LSLSystemAPI.cs 11563-11570). A seated avatar's box is what it sits on
//   (11556-11559) and Ferroan has no seated presence; docs/found/Q496.md
//   records that.
// - gate_off, gate_on_administrator, gate_on_not_administrator and
//   phlox_overrides_yengine: the four llSetObjectPermMask gate cases the
//   pin's own suite covers (DroppedChecksTests.cs 446-491), read before and
//   after. A mask set the owner may not set is the gate's whole subject.
//
// The four script-accounting codes the row's split moved to Q772 are named on
// the recording's own `excluded` line and are not asked for: 9
// (OBJECT_RUNNING_SCRIPT_COUNT), 11 (OBJECT_SCRIPT_MEMORY), 12
// (OBJECT_SCRIPT_TIME) and 10001 (IW_OBJECT_SCRIPT_MEMORY_USED) all read
// per-item engine accounting (ScriptTotal, LSLSystemAPI.cs 11389-11416) that
// Ferroan does not have. Code 10 (OBJECT_TOTAL_SCRIPT_COUNT) is asked for: the
// split's exclusion list does not name it, and the pin reads grp.ScriptCount()
// (SceneObjectGroup.cs 6629-6637), the sum over the group's parts of their LSL
// task-inventory items, which Ferroan stores.
//
// Every answer is the script's own text: the pin's exact F float spelling for
// the floats and vectors, R for the quaternions, and EL's five reads for a
// list element, which together pin its LSL type and value. One llSay line per
// case on channel 0. The four .lsl inputs are the sections' scripts and
// objectdetails-cases.txt the section, name and expression of every case; the
// recording's own `script` lines tie each section to its file, and
// objectdetails.sha256 covers the recording.
//
// The Rust compare in crates/ferroan-scene/src/frame/tests replays each
// section on the Ferroan frame through the region-start path — the entry the
// production region start runs — and reads the parts and masks back through
// the frame.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ObjectDetailsSet : RecordingSet
    {
        public override string Name => "objectdetails";

        public override string Record(string revision, bool yengine) =>
            RunObjectDetails(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("objectdetails.lsl", ObjectDetailsScript),
                ("objectdetails-linkset.lsl", LinksetScript),
                ("objectdetails-avatar.lsl", AvatarScript),
                ("objectdetails-gate.lsl", GateScript),
                ("objectdetails-cases.txt", SectionedCasesText()),
            };
    }

    // ── The keys (Q496) ──────────────────────────────────────────────────────

    // A key literal as every script in this tool writes one: a `(key)` cast
    // over the UUID's text. `llGetObjectDetails` and `llGetBoundingBox` both
    // declare their first parameter a key (funcs.txt 276 and 331), and a bare
    // string literal there does not compile. Phlox's keys are strings at the
    // argument boundary — `llGetListEntryType` 16126-16129 — so the cast
    // carries the text through to the body, which is what makes the two keys
    // below refusals the body's own.
    private static string Key(UUID id) => "(key)\"" + id + "\"";

    // A well-formed key with no part and no presence behind it. Both the
    // details and the box cases ask for it, so the empty-list and zero-box
    // answers are recorded on both.
    private const string MissingKey = "(key)\"00000000-0000-0000-0000-000000009999\"";

    // The two keys llGetObjectDetails and llGetBoundingBox refuse outright:
    // one that does not parse as a UUID at all, and the zero key
    // (LSLSystemAPI.cs 11422 and 11549, both `!UUID.TryParse || key ==
    // UUID.Zero`).
    private const string UnparseableKey = "(key)\"not-a-key\"";
    private const string ZeroKey = "(key)\"00000000-0000-0000-0000-000000000000\"";

    // The avatar the avatar section seats, and the two keys the object and
    // avatar sections ask about: the script's own part, and the presence.
    private static readonly UUID AvatarId = new("00000000-0000-0000-0000-000000005555");

    // The same keys as the case list writes them, and as constants rather
    // than `Key(Source)`: a static field's initialiser runs in an order the
    // compiler does not promise across the two files of this partial class,
    // and a key read before `Source` is initialised is the zero key. The run
    // below checks each against the id it seats.
    private const string ObjectKey = "(key)\"00000000-0000-0000-0000-000000001111\"";
    private const string AvatarKey = "(key)\"00000000-0000-0000-0000-000000005555\"";

    // The linkset child's, which its own cases address by text and not by
    // `llGetKey()`. The engine declares `llGetKey` (its builtins table, line
    // 138) and carries no body for it, so a region-start script that calls it
    // faults with the engine's generic "runtime error" and says nothing; the
    // literal is the same value the pin's `llGetKey` answers — the part the
    // script is rezzed into — and the recording's own `prim` line names it.
    // docs/found/Q496.md records the gap.
    private const string ChildKey = "(key)\"00000000-0000-0000-0000-000000007777\"";

    // ── The cases ────────────────────────────────────────────────────────────

    // Every matchable code, in the pin's body order (LSLSystemAPI.cs
    // 11440-11487), each on its own line, so a wrong value, a dropped element
    // and a reordering all fail separately. The four Q772 codes are not here;
    // the recording's `excluded` line names them.
    private static readonly (string Name, string Expr)[] ObjectDetailsCases =
    {
        ("details_name", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_NAME]))"),
        ("details_desc", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_DESC]))"),
        ("details_pos", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_POS]))"),
        ("details_rot", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_ROT]))"),
        ("details_velocity", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_VELOCITY]))"),
        ("details_owner", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_OWNER]))"),
        ("details_group", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_GROUP]))"),
        ("details_creator", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_CREATOR]))"),
        (
            "details_total_script_count",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_TOTAL_SCRIPT_COUNT]))"),
        (
            "details_prim_equivalence",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_PRIM_EQUIVALENCE]))"),
        ("details_server_cost", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_SERVER_COST]))"),
        (
            "details_streaming_cost",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_STREAMING_COST]))"),
        (
            "details_physics_cost",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_PHYSICS_COST]))"),
        (
            "details_character_time",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_CHARACTER_TIME]))"),
        ("details_root", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_ROOT]))"),
        (
            "details_attached_point",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_ATTACHED_POINT]))"),
        (
            "details_pathfinding_type",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_PATHFINDING_TYPE]))"),
        ("details_physics", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_PHYSICS]))"),
        ("details_phantom", "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_PHANTOM]))"),
        (
            "details_temp_on_rez",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_TEMP_ON_REZ]))"),
        (
            "details_render_weight",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_RENDER_WEIGHT]))"),
        (
            "details_hover_height",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_HOVER_HEIGHT]))"),
        (
            "details_body_shape_type",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_BODY_SHAPE_TYPE]))"),
        (
            "details_last_owner_id",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_LAST_OWNER_ID]))"),
        (
            "details_click_action",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_CLICK_ACTION]))"),
        ("details_unknown_code", "LD(llGetObjectDetails(" + ObjectKey + ", [9999]))"),
        // The order: three codes out of body order, answered in the order asked.
        (
            "details_order",
            "LD(llGetObjectDetails(" + ObjectKey + ", [OBJECT_CREATOR, OBJECT_NAME, OBJECT_DESC]))"),
        // Convert.ToInt32 (LSLSystemAPI.cs 11440): a float rounds to even, a
        // text parses, a vector and an out-of-range float both throw and are
        // skipped without an answer, so seven parameters answer five. 1.0 and
        // OBJECT_NAME are both code 1, "2" is OBJECT_DESC and 4.5 rounds to 4,
        // OBJECT_ROT. The two fractions each rule out one wrong rule: half-up
        // would answer 5 for 4.5, and a truncating cast would answer 1 for
        // 1.5 — .NET's Convert.ToInt32 answers 2 — so the recording pins the
        // rounding from both sides and not only from the tie.
        (
            "details_coercion",
            "LD(llGetObjectDetails("
                + ObjectKey
                + ", [1.0, \"2\", <1,2,3>, 4.5, 1.5, 100000000000.0, OBJECT_NAME]))"),
        // The keys that answer the empty list.
        ("details_missing_key", "LD(llGetObjectDetails(" + MissingKey + ", [OBJECT_NAME]))"),
        (
            "details_unparseable_key",
            "LD(llGetObjectDetails(" + UnparseableKey + ", [OBJECT_NAME]))"),
        ("details_zero_key", "LD(llGetObjectDetails(" + ZeroKey + ", [OBJECT_NAME]))"),
        // The box and the centre.
        ("bbox_self", "LD(llGetBoundingBox(" + ObjectKey + "))"),
        ("bbox_missing_key", "LD(llGetBoundingBox(" + MissingKey + "))"),
        ("bbox_unparseable_key", "LD(llGetBoundingBox(" + UnparseableKey + "))"),
        ("bbox_zero_key", "LD(llGetBoundingBox(" + ZeroKey + "))"),
        ("gcenter", "V(llGetGeometricCenter())"),
        // The five mask readings and the two indices the default arm answers 0
        // for.
        ("mask_base", "(string)llGetObjectPermMask(MASK_BASE)"),
        ("mask_owner", "(string)llGetObjectPermMask(MASK_OWNER)"),
        ("mask_group", "(string)llGetObjectPermMask(MASK_GROUP)"),
        ("mask_everyone", "(string)llGetObjectPermMask(MASK_EVERYONE)"),
        ("mask_next", "(string)llGetObjectPermMask(MASK_NEXT)"),
        ("mask_out_of_range_high", "(string)llGetObjectPermMask(5)"),
        ("mask_out_of_range_low", "(string)llGetObjectPermMask(-1)"),
        // The set the gate refuses: the gate is off in this section, so not
        // even an administrator may write (D222). The read-back is the
        // function's own, so a write that landed would answer differently.
        ("set_refused_gate_off", "SET(MASK_NEXT, PERM_COPY)"),
    };

    // The linkset section's cases. The script sits in the child, so the child's
    // key addresses it and the group's box and centre are the child's own
    // answers; the masks are the child's. The key is the constant and not
    // `llGetKey()`, which the engine declares and does not implement. The last
    // two detail cases are the flag pair: both read the group's *root* bits
    // while the script asks about the child, which carries one of the two and
    // the root the other, so neither answer is 0 and the pair cannot be
    // swapped, dropped or read off the addressed part.
    private static readonly (string Name, string Expr)[] LinksetCases =
    {
        ("bbox_group", "LD(llGetBoundingBox(" + ChildKey + "))"),
        ("gcenter", "V(llGetGeometricCenter())"),
        ("details_name", "LD(llGetObjectDetails(" + ChildKey + ", [OBJECT_NAME]))"),
        ("details_pos", "LD(llGetObjectDetails(" + ChildKey + ", [OBJECT_POS]))"),
        ("details_rot", "LD(llGetObjectDetails(" + ChildKey + ", [OBJECT_ROT]))"),
        (
            "details_prim_equivalence",
            "LD(llGetObjectDetails(" + ChildKey + ", [OBJECT_PRIM_EQUIVALENCE]))"),
        ("details_root", "LD(llGetObjectDetails(" + ChildKey + ", [OBJECT_ROOT]))"),
        ("details_phantom", "LD(llGetObjectDetails(" + ChildKey + ", [OBJECT_PHANTOM]))"),
        (
            "details_temp_on_rez",
            "LD(llGetObjectDetails(" + ChildKey + ", [OBJECT_TEMP_ON_REZ]))"),
        ("mask_base", "(string)llGetObjectPermMask(MASK_BASE)"),
        ("mask_owner", "(string)llGetObjectPermMask(MASK_OWNER)"),
        ("mask_next", "(string)llGetObjectPermMask(MASK_NEXT)"),
    };

    // The avatar section's cases, on the presence seated above. Every
    // matchable code the pin's `AvatarDetails` answers, and the default arm's
    // own: the first recording asked seventeen, and the eight the review
    // round added are arms no case pinned — the zero key for creator and last
    // owner where the object path answers the part's and the root's, the
    // costs and the two flag bits at 0 where the object path answers the
    // part's physics cost and the group's bits, and the total the
    // attachments' (none seated, so zero). The refused keys stay in the
    // object section alone: the guard at 11422 runs before the path split, so
    // its three cases there pin it for every caller.
    private static readonly (string Name, string Expr)[] AvatarCases =
    {
        ("bbox_avatar", "LD(llGetBoundingBox(" + AvatarKey + "))"),
        ("details_name", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_NAME]))"),
        ("details_desc", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_DESC]))"),
        ("details_pos", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_POS]))"),
        ("details_rot", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_ROT]))"),
        ("details_velocity", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_VELOCITY]))"),
        ("details_owner", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_OWNER]))"),
        ("details_group", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_GROUP]))"),
        ("details_creator", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_CREATOR]))"),
        (
            "details_total_script_count",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_TOTAL_SCRIPT_COUNT]))"),
        (
            "details_prim_equivalence",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_PRIM_EQUIVALENCE]))"),
        ("details_server_cost", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_SERVER_COST]))"),
        (
            "details_streaming_cost",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_STREAMING_COST]))"),
        (
            "details_physics_cost",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_PHYSICS_COST]))"),
        (
            "details_character_time",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_CHARACTER_TIME]))"),
        ("details_root", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_ROOT]))"),
        (
            "details_attached_point",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_ATTACHED_POINT]))"),
        (
            "details_pathfinding_type",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_PATHFINDING_TYPE]))"),
        ("details_physics", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_PHYSICS]))"),
        ("details_phantom", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_PHANTOM]))"),
        (
            "details_temp_on_rez",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_TEMP_ON_REZ]))"),
        (
            "details_render_weight",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_RENDER_WEIGHT]))"),
        (
            "details_hover_height",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_HOVER_HEIGHT]))"),
        (
            "details_body_shape_type",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_BODY_SHAPE_TYPE]))"),
        (
            "details_last_owner_id",
            "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_LAST_OWNER_ID]))"),
        ("details_click_action", "LD(llGetObjectDetails(" + AvatarKey + ", [OBJECT_CLICK_ACTION]))"),
        ("details_unknown_code", "LD(llGetObjectDetails(" + AvatarKey + ", [9999]))"),
        ("gcenter", "V(llGetGeometricCenter())"),
    };

    // The gate sections' cases: read, set and read back, then read again. The
    // section's harness decides which of the pin's four answers these are.
    private static readonly (string Name, string Expr)[] GateCases =
    {
        ("mask_next_before", "(string)llGetObjectPermMask(MASK_NEXT)"),
        ("set_then_read", "SET(MASK_NEXT, PERM_COPY)"),
    };

    // ── The scripts ──────────────────────────────────────────────────────────

    // The rotation renderer beside ExactText's F and V: a quaternion's four
    // components in the pin's exact float spelling.
    private const string RotationText =
        "string R(rotation r)\n{\n"
        + "    return \"<\" + F(r.x) + \",\" + F(r.y) + \",\" + F(r.z) + \",\" + F(r.s) + \">\";\n}\n\n";

    // One element of an answer list, and the list around it. The five reads
    // are each total on every element type the five functions answer — an
    // integer, a float, a string, a vector and a quaternion all convert or
    // fall to a default without raising (LSLList.cs 345-455) — so no element
    // can make the renderer fail, and together they pin its type and its
    // value: the LSL string form carries the shape (`<1.000000, 2.000000,
    // 3.000000>` for a vector, a bare UUID for a key the pin answers as
    // text), F the exact float, and the integer read the truncation. An
    // integer and a float of the same value read the same through all five and
    // no LSL operation tells them apart, so the recording cannot; the
    // implementation still answers the type the pin answers
    // (docs/found/Q496.md). The pin's UUID answers are C# strings — every one
    // is a `.ToString()` — so they read as text and not as keys.
    private const string ElementText =
        "string EL(list d, integer i)\n{\n"
        + "    return \"i\" + (string)llList2Integer(d, i)\n"
        + "         + \" f\" + F(llList2Float(d, i))\n"
        + "         + \" s[\" + llList2String(d, i) + \"]\"\n"
        + "         + \" v\" + V(llList2Vector(d, i))\n"
        + "         + \" r\" + R(llList2Rot(d, i));\n}\n\n"
        + "string LD(list d)\n{\n"
        + "    string built = \"n\" + (string)llGetListLength(d);\n"
        + "    integer i = 0;\n"
        + "    for (i = 0; i < llGetListLength(d); i = i + 1)\n"
        + "    {\n"
        + "        built = built + \" | \" + EL(d, i);\n"
        + "    }\n"
        + "    return built;\n}\n\n";

    // The set-then-read helper, as the scale row's `SC` is: LSL has no
    // statement inside an expression, so a case that writes a mask and reads
    // it back is one function call and not two statements joined by a semicolon.
    private const string MaskText =
        "string SET(integer mask, integer value)\n{\n"
        + "    llSetObjectPermMask(mask, value);\n"
        + "    return (string)llGetObjectPermMask(mask);\n}\n\n";

    private static string Script((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append(RotationText);
        sb.Append(ElementText);
        sb.Append(MaskText);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"")
                .Append(name)
                .Append(" \" + ")
                .Append(expr)
                .Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    private static string ObjectDetailsScript => Script(ObjectDetailsCases);

    private static string LinksetScript => Script(LinksetCases);

    private static string GateScript => Script(GateCases);

    private static string AvatarScript => Script(AvatarCases);

    /// <summary>
    /// Every case of every section, as a section, a name and an expression tab
    /// separated. The sections share one case file because a reader that groups
    /// by section needs all four in one place.
    /// </summary>
    private static string SectionedCasesText()
    {
        var sb = new StringBuilder();
        void All(string section, (string Name, string Expr)[] cases)
        {
            foreach (var (name, expr) in cases)
                sb.Append(section).Append('\t').Append(name).Append('\t').Append(expr).Append('\n');
        }
        All("object", ObjectDetailsCases);
        All("linkset", LinksetCases);
        All("avatar", AvatarCases);
        All("gate", GateCases);
        return sb.ToString();
    }

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The seven sections, one harness each: every matchable detail code on a
    /// solo prim, the same on a linkset child, an avatar's, and the four
    /// god-function gate configurations. Every section is the same five
    /// functions on a different scene state, so the sections' answers tell the
    /// states apart by name.
    /// </summary>
    private static string RunObjectDetails(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "excluded 9 11 12 10001");
        Line(
            sb,
            "excluded-reason per-item script accounting (ScriptTotal, LSLSystemAPI.cs 11389-11416)"
                + " belongs to Q772");
        // The two key constants against the two ids the run seats: a drift
        // between them would record a key no section places.
        Require(ObjectKey == Key(Source), "the object key constant is not the source part's key");
        Require(
            AvatarKey == Key(AvatarId),
            "the avatar key constant is not the seated presence's key");
        Require(ChildKey == Key(ChildId), "the child key constant is not the linkset child's");

        // ── object: a solo prim, every code, the three keys, the box and the
        //    centre, the masks and the refused set ──
        using (var h = DetailsHarness(yengine))
        {
            var part = AddDetailsPrim(h, PrimName, Source, DetailsScale);
            WriteSection(
                sb, h, "object", ObjectDetailsScript, part,
                () => RunDetailsScript(h, part, ObjectDetailsScript, ObjectDetailsCases.Length));
        }

        // ── linkset: a root and a child, the script in the child, the child
        //    scaled, offset and turned unlike the root ──
        using (var h = DetailsHarness(yengine))
        {
            var root = AddDetailsPrim(h, "DetailsRoot", RootId, DetailsScale);
            var child = AddDetailsPrim(h, "DetailsChild", ChildId, DetailsChildScale);
            root.ParentGroup.LinkToGroup(child.ParentGroup);
            // OnRezScript resolves the script's host through this very lookup
            // (PhloxEngine.cs), so a child the scene no longer resolves would
            // rez into a null host and answer the null host's zero — the run
            // fails here instead of recording it.
            Require(
                h.Scene.GetSceneObjectPart(child.LocalId) != null,
                "the scene does not resolve the child part after linking");
            Require(root.ParentGroup.PrimCount == 2, "the linkset did not take the child");
            child.OffsetPosition = DetailsChildOffset;
            // `DetailsTurn`, a turn that permutes the axes, so the child's
            // half-extents swap in the group's box and a box that ignored
            // RotationOffset is wrong. Not a quarter turn about Z: that
            // quaternion's sine and cosine are irrational, and the two sides
            // would compute them through different libm's and land an ulp
            // apart. (0.5, 0.5, 0.5, 0.5) — the 120-degree turn about (1, 1,
            // 1) — has every product exact in binary, so the matrix both sides
            // build from it is the same permutation, and the setter's Normalize
            // leaves it alone.
            child.RotationOffset = DetailsTurn;
            // `RootTurn`, a different turn and one `DetailsTurn` does not
            // commute with. The group's box must answer what it answered before
            // this line existed, and the box `GetAxisAlignedBoundingBoxRaw`
            // answers must not: telling those two apart is what the root's turn
            // is for. It is also what the child's `OBJECT_ROT` records, the
            // product of the two, so a root turn equal to the child's would
            // record a value the other composition order answers too.
            root.RotationOffset = RootTurn;
            // Two flags on two different parts, because OBJECT_PHANTOM and
            // OBJECT_TEMP_ON_REZ read the *root's* bits and not the addressed
            // part's: `SceneObjectGroup.IsPhantom` (498-501) and `IsTemporary`
            // (523-526) are each `RootPart.Flags & …`. The root carries Phantom
            // and the child carries TemporaryOnRez, so the child's two answers
            // are 1 and 0, and a reader that took the addressed part's own bits
            // — or one of the two constants for the other — answers 0 and 1.
            // The object section's two lines are both 0, that prim carrying
            // neither bit, and so would match a handler that answered 0 for
            // both. AddFlag is the pin's own path (`SceneObjectPart.cs`
            // 2158-2169), as the scale row's physical section uses it; for
            // TemporaryOnRez it also calls ResetExpire (2153-2156), which sets
            // a sixty-second expiry, and this section's run is inside it.
            root.AddFlag(PrimFlags.Phantom);
            child.AddFlag(PrimFlags.TemporaryOnRez);
            // Two different owner masks, so a read of the wrong part answers
            // different text and a write that landed on the wrong one shows.
            root.OwnerMask = OwnerMaskRoot;
            child.OwnerMask = OwnerMaskChild;
            WriteSection(
                sb, h, "linkset", LinksetScript, child,
                () => RunDetailsScript(h, child, LinksetScript, LinksetCases.Length));
            Line(sb, "root-mask " + root.OwnerMask.ToString("X8"));
            Line(sb, "child-mask " + child.OwnerMask.ToString("X8"));
        }

        // ── avatar: a standing presence, its details and its fixed box ──
        using (var h = DetailsHarness(yengine))
        {
            var part = AddDetailsPrim(h, "AvatarHost", Source, Vector3.One);
            var presence = SceneHelpers.AddScenePresence(h.Scene, AvatarId);
            presence.AbsolutePosition = AvatarAt;
            presence.Rotation = Quaternion.Identity;
            // The two appearance values the avatar's answers read, set to the
            // ones the Rust replay's look carries, as the scales are: a height
            // that is not the pin's 1.8 fallback (LSLSystemAPI.cs 11564) and a
            // visual parameter at SHAPE_MALE that is not zero, so the box and
            // OBJECT_BODY_SHAPE_TYPE (11530-11536) both answer something a
            // default appearance would not.
            Require(presence.Appearance != null, "the presence has no appearance");
            presence.Appearance.AvatarHeight = AvatarHeight;
            presence.Appearance.VisualParams = AvatarVisualParams;
            WriteSection(
                sb, h, "avatar", AvatarScript, part,
                () => RunDetailsScript(h, part, AvatarScript, AvatarCases.Length));
            Line(sb, "avatar " + AvatarId);
            Line(sb, "avatar-height " + F(presence.Appearance.AvatarHeight));
            Line(sb, "avatar-shape-male " + presence.Appearance.VisualParams[AvatarShapeMaleSlot]);
            // The index itself, not only the value: the replay builds its look
            // at its own copy of the slot and the frame handler reads at its
            // own, so a value alone cannot tell a right index from a wrong
            // one — both sides would still match while production read the
            // wrong byte of a real appearance. The replay asserts both of its
            // constants against this line, so a pin move that takes SHAPE_MALE
            // off the index they carry fails the compare instead.
            Line(sb, "avatar-shape-male-slot " + AvatarShapeMaleSlot);
        }

        // ── the four gate configurations ──
        foreach (var (name, configure, admin) in GateConfigurations())
        {
            using var h = DetailsHarness(yengine, configure, admin);
            var part = AddDetailsPrim(h, PrimName, Source, Vector3.One);
            part.NextOwnerMask = uint.MaxValue;
            WriteSection(
                sb, h, name, GateScript, part,
                () => RunDetailsScript(h, part, GateScript, GateCases.Length));
            // Measured, not the configuration's own label: the pin asks
            // `Permissions.IsAdministrator(m_host.OwnerID)`
            // (LSLSystemAPI.cs 11639), so the recorded answer is the one the
            // gate actually saw, and the owner it saw it for.
            Line(sb, "owner " + part.OwnerID);
            Line(sb, "administrator " + (h.Scene.Permissions.IsAdministrator(part.OwnerID) ? "yes" : "no"));
            Line(sb, "next-owner-mask " + part.NextOwnerMask.ToString("X8"));
        }

        return sb.ToString();
    }

    /// <summary>
    /// The four gate configurations, named as the pin's own tests name them
    /// (DroppedChecksTests.cs 460-491). The harness stands InWorldz.Phlox up
    /// itself (SchedulerHarness.cs 74), so the fourth can override it.
    /// </summary>
    private static IEnumerable<(string Name, Action<IConfigSource> Configure, bool Admin)>
        GateConfigurations()
    {
        yield return ("gate_off", _ => { }, true);
        yield return (
            "gate_on_administrator",
            c => c.AddConfig("YEngine").Set("AllowGodFunctions", "true"),
            true);
        yield return (
            "gate_on_not_administrator",
            c => c.AddConfig("YEngine").Set("AllowGodFunctions", "true"),
            false);
        yield return (
            "phlox_overrides_yengine",
            c =>
            {
                c.AddConfig("YEngine").Set("AllowGodFunctions", "true");
                c.Configs["InWorldz.Phlox"].Set("AllowGodFunctions", "false");
            },
            true);
    }

    // The scales and the child's offset — distinctive on every axis, so a box
    // of the wrong shape or from the wrong part is wrong — the avatar's
    // position, and the two owner masks the linkset sets, so a read of the
    // wrong part answers different text. The linkset's two keys are Link.cs's
    // own `RootId` and `ChildId`: one partial class, one set of names, and the
    // same two UUIDs the Rust replay carries.
    //
    // `RootTurn` turns the root, by a turn that does not commute with the
    // child's. `SceneObjectGroup.GetBoundingBox` never reads the root's
    // rotation — a linkset is measured in the root's frame — while
    // `GetAxisAlignedBoundingBoxRaw`, which `coalesced.rs`'s `linkset_bounds`
    // ports, composes it with the child's and takes world positions. At an
    // unturned root the two answer the same box, so this section would not tell
    // a port of one from a port of the other; turned, `GetBoundingBox`'s answer
    // does not move, the other's does, and the child's `OBJECT_POS` and
    // `OBJECT_ROT` move with it. The root's turn is the 180-degree turn about
    // X, (1, 0, 0, 0), and not the child's own 120-degree turn about (1, 1, 1):
    // two parts carrying one quaternion compose to the same product either way
    // round, so `OBJECT_ROT` would record a value that pins no order, and this
    // turn's every product is exact in binary as well.
    private static readonly Vector3 DetailsScale = new(2.0f, 0.5f, 1.25f);
    private static readonly Vector3 DetailsChildScale = new(0.5f, 2.0f, 1.0f);
    private static readonly Vector3 DetailsChildOffset = new(1.5f, -0.75f, 0.25f);
    private static readonly Vector3 AvatarAt = new(30f, 30f, 25f);
    private const uint OwnerMaskRoot = 0x0000_EFEF;
    private const uint OwnerMaskChild = 0x0000_0AFE;
    // Two constants, not one: the child's own 120-degree turn about (1, 1, 1)
    // and the root's 180-degree turn about X. Pointing both parts at one of
    // them gives a linkset whose child is turned by the root's quaternion, and
    // the recorded box then measures a part nobody intended — `GetBoundingBox`
    // reads the child's own `RotationOffset`, and a 180-degree turn's axes are
    // ±1 on the diagonal, so the child's half-extents come back unpermuted and
    // the box is wrong in a way that looks like a plausible answer.
    private static readonly Quaternion DetailsTurn = new(0.5f, 0.5f, 0.5f, 0.5f);
    private static readonly Quaternion RootTurn = new(1f, 0f, 0f, 0f);

    // The avatar's appearance: a height that is not the pin's 1.8 fallback and
    // a non-zero SHAPE_MALE slot, the two values the avatar's box and
    // OBJECT_BODY_SHAPE_TYPE read. The Rust replay's look carries the same two
    // (object_details_replay.rs), and the recording carries what the presence
    // ended up with, so a setter that did not land fails the compare. The
    // recording carries the slot's index too (`avatar-shape-male-slot`), so
    // the replay's two constants are tied to the pin's enum and not only to
    // each other.
    private const float AvatarHeight = 1.93f;
    private const int AvatarShapeMaleSlot = (int)AvatarAppearance.VPElement.SHAPE_MALE;
    private static readonly byte[] AvatarVisualParams = AvatarVisualParamsShape();

    private static byte[] AvatarVisualParamsShape()
    {
        var slots = new byte[40];
        slots[AvatarShapeMaleSlot] = 2;
        return slots;
    }

    /// <summary>
    /// A harness for a section: the chat throttle's config the said runs use
    /// and the ChatModule that records every llSay, plus — for the gate
    /// sections — the god-function key and the administrator rule.
    /// </summary>
    private static SchedulerHarness DetailsHarness(
        bool yengine, Action<IConfigSource> configure = null, bool admin = false)
    {
        var h = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                configure?.Invoke(cfg);
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        // The test scene's permissions seam, as the pin's own gate tests set
        // it (DroppedChecksTests.cs 452): a handler that answers for the owner
        // every part in the run carries. Hooked after SetupSceneModules, which
        // resolves the scene's module interfaces last, and hooked in every
        // section rather than only the administrator ones: `IsAdministrator`
        // returns true when no handler is attached
        // (Scene.Permissions.cs 911-923), so leaving the seam alone would make
        // `gate_on_not_administrator` an administrator and record a write
        // where the row needs a refusal.
        h.Scene.Permissions.OnIsAdministrator += id => admin && id == Owner;
        return h;
    }

    /// <summary>
    /// A prim in the scene with a fixed name, key and scale, at the position
    /// the sections place it at. The five masks are set to five different
    /// values after the group is in the scene, so nothing on the way in
    /// normalises them.
    /// </summary>
    private static SceneObjectPart AddDetailsPrim(
        SchedulerHarness h, string name, UUID uuid, Vector3 scale)
    {
        var part = new SceneObjectPart(
            Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
            Scale = scale,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        part.BaseMask = 0x0000_00FF;
        part.OwnerMask = 0x0000_01DF;
        part.GroupMask = 0x0000_0AFE;
        part.EveryoneMask = 0x0000_0D07;
        part.NextOwnerMask = 0x0000_EFEF;
        return part;
    }

    /// <summary>One section's header, its prim line, its said lines and its
    /// queue. <paramref name="run"/> does the section's own run.</summary>
    private static void WriteSection(
        StringBuilder sb, SchedulerHarness h, string section, string script, SceneObjectPart part,
        Func<(List<(int Channel, string Message)> Said, int Queue)> run)
    {
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "prim " + part.UUID + " at " + V(part.ParentGroup.AbsolutePosition));
        var result = run();
        WriteDetailsSaid(sb, result.Said);
        Line(sb, "queue " + result.Queue);
    }

    /// <summary>
    /// One section's run: rez <paramref name="script"/> into
    /// <paramref name="part"/>, pump until it said every case and waits, and
    /// return the lines and the queue. The run fails loudly unless the script
    /// settled on every case.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunDetailsScript(
        SchedulerHarness h, SceneObjectPart part, string script, int count)
    {
        // The part must resolve in the scene before the rez: OnRezScript looks
        // the host up by local id and returns without posting a load when it
        // does not (PhloxEngine.cs 807-812), which reads as a script that
        // never ran at all.
        Require(
            h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part at local id " + part.LocalId);
        UUID item = h.RezScriptInto(part, script);
        Require(
            part.Inventory.GetInventoryItem(item) != null,
            "the rezzed item is not in the part's inventory");
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= count && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the object-details script did not say every case: " + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the object-details script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != count)
            throw new InvalidOperationException(
                $"the object-details run said {h.SaidOn.Count} lines, not {count}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's said lines, every one on channel 0, as hex.</summary>
    private static void WriteDetailsSaid(
        StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
                throw new InvalidOperationException(
                    "the object-details script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }
}