// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// prim-params.txt: Q501's prim-params recording (the P4.G12.7a row), the rule
// walk shared by the five functions over the pose, size, name, description and
// text rules. Three sections over one script, one harness each:
//
// - box: a lone prim, the script in it as the group's root and its own host.
//   Every read and every set-form rule on the part itself, the walk's stop
//   behaviours, the clamp and cap rules, the six link selectors on a one-prim
//   group and the fast and non-fast setter forms.
// - linkset-root: a root and a child, the script in the group's root. The
//   link target mid-list, the child's offset cap, and the ordered get list:
//   each rule for every prim before the next rule, and the rules after a
//   PRIM_LINK_TARGET reading from the prims its link selects.
// - linkset-child: the same two prims, the script in the group's child, so the
//   same cases tell the host resolution apart by name.
//
// Each section's host part carries the seeded inventory pair
// `projector_name_found` resolves: a texture named PPNamedTexture and a
// same-named notecard of another asset id seeded ahead of it
// (SeedPPNamedTexturePair). The pin's FindInventoryItem type filter
// (LSLSystemAPI.cs 19519) picks the texture, and the recording witnesses
// the resolution and the pin's own read-back of it — the projector getter
// renders the stored asset id as the name of the row holding it
// (ConditionalTextureNameOrUUID, 9552-9562), so the found case's said line
// carries the name and cannot tell the texture's asset id from the decoy's;
// the Rust replay's resolver tests witness the filter on the returned id,
// which no said line carries. A port that breaks the name comparison answers
// the miss's shout, which the recording refuses. The recording's top level
// carries the four `atype`/`itype` lines the Rust replay writes its own
// stored rows from, read from the OpenMetaverse assembly the harness links,
// as Animation.cs's four are.
//
// The rule codes are the literals of the constants the pin's compiler declares
// (LSL_Constants.cs 432-455 at Pin10 7dbaf74dd6): PRIM_POSITION 6, PRIM_SIZE
// 7, PRIM_ROTATION 8, PRIM_TEXT 26, PRIM_NAME 27, PRIM_DESC 28, PRIM_ROT_LOCAL
// 29, PRIM_POS_LOCAL 33 and PRIM_LINK_TARGET 34; the link selectors are the
// same literals the colour recording uses (LINK_SET -1, LINK_ALL_OTHERS -2,
// LINK_ALL_CHILDREN -3, LINK_THIS -4, LINK_ROOT 1). The script spells them as
// literals because Ferroan's own LSL front end carries no constant table for
// them, and the recording and the replay run the one source.
//
// The said lines are the script's own exact text: the shared ExactText F and V
// renderers and the shared RenderList R and Q renderers (Sort.cs), one llSay
// line per case on channel 0, in case order, and the four ShoutError lines on
// the debug channel (2147483647) in the order the pin spoke them — three the
// walk's own stops and the fourth the projector's `Could not find texture` at
// `LSLSystemAPI.cs:7701`, which `projector_name_missing` runs — each sitting
// beside the case whose call ran it, before that case's own say.
// The R renderer reads every element by llGetListEntryType and renders
// it by the exact form, so a get list's length, element order, element types
// and float bits all ride the say channel.
//
// The rotation writes and reads also ride the direct-read channel: the
// `*-rot before`/`after` lines are four "R"-format components of each part's
// RotationOffset, compared bit for bit by the Rust replay, because LSL exposes
// no exact rotation text and the walk's rotation rules are the ulp-sensitive
// ones (PRIM_ROT_LOCAL stores the raw value the setter normalises; PRIM_ROTATION
// normalises first and offsets a child's by the root's). The scene-side state
// lines after each run — `*-scale`, `*-pos`, `*-name`, `*-desc`, `*-text` and
// `*-textcolor` — read the parts the scene holds: the scale and position in
// "R" format, the three texts as UTF-8 hex (the name's 63-character cap and
// the osUTF8 byte cap, the description's 127-byte cap and the text's 254-byte
// cap all cut at character boundaries or the recording shows where), and the
// text colour through GetTextColor's four components.
//
// The walk's three stops are recorded: a rule whose value is missing — the
// description rule at the end of the list with nothing after its code — ends
// the walk silently (the case reads back the name rule before it applied and
// the description rule that did not), a non-integer rule code and an unknown
// rule number each end the walk with the pin's ShoutError line ("Script
// error: llSetPrimitiveParams error running rule #N: …"), and the
// unknown-after-size case proves the rule counter counts rules and not list
// positions. The getter walk's own tolerances ride the say channel too: an
// unknown or non-integer rule answers the empty list, and a PRIM_LINK_TARGET
// mid-list re-points the rules after it at the prims its link selects.
//
// The recording carries no `queue` line: the size rule raises the pin's
// changed event (the Scale setter's TriggerScriptChangedEvent,
// SceneObjectPart.cs 1273-1290) for a part whose scripts never registered
// `changed`, so the queue this run leaves is the engine's event posting and not
// the row's subject; the Rust parse refuses a queue line rather than compare
// one. The pin's ScriptSleep(200) the two non-fast setter forms close with is
// an anti-abuse pause that changes no recorded value — no event rides it and
// every case's answer is the same through either form — so, as Q497's three
// pose writes are (docs/found/Q497.md), the Ferroan bridge answers the walk
// without it and the fast and non-fast cases above are recorded as the equal
// values they are.
//
// The seated-avatar branches the row cites (SetSitterPrimRule 8532-8564 and
// the getter's sitter cases) have no sitter for any harness here to record:
// the scene holds no seated avatar in any section, and Ferroan resolves no
// sitter link numbers either, so no case addresses one. docs/found/Q501.md
// records the gap and what it would take to close it.
//
// prim-params.lsl is the script and prim-params-cases.txt the name and
// expression of every case, from the tool's one case list. The Rust compare in
// crates/ferroan-scene/src/frame/tests/prim_params_replay.rs replays the three
// sections on the Ferroan frame through the region-start path.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PrimParamsSet : RecordingSet
    {
        public override string Name => "prim-params";

        public override string Record(string revision, bool yengine) => RunPrimParams(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("prim-params.lsl", PrimParamsScript), ("prim-params-cases.txt", CasesText(PrimParamsCases)) };
    }

    // ── The prim-params placements (Q501, the P4.G12.7a row) ─────────────────

    // Every constant carries a `PP` prefix because every set is one partial
    // class: an unprefixed name collides with another set's.

    /// <summary>The box prim's placement and the linkset root's (Position.cs's
    /// `PositionRootAt` shape, at a region-centre position the case moves stay
    /// inside): the root moves from here, capped at 10 m per rule.</summary>
    private static readonly Vector3 PPAt = new(128f, 128f, 30f);

    /// <summary>The linkset root's turn before the run — 180 degrees about Z,
    /// exact in float and the same rotation Position.cs's linkset section uses,
    /// so a child's PRIM_ROTATION product is distinguishable from the value
    /// given and the child's world position leaves the root's +X side.</summary>
    private static readonly Quaternion PPRootRot = new(0f, 0f, 1f, 0f);

    /// <summary>The child's offset before the run, the same (4, 0, 0) the
    /// position recording's linkset section uses.</summary>
    private static readonly Vector3 PPChildOffset = new(4f, 0f, 0f);

    /// <summary>The box prim's name before the run.</summary>
    private const string PPPrimName = "PPPrim";

    /// <summary>A 70-character ASCII name: past the 63-character
    /// CapPrimName cut, so the read-back is the first 63 characters.</summary>
    private static readonly string PPName70 = string.Concat(Enumerable.Repeat("0123456789", 7));

    /// <summary>Forty two-byte characters (80 UTF-8 bytes, 40 UTF-16 units):
    /// under the character cap, over the 63-byte osUTF8 cap the Name setter
    /// writes, so the recording shows which of the two cuts the pin applies and
    /// where a character would straddle the byte bound.</summary>
    private static readonly string PPName80Bytes = newstring('é', 40);

    /// <summary>150 UTF-8 bytes of description — sixty two-byte characters
    /// (120 bytes) then ten three-byte ones (30 bytes): the 127-byte
    /// CapPrimDesc cut lands inside the three-byte run, one character short of
    /// a boundary, so a byte cut and a character cut answer different texts.</summary>
    private static readonly string PPDesc150 = newstring('é', 60) + newstring('名', 10);

    /// <summary>300 UTF-8 bytes of floating text — a hundred ASCII, forty
    /// two-byte and forty three-byte characters: the 254-byte MaxFloatingTextBytes
    /// cut lands inside the three-byte run, so the whole-character cut and a byte
    /// cut answer different texts.</summary>
    private static readonly string PPText300 = newstring('a', 100) + newstring('é', 40) + newstring('名', 40);

    private static string newstring(char c, int n) => new(c, n);

    // ── The Q502 seeded inventory pair (the projector's found-by-name case) ──

    // The fixed ids of the pair `projector_name_found` resolves: a texture and
    // a same-named notecard of another asset id, both seeded onto the host part
    // by SeedPPNamedTexturePair. None of them is used by another set (the rule
    // for ids a recording names), and they extend the set's own 50200000 family
    // past the two asset keys the cases spell inline.
    private static readonly UUID PPNamedTextureAsset = new("50200000-0000-4000-8000-000000000003");
    private static readonly UUID PPNamedDecoyAsset = new("50200000-0000-4000-8000-000000000004");
    private static readonly UUID PPNamedTextureItem = new("50200000-0000-4000-8000-000000000011");
    private static readonly UUID PPNamedDecoyItem = new("50200000-0000-4000-8000-000000000012");

    /// <summary>The name both seeded rows carry: the case asks the projector
    /// for this name, and the pin's FindInventoryItem walk (LSLSystemAPI.cs
    /// 19519) matches on it ordinally.</summary>
    private const string PPNamedTextureName = "PPNamedTexture";

    // ── The prim-params cases (Q501, the P4.G12.7a row) ──────────────────────

    private static readonly (string Name, string Expr)[] PrimParamsCases =
    {
        // The initial state, read before any write: the scale, the position
        // pair (a root's world and local positions are the same read, and the
        // linkset-child section tells the two apart), the rotation pair, the
        // name and description through the getter walk, and the text triple.
        ("scale_initial", "RScale()"),
        ("pos_initial", "RPos() + \" \" + RLocalPos()"),
        ("rot_initial", "RRot() + \" \" + RLocalRot()"),
        ("name_initial", "GetName()"),
        ("desc_initial", "GetDesc()"),
        ("text_initial", "GP([26])"),
        // The getter walk's own answers before any write: one rule, the two
        // pose rules, the two rotation rules, the ordered two-rule list, the
        // whole rule set in one list, and the two tolerances — an unknown rule
        // and a non-integer first element both answer the empty list.
        ("get_size", "GP([7])"),
        ("get_pos_pair", "GP([6, 33])"),
        ("get_rot_pair", "GP([8, 29])"),
        ("get_ordered", "GP([7, 27])"),
        ("get_all", "GP([7, 6, 33, 8, 29, 26, 27, 28])"),
        ("get_unknown_rule", "GP([9999])"),
        ("get_noninteger_rule", "GP([<1.0,0.0,0.0>, 7])"),
        // The get walk with a link target mid-list: the size of every prim the
        // caller selected, then the position of the prims link 2 selects — and
        // nothing at all in the box section, where link 2 is past the count.
        ("get_link_target", "R(llGetLinkPrimitiveParams(-1, [7, 34, 2, 6]))"),
        // The size rule and its clamp, on the host.
        ("set_size", "WSize(<0.25,0.5,0.75>)"),
        ("set_size_clamp", "WSize(<0.001,100.0,0.5>)"),
        // The position rules: the root's move, its 10 m cap (from the position
        // the previous case left, a 20 m target stops at 10 m along the same
        // line), and POS_LOCAL on a root, which is the same write.
        ("set_pos", "WPos(<130.0,128.0,30.0>)"),
        ("set_pos_cap", "WPos(<150.0,128.0,30.0>)"),
        ("set_pos_local", "WPosLocal(<141.0,128.0,30.0>)"),
        // The rotation rules: the unit and the non-unit input (the walk
        // normalises before writing a PRIM_ROTATION), and the local rule's
        // raw value the setter normalises. The before/after bits around the
        // run carry what each stored.
        ("set_rot", "WRot(<0.0,0.0,0.70710678,0.70710678>)"),
        ("set_rot_nonunit", "WRot(<0.0,2.0,0.0,0.0>)"),
        ("set_rot_local", "WRotLocal(<0.0,0.0,0.70710678,0.70710678>)"),
        ("set_rot_local_nonunit", "WRotLocal(<0.0,0.0,2.0,2.0>)"),
        // The name and description rules and their caps: the 70-character cut
        // at 63, the 80-byte multibyte name the osUTF8 setter cap cuts, and the
        // 150-byte description the 127-byte whole-character cut shortens.
        ("set_name", "WName(\"PPName\")"),
        ("set_name_cap", "WName(\"" + PPName70 + "\")"),
        ("set_name_mb", "WName(\"" + PPName80Bytes + "\")"),
        ("set_desc", "WDesc(\"PPDesc\")"),
        ("set_desc_cap", "WDesc(\"" + PPDesc150 + "\")"),
        // The text rule: the write and its read-back triple, the colour and
        // alpha clamps, the 300-byte whole-character cut, the string alpha
        // Convert.ToDouble parses, the alpha it cannot parse (the rule is
        // skipped and the text stands), the colour that is not a vector (the
        // rule is skipped) and the integer text element (its ToString).
        ("set_text", "WText(\"PPText\", <1.0,0.5,0.25>, 0.75)"),
        ("set_text_clamp", "WText(\"clamped\", <2.0,-1.0,0.5>, 1.5)"),
        ("set_text_cap", "WText(\"" + PPText300 + "\", <1.0,1.0,1.0>, 1.0)"),
        ("set_text_alpha_string", "TextAlphaStr()"),
        ("set_text_alpha_bad", "TextAlphaBad()"),
        ("set_text_color_bad", "TextColorBad()"),
        ("set_text_int", "TextInt()"),
        // The walk's stops: the missing argument ends it silently after the
        // name rule applied, and the two shout stops — a non-integer rule
        // code and an unknown rule number — each name their rule number, the
        // last one after a size rule that did apply.
        ("stop_missing_arg", "StopMissing()"),
        ("stop_noninteger_rule", "StopNonInt()"),
        ("stop_unknown_rule", "StopUnknown()"),
        ("stop_unknown_after", "StopUnknownAfter()"),
        ("stop_bad_target", "StopBadTarget()"),
        // The link selectors, each read back on the host as scale, position
        // and name: LINK_SET and LINK_ROOT and LINK_THIS change the host in
        // every section but the last two differ on the linkset, LINK_ALL_CHILDREN
        // and LINK_ALL_OTHERS change the host only where the host is the child
        // or the root respectively, and 99 is past the count everywhere.
        ("link_target_mid", "LinkTargetMid()"),
        ("link_root", "WLink(1, [7, <0.75,0.25,0.125>])"),
        ("link_this", "WLink(-4, [27, \"ThisName\"])"),
        ("link_children", "WLink(-3, [7, <0.1,0.2,0.3>])"),
        ("link_others", "WLink(-2, [7, <0.4,0.4,0.4>])"),
        ("link_past", "WLink(99, [7, <0.9,0.9,0.9>])"),
        // The child's offset cap: a 300 m offset target stops at the child's
        // 256 m cap along the same line, read back as the child's local
        // position — and nothing at all in the box section.
        ("child_cap", "ChildCap()"),
        // The two setter forms, the fast one and the one the pin sleeps 200 ms
        // after: the equal values are the record of the walk being the same.
        ("fast_form", "WLinkFast(-1, [7, <0.375,0.625,0.375>])"),
        ("nonfast_form", "WLink(-1, [7, <0.625,0.375,0.625>])"),
        // ── Q502, the P4.G12.7b row: the seven shape rules ───────────────────
        //
        // Each case writes its rule and reads the same rule back, so the
        // read-back is the write's proof and a wrong implementation reddens its
        // own line. The prim-type cases follow the pin's own switch order, each
        // with the arguments its case takes and the fudge it answers; the slice,
        // material, flexible, point-light, projector and probe cases carry the
        // clamp, the short remainder or the guard the pin answers. The values
        // are chosen off the wire grid wherever the rule stores a float, because
        // an on-grid value cannot tell a property store from a blob store.
        // The projector's texture resolves three ways the cases cover: by key
        // (projector_on), by name off the seeded inventory pair
        // (projector_name_found, whose same-named notecard seeded ahead of it
        // is what makes the pin's type filter load-bearing), or not at all
        // (projector_name_missing). The missing texture is the row's one new
        // shout and moves the run's debug-channel count from three to four;
        // the found case adds no shout and leaves the count at four.
        ("get_type_initial", "GP([9])"),
        ("type_box", "WR([9, 0, 0, <0.5,0.5,0.5>, 0.25, <0.1,0.2,0.0>, <0.3,0.0,0.0>, <0.0,0.1,0.0>], [9])"),
        ("type_cylinder", "WR([9, 1, 16, <0.4,0.4,0.4>, 0.5, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>], [9])"),
        ("type_prism", "WR([9, 2, 48, <0.3,0.3,0.3>, 0.0, <0.0,0.0,0.0>, <1.0,0.0,0.0>, <0.0,0.0,0.0>], [9])"),
        ("type_sphere", "WR([9, 3, 0, <0.5,0.5,0.5>, 0.25, <0.0,0.0,0.0>, <0.0,0.0,0.0>], [9])"),
        ("type_torus", "WR([9, 4, 1, <0.2,0.2,0.2>, 0.0, <0.0,0.0,0.0>, <0.5,0.5,0.5>, <0.0,0.0,0.0>, <0.1,0.9,0.0>, <0.5,0.0,0.0>, 2.0, 0.5, 0.3], [9])"),
        ("type_tube", "WR([9, 5, 1, <0.2,0.2,0.2>, 0.0, <0.0,0.0,0.0>, <0.5,0.5,0.5>, <0.0,0.0,0.0>, <0.1,0.9,0.0>, <0.5,0.0,0.0>, 3.0, 0.25, 0.0], [9])"),
        ("type_ring", "WR([9, 6, 1, <0.2,0.2,0.2>, 0.0, <0.0,0.0,0.0>, <0.5,0.5,0.5>, <0.0,0.0,0.0>, <0.1,0.9,0.0>, <0.5,0.0,0.0>, 4.0, 0.75, 0.9], [9])"),
        ("type_clamp", "WR([9, 0, 99, <2.0,-1.0,0.5>, 5.0, <9.0,-9.0,0.0>, <9.0,-9.0,0.0>, <9.0,9.0,0.0>], [9])"),
        ("type_short_box", "WR([9, 0, 0, <0.5,0.5,0.5>], [9])"),
        ("type_sculpt_key", "WR([9, 7, \"50200000-0000-4000-8000-000000000001\", 1], [9])"),
        ("type_sculpt_type5", "WR([9, 7, \"50200000-0000-4000-8000-000000000001\", 5], [9])"),
        ("type_sculpt_unknown_name", "WR([9, 7, \"PPNoSuchTexture\", 1], [9])"),
        // The slice cases spell their cut with three components, not two: the
        // pin's `case PRIM_SLICE` casts to `Vector3` (8298-8300) and `PrimSetSlice`
        // reads only `.X` and `.Y` (7665-7669), so the third is ignored on the
        // write and the read answers 0 for it (7675-7685). A two-component
        // literal does not reach either: the Phlox front end will not parse one
        // as a function argument, and the run died at compile with five
        // "extraneous input '>'" errors on these five lines.
        ("slice_after_box", "WSliceBox(<0.2,0.8,0.0>)"),
        ("slice_after_cylinder", "WSliceCyl(<0.3,0.9,0.0>)"),
        ("slice_after_sphere", "WSliceSphere(<0.3,0.9,0.0>)"),
        ("slice_after_sculpt", "WSliceSculpt(<0.1,0.5,0.0>)"),
        ("slice_tight", "WSliceBox(<0.5,0.505,0.0>)"),
        ("material_seven", "WMaterial(7)"),
        ("material_text", "WMaterialText(\"3\")"),
        ("material_refused", "WMaterial(8)"),
        ("flexi_on", "WFlexi(1, 2, 1.234, 0.5678, 2.3456, 3.4567, <1.0,2.0,3.0>)"),
        ("flexi_clamp", "WFlexi(1, 9, -50.0, 99.0, -99.0, 99.0, <0.0,0.0,0.0>)"),
        ("flexi_short", "WFlexiShort(1, 2, 0.5)"),
        ("flexi_off", "WFlexi(0, 0, 0.0, 0.0, 0.0, 0.0, <0.0,0.0,0.0>)"),
        ("light_on", "WLight(1, <0.4,0.7,0.9>, 0.75, 5.0, 0.5)"),
        ("light_clamp", "WLight(1, <2.0,-1.0,0.5>, 5.0, 0.001, 99.0)"),
        ("light_short", "WLightShort(1, <1.0,1.0,1.0>)"),
        ("light_off", "WLight(0, <0.0,0.0,0.0>, 0.0, 1.0, 0.1)"),
        ("projector_off", "WProjector(\"\", 1.0, 0.0, 0.5)"),
        ("projector_on", "WProjector(\"50200000-0000-4000-8000-000000000002\", 1.0, 0.0, 0.5)"),
        ("projector_clamp", "WProjector(\"50200000-0000-4000-8000-000000000002\", 99.0, -99.0, 99.0)"),
        ("projector_name_missing", "WProjector(\"PPNoSuchTexture\", 1.0, 0.0, 0.5)"),
        ("projector_name_found", "WProjector(\"" + PPNamedTextureName + "\", 1.0, 0.0, 0.5)"),
        ("probe_on", "WProbe(1, 50.123, 100.456, 3)"),
        ("probe_clamp", "WProbe(1, 999.0, 9999.0, 300)"),
        ("probe_off", "WProbe(0, 0.0, 0.0, 0)"),
        // The final state through the getter walk: the text triple and the
        // whole rule set in one list.
        ("final_text", "GP([26])"),
        ("final_all", "GP([7, 6, 33, 8, 29, 26, 27, 28])"),
    };

    // ── The script helpers ───────────────────────────────────────────────────

    // The read helpers are the host's own reads; the write helpers write and
    // then read back, so the read-back is the write's proof. The name and
    // description read back through the getter walk because Ferroan binds no
    // llGetObjectName or llGetObjectDesc yet (that is Q495's row, P4.G12.1),
    // and the same walk is the row's subject, so the read-back proves the walk
    // and the write together. Every parameter is spelled with the grammar's own
    // type names — `integer`, not `int`.
    private const string PPHelpers =
        "string RScale()\n{\n    return V(llGetScale());\n}\n\n"
        + "string RPos()\n{\n    return V(llGetPos());\n}\n\n"
        + "string RLocalPos()\n{\n    return V(llGetLocalPos());\n}\n\n"
        + "string RRot()\n{\n    return (string)llGetRot();\n}\n\n"
        + "string RLocalRot()\n{\n    return (string)llGetLocalRot();\n}\n\n"
        + "string GetName()\n{\n    return llList2String(llGetPrimitiveParams([27]), 0);\n}\n\n"
        + "string GetDesc()\n{\n    return llList2String(llGetPrimitiveParams([28]), 0);\n}\n\n"
        + "string GP(list r)\n{\n    return R(llGetPrimitiveParams(r));\n}\n\n"
        + "string RLink(integer l, list r)\n{\n    return R(llGetLinkPrimitiveParams(l, r));\n}\n\n"
        + "string WSize(vector s)\n{\n    llSetPrimitiveParams([7, s]);\n    return RScale();\n}\n\n"
        + "string WPos(vector p)\n{\n    llSetPrimitiveParams([6, p]);\n    return RPos() + \" \" + RLocalPos();\n}\n\n"
        + "string WPosLocal(vector p)\n{\n    llSetPrimitiveParams([33, p]);\n    return RLocalPos() + \" \" + RPos();\n}\n\n"
        + "string WRot(rotation r)\n{\n    llSetPrimitiveParams([8, r]);\n    return RRot();\n}\n\n"
        + "string WRotLocal(rotation r)\n{\n    llSetPrimitiveParams([29, r]);\n    return RLocalRot();\n}\n\n"
        + "string WName(string n)\n{\n    llSetPrimitiveParams([27, n]);\n    return GetName();\n}\n\n"
        + "string WDesc(string d)\n{\n    llSetPrimitiveParams([28, d]);\n    return GetDesc();\n}\n\n"
        + "string WText(string t, vector c, float a)\n{\n    llSetPrimitiveParams([26, t, c, a]);\n    return GP([26]);\n}\n\n"
        // The link write's read-back is the host's own scale, position and
        // name, so a selector that wrote the host changes the line and one
        // that did not leaves it — the same proof the colour recording's
        // host reads give, over the rules this row writes.
        + "string WLink(integer l, list r)\n{\n    llSetLinkPrimitiveParams(l, r);\n    return RScale() + \" \" + RPos() + \" \" + GetName();\n}\n\n"
        + "string WLinkFast(integer l, list r)\n{\n    llSetLinkPrimitiveParamsFast(l, r);\n    return RScale() + \" \" + RPos() + \" \" + GetName();\n}\n\n"
        // The text rule's conversion edges: the string alpha Convert.ToDouble
        // parses, the one it cannot (the rule is skipped and the text stands),
        // the colour that is not a vector (the rule is skipped) and the integer
        // text element, whose ToString is the text.
        + "string TextAlphaStr()\n{\n    llSetPrimitiveParams([26, \"StrAlpha\", <1.0,1.0,1.0>, \"0.5\"]);\n    return GP([26]);\n}\n\n"
        + "string TextAlphaBad()\n{\n    llSetPrimitiveParams([26, \"BadAlpha\", <1.0,1.0,1.0>, \"abc\"]);\n    return GP([26]);\n}\n\n"
        + "string TextColorBad()\n{\n    llSetPrimitiveParams([26, \"BadColor\", 5, 0.5]);\n    return GP([26]);\n}\n\n"
        + "string TextInt()\n{\n    llSetPrimitiveParams([26, 42, <1.0,1.0,1.0>, 0.5]);\n    return GP([26]);\n}\n\n"
        // The walk's stops. The missing argument ends the walk silently: the
        // name rule applied and the description rule after it — the truncated
        // one, its value the missing argument — did not. The two shout stops
        // each name the rule number the walk counted, and the last one runs a
        // size rule that applied before the unknown number ended the walk.
        // The bad target's vector link is not an integer, and the walk ends
        // without a shout.
        + "string StopMissing()\n{\n    llSetPrimitiveParams([27, \"StopName\", 28]);\n    return GetName() + \" / \" + GetDesc();\n}\n\n"
        + "string StopNonInt()\n{\n    llSetPrimitiveParams([<1.0,0.0,0.0>, 27, \"NeverName\"]);\n    return GetName();\n}\n\n"
        + "string StopUnknown()\n{\n    llSetPrimitiveParams([9999, 27, \"NeverName2\"]);\n    return GetName();\n}\n\n"
        + "string StopUnknownAfter()\n{\n    llSetPrimitiveParams([7, <0.125,0.25,0.5>, 8888, 27, \"NeverName3\"]);\n    return RScale() + \" / \" + GetName();\n}\n\n"
        + "string StopBadTarget()\n{\n    llSetPrimitiveParams([34, <1.0,0.0,0.0>, 27, \"NeverName4\"]);\n    return GetName();\n}\n\n"
        // The link target mid-list: the size rule applies to every prim the
        // caller selected, then the target re-points the rules after it at the
        // prims link 2 selects, and the position rule moves only those. The
        // read-back is the host's state and link 2's local-position and
        // rotation pair.
        + "string LinkTargetMid()\n{\n    llSetLinkPrimitiveParams(-1, [7, <0.5,0.5,0.5>, 34, 2, 6, <6.0,0.0,0.0>]);\n    return RScale() + \" \" + RPos() + \" \" + RLink(2, [33, 29]);\n}\n\n"
        // The child's offset cap: 300 m stops at the child's 256 m cap along
        // the same line, read back as link 2's local position.
        + "string ChildCap()\n{\n    llSetLinkPrimitiveParams(2, [6, <300.0,0.0,0.0>]);\n    return RLink(2, [33]);\n}\n\n"
        // ── Q502, the shape rules ────────────────────────────────────────────
        //
        // The generic write-then-read-back, and one helper per shape rule whose
        // argument order is the pin's own and not the wiki's: PRIM_FLEXIBLE is
        // `on, softness, gravity, drag, wind, tension, force` and
        // PRIM_POINT_LIGHT is `on, color, intensity, radius, falloff`. Each
        // helper that depends on the shape it is applied to writes that shape
        // first, so a case witnesses its own rule from a known prim and not from
        // whatever the previous case left behind.
        + "string WR(list w, list r)\n{\n    llSetPrimitiveParams(w);\n    return R(llGetPrimitiveParams(r));\n}\n\n"
        // The slice branches on the prim type in the setter and again in the
        // getter, and not the same way in each: the write reaches the profile
        // fields only for a sphere, torus, tube or ring, while the read answers
        // the default for a sculpt as well. So a box and a cylinder both take
        // the path fields, a sphere the profile fields, and a sculpt reads back
        // the default whatever was written to it. The tight case is the pin's
        // own repair of an end within 0.02 of its begin.
        + "string WSliceBox(vector s)\n{\n    llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);\n    llSetPrimitiveParams([35, s]);\n    return GP([35]);\n}\n\n"
        + "string WSliceCyl(vector s)\n{\n    llSetPrimitiveParams([9, 1, 16, <0.4,0.4,0.4>, 0.5, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);\n    llSetPrimitiveParams([35, s]);\n    return GP([35]);\n}\n\n"
        + "string WSliceSphere(vector s)\n{\n    llSetPrimitiveParams([9, 3, 0, <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);\n    llSetPrimitiveParams([35, s]);\n    return GP([35]);\n}\n\n"
        + "string WSliceSculpt(vector s)\n{\n    llSetPrimitiveParams([9, 7, \"50200000-0000-4000-8000-000000000001\", 1]);\n    llSetPrimitiveParams([35, s]);\n    return GP([35]);\n}\n\n"
        + "string WMaterial(integer m)\n{\n    llSetPrimitiveParams([2, m]);\n    return GP([2]);\n}\n\n"
        + "string WMaterialText(string m)\n{\n    llSetPrimitiveParams([2, m]);\n    return GP([2]);\n}\n\n"
        // The flexible rule on a known straight box, so the path-curve branch
        // the pin takes for a straight unsculpted prim is the one it reaches.
        + "string WFlexi(integer on, integer softness, float gravity, float drag, float wind, float tension, vector force)\n{\n    llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);\n    llSetPrimitiveParams([21, on, softness, gravity, drag, wind, tension, force]);\n    return GP([21]);\n}\n\n"
        + "string WFlexiShort(integer on, integer softness, float gravity)\n{\n    llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);\n    llSetPrimitiveParams([21, on, softness, gravity]);\n    return GP([21]);\n}\n\n"
        + "string WLight(integer on, vector color, float intensity, float radius, float falloff)\n{\n    llSetPrimitiveParams([23, on, color, intensity, radius, falloff]);\n    return GP([23]);\n}\n\n"
        + "string WLightShort(integer on, vector color)\n{\n    llSetPrimitiveParams([23, on, color]);\n    return GP([23]);\n}\n\n"
        // The projector's texture resolves as a key before it resolves as a
        // name, so a key turns projection on with no inventory lookup and no
        // shout, and the seeded name turns it on through the inventory lookup
        // and answers the found item's asset id; the missing name is the row's
        // one new shout.
        + "string WProjector(string texture, float fov, float focus, float ambiance)\n{\n    llSetPrimitiveParams([42, texture, fov, focus, ambiance]);\n    return GP([42]);\n}\n\n"
        + "string WProbe(integer on, float ambiance, float clip, integer flags)\n{\n    llSetPrimitiveParams([44, on, ambiance, clip, flags]);\n    return GP([44]);\n}\n\n";

    // The script: the exact-text functions, the list renderers, the helpers,
    // then one llSay line per case in list order, as the colour and position
    // cases are built.
    private static string PrimParamsScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(RenderList);
            sb.Append(PPHelpers);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, expr) in PrimParamsCases)
            {
                sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The three sections, one harness each: the lone prim, the linkset with
    /// the script in the group's root, and the same linkset with the script in
    /// its child. Every section is the same script on a different host, so the
    /// sections' answers tell the three states apart by name.
    /// </summary>
    private static string RunPrimParams(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        // The four inventory-type values the seeded pair carries and the Rust
        // replay writes onto its own stored rows, read from the OpenMetaverse
        // assembly the harness links, for the reason Animation.cs states: a
        // constant mistranscribed on either side of the port writes rows the
        // recorded answers do not match. The pin's FindInventoryItem type gate
        // (LSLSystemAPI.cs 19519) reads the Type column and the replay's
        // resolve_texture_arg reads its asset_type column, so both sides must
        // hold the pin's own enum values: a texture value that is not the
        // pin's makes the found case answer the miss, which the recording
        // refuses, and a notecard value equal to it lets the decoy through a
        // gate the recording's said line cannot show — it renders both rows
        // by name — so the replay's resolver tests hold it on the returned id.
        Line(sb, "atype texture " + (int)OpenMetaverse.AssetType.Texture);
        Line(sb, "atype notecard " + (int)OpenMetaverse.AssetType.Notecard);
        Line(sb, "itype texture " + (int)OpenMetaverse.InventoryType.Texture);
        Line(sb, "itype notecard " + (int)OpenMetaverse.InventoryType.Notecard);
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(PrimParamsScript)));

        // ── box: the lone prim, the script in it ──
        using (var h = PPHarness(yengine))
        {
            var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = PPPrimName,
                UUID = Source,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PPAt;
            SeedPPNamedTexturePair(part);
            Quaternion boxBefore = part.RotationOffset;
            var said = RunPPSection(h, part);
            Line(sb, "section box");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "box-rot before " + RotQuad(boxBefore));
            WritePPSaid(sb, said);
            Line(sb, "box-rot after " + RotQuad(part.RotationOffset));
            WritePPScene(sb, "box", part);
        }

        // ── linkset-root: the script in the group's root ──
        using (var h = PPHarness(yengine))
        {
            var (root, child) = AddPPLinkset(h);
            SeedPPNamedTexturePair(root.RootPart);
            Quaternion rootBefore = root.RootPart.RotationOffset;
            Quaternion childBefore = child.RotationOffset;
            var said = RunPPSection(h, root.RootPart);
            Line(sb, "section linkset-root");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "root-rot before " + RotQuad(rootBefore));
            Line(sb, "child-rot before " + RotQuad(childBefore));
            WritePPSaid(sb, said);
            Line(sb, "root-rot after " + RotQuad(root.RootPart.RotationOffset));
            Line(sb, "child-rot after " + RotQuad(child.RotationOffset));
            WritePPScene(sb, "root", root.RootPart);
            WritePPScene(sb, "child", child);
        }

        // ── linkset-child: the same two prims, the script in the child ──
        using (var h = PPHarness(yengine))
        {
            var (root, child) = AddPPLinkset(h);
            SeedPPNamedTexturePair(child);
            Quaternion rootBefore = root.RootPart.RotationOffset;
            Quaternion childBefore = child.RotationOffset;
            var said = RunPPSection(h, child);
            Line(sb, "section linkset-child");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "root-rot before " + RotQuad(rootBefore));
            Line(sb, "child-rot before " + RotQuad(childBefore));
            WritePPSaid(sb, said);
            Line(sb, "root-rot after " + RotQuad(root.RootPart.RotationOffset));
            Line(sb, "child-rot after " + RotQuad(child.RotationOffset));
            WritePPScene(sb, "root", root.RootPart);
            WritePPScene(sb, "child", child);
        }

        return sb.ToString();
    }

    /// <summary>
    /// The two-prim linkset the two linkset sections run on, linked through the
    /// region's own path as the colour and position runs' are, with the root
    /// turned 180 degrees about Z and the child offset from it, and the child
    /// resolved after the link (the same check, for the same reason:
    /// `OnRezScript` resolves the script's host through this very lookup, so a
    /// child the scene no longer resolves would rez into a null host and answer
    /// the null host's answers).
    /// </summary>
    private static (SceneObjectGroup Root, SceneObjectPart Child) AddPPLinkset(SchedulerHarness h)
    {
        var root = SceneHelpers.AddSceneObject(h.Scene, "PPRoot", Owner);
        var childGroup = SceneHelpers.AddSceneObject(h.Scene, "PPChild", Owner);
        var child = childGroup.RootPart;
        root.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        root.AbsolutePosition = PPAt;
        root.RootPart.UpdateRotation(PPRootRot);
        child.OffsetPosition = PPChildOffset;
        return (root, child);
    }

    /// <summary>
    /// The seeded inventory pair the found-by-name projector case resolves: a
    /// texture named <see cref="PPNamedTextureName"/> and a same-named
    /// notecard of another asset id, both on the host part. The pin's
    /// FindInventoryItem walk (LSLSystemAPI.cs 19519: ordinal Name match,
    /// then the Type column, first hit in enumeration order) passes the
    /// notecard on its type and answers the texture. The notecard is seeded
    /// first because it is what a name lookup with no type gate answers;
    /// the recording's read-back renders the stored asset id as the holding
    /// row's name (ConditionalTextureNameOrUUID, 9552-9562), so the found
    /// case's said line cannot tell the two rows' ids apart and the Rust
    /// replay's resolver tests witness the gate on the returned id. A port
    /// that breaks the name comparison answers the miss's shout, which the
    /// recording refuses.
    ///
    /// The pair goes in through RestoreInventoryItems
    /// (SceneObjectPartInventory.cs 1117) rather than AddInventoryItem (1032):
    /// the latter resolves every name through FindAvailableInventoryName
    /// (1011), whose InventoryContainsName scan (990) is global across the
    /// prim's items and renames a collision to "{0} {1}", so two same-named
    /// items cannot both keep their name through it. RestoreInventoryItems
    /// assumes the fields are already filled, and the assignments below mirror
    /// what AddInventoryItem itself writes (1076-1079: ParentID, ParentPartID,
    /// Name and GroupID off the part), less the rename, the changed event and
    /// the persistence flag. The perms the part shows are untouched: the
    /// aggregate RestoreInventoryItems closes with writes the part's
    /// AggregatedInner*Perms fields alone, not the masks AssetKeyIfFullPerm
    /// reads (SceneObjectPart.cs 2661-2680, 555-556).
    /// </summary>
    private static void SeedPPNamedTexturePair(SceneObjectPart part)
    {
        var decoy = new TaskInventoryItem
        {
            ItemID = PPNamedDecoyItem,
            AssetID = PPNamedDecoyAsset,
            Name = PPNamedTextureName,
            Type = (int)AssetType.Notecard,
            InvType = (int)InventoryType.Notecard,
            ParentID = part.UUID,
            ParentPartID = part.UUID,
            GroupID = part.GroupID,
        };
        var texture = new TaskInventoryItem
        {
            ItemID = PPNamedTextureItem,
            AssetID = PPNamedTextureAsset,
            Name = PPNamedTextureName,
            Type = (int)AssetType.Texture,
            InvType = (int)InventoryType.Texture,
            ParentID = part.UUID,
            ParentPartID = part.UUID,
            GroupID = part.GroupID,
        };
        part.Inventory.RestoreInventoryItems(new[] { decoy, texture });
    }

    /// <summary>One part's state after its run, as the scene holds it: the
    /// scale and the world position in "R" format, the name, description and
    /// floating text as UTF-8 hex, and the text colour through the entry's own
    /// GetTextColor. These are the reads the script cannot make of a part that
    /// is not its host, and the bit-exact reads of the three caps' stored texts.</summary>
    private static void WritePPScene(StringBuilder sb, string what, SceneObjectPart part)
    {
        Line(sb, what + "-scale after " + V(part.Scale));
        Line(sb, what + "-pos after " + V(part.AbsolutePosition));
        Line(sb, what + "-name after " + Hex(Encoding.UTF8.GetBytes(part.Name ?? string.Empty)));
        Line(sb, what + "-desc after " + Hex(Encoding.UTF8.GetBytes(part.Description ?? string.Empty)));
        Line(sb, what + "-text after " + Hex(Encoding.UTF8.GetBytes(part.Text ?? string.Empty)));
        Color4 c = part.GetTextColor();
        Line(sb, what + "-textcolor after " + F(c.R) + " " + F(c.G) + " " + F(c.B) + " " + F(c.A));
    }

    /// <summary>One section's said lines in the order they fired, each with its
    /// channel: the debug-channel shouts sit beside the case says they belong
    /// to, which is the order the pin spoke them in.</summary>
    private static void WritePPSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    // The shape rules Q502 added to this set are slower than the rules already
    // here — a sculpt and a mesh prim cost the engine more than a box does — so
    // this set pumps on a window of its own rather than the shared 120 s the
    // shorter lists ran in. The window only bounds a wait: PumpUntil returns the
    // moment the script has said every case and settled, so a fast run is not
    // slowed by it.
    private static readonly TimeSpan PPCap = TimeSpan.FromSeconds(300);

    /// <summary>
    /// One section's run: rez the prim-params script into <paramref name="part"/>,
    /// pump until it said every case and waits, and return the lines. The run
    /// fails loudly unless the script settled on every case, said on no other
    /// channel, and shouted exactly the four times the walk stops and the
    /// projector's missing texture shout.
    /// </summary>
    private static List<(int Channel, string Message)> RunPPSection(
        SchedulerHarness h, SceneObjectPart part)
    {
        UUID item = h.RezScriptInto(part, PrimParamsScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= PrimParamsCases.Length && h.RunStateOf(item) == "Waiting",
                PPCap))
            throw new InvalidOperationException(
                "the prim-params script did not say every case: "
                + h.Diagnose(item) + h.StatusOf(item) + DiagnoseLoader(h.Loader, item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the prim-params script is " + h.RunStateOf(item));
        foreach (var (channel, _) in h.SaidOn)
            if (channel != 0 && channel != DebugChannel)
                throw new InvalidOperationException("the prim-params script said on channel " + channel);
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != PrimParamsCases.Length)
            throw new InvalidOperationException($"the prim-params run said {said} channel-0 lines, not {PrimParamsCases.Length}");
        int debug = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (debug != 4)
            throw new InvalidOperationException($"the prim-params run shouted {debug} times, not 4");
        return h.SaidOn.ToList();
    }

    /// <summary>
    /// A harness for the prim-params sections: the chat throttle's config the
    /// said runs use and the ChatModule that records every llSay, as the colour
    /// and position sections run on.
    /// </summary>
    private static SchedulerHarness PPHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }
}