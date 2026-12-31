// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q504 (P4.G12.7d), the physics, sit and behaviour rules of the prim-params walk.
//
// What the recording holds, and how its lines read:
//
//   pin <revision>                the pin the run was taken against.
//   section <name>                one section's lines follow. Three sections run
//                                 the same script on three hosts: `box`, a lone
//                                 prim with the script in it; `linkset-root`, a
//                                 two-prim linkset with the script in the root;
//                                 and `linkset-child`, the same two prims with the
//                                 script in the child. The three placements are
//                                 the row's own care point — every rule is set and
//                                 read on the root, on a child and through a link
//                                 number that names several.
//   engine <name>                 the engine the section ran on.
//   script <sha256>               the SHA-256 of the section's script, hex.
//   said <channel> <hex>          one llSay or one ShoutError, in the order the
//                                 pin spoke them, the message as UTF-8 hex. A
//                                 channel-0 line carries `"name " + answer`, the
//                                 name being the case below. Channel 2147483647 is
//                                 DEBUG_CHANNEL: the walk's two shout stops, which
//                                 no script can listen on and which the recording
//                                 keeps because the text is the pin's.
//   <part>-flags after <hex>      the stored flag word the section left, hex.
//   <part>-<field> after <value>  one stored field of the section's last part, in
//                                 the clear: the reads the script cannot make of a
//                                 part that is not its host, and the bit-exact
//                                 reads of the four material floats and the
//                                 damage. `<part>` is `box`, `root` or `child`.
//
// The answer of every case is rendered by the shared `R` (Sort.cs): the entry
// count, then `|type:value` per entry, the type being LSL's own (1 integer,
// 2 float, 5 vector, 6 rotation) and the float and vector exact through `F` and
// `V` (Program.cs). The type is what tells the two no-op reads apart —
// PRIM_CAST_SHADOWS answers the integer 0 and PRIM_HEALTH answers the float 0.0
// — so a port that answers the right number with the wrong type is a difference
// here and not only in a rendering.
//
// All fifteen of the row's rules are recorded. The two the first pass left out
// are here from Q504's fourth pass: PRIM_OMEGA (32), whose read answers the
// pin's unsaved `s_primOmegas` table and whose write is the only one of the
// fifteen that reaches a part's angular velocity, and PRIM_COLLISION_SOUND (53),
// whose write resolves a key or a sound's name in the prim's own inventory.
// Two reaches of those two are ported and no case here witnesses either: the
// miss shout of `PrimSetCollisionSound` (9895-9899), the answer carrying every
// line the walk met in the order it met them, and the child's scheduled full
// update (`SceneObjectPart.cs` 5495-5501), a packet being neither a said line
// nor a stored column. No case here reaches the miss and none of the six
// collision-sound cases could: four pass a parseable key, `cs-suppress` passes
// the empty name that 9879-9880 answers with `invalidCollisionSoundUUID` and
// not a shout — which `PrimCollisionSound`'s read (9909-9914) then prints as
// NULL_KEY, so the case witnesses the suppress branch and not a resolution —
// and `bad-cs-num` passes a number the rule's `is not string` (8291) refuses
// before the body runs. Two are not ported at all: the physical-actor branch of
// `PrimTargetOmega` (11220-11222), which no harness prim takes, and
// `aggregateScriptEvents`'s group-root branch and the declared-event mask it
// rebuilds, whose copy TB458 records. docs/found/Q504.md names each. The physics
// actor a shape write rebuilds is still outside this recording, as D147 puts it.

using System.Security.Cryptography;
using System.Text;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PrimParamsPhysicsSitSet : RecordingSet
    {
        public override string Name => "prim-params-physics-sit";

        public override string Record(string revision, bool yengine) =>
            RunPrimParamsPhysicsSit(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("prim-params-physics-sit.lsl", PrimParamsPhysicsSitScript),
                ("prim-params-physics-sit-cases.txt", CasesText(PPSCases)),
            };
    }

    // ── The placements (Q504, the P4.G12.7d row) ────────────────────────────────

    // Every constant carries a `PPS` prefix because every set is one partial
    // class: an unprefixed name collides with another set's.

    /// <summary>The box prim's placement and the linkset root's, at a
    /// region-centre position the run stays inside.</summary>
    private static readonly Vector3 PPSAt = new(128f, 128f, 30f);

    /// <summary>The linkset root's turn before the run — 180 degrees about Z,
    /// exact in float — so a child's world position leaves the root's +X side
    /// and a rotation the child carries is distinguishable from one written on
    /// the root.</summary>
    private static readonly Quaternion PPSRootRot = new(0f, 0f, 1f, 0f);

    /// <summary>The child's offset before the run.</summary>
    private static readonly Vector3 PPSChildOffset = new(4f, 0f, 0f);

    /// <summary>The box prim's name before the run.</summary>
    private const string PPSPrimName = "PPSPrim";

    /// <summary>A sound key the set's inventory holds nothing for, written out as
    /// the quoted text PRIM_COLLISION_SOUND's name is read from. The rule takes
    /// the text a key carries rather than the key, so the case spells it as an LSL
    /// string literal and the recording carries one resolution path — the parse,
    /// not the inventory scan — on every placement. A sound item named in a
    /// script's own inventory would be a second path and a fourth fixture
    /// dependency; the scan is exercised by nothing here and its absence is
    /// recorded in the note.</summary>
    private const string PPCSSoundKey = "\"9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35\"";

    // ── The cases (Q504, the P4.G12.7d row) ─────────────────────────────────────

    /// <summary>One case per line the script says on channel 0, in the order
    /// they run. The reads come first so the recording carries what a fresh prim
    /// answers, then the writes each followed by the read of the rule it wrote,
    /// then the wrong-type cases, then the walk's two stops, then the link
    /// selectors.</summary>
    private static readonly (string Name, string Expr)[] PPSCases =
    {
        // The fifteen reads before any write. `read-31` is the rule with no
        // getter case in the pin, so it answers an empty list. `read-32` and
        // `read-53` are the two the first pass left out: a fresh prim's omega is
        // the scene's zero angular velocity read through `PrimOmega`'s else
        // branch — the zero vector, 0.0 and a gain of 0.0 — and a fresh prim's
        // collision sound is the zero key at volume 0.0.
        ("read-3", "R1(3)"),
        ("read-4", "R1(4)"),
        ("read-5", "R1(5)"),
        ("read-24", "R1(24)"),
        ("read-30", "R1(30)"),
        ("read-31", "R1(31)"),
        ("read-32", "R3([32])"),
        ("read-39", "R1(39)"),
        ("read-40", "R1(40)"),
        ("read-41", "R3([41])"),
        ("read-43", "R1(43)"),
        ("read-50", "R1(50)"),
        ("read-51", "R3([51])"),
        ("read-52", "R1(52)"),
        ("read-53", "R3([53])"),
        // The object-wide three: physics, temporary-on-rez and phantom. Each
        // write is followed by its own read, and the fourth group writes all
        // three at once to witness that they leave one another standing.
        ("w-3-on", "WI(3, 1)"),
        ("w-3-off", "WI(3, 0)"),
        ("w-4-on", "WI(4, 1)"),
        ("w-5-on", "WI(5, 1)"),
        ("w-3-on-again", "WI(3, 1)"),
        ("w-all-three", "AllThree()"),
        // PRIM_CAST_SHADOWS is a no-op that reads no values, and PRIM_HEALTH
        // accepts a float and drops it. Both reads answer the pin's literal
        // whatever was written, and the types differ: 24 answers an integer and
        // 52 a float.
        ("w-24", "WI(24, 1)"),
        ("w-52", "HM(0.75)"),
        // The physics shape type: convex is admitted on any prim, and none is
        // refused on the root and admitted on a child — which is the one rule
        // here whose answer depends on the placement.
        ("w-30-convex", "WI(30, 2)"),
        ("w-30-prim", "WI(30, 0)"),
        ("w-30-none", "WI(30, 1)"),
        ("w-30-unchanged", "WI(30, 0)"),
        // The material rule's mask: all four bits, then one bit alone, so the
        // recording shows the three the mask did not name standing. The single
        // bit case is named `w-31-friction` after the bit it was written for,
        // but mask 4 is `SlConst.cs` 64's RESTITUTION and not FRICTION, which
        // is 2, so the case moves restitution from 0.625 to 0.125 and leaves
        // friction standing at the 0.375 `w-31-all` stored; the 0.25 it passes
        // for friction, and its 9.0 for density and 0.5 for gravity, are all
        // dropped by the mask, and the read of the case answers the four
        // `llGetPhysicsMaterial` gives rather than the rule's own, which is
        // empty. The name is the recording's and the case file's and the
        // fixture's stem, so renaming it would mean regenerating every set
        // against a fresh run of the pin; the fact is carried here and in
        // docs/found/Q504.md instead.
        ("w-31-all", "WM(15, 1.25, 0.375, 0.625, 1.5)"),
        ("w-31-friction", "WM(4, 9.0, 0.25, 0.125, 0.5)"),
        // The two sit bits and the sit flags, whose stored two bits the read
        // answers beside the three it derives.
        ("w-39-on", "WI(39, 1)"),
        ("w-40-on", "WI(40, 1)"),
        ("w-50-bits", "WI(50, 48)"),
        ("w-50-clear", "WI(50, 0)"),
        // The click action. PAY reverts to NONE here, Ferroan carrying no
        // declared-event mask for the pin's HasMoneyEvent to read; the read
        // answers the byte the part stores.
        ("w-43-touch", "WI(43, 1)"),
        ("w-43-pay", "WI(43, 3)"),
        ("w-43-drag", "WI(43, 4)"),
        // The sit target: set, cleared, set explicitly active at a zero offset
        // with a zero-length rotation, clamped, and given a rotation whose
        // length sits between `NormalizedRot`'s 1e-6 and the 1e-3 the sibling
        // `Quaternion.Normalize` path refuses on — the two answer that length
        // differently, and `PrimSetSitTarget` 4063 calls `NormalizedRot`
        // (docs/found/Q504.md carries the pair).
        ("st-set", "ST(1, <0.5, 0.0, 0.25>, PPSSitRotLiteral)"),
        ("st-clear", "ST(0, <0.5, 0.0, 0.25>, PPSSitRotLiteral)"),
        ("st-zero-active", "ST(1, <0.0, 0.0, 0.0>, <0.0, 0.0, 0.0, 0.0>)"),
        ("st-clamp", "ST(1, PPSSitFarLiteral, <0.0, 0.0, 0.0, 1.0>)"),
        ("st-short-rot", "ST(1, <0.5, 0.0, 0.25>, <0.0001, 0.0, 0.0, 0.0>)"),
        // The damage: the clamp's three regions, and an integer amount, which
        // the pin's PrimFloat takes as a float.
        ("dm-set", "DM(25.0, 0)"),
        ("dm-high", "DM(250.0, 0)"),
        ("dm-low", "DM(-5.0, 0)"),
        ("dm-int", "DM(3, 0)"),
        // The damage case the review's FIX 3 named: an amount that is not a
        // number at all. `llSqrt(-1.0)` is NaN in LSL, `Math.Clamp(NaN, 0f, 100f)`
        // is NaN (`PrimSetDamage` 6712 stores it and the group's `Damage` keeps
        // it), and `PrimDamage`'s `Math.Max(0f, NaN)` is NaN rather than the 0.0
        // a float maximum that answers the other operand would give — measured
        // under .NET 10.0.15 on 27 December 2026, the runtime the oracle builds
        // against. The read answers the NaN and the generic type, and the
        // recording's `-damage` line carries the same NaN for the part.
        ("dm-nan", "DMNan()"),
        // The two rules the first pass left out. PRIM_OMEGA's write is the only
        // one of the fifteen that reaches a part's angular velocity, and its
        // read answers the write's own axis, spin rate and gain while the prim
        // still spins from it: a unit axis at a gain of 3 reads back the axis,
        // the rate and the 3; an axis of length 3 reads back the normalised axis
        // and the rate times that length, which a read off the scene's angular
        // velocity alone would give the same axis and rate but a gain of 1; a
        // negative rate reads back the axis it was given and the negative rate,
        // since PrimOmega (11244-11257) divides the stored axis by its own
        // length and scales the stored rate by that length, and the omega read
        // off the part there is <0,0,-2>, which normalised instead would answer
        // <0,0,-1> at a rate of 2; and a gain of 0 stops the spin, which leaves
        // the stored axis standing where the scene's zero vector would answer
        // the zero vector.
        ("om-unit", "OM(<0.0, 0.0, 1.0>, 2.0, 3.0)"),
        ("om-long-axis", "OM(<3.0, 0.0, 0.0>, 2.0, 0.5)"),
        ("om-neg-rate", "OM(<0.0, 0.0, 1.0>, -2.0, 0.5)"),
        ("om-stop", "OM(<1.0, 0.0, 0.0>, 5.0, 0.0)"),
        // PRIM_COLLISION_SOUND's three resolutions and its clamp: a key that
        // parses, the zero key, and the empty string SL reads as "suppress",
        // which stores the scene's all-ones key and derives the type -1 the
        // read then answers as NULL_KEY. The last writes the clamp's far side,
        // 5.0 held to 1.0.
        ("cs-key", "CS(PPCSoundKeyLiteral, 0.5)"),
        ("cs-zero", "CS(\"00000000-0000-0000-0000-000000000000\", 0.0)"),
        ("cs-suppress", "CS(\"\", 1.0)"),
        ("cs-clamp", "CS(PPCSoundKeyLiteral, 5.0)"),
        // The wrong types. Each names a value the pin's pattern test refuses,
        // and each is followed by the read of the rule it named: the rule is
        // skipped, the walk goes on, and the part keeps what it had.
        ("bad-flag-str", "BadFlagStr()"),
        ("bad-shape-str", "BadShapeStr()"),
        ("bad-click-str", "BadClickStr()"),
        ("bad-sittarget-vec", "BadSitTargetVec()"),
        ("bad-damage-str", "BadDamageStr()"),
        ("bad-damage-type", "BadDamageType()"),
        ("bad-material-str", "BadMaterialStr()"),
        // The two new rules' refusals. PRIM_OMEGA's axis is the pin's
        // `is not Vector3` and its two rates go through a `try`/`catch` around
        // `Convert.ToDouble`, so a string refuses the rule; PRIM_COLLISION_SOUND's
        // name is the pin's `is not string`, and a float that reads as a number
        // is not one. Each leaves the part where the case before it put it, and
        // the read of the rule shows that: the omega still answers the stop above
        // and the collision sound still answers the clamp's key.
        ("bad-omega-str", "BadOmegaStr()"),
        ("bad-cs-num", "BadCollisionSoundNum()"),
        // What was applied before the refusal: allow-unsit applies, the
        // scripted-only rule after it is skipped for a string, and the click
        // action after that applies. The three reads tell the three apart.
        ("applied-before", "AppliedBefore()"),
        // The walk's two stops. A non-integer rule code and an unknown rule
        // number each shout once on DEBUG_CHANNEL and end the walk, so the rule
        // after the stop never runs and the part keeps its earlier write.
        ("stop-nonint", "StopNonInt()"),
        ("stop-unknown", "StopUnknownAfter()"),
        // The link selectors: -1 names every prim in the group, 2 names the
        // child alone, and the read of the host beside the read of link 2 tells
        // a selector that wrote the host from one that did not.
        ("link-set", "LinkSet()"),
        ("link-child", "LinkChild()"),
        ("link-child-shape", "LinkChildShape()"),
        ("link-set-shape", "LinkSetShape()"),
        // The two new rules across a selection. -1 names every prim in the
        // group, and each of the two stores per prim: the omega on the prim the
        // script names and not on the root, and the collision sound on each part's
        // own columns. The host's read and link 2's read tell the two apart in
        // the two linkset sections and answer the same part in the box section,
        // where link 2 names nothing.
        ("link-omega", "LinkOmega()"),
        ("link-collision", "LinkCollision()"),
    };

    // ── The script ──────────────────────────────────────────────────────────────

    /// <summary>The script's own functions: the two read renderers, the four
    /// typed writers, the seven wrong-type cases, the two walk stops and the four
    /// link selectors. Every name is this set's own, because the script is one
    /// file and the engine compiles it alone.</summary>
    private const string PPSHelpers =
        "string R1(integer c)\n{\n    return R(llGetPrimitiveParams([c]));\n}\n\n"
        + "string R3(list r)\n{\n    return R(llGetPrimitiveParams(r));\n}\n\n"
        + "string RL(integer l, list r)\n{\n    return R(llGetLinkPrimitiveParams(l, r));\n}\n\n"
        // The integer-valued rules: the walk's length for each is one, and the
        // pin's test is `is not int`, so an integer is the only value that
        // reaches the rule.
        + "string WI(integer c, integer v)\n{\n    llSetPrimitiveParams([c, v]);\n    return R1(c);\n}\n\n"
        // The material rule's five values, in the rule's own order — mask,
        // density, friction, restitution, gravity — which is not the order
        // llSetPhysicsMaterial takes. The read-back is llGetPhysicsMaterial's
        // four, because the rule has no getter case of its own.
        + "string WM(integer mask, float d, float f, float r, float g)\n"
        + "{\n    llSetPrimitiveParams([31, mask, d, f, r, g]);\n    return R(llGetPhysicsMaterial());\n}\n\n"
        // The health rule takes a float and drops it; the read is the pin's
        // literal, not the value written.
        + "string HM(float h)\n{\n    llSetPrimitiveParams([52, h]);\n    return R1(52);\n}\n\n"
        // The sit target's three values and the damage's two.
        + "string ST(integer a, vector o, rotation q)\n"
        + "{\n    llSetPrimitiveParams([41, a, o, q]);\n    return R3([41]);\n}\n\n"
        + "string DM(float d, integer t)\n{\n    llSetPrimitiveParams([51, d, t]);\n    return R3([51]);\n}\n\n"
        // The review's FIX 3 case: an amount that is not a number. `llSqrt` of a
        // negative is NaN, `PrimSetDamage`'s `Math.Clamp` lets it through and
        // `PrimDamage`'s `Math.Max(0f, NaN)` answers it rather than the other
        // operand, so the read carries the NaN and the generic type.
        + "string DMNan()\n{\n    llSetPrimitiveParams([51, llSqrt(-1.0), 0]);\n    return R3([51]);\n}\n\n"
        // The two rules the first pass left out. PRIM_OMEGA's three values are
        // the axis, the spin rate and the gain in the rule's own order, and its
        // read answers the write's own three while the prim still spins from it.
        + "string OM(vector a, float s, float g)\n{\n    llSetPrimitiveParams([32, a, s, g]);\n    return R3([32]);\n}\n\n"
        // PRIM_COLLISION_SOUND's name and volume. The name is the pin's
        // `is not string`, so a key goes in as the text the key carries.
        + "string CS(string k, float v)\n{\n    llSetPrimitiveParams([53, k, v]);\n    return R3([53]);\n}\n\n"
        + "string BadOmegaStr()\n{\n    llSetPrimitiveParams([32, \"x\", 1.0, 1.0]);\n    return R3([32]);\n}\n\n"
        + "string BadCollisionSoundNum()\n{\n    llSetPrimitiveParams([53, 5.0, 0.5]);\n    return R3([53]);\n}\n\n"
        // The wrong types. `PrimFloat` is strict — it names float, double and
        // int and refuses everything else, a string that parses included — and
        // it refuses two of the seven, the damage's amount and the material's
        // density; the other five are the pin's own `is not` patterns over the
        // rule's values. Each refuses its rule and the walk goes on.
        + "string AllThree()\n{\n    llSetPrimitiveParams([3, 1, 4, 0, 5, 0]);\n    return R3([3, 4, 5]);\n}\n\n"
        + "string BadFlagStr()\n{\n    llSetPrimitiveParams([39, \"x\"]);\n    return R1(39);\n}\n\n"
        + "string BadShapeStr()\n{\n    llSetPrimitiveParams([30, \"x\"]);\n    return R1(30);\n}\n\n"
        + "string BadClickStr()\n{\n    llSetPrimitiveParams([43, \"x\"]);\n    return R1(43);\n}\n\n"
        // The sit target's offset is a string here, not a two-component vector:
        // `<1.0, 2.0>` is not an LSL vector literal at all and the pin's compiler
        // rejects the script before any of it runs, so the wrong type has to be a
        // type the list can hold. A string is the one the other six cases use and
        // the one no coercion turns into a vector.
        + "string BadSitTargetVec()\n"
        + "{\n    llSetPrimitiveParams([41, 1, \"not a vector\", <0.0, 0.0, 0.0, 1.0>]);\n    return R3([41]);\n}\n\n"
        + "string BadDamageStr()\n{\n    llSetPrimitiveParams([51, \"5.0\", 0]);\n    return R3([51]);\n}\n\n"
        + "string BadDamageType()\n{\n    llSetPrimitiveParams([51, 5.0, \"x\"]);\n    return R3([51]);\n}\n\n"
        + "string BadMaterialStr()\n"
        + "{\n    llSetPrimitiveParams([31, 15, \"x\", 0.4, 0.6, 1.5]);\n    return R(llGetPhysicsMaterial());\n}\n\n"
        // What was applied before a refusal, and the two walk stops. The stop
        // cases each shout once on DEBUG_CHANNEL, which is the only channel the
        // run shouts on.
        + "string AppliedBefore()\n"
        + "{\n    llSetPrimitiveParams([39, 1, 40, \"x\", 43, 3]);\n"
        + "    return R1(39) + \" / \" + R1(40) + \" / \" + R1(43);\n}\n\n"
        + "string StopNonInt()\n"
        + "{\n    llSetPrimitiveParams([<1.0, 0.0, 0.0>, 39, 1]);\n    return R1(39);\n}\n\n"
        + "string StopUnknownAfter()\n"
        + "{\n    llSetPrimitiveParams([39, 1, 8888, 43, 3]);\n"
        + "    return R1(39) + \" / \" + R1(43);\n}\n\n"
        // The link selectors. -1 is LINK_SET, every prim in the group including
        // the host's own; 2 is the child alone, which in the box section names
        // nothing and writes nothing.
        + "string LinkSet()\n"
        + "{\n    llSetLinkPrimitiveParams(-1, [39, 1, 50, 48]);\n"
        + "    return R1(39) + \" / \" + R1(50);\n}\n\n"
        + "string LinkChild()\n"
        + "{\n    llSetLinkPrimitiveParams(2, [39, 0, 41, 1, <0.0, 1.0, 0.0>, <0.0, 0.0, 0.0, 1.0>]);\n"
        + "    return RL(2, [39, 41]) + \" / \" + R1(39);\n}\n\n"
        + "string LinkChildShape()\n"
        + "{\n    llSetLinkPrimitiveParams(2, [30, 1]);\n    return RL(2, [30]);\n}\n\n"
        + "string LinkSetShape()\n"
        + "{\n    llSetLinkPrimitiveParams(-1, [30, 2]);\n"
        + "    return R1(30) + \" / \" + RL(2, [30]);\n}\n\n"
        // The two new rules on a multi-part selection. -1 writes the host and the
        // child, and each answer is that prim's own: PRIM_OMEGA's store is keyed
        // by the part and PRIM_COLLISION_SOUND's three columns are per part, so a
        // set-wide write is two writes and the read after it tells them apart.
        + "string LinkOmega()\n"
        + "{\n    llSetLinkPrimitiveParams(-1, [32, <0.0, 1.0, 0.0>, 1.0, 2.0]);\n"
        + "    return R3([32]) + \" / \" + RL(2, [32]);\n}\n\n"
        + "string LinkCollision()\n"
        + "{\n    llSetLinkPrimitiveParams(-1, [53, " + PPCSSoundKey + ", 0.25]);\n"
        + "    return R3([53]) + \" / \" + RL(2, [53]);\n}\n\n";

    /// <summary>The script: the exact-text functions, the list renderers, this
    /// set's helpers and the two literals the sit-target cases name, then one
    /// llSay line per case in list order.</summary>
    private static string PrimParamsPhysicsSitScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(RenderList);
            sb.Append(PPSHelpers);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, expr) in PPSCases)
            {
                sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(PPSLiteral(expr)).Append(");\n");
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    /// <summary>The literals a case names by name: the sit rotation, the far
    /// offset and the sound key. They are written out here rather than inlined in
    /// the case table so the table reads as the shape of the run and the exact
    /// floats and the one key stay in one place.</summary>
    private static string PPSLiteral(string expr) =>
        expr
            .Replace("PPSSitRotLiteral", "<0.0, 0.0, 0.70710678, 0.70710678>")
            .Replace("PPSSitFarLiteral", "<400.0, -400.0, 350.0>")
            .Replace("PPCSoundKeyLiteral", PPCSSoundKey);

    // ── The run ─────────────────────────────────────────────────────────────────

    /// <summary>The three sections, one harness each: the lone prim, the
    /// linkset with the script in the group's root, and the same linkset with
    /// the script in its child. Every section is the same script on a different
    /// host, so the sections' answers tell the three placements apart by name,
    /// and the one rule whose answer depends on the placement — PRIM_PHYSICS_SHAPE_TYPE's
    /// refusal of none on the root — shows in `root` and not in `child`.</summary>
    private static string RunPrimParamsPhysicsSit(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(PrimParamsPhysicsSitScript)));

        // ── box: the lone prim, the script in it ──
        using (var h = PPSHarness(yengine))
        {
            var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = PPSPrimName,
                UUID = Source,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PPSAt;
            var said = RunPPSSection(h, part);
            Line(sb, "section box");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            WritePPSSaid(sb, said);
            WritePPSScene(sb, "box", part, group);
        }

        // ── linkset-root: the script in the group's root ──
        using (var h = PPSHarness(yengine))
        {
            var (root, child) = AddPPSLinkset(h);
            var said = RunPPSSection(h, root.RootPart);
            Line(sb, "section linkset-root");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            WritePPSSaid(sb, said);
            WritePPSScene(sb, "root", root.RootPart, root);
            WritePPSScene(sb, "child", child, root);
        }

        // ── linkset-child: the same two prims, the script in the child ──
        using (var h = PPSHarness(yengine))
        {
            var (root, child) = AddPPSLinkset(h);
            var said = RunPPSSection(h, child);
            Line(sb, "section linkset-child");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            WritePPSSaid(sb, said);
            WritePPSScene(sb, "root", root.RootPart, root);
            WritePPSScene(sb, "child", child, root);
        }

        return sb.ToString();
    }

    /// <summary>The two-prim linkset the two linkset sections run on, linked
    /// through the region's own path as the position and colour runs' are, with
    /// the root turned 180 degrees about Z and the child offset from it, and the
    /// child resolved after the link: `OnRezScript` resolves the script's host
    /// through this very lookup, so a child the scene no longer resolves would
    /// rez into a null host and answer the null host's answers.</summary>
    private static (SceneObjectGroup Root, SceneObjectPart Child) AddPPSLinkset(SchedulerHarness h)
    {
        var root = SceneHelpers.AddSceneObject(h.Scene, "PPSRoot", Owner);
        var childGroup = SceneHelpers.AddSceneObject(h.Scene, "PPSChild", Owner);
        var child = childGroup.RootPart;
        root.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        root.AbsolutePosition = PPSAt;
        root.RootPart.UpdateRotation(PPSRootRot);
        child.OffsetPosition = PPSChildOffset;
        return (root, child);
    }

    /// <summary>One part's stored state after its run, as the scene holds it:
    /// the flag word in hex, the three sit properties and the sit target's three
    /// fields, the shape type and the click action, the four material floats in
    /// `llGetPhysicsMaterial`'s order, and the group's damage. These are the
    /// reads the script cannot make of a part that is not its host, and the ones
    /// a rule's write leaves where the read of the rule itself cannot show them:
    /// PRIM_CAST_SHADOWS and PRIM_HEALTH answer the pin's literal whatever the
    /// part holds, so the flag word is the only read that shows what the three
    /// object-wide rules stored, and PRIM_DAMAGE stores on the group's root, so
    /// both parts of a linkset answer the same damage from either section.
    /// The flag word has one contaminated case. The collision-sound rule ends at
    /// part.aggregateScriptEvents(), and on a group root that reaches
    /// SceneObjectGroup.aggregateScriptEvents (3078-3086), which writes the
    /// root's effective word onto every part that is not the root; the effective
    /// word carries InventoryEmpty when the root's own inventory is empty
    /// (SceneObjectPart.cs 2646-2650), so linkset-child records 00000801 for a
    /// child that holds the group's only script. Ferroan does not reproduce the
    /// copy (TB458) and its replay allows that one bit on that one part.</summary>
    private static void WritePPSScene(StringBuilder sb, string what, SceneObjectPart part, SceneObjectGroup group)
    {
        Line(sb, what + "-flags after " + ((uint)part.Flags).ToString("X8"));
        Line(sb, what + "-allowunsit after " + (part.AllowUnsit ? 1 : 0));
        Line(sb, what + "-scriptedsitonly after " + (part.ScriptedSitOnly ? 1 : 0));
        Line(sb, what + "-sitflags after " + part.SitFlagsStored);
        Line(sb, what + "-sittarget-set after " + (part.IsSitTargetSet ? 1 : 0));
        Line(sb, what + "-sittarget-pos after " + V(part.SitTargetPosition));
        Line(sb, what + "-sittarget-rot after " + RotQuad(part.SitTargetOrientation));
        Line(sb, what + "-shape after " + part.PhysicsShapeType);
        Line(sb, what + "-clickaction after " + part.ClickAction);
        Line(sb, what + "-material after "
            + F(part.GravityModifier) + " " + F(part.Restitution) + " "
            + F(part.Friction) + " " + F(part.Density));
        Line(sb, what + "-damage after " + F(group.Damage));
        // Q504's second pass. The three collision-sound fields are the part's own
        // and the pin writes all three from one rule, so all three are recorded;
        // `CollisionSoundType` is `XmlIgnore`d there and carries no column here,
        // which is what makes it worth a line of its own. The angular velocity is
        // the part's, and the unsaved per-prim spin entry the rule's read answers
        // from is witnessed by that read and not by a field.
        Line(sb, what + "-collisionsound after " + part.CollisionSound);
        Line(sb, what + "-collisiontype after " + part.CollisionSoundType);
        Line(sb, what + "-collisionvolume after " + F(part.CollisionSoundVolume));
        Line(sb, what + "-omega after " + V(part.AngularVelocity));
    }

    /// <summary>One section's said lines in the order they fired, each with its
    /// channel: the debug-channel shouts sit beside the case says they belong
    /// to, which is the order the pin spoke them in.</summary>
    private static void WritePPSSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    /// <summary>One section's run: rez the script into <paramref name="part"/>,
    /// pump until it said every case and waits, and return the lines. The run
    /// fails loudly unless the script settled on every case, said on no channel
    /// but the two the cases use, and shouted exactly the two times the walk's
    /// stops shout.</summary>
    private static List<(int Channel, string Message)> RunPPSSection(
        SchedulerHarness h, SceneObjectPart part)
    {
        UUID item = h.RezScriptInto(part, PrimParamsPhysicsSitScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= PPSCases.Length && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException(
                "the physics-sit script did not say every case: "
                + h.Diagnose(item) + h.StatusOf(item) + DiagnoseLoader(h.Loader, item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the physics-sit script is " + h.RunStateOf(item));
        foreach (var (channel, _) in h.SaidOn)
            if (channel != 0 && channel != DebugChannel)
                throw new InvalidOperationException("the physics-sit script said on channel " + channel);
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != PPSCases.Length)
            throw new InvalidOperationException($"the physics-sit run said {said} channel-0 lines, not {PPSCases.Length}");
        int debug = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (debug != 2)
            throw new InvalidOperationException($"the physics-sit run shouted {debug} times, not 2");
        return h.SaidOn.ToList();
    }

    /// <summary>A harness for the physics-sit sections: the chat throttle's
    /// config the said runs use and the ChatModule that records every llSay, as
    /// the prim-params, colour and position sections run on.</summary>
    private static SchedulerHarness PPSHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }
}