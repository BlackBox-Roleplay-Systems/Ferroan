// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// animation.txt: Q476's P4.G9.2 recording — llStartAnimation, llStopAnimation,
// llGetAnimation, llGetAnimationList, llGetAnimationOverride,
// llSetAnimationOverride and llResetAnimationOverride — six sections on one
// script, one harness each. The script is one source for every section (as
// the scale sections are), so the sections' answers tell the six grant states
// of the script's own inventory item apart by name: the pin's permission
// gates read PermsGranter and PermsMask off that item (LSLSystemAPI.cs
// 4752-4782 and 4783-4871 at Pin10), and this rig writes the two fields the
// way the pin's own test rig does (ApiCallRig.Grant,
// AnimationAttachRulesTests.cs 59-64), before the engine's first pump runs
// state_entry — OnRezScript posts the load (PhloxEngine.cs 789 and 826-837),
// so the grant is in place before the script reads it.
//
// - fresh: a new item — the zero granter and the empty mask. Every gated
//   call is the pin's silent branch, and the two reads answer with no grant
//   at all (they check no permission).
// - mask-no-granter: the zero granter and the trigger bit. The granter-zero
//   check comes first (4755, 4787, 4814, 4855), so nothing plays and the
//   override trio stays silent; an implementation that checked the mask
//   alone would shout the trio's refusal here.
// - noted: the granter present and the empty mask. The start and stop stay
//   silent on the missing bit; the override trio is the pin's refusal, with
//   each call's own text (4793, 4819, 4860).
// - trigger: the trigger bit alone. The start and stop run their whole course
//   — a built-in by its UUID text first, while the set does not hold it, so
//   the list after it tells a resolver with the text arm from one without;
//   then by name and as the duplicate, the other built-in, a random UUID text
//   and an unknown name both shouting "Could not find animation" where the
//   gate passed, the inventory animation by name and its duplicate, the stop
//   by key text, the stop of an id nothing holds, and the stop of the default
//   — and the override trio is refused.
// - override: the override bit alone. The start and stop are silent, so every
//   list stays the default; the override trio runs: set by built-in name in
//   both cases (lower case in, the table's name out), by a UUID text the
//   table does not hold, by the inventory animation's name, the not-found
//   refusal storing nothing, the state reset, and the ALL reset clearing
//   every state.
// - granted: both bits. Everything runs, the final map holds the two states
//   the script sets after the ALL reset, and the last start leaves the
//   inventory animation playing, as it does in trigger.
//
// Beside those cases the script runs the pin's UUID.TryParse acceptance
// through the four handlers that parse the key text a script's call
// crossed with - llGetAnimation, llGetAnimationList, llStopAnimation and
// llSetAnimationOverride (LSLSystemAPI.cs 4654 and 4671, the stop form's
// AnimationToStop at 4710-4711 and the set's resolution at 4827) - over
// two tables of fixed spellings: FORMS, the built-in dance1's own text
// spelled the ten ways the entry-type probe table spells it, and AVFORMS,
// the granter's id spelled the same way minus the upper-case row, which an
// all-digit id spells the same as its canonical form. The reads answer
// every AVFORMS spelling in every section - they check no grant: the
// accepted forms the movement name and the default's list, the refused
// ones "" and the empty list. Each stop round starts the built-in, stops it
// by one FORMS spelling and dumps the list, so the accepted spellings take
// the held entry out and the refused ones leave it playing, and a final
// stop after the loop puts the set back to the default alone, as list4
// left it. Each override round sets, reads back and clears one probe state
// by one FORMS spelling, so the accepted spellings answer the table's name
// and the refused ones "" where the pin's set shouts not-found. Where a
// section's gate refuses a round's calls the round still runs, and the
// section records the pin's refusal shouts as its error count.
//
// The recording's lines, per section: the engine, the script hash, the part
// and the granter (the ids the script and the state name), the grant the
// section ran under, the inventory animation's asset and name, then every
// channel-0 say as a `said` line and every DEBUG_CHANNEL shout as an `error`
// line in emission order — the ChatModule records both, and each section's
// two counts are asserted here as the gltf set's are, because Ferroan has
// no frame-side shout channel: the replay compares the says byte for byte
// and holds the pin's error counts as its expectation. Then the animator's
// array entries as `anim <id> <object>` lines (the default first, then the
// others in add order; the sequence numbers are time-based on both servers
// and are not recorded) — the script's last act is a start of the inventory
// animation, so the two granted sections end holding an entry whose object
// id is the part's and the silent four end on the default alone, whose
// object id is the zero UUID. Then the overrides sorted by state, and the
// queue.
//
// The animator entries come from the presence the run left: `Animator.Animations`
// is the set the pin's own `GetAnimationArray` reads, and its `GetArrays`
// carries the object ids the script-added entries name (the pin adds them
// with `m_host.UUID`, the part above). The reads need no grant and no part,
// and every section answers them: a presence that never got an animation
// still holds its default, and the sections' lists tell the granted runs
// from the silent ones.
//
// The grant the section ran under is recorded, not assumed: the `grant` line
// carries the granter and mask the rig wrote, and the replay sets the stored
// item's two fields from it, so the compare runs under the state the pin ran.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class AnimationRecordingSet : RecordingSet
    {
        public override string Name => "animation";

        public override string Record(string revision, bool yengine) => RunAnimation(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("animation.lsl", AnimationScript) };
    }

    // The recording's fixed ids, none of them used by another set (the rule
    // for ids a recording names): the script's part, the granter the reads
    // name and the grants hang off, the inventory animation's asset, and the
    // UUID text the not-found cases use — a random id the table does not
    // hold, which is the pin's own test's case (AnAnimationKeyDoesNotStartAnd
    // ShoutsAnError) with a fixed value.
    private static readonly UUID AnimPart = new("00000000-0000-0000-0000-000047600001");
    private static readonly UUID AnimGranter = new("00000000-0000-0000-0000-000047600002");
    private static readonly UUID AnimWave = new("00000000-0000-0000-0000-000047600003");
    private static readonly UUID AnimMissing = new("00000000-0000-0000-0000-000047600009");
    private const string WaveName = "Q476Wave";
    private static readonly Vector3 AnimGranterAt = new(12.5f, 46f, 23f);

    // The six grant states, in recording order: the section's name, the
    // granter written on the rezzed item, the mask, and the two counts the
    // run must hold — channel-0 says and DEBUG_CHANNEL shouts. The bits are
    // the pin's own constants (SlConst.cs 215 and 221), not copies of their
    // values. The counts are the script's fixed cases, its list dumps and
    // its three acceptance loops: eleven fixed says (the two read cases,
    // the eight override reads and done), seven dump headers — the six list
    // dumps and the entry-type probe dump — and one line per list entry:
    // the probe's ten fixed texts in every section, the silent sections'
    // six lists all holding the default alone, so thirty-four says, and the
    // two granted sections holding the started animations too, so
    // thirty-eight. The reads' acceptance loop adds twenty-two in every
    // section: nine ga lines and the nine gl dumps — four accepted
    // spellings' header-and-entry and five refused spellings' bare header.
    // The stop loop adds twenty in the four sections whose gate refuses it
    // (ten dumps of the default alone) and twenty-five in the two the gate
    // passes (five accepted spellings' one-entry dumps and five refused
    // spellings' two-entry dumps). The override loop adds its ten ovrp
    // reads. So eighty-six says in the silent sections and ninety-five in
    // the two granted. The shouts: the override trio's refusal texts —
    // eight gets, eight sets and two resets — wherever the gate refuses
    // them, the acceptance loops' three calls per spelling refused the same
    // way (thirty more in noted and trigger, whose granter lacks the
    // override bit), the two starts' "Could not find animation" where the
    // gate passed but the name resolved to nothing, and the set's not-found
    // refusal where the trio runs but the name resolves to nothing — the
    // probe loop's five refused spellings each add one there.
    private static readonly (string Name, UUID Granter, int Mask, int Said, int Errors)[] AnimationSections =
    {
        ("fresh", UUID.Zero, 0, 86, 0),
        ("mask-no-granter", UUID.Zero, SlConst.PERMISSION_TRIGGER_ANIMATION, 86, 0),
        ("noted", AnimGranter, 0, 86, 48),
        ("trigger", AnimGranter, SlConst.PERMISSION_TRIGGER_ANIMATION, 95, 50),
        ("override", AnimGranter, SlConst.PERMISSION_OVERRIDE_ANIMATIONS, 86, 6),
        (
            "granted",
            AnimGranter,
            SlConst.PERMISSION_TRIGGER_ANIMATION | SlConst.PERMISSION_OVERRIDE_ANIMATIONS,
            95,
            8
        ),
    };

    // The built-in UUID texts the script's by-text cases name, from the
    // pin's own table (DefaultAvatarAnimations.GetDefaultAnimation), so the
    // script is tied to the table the run reads and not to a copy of it.
    private static string BuiltinText(string name)
        => OpenSim.Region.Framework.Scenes.Animation.DefaultAvatarAnimations
            .GetDefaultAnimation(name)
            .ToString();

    // The acceptance tables' spellings, built from the canonical text rather
    // than copied, so the tables stay tied to what the run reads: the
    // canonical form, the upper-case form, the undashed form, the two
    // space-padded forms, the broken 35-character form, the misplaced dash
    // (the dash at 13 replaced by a hex digit, so a parser that skips that
    // one check still assembles the canonical UUID's own digits), a
    // non-hex digit in place of the first, an interior space in place of the
    // dash at 8, and the empty text — the ten the recording's entry-type
    // probe table already records (UUID.cs 865-885 and 1006-1012).
    private static string[] AcceptanceSpellings(string canonical) => new[]
    {
        canonical,
        canonical.ToUpperInvariant(),
        canonical.Replace("-", string.Empty),
        " " + canonical,
        canonical + " ",
        canonical[..35],
        canonical[..13] + "f" + canonical[14..],
        "g" + canonical[1..],
        canonical[..8] + " " + canonical[9..],
        string.Empty,
    };

    // The stop and override tables: the built-in dance1's own text, so the
    // accepted spellings name an animation the held set and the built-in
    // table both answer, and the refused ones resolve to nothing.
    private static string[] AnimForms => AcceptanceSpellings(BuiltinText("dance1"));

    // The reads' table: the granter's id spelled the same way minus the
    // upper-case row, which for an all-digit id is the canonical row's own
    // text and would carry nothing the canonical row does not. Upper-case
    // acceptance rides the stop and override tables, whose built-in text
    // has letters.
    private static string[] AnimReadForms =>
        AcceptanceSpellings(AnimGranter.ToString()).Where((spelling, index) => index != 1).ToArray();

    // One LSL list literal of the quoted spellings.
    private static string ListLiteral(string[] spellings)
        => string.Join(", ", spellings.Select(spelling => "\"" + spelling + "\""));

    // The one script. The two reads run in both crossing forms: the avatar
    // as a string constant, which Phlox's `string` parameter takes as it is
    // and the engine's `key` parameter converts, and the same id as a
    // `(key)` cast, which the engine compresses (the game-control getters'
    // split, Q505, recorded both forms). The two answers must be one text:
    // a scene_key that rendered the compressed form in another case or
    // without the hyphens would show in anim0k against anim0 in the replay.
    private static string AnimationScript
    {
        get
        {
            var sb = new StringBuilder();
            sb.Append("// Q476 (P4.G9.2): the animation recording script. One source for every\n");
            sb.Append("// section; the section's grant state is what moves the answers. The\n");
            sb.Append("// constants are the recording's fixed ids and the pin table's own texts.\n");
            sb.Append("string AVATAR = \"").Append(AnimGranter).Append("\";\n");
            sb.Append("string DANCE1 = \"").Append(BuiltinText("dance1")).Append("\";\n");
            sb.Append("string DANCE2 = \"").Append(BuiltinText("dance2")).Append("\";\n");
            sb.Append("string MISSING = \"").Append(AnimMissing).Append("\";\n");
            sb.Append("string WAVE = \"").Append(WaveName).Append("\";\n");
            sb.Append("\n");
            sb.Append("// The acceptance tables: the recording's entry-type probe table and the\n");
            sb.Append("// four key-parsing handlers' table, one list of fixed spellings each.\n");
            sb.Append("// FORMS spells the built-in dance1's own text ten ways - the canonical\n");
            sb.Append("// form, upper case, undashed, space-padded on either end, the broken\n");
            sb.Append("// 35-character form, the misplaced dash, a non-hex digit, an interior\n");
            sb.Append("// space and the empty text (UUID.cs 865-885 and 1006-1012) - and runs\n");
            sb.Append("// through the entry-type dump, the stop rounds and the override rounds.\n");
            sb.Append("// AVFORMS spells the granter's id the same way minus the upper-case\n");
            sb.Append("// row, which an all-digit id spells the same as its canonical form, and\n");
            sb.Append("// runs through the two reads.\n");
            sb.Append("list FORMS = [").Append(ListLiteral(AnimForms)).Append("];\n");
            sb.Append("list AVFORMS = [").Append(ListLiteral(AnimReadForms)).Append("];\n");
            sb.Append("\n");
            sb.Append("// Every animation the list holds, as its index, entry type and text:\n");
            sb.Append("// the pin's list holds the UUIDs' strings, and Phlox reports a string\n");
            sb.Append("// that parses as a UUID as type 4, a key, not as 3 (LSLSystemAPI.cs\n");
            sb.Append("// 16127-16129) — the type line carries that sniff, and a port\n");
            sb.Append("// answering 3 for a text entry diverges here. The loop variable is\n");
            sb.Append("// declared ahead of the loop: the pin's grammar takes an expression\n");
            sb.Append("// statement, not a declaration, as a for-initializer (LSL.g4's\n");
            sb.Append("// forStmt; Q505's pin fact).\n");
            sb.Append("integer dump(list l, string tag)\n{\n");
            sb.Append("    integer n = llGetListLength(l);\n");
            sb.Append("    integer i;\n");
            sb.Append("    llSay(0, tag + \" n \" + (string)n);\n");
            sb.Append("    for (i = 0; i < n; i++)\n");
            sb.Append("        llSay(0, tag + \" e\" + (string)i + \" t\" + (string)llGetListEntryType(l, i) + \" \" + (string)llList2String(l, i));\n");
            sb.Append("    return n;\n");
            sb.Append("}\n\n");
            sb.Append("// The parameter is not named state: the grammar's lexer takes 'state'\n");
            sb.Append("// as a keyword (stateDef, stateChangeStmt), and an identifier spelled\n");
            sb.Append("// like it is a compile refusal — the loader's own errors, read through\n");
            sb.Append("// the harness's WaitForCompileErrors, proved exactly that on this\n");
            sb.Append("// set's second run.\n");
            sb.Append("integer ovrSay(string tag, string stateName)\n{\n");
            sb.Append("    llSay(0, tag + \" [\" + llGetAnimationOverride(stateName) + \"]\");\n");
            sb.Append("    return 0;\n");
            sb.Append("}\n\n");
            sb.Append("default\n{\n    state_entry()\n    {\n");
            sb.Append("        // The two reads first: they check no grant, and every section answers them.\n");
            sb.Append("        llSay(0, \"anim0 \" + llGetAnimation(AVATAR));\n");
            sb.Append("        dump(llGetAnimationList(AVATAR), \"list0\");\n");
            sb.Append("        // The same two under the engine's declared key form: the cast\n");
            sb.Append("        // compresses and the constant does not, and both answers are one text.\n");
            sb.Append("        llSay(0, \"anim0k \" + llGetAnimation((key)\"").Append(AnimGranter).Append("\"));\n");
            sb.Append("        dump(llGetAnimationList((key)\"").Append(AnimGranter).Append("\"), \"list0k\");\n");
            sb.Append("\n");
            sb.Append("        // The entry-type acceptance table: the FORMS spellings above run\n");
            sb.Append("        // through the same dump, so the pin's UUID.TryParse acceptance\n");
            sb.Append("        // is recorded entry by entry - leading spaces skipped, at least\n");
            sb.Append("        // 32 characters, the dashed form at 36 with its dashes at 8,\n");
            sb.Append("        // 13, 18 and 23 and spaces tolerated only past 35, the undashed\n");
            sb.Append("        // form of 32 hex digits, every digit a hex nibble in either\n");
            sb.Append("        // case (UUID.cs 865-885 and 1006-1012). The animation lists\n");
            sb.Append("        // exercise the accepted baseline alone; a sniff accepting too\n");
            sb.Append("        // much or too little diverges on these ten, and the same spellings\n");
            sb.Append("        // now run through the four handlers that parse the key text a\n");
            sb.Append("        // script's call crossed with, below.\n");
            sb.Append("        dump(FORMS, \"probe\");\n");
            sb.Append("        // The reads' acceptance table: the granter's own spellings through\n");
            sb.Append("        // the two reads, whose gates parse the text (LSLSystemAPI.cs\n");
            sb.Append("        // 4654 and 4671). Both check no grant, so every section answers\n");
            sb.Append("        // them: an accepted spelling the movement name and the default's\n");
            sb.Append("        // list, a refused one \"\" and the empty list.\n");
            sb.Append("        integer i;\n");
            sb.Append("        string member;\n");
            sb.Append("        for (i = 0; i < 9; i++)\n");
            sb.Append("        {\n");
            sb.Append("            member = llList2String(AVFORMS, i);\n");
            sb.Append("            llSay(0, \"ga\" + (string)i + \" [\" + llGetAnimation(member) + \"]\");\n");
            sb.Append("            dump(llGetAnimationList(member), \"gl\" + (string)i);\n");
            sb.Append("        }\n");
            sb.Append("        // The start forms: the built-in by its UUID text FIRST, while the\n");
            sb.Append("        // set does not hold it yet, so the list below tells a resolver with\n");
            sb.Append("        // the text arm from one without; then the same built-in by name (the\n");
            sb.Append("        // duplicate where the gate passed), the other built-in, the two\n");
            sb.Append("        // not-found shouts, the inventory animation by name, and its\n");
            sb.Append("        // duplicate.\n");
            sb.Append("        llStartAnimation(DANCE1);\n");
            sb.Append("        dump(llGetAnimationList(AVATAR), \"list1\");\n");
            sb.Append("        llStartAnimation(\"dance1\");\n");
            sb.Append("        llStartAnimation(\"DANCE2\");\n");
            sb.Append("        llStartAnimation(MISSING);\n");
            sb.Append("        llStartAnimation(\"no such dance\");\n");
            sb.Append("        llStartAnimation(WAVE);\n");
            sb.Append("        llStartAnimation(WAVE);\n");
            sb.Append("        dump(llGetAnimationList(AVATAR), \"list2\");\n");
            sb.Append("\n");
            sb.Append("        // The stop forms: built-in by name, the other built-in by its UUID text\n");
            sb.Append("        // (the stop form accepts a key), the inventory animation by name — then\n");
            sb.Append("        // the three that answer nothing: a UUID nothing holds, an unknown name,\n");
            sb.Append("        // and the default itself (the pin's reset branch, which plays no pack).\n");
            sb.Append("        llStopAnimation(\"dance1\");\n");
            sb.Append("        llStopAnimation(DANCE2);\n");
            sb.Append("        llStopAnimation(WAVE);\n");
            sb.Append("        dump(llGetAnimationList(AVATAR), \"list3\");\n");
            sb.Append("        llStopAnimation(MISSING);\n");
            sb.Append("        llStopAnimation(\"no such dance\");\n");
            sb.Append("        llStopAnimation(\"STAND\");\n");
            sb.Append("        dump(llGetAnimationList(AVATAR), \"list4\");\n");
            sb.Append("\n");
            sb.Append("        // The stop forms' acceptance table: the built-in's own spellings\n");
            sb.Append("        // against a held animation. Each round starts DANCE1 again, stops\n");
            sb.Append("        // it by that spelling and dumps the list: the pin's AnimationToStop\n");
            sb.Append("        // parses the text first (4710-4711), so every spelling its\n");
            sb.Append("        // UUID.TryParse accepts takes the held entry out and every spelling\n");
            sb.Append("        // it refuses falls through to the part's inventory and the built-in\n");
            sb.Append("        // table, finds neither and leaves the entry playing. The stop after\n");
            sb.Append("        // the loop puts the set back to the default alone, as list4 left\n");
            sb.Append("        // it, so the trio and the last act read the state they read before.\n");
            sb.Append("        for (i = 0; i < 10; i++)\n");
            sb.Append("        {\n");
            sb.Append("            member = llList2String(FORMS, i);\n");
            sb.Append("            llStartAnimation(DANCE1);\n");
            sb.Append("            llStopAnimation(member);\n");
            sb.Append("            dump(llGetAnimationList(AVATAR), \"sp\" + (string)i);\n");
            sb.Append("        }\n");
            sb.Append("        llStopAnimation(DANCE1);\n");
            sb.Append("\n");
            sb.Append("        // The override trio: unset, then set by built-in name in both cases\n");
            sb.Append("        // (lower case in, the table's name out), by a UUID text the table does\n");
            sb.Append("        // not hold, by the inventory animation's name, by a name nothing is\n");
            sb.Append("        // (the not-found refusal, storing nothing), the state reset, the ALL\n");
            sb.Append("        // reset, and the two states the final map holds.\n");
            sb.Append("        ovrSay(\"ovr0\", \"SIT\");\n");
            sb.Append("        llSetAnimationOverride(\"SIT\", \"DANCE2\");\n");
            sb.Append("        ovrSay(\"ovr1\", \"SIT\");\n");
            sb.Append("        llSetAnimationOverride(\"CROUCH\", \"dance3\");\n");
            sb.Append("        ovrSay(\"ovr2\", \"CROUCH\");\n");
            sb.Append("        llSetAnimationOverride(\"WALK\", MISSING);\n");
            sb.Append("        ovrSay(\"ovr3\", \"WALK\");\n");
            sb.Append("        llSetAnimationOverride(\"FLY\", WAVE);\n");
            sb.Append("        ovrSay(\"ovr4\", \"FLY\");\n");
            sb.Append("        llSetAnimationOverride(\"RUN\", \"no such dance\");\n");
            sb.Append("        ovrSay(\"ovr5\", \"RUN\");\n");
            sb.Append("        llResetAnimationOverride(\"SIT\");\n");
            sb.Append("        ovrSay(\"ovr6\", \"SIT\");\n");
            sb.Append("        llSetAnimationOverride(\"JUMP\", \"DANCE4\");\n");
            sb.Append("        llResetAnimationOverride(\"ALL\");\n");
            sb.Append("        ovrSay(\"ovr7\", \"JUMP\");\n");
            sb.Append("        llSetAnimationOverride(\"CROUCH\", \"DANCE5\");\n");
            sb.Append("        llSetAnimationOverride(\"WALK\", MISSING);\n");
            sb.Append("        // The override set's acceptance table: the built-in's own spellings\n");
            sb.Append("        // set, read back and cleared. The pin's llSetAnimationOverride\n");
            sb.Append("        // resolves a parseable UUID first (4827), so every spelling its\n");
            sb.Append("        // UUID.TryParse accepts stores the built-in's id and the read back\n");
            sb.Append("        // answers the table's name, and every spelling it refuses resolves\n");
            sb.Append("        // to nothing, stores nothing and reads back \"\". The reset clears\n");
            sb.Append("        // the probe state each round, so the final map holds the two states\n");
            sb.Append("        // the trio set above.\n");
            sb.Append("        for (i = 0; i < 10; i++)\n");
            sb.Append("        {\n");
            sb.Append("            member = llList2String(FORMS, i);\n");
            sb.Append("            llSetAnimationOverride(\"PROBE\", member);\n");
            sb.Append("            ovrSay(\"ovrp\" + (string)i, \"PROBE\");\n");
            sb.Append("            llResetAnimationOverride(\"PROBE\");\n");
            sb.Append("        }\n");
            sb.Append("        // The last act: start the inventory animation again, so the two\n");
            sb.Append("        // granted sections end holding a scripted entry — the anim lines\n");
            sb.Append("        // carry the part's UUID as its object id — while the silent four\n");
            sb.Append("        // end on the default alone. The stop above removed it, so this\n");
            sb.Append("        // add plays where the gate passed.\n");
            sb.Append("        llStartAnimation(WAVE);\n");
            sb.Append("        llSay(0, \"done\");\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The pin loader's own animation table first — every name
    /// <c>AnimsUUIDbyName</c> holds, in name order, with the id it answers —
    /// then the four inventory-type values the stored rows' columns carry,
    /// read from the assembly the harness links — then the six sections, one
    /// harness each: the same script under six grant states of its own item.
    /// Every section rezzes into the placed
    /// part (the harness's RezScriptInto, TaskInventoryHelpers.AddScript plus
    /// the engine's OnRezScript through reflection), writes the grant on the
    /// rezzed item, pumps until the script said its last line and waits, and
    /// records the lines, the animator's entries and the overrides the run
    /// left. The run fails loudly unless the script settled and held the
    /// section's two counts.
    /// </summary>
    private static string RunAnimation(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        // The table the replay ties Ferroan's copy to, every row of it: the
        // run itself resolves only a few built-in names, so a name or id
        // Ferroan's table mistranscribes would pass the sections and fail
        // nothing. The loader reads data/avataranimations.xml from the
        // working directory (DefaultAvatarAnimations.cs 40-48, 74-75), the
        // file staged in the output directory beside the assemblies; the two
        // dictionaries' Add calls are why the dump holds unique names and
        // unique ids — a duplicate on either side would have thrown at load.
        var loaderTable = OpenSim.Region.Framework.Scenes.Animation
            .DefaultAvatarAnimations.AnimsUUIDbyName;
        Require(loaderTable.Count > 0, "the animation loader holds no table");
        foreach (var row in loaderTable.OrderBy(row => row.Key, StringComparer.Ordinal))
            Line(sb, "tbl " + row.Key + " " + row.Value);
        // The four inventory-type values the replay writes onto its stored
        // rows, read from the OpenMetaverse assembly the harness links:
        // TaskInventoryItem declares the two columns (TaskInventoryItem.cs
        // 105-106 at Pin10), the pin's own rig writes an animation item's
        // from the enums (AnimationAttachRulesTests.cs 49-57: Type =
        // (int)AssetType.Animation, InvType = (int)InventoryType.Animation),
        // and the row's two gates read the Type column — InventoryAnimation
        // and FindInventoryItem's (int)AssetType.Animation (LSLSystemAPI.cs
        // 4724 and 4832) and GetInventorySelf's literal 10 (544), which
        // AssetType.LSLText and InventoryType.LSL spell alike (SLUtil.cs 123
        // pairs the two). The InvType columns ride along: Scene.Inventory.cs
        // 384 and 724 gate a script item's InvType on (int)InventoryType.LSL
        // — the rule shape the region-start fixture records — so a stored
        // row that carried any other value would not be the row the pin ran. A
        // constant mistranscribed on either side of the port writes a row
        // the recorded answers do not match, instead of passing every
        // section with a column nothing but the port itself reads.
        Line(sb, "atype animation " + (int)OpenMetaverse.AssetType.Animation);
        Line(sb, "atype lsltext " + (int)OpenMetaverse.AssetType.LSLText);
        Line(sb, "itype animation " + (int)OpenMetaverse.InventoryType.Animation);
        Line(sb, "itype lsl " + (int)OpenMetaverse.InventoryType.LSL);
        string script = AnimationScript;
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script)));

        foreach (var (name, granter, mask, wantSaid, wantErrors) in AnimationSections)
        {
            using var h = AnimationHarness(yengine);
            var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = PrimName,
                UUID = AnimPart,
                Scale = Vector3.One,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            // The inventory animation, added the way the pin's own rig adds
            // it (AnimationAttachRulesTests.cs 47-56): a TaskInventoryItem
            // of AssetType.Animation on the part, under the fixed asset id
            // the recording names.
            var animItem = new TaskInventoryItem
            {
                ItemID = UUID.Random(),
                AssetID = AnimWave,
                Name = WaveName,
                Type = (int)AssetType.Animation,
                InvType = (int)InventoryType.Animation,
            };
            part.Inventory.AddInventoryItem(animItem, false);
            // The granter, a root agent the scene holds: the reads name it
            // and the grants hang off it.
            Viewer(h, AnimGranter, AnimGranterAt);
            // Rez the script, then write the grant the way the pin's rig
            // writes it (ApiCallRig.Grant): the load is posted, not run
            // (PhloxEngine.cs 826-837), so the first pump sees the grant.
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
                    "the animation script did not say done: " + h.Diagnose(item)
                    + $" partInv={(part.Inventory.GetInventoryItem(item) is null ? "MISSING" : "present")}"
                    + DiagnoseLoader(h.Loader, item));
            // A fixed window after it, so a line that comes later is recorded too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException("the animation script is " + h.RunStateOf(item));
            if (h.SaidOn.Count(s => s.Message == "done") != 1)
                throw new InvalidOperationException("the animation script ran state_entry more than once");
            int said = h.SaidOn.Count(s => s.Channel == 0);
            if (said != wantSaid)
                throw new InvalidOperationException(
                    $"the {name} run said {said} channel-0 lines, not {wantSaid}");
            int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
            if (errors != wantErrors)
                throw new InvalidOperationException(
                    $"the {name} run shouted {errors} times, not {wantErrors}");

            var sp = h.Scene.GetScenePresence(AnimGranter);
            Require(sp != null, "the granter is not in the scene after the run");

            Line(sb, "section " + name);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "part " + AnimPart + " owner " + Owner + " at " + V(PrimAt));
            Line(sb, "granter " + AnimGranter + " at " + V(AnimGranterAt));
            Line(sb, "grant " + granter + " " + mask);
            Line(sb, "anim-item " + AnimWave + " " + WaveName);
            foreach (var (channel, message) in h.SaidOn)
            {
                if (channel == 0)
                    Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
                else if (channel == DebugChannel)
                    Line(sb, "error " + Hex(Encoding.UTF8.GetBytes(message)));
                else
                    throw new InvalidOperationException(
                        "the animation script said on channel " + channel);
            }
            foreach (string line in AnimationEntries(sp))
            {
                Line(sb, line);
            }
            foreach (var pair in sp.Overrides.CloneAOPairs().OrderBy(p => p.Key, StringComparer.Ordinal))
            {
                Line(sb, "ovr " + pair.Key + " " + pair.Value);
            }
            Line(sb, "queue " + tap.Queue().Count);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the animation sections: the chat throttle's config the
    /// said runs use and the ChatModule that records every llSay and every
    /// DEBUG_CHANNEL shout, as the scale sections' is.
    /// </summary>
    private static SchedulerHarness AnimationHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// The presence's animator entries as `anim &lt;id&gt; &lt;object&gt;` lines:
    /// the default first, then the others in add order, exactly as the set's
    /// `GetArrays` — which `GetAnimationArray` reads for ids alone — answers
    /// them. The sequence numbers are not recorded: they are time-based on
    /// both servers (`LLClientView.NextAnimationSequenceNumber` and
    /// Ferroan's `Sequence`), and the object id is what tells a script-added
    /// entry (the pin adds it with `m_host.UUID`, and the script's last act
    /// leaves one playing where the gate passed) from the default's, whose
    /// object id is the zero UUID.
    /// </summary>
    private static IEnumerable<string> AnimationEntries(ScenePresence sp)
    {
        var set = sp.Animator.Animations;
        Require(set != null, "the presence's animator has no animation set");
        set.GetArrays(out UUID[] ids, out int[] seqs, out UUID[] objects);
        Require(ids.Length == objects.Length, "GetArrays answered ragged arrays");
        for (int i = 0; i < ids.Length; i++)
        {
            yield return "anim " + ids[i] + " " + objects[i];
        }
    }
}