// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// sit-ranges.txt: Q542's P4.G21.3 recording — the ten sit-range and stand-target
// calls, `osGetSitTargetPos`, `osGetSitTargetRot`, `osSetSitActiveRange`,
// `osSetLinkSitActiveRange`, `osSetStandTarget`, `osSetLinkStandTarget`,
// `osGetSitActiveRange`, `osGetLinkSitActiveRange`, `osGetStandTarget` and
// `osGetLinkStandTarget` (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 11930,
// 11933, 12843-12848, 12851-12859, 12862-12868, 12871-12879, 14162,
// 14165-14170, 14173 and 14176-14180 at Pin10 7dbaf74dd6, over `GetLinkParts`
// 7050-7080 and `OsslSingleLinkPart` 12599-12604), in six sections, one harness
// each. The row's oracle clause is "each on the root and on a link, and a sit
// attempt outside the range", and the sections carry it:
//
// - lone: one prim and the script in it, so every host call's `m_host` is that
//   prim and every link number is read against a group of one.
// - linkset-root: a two-prim linkset and the script in the group's **root**, so
//   the host calls write the root and link 2 the child.
// - linkset-child: the same two prims and the script in the **child**, so the
//   host calls write the child and link 1 the root. The three sections' answers
//   differ by name, which is what tells the host apart from the link number.
// - sit-inside / sit-outside: the row's sit attempt, one seat part with a sit
//   target and one presence each, at 3 m and 5 m from it against the 4 m range
//   the section's own script stores. `ScenePresence.HandleAgentRequestSit`
//   (3569-3604, the public manual-sit door) runs the pin's own walk into the
//   private `SendSitResponse` (3483-3567), whose 3489-3498 legs are the whole of
//   the case: a negative range returns, and a range above 1e-5 bounds
//   `Vector3.DistanceSquared(AbsolutePosition, part.AbsolutePosition + offset)`.
//   The presence's `IsSitting` (1020, `SitGround || ParentID != 0`) is the
//   observable, read before and after, and the part's own `SitActiveRange` is
//   read after so the file says which range the attempt ran under.
// - switch-off: the lone run again with `[OSSL] AllowOSFunctions = false` and the
//   same script in the same kind of prim. None of the ten bodies reaches
//   `OsslCheck()` and the shipped ini carries no `Allow_` line for any of them, so
//   the master switch refuses nothing here and the script says every line exactly
//   as it does in `lone`; that is the row's gate evidence and the reason each of the ten
//   binding markers carries `gate=none`. Q547's `apparent-time` records the
//   opposite shape for its four gated names, and the two together are what make
//   the marker's `gate=` key a measurement rather than an assumption.
//
// The said lines are the script's own exact text: the shared `ExactText` `F` and
// `V` write a float as its sign, significand and power of two and a vector as
// three of those, so a range one ulp off the pin's reads differently here, and
// `nan`, `+inf` and `-inf` are spelled rather than printed as a decimal that
// could round. The two infinities and the NaN are **made at run time**, as the
// `expr` set's are, because the LSL compiler refuses an infinity literal
// (TRANQUILLITY_BUGS.md TB309): `llPow(0.0, -1.0)` is +inf, `llLog(0.0)` is
// -inf and `llSqrt(-1.0)` is NaN. Those three go into `osSetSitActiveRange` and
// `osSetStandTarget`, which is where the row's cap and its absence are
// observable: 128 bounds the range from above and nothing bounds the stand
// offset, so a NaN and both infinities land in the part and the read-back says
// so. A negative range, a huge one and the `-2147483648.0` the unknown link
// number answers are all named by the file too.
//
// The rotation the sit-target getter answers is said through its three basis
// vectors, because Phlox exposes no quaternion components to LSL — the shape the
// camera-getters set takes for the same reason — and the part's stored
// `SitTargetOrientation` is recorded beside it in `RotQuad`'s "R" text. Neither
// field is written by this row: `SitTargetPosition` and `SitTargetOrientation`
// belong to Q479's sit-target row (P4.G5), so what the two getters can witness
// here is the value a part no writer touched carries, and the file says so on
// its `sit-set` lines rather than leaving the default to be read as an answer.
//
// The recording's lines, per section, in the run's order: `pin` once above them
// all; `section`; `engine`; `script`, the SHA-256 of the source the section rez'd
// — the main script in the first four sections and the seat script in the two
// sit sections; then, in the four prim sections, the part facts before the run
// (`<tag>-range before`, `<tag>-stand before`, `<tag>-sit-pos before`,
// `<tag>-sit-rot before`, `<tag>-sit-set`) and after it (`… after`, plus
// `<tag>-sit-target-avatar after` for the seat), the linkset's own facts
// (`prim count`), and every channel-0 say as a `said` line — the hex of the
// message's UTF-8 bytes, as the other sets' are — in emission order. The sit
// sections add `seat`, `stander`, `seated before`, `seated after`,
// `seat-part after` and `queue`.
//
// The part facts are the bit-exact reads the script cannot make of a part that
// is not its host: `SitActiveRange` and `StandOffset` are the two public
// auto-properties the row writes (`SceneObjectPart.cs` 1469-1470), and reading
// them after the run is what ties a said line to the field the sit decision
// reads. Each section rezzes with its own asset key, for the bytecode-cache
// reason at step 1 of the tool's README, and records no id: `RezScriptInto`
// picks the pair, and nothing in the file names one, so a re-record cannot move
// on it.
//
// The say count each section must hold is asserted at record time, as the
// prim-params and link-inventory sets assert theirs, because Ferroan's replay
// compares the lines byte for byte and holds the counts as its expectation. No
// section here is gated, so no section requires a kill and none carries a
// `status` line.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class SitRangesSet : RecordingSet
    {
        public override string Name => "sit-ranges";

        public override string Record(string revision, bool yengine) =>
            RunSitRanges(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("sit-ranges.lsl", SitRangesSource),
                ("sit-ranges-seat.lsl", SitRangesSeatSource),
            };
    }

    // The places and the ids this set alone uses. The root stands where the
    // prim-params root stands and the child two metres along +X from it, so the
    // two prims are distinct parts at distinct world positions and a read that
    // took one for the other says a different line.
    private static readonly Vector3 SitRangesAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 SitRangesChildOffset = new(2f, 0f, 0f);
    private const string SitRangesRootName = "SitRangesRoot";
    private const string SitRangesChildName = "SitRangesChild";
    private const string SitRangesLoneName = "SitRangesLone";
    private const string SitRangesSeatName = "SitRangesSeat";

    // The four prims' own keys, pinned in this row's block the way the speed and
    // identity-getters sets pin theirs (`0000` + the row number + a sequence, as
    // `SpeedPart` and `SoloId` are). They are pinned because the recording carries
    // them: the two linkset sections write `prim root` and `prim child` and the seat
    // section writes `seat`, each with its part's key, and `verify` compares this
    // set's bytes against a second run's. `SceneHelpers.AddSceneObject(scene, name,
    // ownerId)` gives the part `UUID.Random()` (SceneHelpers.cs 617-619), so every
    // prim here is built through `SitRangesPrim` below with one of these four and
    // not through that overload; a random key would fail the comparison on the key
    // alone and say nothing about the ten.
    private static readonly UUID SitRangesRootId = new("00000000-0000-0000-0000-000005420001");
    private static readonly UUID SitRangesChildId = new("00000000-0000-0000-0000-000005420002");
    private static readonly UUID SitRangesLoneId = new("00000000-0000-0000-0000-000005420003");
    private static readonly UUID SitRangesSeatId = new("00000000-0000-0000-0000-000005420004");

    // The sit attempt's own figures: the seat's offset from the group position,
    // the range the section's script stores, and the two presences. 3 m against
    // a 4 m range is inside it and 5 m is outside, both clear of the 1e-5
    // epsilon at 3493 and of the squared distance's own rounding, so neither
    // section's answer sits on a comparison the f32 arithmetic could flip.
    private static readonly Vector3 SitRangesSeatOffset = new(0f, 1f, 0f);
    private const float SitRangesRange = 4f;
    // The presence's key, in the same block as the four prims' and recorded twice
    // over: on the `stander` line and, when the inside section seats it, on the
    // seat's `seat-avatar after` line. Both sections run their own harness, so the
    // one key is two presences in two scenes and neither reaches the other.
    private static readonly UUID SitRangesAgent = new("00000000-0000-0000-0000-000005420005");
    private static readonly Vector3 SitRangesInsideAt = new(15.5f, 40f, 23f);
    private static readonly Vector3 SitRangesOutsideAt = new(17.5f, 40f, 23f);

    // The one script the four prim sections rez: the shared exact-text pair, the
    // seven helpers below and one llSay per case. The two link helpers' first
    // parameter is spelled `integer`, the LSL type and the one Phlox's own
    // function table registers (`Types/Defaults.cs` 5564 and 5578, `linkNumber`
    // and `v`); a C# habit of `int` is a syntax error the parser reports four
    // times on each of the two lines, and since the tool writes every file only
    // after all 153 sets have run it takes the whole recording with it.
    private const string SitRangesHelpers =
        "string SrSitRot(rotation r)\n{\n"
        + "    return V(llRot2Fwd(r)) + \" \" + V(llRot2Left(r)) + \" \" + V(llRot2Up(r));\n"
        + "}\n\n"
        // Both parts' ranges and then the host's, so one line says what a write
        // did to the part it addressed and to the part it must not have touched.
        + "string SrBothRange()\n{\n"
        + "    return F(osGetLinkSitActiveRange(1)) + \" \" + F(osGetLinkSitActiveRange(2));\n"
        + "}\n\n"
        + "string SrBothStand()\n{\n"
        + "    return V(osGetLinkStandTarget(1)) + \" \" + V(osGetLinkStandTarget(2));\n"
        + "}\n\n"
        + "string SrRange(float r)\n{\n"
        + "    osSetSitActiveRange(r);\n"
        + "    return SrBothRange() + \" host \" + F(osGetSitActiveRange());\n"
        + "}\n\n"
        + "string SrStand(vector v)\n{\n"
        + "    osSetStandTarget(v);\n"
        + "    return SrBothStand() + \" host \" + V(osGetStandTarget());\n"
        + "}\n\n"
        + "string SrLinkRange(integer l, float r)\n{\n"
        + "    osSetLinkSitActiveRange(l, r);\n"
        + "    return SrBothRange();\n"
        + "}\n\n"
        + "string SrLinkStand(integer l, vector v)\n{\n"
        + "    osSetLinkStandTarget(l, v);\n"
        + "    return SrBothStand();\n"
        + "}\n\n";

    /// <summary>
    /// The case list: the four host getters and the link-numbered getters first,
    /// before any write, so the file carries what a part no writer touched
    /// answers; then the host range write over the nine figures the row's brief
    /// names; then the link range write over every link number the resolver
    /// distinguishes; then the same pair for the stand offset. Each write's line
    /// carries the read-back beside it, so a selection that wrote the wrong part
    /// is visible on the same line and not on a later one.
    /// </summary>
    private static readonly (string Name, string Expr)[] SitRangesCases =
    {
        ("sit-pos", "V(osGetSitTargetPos())"),
        ("sit-rot", "SrSitRot(osGetSitTargetRot())"),
        ("range", "F(osGetSitActiveRange())"),
        ("stand", "V(osGetStandTarget())"),
        // The link numbers, before any write. 0 and 1 are the root, 2 the
        // child, 3 past a two-prim group's last prim, -1 LINK_SET, -2
        // LINK_ALL_OTHERS, -3 LINK_ALL_CHILDREN, -4 LINK_THIS and -9 a negative
        // number that is none of the four.
        ("link-range-0", "F(osGetLinkSitActiveRange(0))"),
        ("link-range-1", "F(osGetLinkSitActiveRange(1))"),
        ("link-range-2", "F(osGetLinkSitActiveRange(2))"),
        ("link-range-3", "F(osGetLinkSitActiveRange(3))"),
        ("link-range-set", "F(osGetLinkSitActiveRange(-1))"),
        ("link-range-others", "F(osGetLinkSitActiveRange(-2))"),
        ("link-range-children", "F(osGetLinkSitActiveRange(-3))"),
        ("link-range-this", "F(osGetLinkSitActiveRange(-4))"),
        ("link-range-negative", "F(osGetLinkSitActiveRange(-9))"),
        ("link-stand-0", "V(osGetLinkStandTarget(0))"),
        ("link-stand-1", "V(osGetLinkStandTarget(1))"),
        ("link-stand-2", "V(osGetLinkStandTarget(2))"),
        ("link-stand-3", "V(osGetLinkStandTarget(3))"),
        ("link-stand-set", "V(osGetLinkStandTarget(-1))"),
        ("link-stand-others", "V(osGetLinkStandTarget(-2))"),
        ("link-stand-children", "V(osGetLinkStandTarget(-3))"),
        ("link-stand-this", "V(osGetLinkStandTarget(-4))"),
        ("link-stand-negative", "V(osGetLinkStandTarget(-9))"),
        // The host range: 5 is under the cap and stores as itself, 200 is over
        // it and stores as 128, 128 is the cap and stores as itself, -3 is
        // negative and the cap does not touch it, 1e30 is huge and the cap does
        // touch it. Of the three the LSL compiler cannot name as a literal the
        // cap catches exactly one: +inf compares greater than every finite
        // number, so `if (v > 128f)` is true of it and the part stores 128,
        // while NaN compares false against everything and -inf lies below both,
        // so those two store as they arrive. A one-sided cap is a cap on the
        // positive reals and not a cap on the non-finites, and infinity is a
        // positive real; the recording says so on the host-range-inf line in
        // each of its four prim sections, and the measured lines are
        // host-range-nan nan, host-range-inf +8388608p-16 and
        // host-range-ninf -inf.
        ("host-range-5", "SrRange(5.0)"),
        ("host-range-cap", "SrRange(200.0)"),
        ("host-range-cap-exact", "SrRange(128.0)"),
        ("host-range-negative", "SrRange(-3.0)"),
        ("host-range-huge", "SrRange(1.0e30)"),
        ("host-range-nan", "SrRange(llSqrt(-1.0))"),
        ("host-range-inf", "SrRange(llPow(0.0,-1.0))"),
        ("host-range-ninf", "SrRange(llLog(0.0))"),
        ("host-range-zero", "SrRange(0.0)"),
        // The link range over every selection, each line answering both parts'
        // ranges. LINK_SET writes both, LINK_ALL_OTHERS every part but the
        // calling one, LINK_ALL_CHILDREN every part but the root, LINK_THIS the
        // calling part, 0 and 1 the root, 3 nothing in a two-prim group and -9
        // nothing at all: those last two leave both parts as they were, and in a
        // group of one `2`, LINK_ALL_OTHERS and LINK_ALL_CHILDREN leave them as
        // they were too -- five of the nine in `lone` and `switch-off` -- which
        // the line says by carrying both parts after every write.
        ("link-range-2", "SrLinkRange(2, 7.5)"),
        ("link-range-set", "SrLinkRange(-1, 9.25)"),
        ("link-range-others", "SrLinkRange(-2, 11.5)"),
        ("link-range-children", "SrLinkRange(-3, 12.75)"),
        ("link-range-this", "SrLinkRange(-4, 14.25)"),
        ("link-range-0", "SrLinkRange(0, 16.5)"),
        ("link-range-1", "SrLinkRange(1, 17.75)"),
        ("link-range-past", "SrLinkRange(3, 18.25)"),
        ("link-range-negative", "SrLinkRange(-9, 19.75)"),
        // The host stand offset, then the same nine link numbers for it. No bound
        // runs on this field at the pin — its own two bodies carry a
        // `// todo add limits ?` comment (OSSL_Api.cs 6140, 6149 at Pin10) — so
        // the NaN and the two infinities store as they arrive and the line says
        // so. The nine numbers are not the nine selections, and the difference is
        // the point: `osSetLinkStandTarget` takes `OsslSingleLinkPart` (12874),
        // which refuses LINK_SET, LINK_ALL_OTHERS and LINK_ALL_CHILDREN at 12602,
        // so those three write nothing here while the range block above writes
        // the whole linkset with them. Every line carries both parts' offsets
        // after the write, so the refusal is on the page and not inferred.
        ("host-stand-offset", "SrStand(<1.5,-2.25,0.75>)"),
        ("host-stand-nan", "SrStand(<llSqrt(-1.0),0.0,0.0>)"),
        ("host-stand-inf", "SrStand(<llPow(0.0,-1.0),llLog(0.0),0.0>)"),
        ("host-stand-zero", "SrStand(<0.0,0.0,0.0>)"),
        ("link-stand-2", "SrLinkStand(2, <0.125,0.25,-0.5>)"),
        ("link-stand-set", "SrLinkStand(-1, <1.0,2.0,3.0>)"),
        ("link-stand-others", "SrLinkStand(-2, <4.0,5.0,6.0>)"),
        ("link-stand-children", "SrLinkStand(-3, <7.0,8.0,9.0>)"),
        ("link-stand-this", "SrLinkStand(-4, <10.0,11.0,12.0>)"),
        ("link-stand-0", "SrLinkStand(0, <13.0,14.0,15.0>)"),
        ("link-stand-1", "SrLinkStand(1, <15.0,16.0,17.0>)"),
        ("link-stand-past", "SrLinkStand(3, <16.0,17.0,18.0>)"),
        ("link-stand-negative", "SrLinkStand(-9, <19.0,20.0,21.0>)"),
        ("done", "\"said-everything\""),
    };

    /// <summary>
    /// `SitRangesRange` as an LSL float literal. `4f` renders under `"R"` as `4`, and
    /// the one write this script makes asks for the float parameter Phlox registers at
    /// `Types/Defaults.cs` 5557-5563, so a rendering with neither a decimal point nor
    /// an exponent takes a `.0` rather than leave the widening to the engine. An
    /// integer literal is legal LSL at a float parameter, but a type error is only
    /// reported once the parser has cleared the line, and the parser is what took the
    /// first run of this set; this costs nothing and removes the question.
    /// </summary>
    private static string SitRangesRangeLiteral
    {
        get
        {
            var text = SitRangesRange.ToString("R", CultureInfo.InvariantCulture);
            return text.IndexOfAny(new[] { '.', 'e', 'E' }) < 0 ? text + ".0" : text;
        }
    }

    // The seat section's script: the shared exact-text pair, one write of the
    // range the sit attempt is measured against, and one say. It is not the main
    // script, because the main script's own last write leaves the part at a
    // range this section does not want and its says would carry the sit
    // sections' pump.
    private static readonly string SitRangesSeatSource =
        ExactText
        + "default\n{\n    state_entry()\n    {\n"
        + "        osSetSitActiveRange(" + SitRangesRangeLiteral + ");\n"
        + "        llSay(0, \"range \" + F(osGetSitActiveRange()));\n"
        + "    }\n}\n";

    /// <summary>
    /// The script the four prim sections rez: the exact-text pair, the helpers
    /// and one llSay line per case, in list order.
    /// </summary>
    private static string SitRangesSource
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(SitRangesHelpers);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, expr) in SitRangesCases)
            {
                sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    /// <summary>
    /// The whole run: six sections, each on its own harness — the three prim
    /// shapes on the main script and the two sit attempts on the seat script —
    /// with the part's two written fields and its three sit-target fields read
    /// before and after each, the say counts asserted, and the switch-off
    /// section's script required to run rather than to be killed.
    /// </summary>
    private static string RunSitRanges(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── lone: one prim, the script in it ──
        using (var h = SitRangesHarness(yengine, false))
        {
            var part = SitRangesLonePrim(h);
            var before = SitRangesRead(part);
            var (_, said) = SitRangesRun(h, part, SitRangesSource, SitRangesCases.Length);
            Line(sb, "section lone");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(SitRangesSource))));
            SitRangesWriteFacts(sb, "lone", part, before);
            Line(sb, "prim count " + part.ParentGroup.PrimCount.ToString(CultureInfo.InvariantCulture));
            SitRangesWriteSaid(sb, said);
        }

        // ── linkset-root and linkset-child: the same two prims, two hosts ──
        foreach (string section in new[] { "linkset-root", "linkset-child" })
        {
            using var h = SitRangesHarness(yengine, false);
            var (root, child) = SitRangesLinkset(h);
            var host = section == "linkset-root" ? root : child;
            var other = section == "linkset-root" ? child : root;
            var before = SitRangesRead(host);
            var otherBefore = SitRangesRead(other);
            var (_, said) = SitRangesRun(h, host, SitRangesSource, SitRangesCases.Length);
            Line(sb, "section " + section);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(SitRangesSource))));
            Line(sb, "prim root " + root.UUID + " at " + V(root.AbsolutePosition) + " link " + root.LinkNum.ToString(CultureInfo.InvariantCulture));
            Line(sb, "prim child " + child.UUID + " at " + V(child.AbsolutePosition) + " link " + child.LinkNum.ToString(CultureInfo.InvariantCulture));
            SitRangesWriteFacts(sb, "host", host, before);
            SitRangesWriteFacts(sb, "other", other, otherBefore);
            Line(sb, "prim count " + host.ParentGroup.PrimCount.ToString(CultureInfo.InvariantCulture));
            SitRangesWriteSaid(sb, said);
        }

        // ── sit-inside and sit-outside: the row's sit attempt ──
        SitRangesSeatSection(sb, "sit-inside", yengine, SitRangesInsideAt);
        SitRangesSeatSection(sb, "sit-outside", yengine, SitRangesOutsideAt);

        // ── switch-off: the master switch off, and the ten still run ──
        using (var h = SitRangesHarness(yengine, true))
        {
            var part = SitRangesLonePrim(h);
            var before = SitRangesRead(part);
            var (item, said) = SitRangesRun(h, part, SitRangesSource, SitRangesCases.Length);
            Line(sb, "section switch-off");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(SitRangesSource))));
            // The gate's witness: the run state the ten left the script in with
            // the master switch off. `Waiting` is the answer — a killed script
            // would be the gate's and not the row's, and none of the ten bodies
            // reaches `OsslCheck()`.
            Line(sb, "gate AllowOSFunctions false, state " + h.RunStateOf(item));
            SitRangesWriteFacts(sb, "lone", part, before);
            Line(sb, "prim count " + part.ParentGroup.PrimCount.ToString(CultureInfo.InvariantCulture));
            SitRangesWriteSaid(sb, said);
        }

        return sb.ToString();
    }

    /// <summary>
    /// The seat section's own run: one part with a sit target, the seat script
    /// rezzed into it so the part carries the range the attempt is measured
    /// against, one presence at the section's distance, and the pin's public
    /// manual-sit door called on it. The presence's `IsSitting` before and after
    /// is the whole of the case, and the part's range after the run says which
    /// figure the walk tested.
    /// </summary>
    private static void SitRangesSeatSection(
        StringBuilder sb, string section, bool yengine, Vector3 stander)
    {
        using var h = SitRangesHarness(yengine, false);
        var part = SitRangesPrim(h, SitRangesSeatName, SitRangesSeatId, SitRangesAt);
        // The seat, as Text.cs 535's rig sets one: active, at an offset the
        // part holds and an identity orientation, so `IsSitTargetSet` is true
        // and `SitTargetAvatar` is the nil key and `FindNextAvailableSitTarget`
        // (3438-3450) answers this part.
        part.SetSitTarget(true, SitRangesSeatOffset, Quaternion.Identity);
        Require(part.IsSitTargetSet, "the seat part has no sit target after SetSitTarget");
        Require(
            part.SitTargetAvatar == UUID.Zero,
            "the seat part's sit target is taken before the run: " + part.SitTargetAvatar);

        UUID item = h.RezScriptInto(part, SitRangesSeatSource);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count == 1 && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException(
                $"the {section} script did not say its range: " + h.Diagnose(item)
                + h.StatusOf(item) + DiagnoseLoader(h.Loader, item));
        tap.PumpFor(TimeSpan.FromMilliseconds(200));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException($"the {section} script is " + h.RunStateOf(item));
        float stored = part.SitActiveRange;
        Require(
            stored == SitRangesRange,
            $"the {section} script stored {stored.ToString("R", CultureInfo.InvariantCulture)}, not the range the section aims at");

        var client = Viewer(h, SitRangesAgent, stander);
        var sp = h.Scene.GetScenePresence(SitRangesAgent);
        Require(sp != null, $"the {section} presence is not in the scene after the run");
        Require(!sp.IsSitting, $"the {section} presence is seated before the attempt");

        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(SitRangesSeatSource))));
        Line(sb, "seat " + part.UUID + " at " + V(part.AbsolutePosition)
             + " target " + V(part.SitTargetPosition) + " " + RotQuad(part.SitTargetOrientation)
             + " range " + F(stored));
        Line(sb, "stander " + SitRangesAgent + " at " + V(stander)
             + " distance-squared " + F(Vector3.DistanceSquared(sp.AbsolutePosition, part.AbsolutePosition)));
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "seated before " + sp.IsSitting);
        // The door the viewer's own manual sit reaches: 3569-3604, which walks
        // to SendSitResponse 3483 with the module's zero offset and manualSit
        // true, and whose 3489-3498 legs are the range's whole of it.
        sp.HandleAgentRequestSit(client, SitRangesAgent, part.UUID, Vector3.Zero);
        tap.PumpFor(TimeSpan.FromMilliseconds(200));
        Line(sb, "seated after " + sp.IsSitting);
        Line(sb, "seat-part after " + (sp.ParentPart == null ? UUID.Zero : sp.ParentPart.UUID));
        Line(sb, "seat-avatar after " + part.SitTargetAvatar);
        Line(sb, "range after " + F(part.SitActiveRange));
        Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// A harness for every section of this set: the chat throttle's config the
    /// said runs use and the ChatModule that records every llSay, plus the OSSL
    /// section's master switch off in the one section that turns it. The switch
    /// is a config the bodies never read — none of the ten reaches
    /// <c>OsslCheck()</c> — and that is what the section measures.
    /// </summary>
    private static SchedulerHarness SitRangesHarness(bool yengine, bool switchOff)
    {
        var h = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                if (switchOff)
                    cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// One prim in the scene with a pinned name and key at the position the caller
    /// places it at. Built here and not through `SceneHelpers.AddSceneObject`, whose
    /// three-argument overload gives the part `UUID.Random()` (SceneHelpers.cs
    /// 617-619) and this set records its parts' keys on lines; the shape is the
    /// identity-getters set's own prim builder (IdentityGetters.cs 451-472), which
    /// the pin's own committed recording shows reaches the scene and answers at the
    /// position it is given.
    /// </summary>
    private static SceneObjectPart SitRangesPrim(
        SchedulerHarness h, string name, UUID uuid, Vector3 at)
    {
        var part = new SceneObjectPart(
            Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        return part;
    }

    /// <summary>The lone prim the `lone` and `switch-off` sections run on.</summary>
    private static SceneObjectPart SitRangesLonePrim(SchedulerHarness h)
        => SitRangesPrim(h, SitRangesLoneName, SitRangesLoneId, SitRangesAt);

    /// <summary>
    /// The two-prim linkset the two linkset sections run on: one prim each through
    /// `SitRangesPrim` at the root's position and two metres along +X from it, then
    /// linked the way the identity-getters set links its two (476-492), with the
    /// child resolved after the link — the same check for the same reason:
    /// `OnRezScript` resolves the script's host through this very lookup, so a child
    /// the scene no longer resolves would rez into a null host and answer the null
    /// host's answers.
    /// </summary>
    private static (SceneObjectPart Root, SceneObjectPart Child) SitRangesLinkset(SchedulerHarness h)
    {
        var root = SitRangesPrim(h, SitRangesRootName, SitRangesRootId, SitRangesAt);
        var child = SitRangesPrim(
            h, SitRangesChildName, SitRangesChildId, SitRangesAt + SitRangesChildOffset);
        root.ParentGroup.LinkToGroup(child.ParentGroup);
        Require(
            child.ParentGroup == root.ParentGroup && root.ParentGroup.PrimCount == 2,
            "the linkset is not two prims in one group: " + root.ParentGroup.PrimCount);
        // The link number is a part's, not its group's, and the root's own part is
        // what `m_host` is when the script runs in the root.
        Require(
            root.LinkNum == 1 && child.LinkNum == 2,
            "the link numbers are not 1 and 2: root " + root.LinkNum + ", child " + child.LinkNum);
        Require(
            h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        return (root, child);
    }

    /// <summary>
    /// One section's run: rez <paramref name="source"/> into <paramref
    /// name="part"/>, pump until it said every case and waits, and return the
    /// lines. The run fails loudly unless the script settled on every case and
    /// said on no channel but 0, so a case that threw mid-run leaves no file.
    /// </summary>
    private static (UUID Item, List<(int Channel, string Message)> Said) SitRangesRun(
        SchedulerHarness h, SceneObjectPart part, string source, int cases)
    {
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= cases && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException(
                $"the sit-ranges script did not say every case: {h.Diagnose(item)} "
                + h.StatusOf(item) + DiagnoseLoader(h.Loader, item));
        // A fixed window after it, as the prim-params run takes, so a line that
        // comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the sit-ranges script is " + h.RunStateOf(item));
        foreach (var (channel, _) in h.SaidOn)
            if (channel != 0)
                throw new InvalidOperationException("the sit-ranges script said on channel " + channel);
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != cases)
            throw new InvalidOperationException(
                $"the sit-ranges run said {said.ToString(CultureInfo.InvariantCulture)} "
                + "channel-0 lines, not " + cases.ToString(CultureInfo.InvariantCulture));
        // The script is Waiting and not Killed: with the master switch off the
        // ten bodies still run, so a kill here would be the gate's and not the
        // row's, and this section exists to say there is no gate.
        Require(!h.RunStateOf(item).Contains("Killed"), "the sit-ranges script was killed");
        return (item, h.SaidOn.ToList());
    }

    /// <summary>One part's five readable facts, before the run or after it.</summary>
    private static (float Range, Vector3 Stand, Vector3 SitPos, Quaternion SitRot, bool SitSet) SitRangesRead(
        SceneObjectPart part)
        => (part.SitActiveRange, part.StandOffset, part.SitTargetPosition,
            part.SitTargetOrientation, part.IsSitTargetSet);

    /// <summary>
    /// One part's six facts on the section's tag, grouped by owner and not by
    /// declaration order: the two this row writes (`SceneObjectPart.cs` 1469 and
    /// 1470), then the three Q479 owns (the orientation at 1390, the position at
    /// 1403, the bit at 159), then the sit-target avatar at 1619. The last two
    /// of the Q479 three print position before orientation, which reverses the
    /// order just given and follows the two getters' own, `osGetSitTargetPos` at
    /// 11930 before `osGetSitTargetRot` at 11933.
    /// The first four lines carry a before half and an after half; `sit-set` and
    /// `sit-target-avatar` carry the after half alone, because the ten move
    /// neither and a before half would be a line the run cannot differ on. The
    /// sit-target pair is recorded so the file says the two getters answered a
    /// part no writer of this row touched, and `sit-set` so a reader does not
    /// take the nil vector for an answer about a target that was never set.
    /// `SitRangesRead` yields five of the six; the avatar is read off the part at
    /// the last line.
    /// </summary>
    private static void SitRangesWriteFacts(
        StringBuilder sb, string tag, SceneObjectPart part,
        (float Range, Vector3 Stand, Vector3 SitPos, Quaternion SitRot, bool SitSet) before)
    {
        var after = SitRangesRead(part);
        Line(sb, tag + "-range before " + F(before.Range) + " after " + F(after.Range));
        Line(sb, tag + "-stand before " + V(before.Stand) + " after " + V(after.Stand));
        Line(sb, tag + "-sit-pos before " + V(before.SitPos) + " after " + V(after.SitPos));
        Line(sb, tag + "-sit-rot before " + RotQuad(before.SitRot) + " after " + RotQuad(after.SitRot));
        Line(sb, tag + "-sit-set " + (after.SitSet ? "set" : "clear"));
        Line(sb, tag + "-sit-target-avatar after " + part.SitTargetAvatar);
    }

    /// <summary>One section's said lines in the order they fired, each with its
    /// channel and the hex of its message's UTF-8 bytes, as the other sets' are.</summary>
    private static void SitRangesWriteSaid(
        StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
    }
}