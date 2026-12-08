// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The script oracle (P4.19, extended by P4.F1.7 and the F1.2 family). A real
// Phlox engine on a Tranquillity test scene, through the pin's Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs,
// with DoWork pumped by hand. It records ten runs:
//
//   default.txt      Constants.DefaultScriptText rezzed in one prim: the events
//                    the script ran, what it said, the chat each viewer got from
//                    the pin's ChatModule, and the datagram the pin's
//                    LLClientView.SendChatMessage makes of each of those calls.
//   flood.txt        A script asleep in state_entry, then 70 posts (touch_start
//                    mixed with timer and on_rez): which posts were queued, which
//                    were dropped, and the queue the script is left with.
//   strings.txt      The fifteen string functions of P4.F1.7 (Q341) in one script
//                    with fixed asset and item ids: every say in order, the state
//                    the script is left in, and the DEBUG_CHANNEL shout the pin's
//                    PhloxExecutionScheduler.TerminateWithError makes when the
//                    last statement (an iwSubStringIndex past the end) throws.
//   overflow.txt     The llReplaceSubString count edges (Q341 review fix): the
//                    two counts beside i32::MIN, and the shout when the pin's
//                    checked Math.Abs throws OverflowException at it.
//   reset.txt        P4.19g's four runs on a hand-driven engine clock (Clock
//                    .SetSourceForTesting): a state change posts state_exit then
//                    state_entry and clears the queue and the listens, a timer is
//                    re-armed only when the new state has timer(), a reset does not
//                    keep globals, and the sixth reset in one clock second sleeps
//                    5 s. reset.lsl holds the four scripts, each after a
//                    "// == <name> ==" marker line. Every run's event list is the
//                    completed events in order; a timer handler is captured as it
//                    runs, inside the pass that woke it (EventTap's post hook).
//   permissions.txt  P4.19h's permission grants: llTakeControls called with the
//                    mask empty, denied with the pin's text on DEBUG_CHANNEL;
//                    then the owner answers the pin's llRequestPermissions
//                    question with the bit asked for and the call proceeds,
//                    leaving the Control record the take writes.
//   int.txt          P4.F1.2's conversion cases (Q336): one llSay line per case,
//                    the case name and the integer text of (string)(expr), for
//                    llFloor, llCeil, llRound and llModPow. int.lsl is the script
//                    and int-cases.txt the name and expression of every line,
//                    from the same list. The Rust compare replays each case on
//                    the Ferroan engine and reads the same text back.
//   int-kill.txt     P4.F1.2's kill case (Q336): a script that says "before",
//                    calls llModPow with modulus 0 and would say "after", run on
//                    the pin's engine with a fixed asset key. The recording holds
//                    the pin's TerminateWithError stop: the say it made before,
//                    the shout on DEBUG_CHANNEL carrying the asset key and the
//                    engine's message, the status the pin reads for the dead
//                    script, and that it is off the run queue. "after" is never
//                    said. int-kill.lsl is the script.
//   touchcollision.txt
//                    P4.19m's five runs on the same frozen clock: one touch event
//                    from the region's grab path, a grab update folded onto the
//                    touch repeat already waiting, a repeated touch held for its
//                    interval and stopped by touch_end, an event dropped when the
//                    script has no handler, and a land collision with an empty
//                    detect array. touchcollision.lsl holds the six scripts behind
//                    the same marker lines. Each event line carries the detect
//                    records and the arguments the engine posted with it.
//   sleeps.txt       P4.19o's function sleeps on the same frozen clock: the 15 ms
//                    after a throttled say and none with the chat throttle off,
//                    the 200 ms of llSetPos, llSetRot and llSetLocalRot, email's
//                    20 s, an IM's 2 s, the 50 ms link back-pressure beside an
//                    empty receiver's control, the notecard count and line
//                    pauses, the reset storm's 5 s, and the llHTTPRequest sleeps —
//                    80 ms on the core throttle's refusal and none with the
//                    in-flight throttle off, and the queue-pressure sleep at 48,
//                    1 and none ms. sleeps.lsl holds the scripts behind the same
//                    marker lines. Every observation is a sleep the engine read
//                    back: the wake the call left on the frozen clock and the run
//                    state it left.
//
// The runs execute under the server's culture, en-US (Culture.cs 84), which
// llToUpper and llToLower read. digest.txt is SHA-256 of default.txt, flood.txt,
// strings.txt, overflow.txt, reset.txt, permissions.txt, int.txt, int-kill.txt,
// touchcollision.txt and sleeps.txt joined, in that order.
// --yengine stands YEngine up first, as a region running both engines does; the
// files must not change.

using System.Collections;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using InWorldz.Phlox.Tests;
using InWorldz.Phlox.Types;
using InWorldz.Phlox.VM;
using Nini.Config;
using OpenMetaverse;
using Phlox.ScriptEngine;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.Chat;
using OpenSim.Region.CoreModules.Scripting.HttpRequest;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;
using DetectParams = OpenSim.Region.ScriptEngine.Shared.DetectParams;

namespace Ferroan.ScriptOracle;

internal static class Program
{
    // The fields the Rust compare places its prim and viewers with.
    private static readonly UUID Source = new("00000000-0000-0000-0000-000000001111");
    private static readonly UUID Owner = new("00000000-0000-0000-0000-000000002222");
    private static readonly UUID NearId = new("00000000-0000-0000-0000-000000003333");
    private static readonly UUID FarId = new("00000000-0000-0000-0000-000000004444");
    // The script asset the kill run rez's with (Q336). The pin's
    // TerminateWithError shouts the script's asset key
    // (PhloxExecutionScheduler.cs 3475), so the kill run rez's with a fixed
    // asset id and the recording carries it; the item id stays the harness's.
    private static readonly UUID KillAsset = new("00000000-0000-0000-0000-000000005555");
    private const string PrimName = "Prim";
    private static readonly Vector3 PrimAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 NearAt = new(12.5f, 50f, 23f);
    private static readonly Vector3 FarAt = new(100f, 200f, 23f);
    // Where the owner stands for the permission run: the granter of the grant.
    private static readonly Vector3 GranterAt = new(12.5f, 46f, 23f);

    // The culture the server runs under, the one Culture.cs sets.
    private static readonly CultureInfo ServerCulture = new("en-US", false);

    private const string FloodScript =
        "default\n{\n    state_entry()\n    {\n        llSleep(600.0);\n    }\n"
        + "    touch_start(integer n)\n    {\n    }\n"
        + "    timer()\n    {\n    }\n"
        + "    on_rez(integer p)\n    {\n    }\n}\n";

    // P4.19h: the same gated call twice. state_entry reads the empty mask, calls
    // llTakeControls (denied), and asks the owner for PERMISSION_TAKE_CONTROLS;
    // run_time_permissions calls llTakeControls again, with the bit set.
    private const string PermissionsScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"mask \" + (string)llGetPermissions());\n"
        + "        llTakeControls(CONTROL_LBUTTON, TRUE, FALSE);\n"
        + "        llRequestPermissions(llGetOwner(), PERMISSION_TAKE_CONTROLS);\n"
        + "    }\n"
        + "    run_time_permissions(integer mask)\n    {\n"
        + "        llSay(0, \"grant \" + (string)mask);\n"
        + "        llTakeControls(CONTROL_LBUTTON, TRUE, FALSE);\n"
        + "    }\n}\n";

    // ── Integer conversion and modular power (P4.F1.2) ────────────────────────

    // The P4.F1.2 conversion cases (Q336), from the pure-function plan's F1.2
    // row: llFloor, llCeil and llRound of 0, of 2.5, of -2.5, of a value just
    // inside each integer bound, of 2147483648, of -2147483649, of NaN, and of
    // both infinities; llModPow of a normal triple, of exponent 0, of a
    // negative exponent, of a negative base, of a base at or above the
    // modulus, of modulus 1, of the widest modulus, and of a long exponent.
    // Each line says the case name and (string)(expr); the four all answer an
    // integer, so the text is the integer form.
    //
    // NaN, +infinity and -infinity are made at run time, not written as
    // literals: the pin's Phlox compiler cannot compile a float literal that
    // saturates to an infinity (TB253), so llSqrt(-1.0) is the NaN,
    // llPow(0.0,-1.0) the +infinity and 0.0 - llPow(0.0,-1.0) the -infinity.
    // The two integer-argument cases pin the argument narrowing: the integer
    // 2147483647 widens to 2147483648.0f, and all three conversions answer
    // -2147483648 for it. The literal -2147483649.0 is not a float and becomes
    // -2147483648.0f, so that case records the literal rounding;
    // -2147483904.0, the next float below -2^31, is the one that crosses
    // LslConvert.FloatToInteger's lower bound (LslConvert.cs 22-27). The zero
    // of every `0.0` literal is the first script's +0.0 once compiled
    // (TB255's pool dedup), and the conversion answers 0 for either sign.
    private static readonly (string Name, string Expr)[] IntCases =
    {
        ("floor_zero", "llFloor(0.0)"),
        ("floor_two_half", "llFloor(2.5)"),
        ("floor_neg_two_half", "llFloor(-2.5)"),
        ("floor_just_under_top", "llFloor(2147483520.0)"),
        ("floor_top", "llFloor(2147483648.0)"),
        ("floor_bottom", "llFloor(-2147483648.0)"),
        ("floor_below_bottom", "llFloor(-2147483904.0)"),
        ("floor_neg_2147483649", "llFloor(-2147483649.0)"),
        ("floor_nan", "llFloor(llSqrt(-1.0))"),
        ("floor_pos_inf", "llFloor(llPow(0.0,-1.0))"),
        ("floor_neg_inf", "llFloor(0.0 - llPow(0.0,-1.0))"),
        ("floor_int_max", "llFloor(2147483647)"),
        ("floor_int_min", "llFloor(-2147483648)"),
        ("ceil_zero", "llCeil(0.0)"),
        ("ceil_two_half", "llCeil(2.5)"),
        ("ceil_neg_two_half", "llCeil(-2.5)"),
        ("ceil_just_under_top", "llCeil(2147483520.0)"),
        ("ceil_top", "llCeil(2147483648.0)"),
        ("ceil_bottom", "llCeil(-2147483648.0)"),
        ("ceil_below_bottom", "llCeil(-2147483904.0)"),
        ("ceil_neg_2147483649", "llCeil(-2147483649.0)"),
        ("ceil_nan", "llCeil(llSqrt(-1.0))"),
        ("ceil_pos_inf", "llCeil(llPow(0.0,-1.0))"),
        ("ceil_neg_inf", "llCeil(0.0 - llPow(0.0,-1.0))"),
        ("ceil_int_max", "llCeil(2147483647)"),
        ("ceil_int_min", "llCeil(-2147483648)"),
        ("round_zero", "llRound(0.0)"),
        ("round_two_half", "llRound(2.5)"),
        ("round_neg_two_half", "llRound(-2.5)"),
        ("round_half", "llRound(0.5)"),
        ("round_neg_half", "llRound(-0.5)"),
        ("round_three_half", "llRound(3.5)"),
        ("round_two_four", "llRound(2.4)"),
        ("round_two_six", "llRound(2.6)"),
        ("round_neg_two_four", "llRound(-2.4)"),
        ("round_just_under_top", "llRound(2147483520.0)"),
        ("round_top", "llRound(2147483648.0)"),
        ("round_bottom", "llRound(-2147483648.0)"),
        ("round_below_bottom", "llRound(-2147483904.0)"),
        ("round_neg_2147483649", "llRound(-2147483649.0)"),
        ("round_nan", "llRound(llSqrt(-1.0))"),
        ("round_pos_inf", "llRound(llPow(0.0,-1.0))"),
        ("round_neg_inf", "llRound(0.0 - llPow(0.0,-1.0))"),
        ("round_int_max", "llRound(2147483647)"),
        ("modpow_normal", "llModPow(2,10,1000)"),
        ("modpow_exp_zero", "llModPow(5,0,7)"),
        ("modpow_exp_neg", "llModPow(5,-1,7)"),
        ("modpow_neg_base", "llModPow(-3,1,5)"),
        ("modpow_neg_base_pow", "llModPow(-3,3,5)"),
        ("modpow_base_ge_mod", "llModPow(7,1,5)"),
        ("modpow_mod_one", "llModPow(123,456,1)"),
        ("modpow_wide_mod", "llModPow(2147483646,2,2147483647)"),
        ("modpow_big_exp", "llModPow(2,31,1000000007)"),
    };

    /// <summary>The F1.2 script: one llSay line per case, in list order.</summary>
    private static string IntScript()
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in IntCases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + (string)(").Append(expr).Append("));\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>int-cases.txt: the case name and expression of every said line, tab separated.</summary>
    private static string IntCasesText()
    {
        var sb = new StringBuilder();
        foreach (var (name, expr) in IntCases)
        {
            sb.Append(name).Append('\t').Append(expr).Append('\n');
        }
        return sb.ToString();
    }

    // The kill case (Q336): the pin's llModPow reduces `a` modulo `c` as its
    // first statement (LSLSystemAPI.cs 1518-1527), so modulus 0 throws
    // DivideByZeroException for every exponent, and the script dies with the
    // shout the plan's section 1 records. The exponent here is 0 on purpose:
    // an implementation that answered a non-positive exponent before reducing
    // would return 1 and keep the script alive, and this recording would not
    // match. The modulus is read from a run-time value, not written as the
    // literal 0, so no compiler folding can answer the call before the engine
    // runs it; llGetTime() * 0.0 is 0.0 on both engines and the cast is 0.
    private const string KillScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        integer m = (integer)(llGetTime() * 0.0);\n"
        + "        llModPow(1, 0, m);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    // The flood: 70 posts while the script sleeps. 63 touch_start and one
    // timer fill the queue to 64. The next touch_start meets a queue of
    // exactly 64; then on_rez, touch_start and timer go on past it.
    private static readonly (SupportedEventList.Events Type, int Count)[] FloodPosts =
    {
        (SupportedEventList.Events.TOUCH_START, 30),
        (SupportedEventList.Events.TIMER, 1),
        (SupportedEventList.Events.TOUCH_START, 33),
        (SupportedEventList.Events.TOUCH_START, 1),
        (SupportedEventList.Events.ON_REZ, 1),
        (SupportedEventList.Events.TOUCH_START, 2),
        (SupportedEventList.Events.TIMER, 1),
        (SupportedEventList.Events.TOUCH_START, 1),
    };

    // P4.F1.7 (Q341): the fifteen string functions in one script. Non-ASCII
    // strings are built at run time with llChar, so the source stays ASCII.
    // Every result is one say on channel 7 as "label|value". The last
    // statement throws on purpose: Phlox kills the script there and shouts
    // the error on DEBUG_CHANNEL, and that shout is part of the recording.
    // The ids below pin the asset the kill shout names. The asset id is
    // unique across every run of one process: the harness's asset service
    // is shared, and two runs that pin the same id leave the later run's
    // load reading the earlier run's text — the strings run and Q336's
    // modulus-zero kill run once both pinned …5555, and the kill run
    // executed the strings script.
    private static readonly UUID StringsAsset = new("00000000-0000-0000-0000-000000005557");
    private static readonly UUID StringsItem = new("00000000-0000-0000-0000-000000006666");

    // The overflow edges (Q341 review fix): the ids the kill shout names.
    private static readonly UUID OverflowAsset = new("00000000-0000-0000-0000-000000009999");
    private static readonly UUID OverflowItem = new("00000000-0000-0000-0000-00000000aaaa");

    private const string StringsScript = """
        // Q341 (P4.F1.7): the fifteen string functions of the pure-function
        // plan, recorded on the pin. Non-ASCII strings are built at run time
        // with llChar, so this source stays ASCII. Every result is one say on
        // channel 7 as "label|value". The last statement throws on purpose.

        default {
            state_entry() {
                string emoji = llChar(128512);                     // U+1F600, one surrogate pair
                string accented = "aBc" + llChar(231) + llChar(233);

                llSay(7, "length.empty|" + (string)llStringLength(""));
                llSay(7, "length.ascii|" + (string)llStringLength("abcdef"));
                llSay(7, "length.pair|" + (string)llStringLength(emoji));

                // The recording runs under the server's en-US culture
                // (Culture.cs 84). The pin's casing is the simple 1:1
                // mapping: the sharp s stays, where Unicode's full casing
                // expands it to SS (docs/found/Q341.md).
                llSay(7, "upper.plain|" + llToUpper(accented));
                llSay(7, "lower.plain|" + llToLower(accented));
                llSay(7, "lower.upper|" + llToLower("STRASSE"));
                // The two code points the invariant culture left alone and
                // the region's en-US maps: the dotless i up to I, the
                // dotted I down to i.
                llSay(7, "upper.dotless|" + llToUpper(llChar(305)));
                llSay(7, "lower.dotted|" + llToLower(llChar(304)));
                llSay(7, "upper.sharp|" + llToUpper("stra" + llChar(223) + "e"));

                llSay(7, "getsub.mid|" + llGetSubString("abcdef", 1, 3));
                llSay(7, "getsub.neg|" + llGetSubString("abcdef", -2, -1));
                llSay(7, "getsub.inv|" + llGetSubString("abcdef", 3, 1));
                llSay(7, "getsub.past|" + llGetSubString("abcdef", 4, 9));
                llSay(7, "getsub.wrap|" + llGetSubString("abcdef", 2, 1));

                llSay(7, "del.mid|" + llDeleteSubString("abcdef", 1, 2));
                llSay(7, "del.neg|" + llDeleteSubString("abcdef", -1, -1));
                llSay(7, "del.inv|" + llDeleteSubString("abcdef", 3, 1));
                llSay(7, "del.all|" + llDeleteSubString("abcdef", 0, 100));

                llSay(7, "insert.mid|" + llInsertString("abc", 1, "XY"));
                llSay(7, "insert.neg|" + llInsertString("abc", -1, "Z"));
                llSay(7, "insert.past|" + llInsertString("abc", 10, "Z"));

                llSay(7, "trim.none|" + llStringTrim("  hi  ", 0));
                llSay(7, "trim.head|" + llStringTrim("  hi  ", 1));
                llSay(7, "trim.tail|" + llStringTrim("  hi  ", 2));
                llSay(7, "trim.both|" + llStringTrim("  hi  ", 3));
                llSay(7, "trim.tab|" + llStringTrim("\t x \n", 3));

                llSay(7, "index.mid|" + (string)llSubStringIndex("abcabc", "c"));
                llSay(7, "index.miss|" + (string)llSubStringIndex("abc", "z"));
                llSay(7, "index.empty|" + (string)llSubStringIndex("abc", ""));
                llSay(7, "index.nosrc|" + (string)llSubStringIndex("", "x"));

                llSay(7, "repl.zero|" + llReplaceSubString("aXbXcX", "X", "__", 0));
                llSay(7, "repl.one|" + llReplaceSubString("aXbXcX", "X", "__", 1));
                llSay(7, "repl.end|" + llReplaceSubString("aXbXcX", "X", "__", -1));
                llSay(7, "repl.miss|" + llReplaceSubString("abc", "z", "__", 1));

                llSay(7, "char.neg|" + llChar(-1));
                llSay(7, "char.ascii|" + llChar(65));
                llSay(7, "char.nul|" + llChar(0));
                llSay(7, "char.pair|" + llChar(128512));

                llSay(7, "ord.pair|" + (string)llOrd(emoji, 0));
                llSay(7, "ord.neg|" + (string)llOrd(emoji, -1));
                llSay(7, "ord.out|" + (string)llOrd(emoji, 7));

                llSay(7, "rev.pair|" + iwReverseString(emoji));
                llSay(7, "rev.plain|" + iwReverseString("abc"));

                llSay(7, "c2i.pair|" + (string)iwChar2Int(emoji, 0));
                llSay(7, "c2i.neg|" + (string)iwChar2Int(emoji, -1));
                llSay(7, "c2i.out|" + (string)iwChar2Int(emoji, 9));
                llSay(7, "c2i.empty|" + (string)iwChar2Int("", 0));
                // The chain the review names: a lone unit survives
                // iwInt2Char, and iwChar2Int reads it back (15799, 15804).
                llSay(7, "c2i.surro|" + (string)iwChar2Int(iwInt2Char(55296), 0));

                llSay(7, "i2c.neg|" + iwInt2Char(-1));
                llSay(7, "i2c.big|" + iwInt2Char(65536));
                llSay(7, "i2c.surro|" + iwInt2Char(55296));
                llSay(7, "i2c.cjk|" + iwInt2Char(19968));

                llSay(7, "ssi.cs|" + (string)iwSubStringIndex("aBc", "B", 0, 1));
                llSay(7, "ssi.ci|" + (string)iwSubStringIndex("aBc", "b", 0, 0));
                llSay(7, "ssi.cimiss|" + (string)iwSubStringIndex("aBc", "b", 0, 1));
                // The zero flag selects ordinal-ignore-case (15632): É
                // holds é, and U+017F (long s) holds nothing but itself.
                llSay(7, "ssi.fold|" + (string)iwSubStringIndex(llChar(201) + "tage", llChar(233), 0, 0));
                llSay(7, "ssi.long1|" + (string)iwSubStringIndex("a" + llChar(383) + "b", "aSb", 0, 0));
                llSay(7, "ssi.long2|" + (string)iwSubStringIndex("aSb", "a" + llChar(383) + "b", 0, 0));
                llSay(7, "ssi.off|" + (string)iwSubStringIndex("abc", "c", 2, 0));
                llSay(7, "ssi.negoff|" + (string)iwSubStringIndex("abc", "b", -5, 0));
                llSay(7, "ssi.empty|" + (string)iwSubStringIndex("abc", "", 0, 0));
                // The second-pass review's fold: OrdinalIgnoreCase folds
                // supplementary pairs as the one code point they are —
                // Deseret U+10400 holds U+10428 at 0 and at 1 after a
                // unit, Adlam U+1E900 holds U+1E922, a different letter of
                // the script does not, and the unassigned region .NET's
                // comparison leaves folds with nothing but itself (probed
                // on .NET 10.0.14, docs/found/Q341.md). llChar builds the
                // characters: ConvertFromUtf32 carries supplementary
                // scalars, so this source stays ASCII.
                llSay(7, "ssi.deseret|" + (string)iwSubStringIndex(llChar(66560), llChar(66600), 0, 0));
                llSay(7, "ssi.deseret.off|" + (string)iwSubStringIndex("a" + llChar(66560), llChar(66600), 0, 0));
                llSay(7, "ssi.deseret.miss|" + (string)iwSubStringIndex(llChar(66560), llChar(66601), 0, 0));
                llSay(7, "ssi.adlam|" + (string)iwSubStringIndex(llChar(125184), llChar(125218), 0, 0));
                llSay(7, "ssi.unassigned|" + (string)iwSubStringIndex(llChar(93883), llChar(93856), 0, 0));

                llSay(7, "done|before-throw");
                // The kill: the offset is past the end. Phlox throws here,
                // the script dies, and the error is shouted on
                // DEBUG_CHANNEL. Nothing says after this line.
                iwSubStringIndex("abc", "z", 99, 0);
            }
        }
        """;

    // Q341 (review fix): llReplaceSubString at the count edges. The pin's
    // Math.Abs is checked: a count of i32::MIN throws OverflowException
    // after the empty-input checks and before the search, even when the
    // nonempty pattern has no match (LSLSystemAPI.cs 15689). LSL cannot
    // write the literal -2147483648, so the expression wraps to it. The
    // last statement throws on purpose, and the shout is part of the
    // recording.
    private const string OverflowScript = """
        // Q341 (review fix): llReplaceSubString at the count edges, recorded
        // on the pin. Every result is one say on channel 7 as
        // "label|value". The last statement throws on purpose.

        default {
            state_entry() {
                // Both counts are past the two matches, so each result
                // replaces every match: the negative from the end.
                llSay(7, "repl.min1|" + llReplaceSubString("aba", "a", "x", -2147483647));
                llSay(7, "repl.max|" + llReplaceSubString("aba", "a", "x", 2147483647));

                llSay(7, "done|before-throw");
                // The kill: the count is i32::MIN. The pin's Math.Abs throws
                // before the search, so the pattern missing changes nothing.
                // Phlox kills the script there and shouts the error on
                // DEBUG_CHANNEL. Nothing says after this line.
                llReplaceSubString("abc", "z", "x", -2147483647 - 1);
            }
        }
        """;

    // ── Reset and state change (P4.19g) ───────────────────────────────────────

    // The four scripts the reset run drives, in order. Each is compiled on its own;
    // reset.lsl holds them one after another behind a "// == <name> ==" marker line.
    private static readonly (string Name, string Source)[] ResetScripts =
    {
        ("state-change",
            "default {\n"
            + "    state_entry() {\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "        llSay(0, \"entry\");\n"
            + "        llSleep(30.0);\n"
            + "    }\n"
            + "    touch_start(integer n) {\n"
            + "        llSay(0, \"touched\");\n"
            + "        state quiet;\n"
            + "    }\n"
            + "    state_exit() {\n"
            + "        llSay(0, \"exit\");\n"
            + "    }\n"
            + "}\n"
            + "state quiet {\n"
            + "    state_entry() {\n"
            + "        llSay(0, \"quiet\");\n"
            + "    }\n"
            + "}\n"),
        ("timer",
            "default {\n"
            + "    state_entry() {\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "        llSetTimerEvent(0.2);\n"
            + "        llSay(0, \"entry\");\n"
            + "    }\n"
            + "    timer() {\n"
            + "        llSay(0, \"tick\");\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:keep\") state withtimer;\n"
            + "        else if (m == \"d:drop\") state notimer;\n"
            + "    }\n"
            + "}\n"
            + "state withtimer {\n"
            + "    state_entry() {\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "        llSay(0, \"withtimer\");\n"
            + "    }\n"
            + "    timer() {\n"
            + "        llSay(0, \"tick\");\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:drop\") state notimer;\n"
            + "    }\n"
            + "}\n"
            + "state notimer {\n"
            + "    state_entry() {\n"
            + "        llSay(0, \"notimer\");\n"
            + "    }\n"
            + "}\n"),
        ("globals-reset",
            "integer gCount;\n"
            + "default {\n"
            + "    state_entry() {\n"
            + "        llSay(0, \"entry g \" + (string)gCount);\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:set\") {\n"
            + "            gCount = 42;\n"
            + "            llSay(0, \"set 42\");\n"
            + "        } else if (m == \"d:go\") {\n"
            + "            llSay(0, \"busy\");\n"
            + "            llSleep(1.0);\n"
            + "            llResetScript();\n"
            + "        }\n"
            + "    }\n"
            + "    touch_start(integer n) {\n"
            + "        llSay(0, \"touched\");\n"
            + "    }\n"
            + "}\n"),
        ("reset-storm",
            "default {\n"
            + "    state_entry() {\n"
            + "        llSay(0, \"entry\");\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:reset\") llResetScript();\n"
            + "    }\n"
            + "}\n"),
    };

    // ── Touch and collision (P4.19m) ──────────────────────────────────────────

    // The avatar that grabs the prim, as SceneHelpers.GenerateAgentData names it:
    // "testfirstname testlastname". Its detect record carries the key, name, type
    // and position BuildTouchDetectParams fills from the scene presence.
    private static readonly UUID ToucherId = new("00000000-0000-0000-0000-000000005555");
    private static readonly Vector3 ToucherAt = new(12.5f, 50f, 23f);

    // The grab update's offset, and the collider the collision sections post: a
    // detected object that is not in the scene, so the engine keeps what physics
    // saw (PhloxEngine.FilteredColliders' FromDetectedObject path).
    private static readonly Vector3 FoldOffset = new(1.5f, -2.5f, 3.5f);
    private static readonly UUID ColliderId = new("00000000-0000-0000-0000-000000006666");
    private static readonly Vector3 ColliderAt = new(1f, 2f, 3f);
    private const string ColliderName = "box";

    // The six scripts the touch run drives, in order. Each is compiled on its own;
    // touchcollision.lsl holds them one after another behind a "// == <name> ==" marker line.
    private static readonly (string Name, string Source)[] TouchScripts =
    {
        ("touch",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    touch_start(integer n) {\n        llSay(0, \"tstart \" + (string)n);\n    }\n"
            + "}\n"),
        ("fold",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    touch_start(integer n) {\n        llSay(0, \"tstart\");\n    }\n"
            + "    touch(integer n) {\n        llSay(0, \"touch\");\n    }\n"
            + "}\n"),
        ("repeat",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    touch_start(integer n) {\n        llSay(0, \"tstart\");\n    }\n"
            + "    touch(integer n) {\n        llSay(0, \"touch\");\n    }\n"
            + "    touch_end(integer n) {\n        llSay(0, \"tend\");\n    }\n"
            + "}\n"),
        ("collide",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    collision_start(integer n) {\n        llSay(0, \"collide \" + (string)n);\n    }\n"
            + "}\n"),
        ("idle",
            "default {\n"
            + "    state_entry() {\n    }\n"
            + "}\n"),
        ("land",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    land_collision(vector pos) {\n        llSay(0, \"land\");\n    }\n"
            + "}\n"),
    };

    // ── Function sleeps (P4.19o) ──────────────────────────────────────────────

    // The URL the HTTP sections request: a reserved TLD no resolver answers, so
    // the pin's outbound filter lets the call through on the DNS error (it cannot
    // stop the script for a name it cannot resolve), the request starts on the
    // job engine and fails there, and nothing leaves the machine. A loopback URL
    // would not do: the filter's default blacklist refuses it, and that refusal
    // sleeps a second of its own over the sleep the section means to read.
    private const string SleepHttpUrl = "http://oracle.invalid/sleeps";

    // The notecard the notecard section reads.
    private const string SleepNotecardText = "alpha\nbeta\ngamma\n";

    // The scripts the sleeps run drives, in order. Each is compiled on its own;
    // sleeps.lsl holds them one after another behind a "// == <name> ==" marker
    // line. The measured call is the last statement of state_entry or of the
    // handler, so the sleep it leaves is the sleep the section reads back.
    private static readonly (string Name, string Source)[] SleepScripts =
    {
        ("say",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"say\");\n    }\n"
            + "}\n"),
        ("owner",
            "default {\n"
            + "    state_entry() {\n        llOwnerSay(\"owner\");\n    }\n"
            + "}\n"),
        ("pos",
            "default {\n"
            + "    state_entry() {\n        llSetPos(llGetPos() + <0.5, 0, 0>);\n    }\n"
            + "}\n"),
        ("rot",
            "default {\n"
            + "    state_entry() {\n        llSetRot(<0, 0, 0.7071068, 0.7071068>);\n    }\n"
            + "}\n"),
        ("lrot",
            "default {\n"
            + "    state_entry() {\n        llSetLocalRot(<0, 0, 0.7071068, 0.7071068>);\n    }\n"
            + "}\n"),
        ("email",
            "default {\n"
            + "    state_entry() {\n        llEmail(\"sleeps@example.invalid\", \"sub\", \"body\");\n    }\n"
            + "}\n"),
        ("im",
            "default {\n"
            + "    state_entry() {\n        llInstantMessage(\"00000000-0000-0000-0000-000000002222\", \"hi\");\n    }\n"
            + "}\n"),
        ("sender",
            "default {\n"
            + "    touch_start(integer n) {\n        llMessageLinked(LINK_SET, 1, \"ping\", \"\");\n    }\n"
            + "}\n"),
        ("receiver",
            "default {\n"
            + "    state_entry() {\n        llSleep(600.0);\n    }\n"
            // An empty touch_start, so the link section's touches queue on the sleeping
            // receiver: ProcessEventQueue drops an event whose FindEventHandler is null
            // before it ever reaches the queue, so a handler-less script cannot fill one.
            + "    touch_start(integer n) {\n    }\n"
            + "}\n"),
        ("count",
            "default {\n"
            + "    state_entry() {\n        llGetNumberOfNotecardLines(\"card\");\n    }\n"
            + "}\n"),
        ("line",
            "default {\n"
            + "    state_entry() {\n        llGetNotecardLine(\"card\", 0);\n    }\n"
            + "}\n"),
        ("storm",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    touch_start(integer n) {\n        llResetScript();\n    }\n"
            + "}\n"),
        ("http",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpUrl + "\", [], \"\");\n    }\n"
            + "}\n"),
        ("pressure",
            "integer gDone;\n"
            + "default {\n"
            + "    state_entry() {\n        gDone = 0;\n        llSleep(600.0);\n    }\n"
            + "    touch_start(integer n) {\n"
            + "        if (gDone == 0) {\n            gDone = 1;\n"
            + "            llHTTPRequest(\"" + SleepHttpUrl + "\", [], \"\");\n        }\n"
            + "    }\n"
            + "}\n"),
    };

    private static readonly TimeSpan Cap = TimeSpan.FromSeconds(120);

    private static int Main(string[] args)
    {
        bool yengine = args.Contains("--yengine");
        string[] rest = args.Where(a => a != "--yengine").ToArray();
        if (rest.Length != 4 || (rest[0] != "generate" && rest[0] != "verify") || rest[2] != "--revision")
        {
            Console.Error.WriteLine("usage: ScriptOracle generate|verify <directory> --revision <sha> [--yengine]");
            return 2;
        }
        string action = rest[0];
        string directory = Path.GetFullPath(rest[1]);
        string revision = rest[3];
        // The server's culture: Culture.cs 84 and 99-107 set
        // CultureInfo("en-US", false) on the thread and as
        // DefaultThreadCurrentCulture, and llToUpper and llToLower read it
        // (LSLSystemAPI.cs 15569-15570, no Invariant). The plan's row says
        // the harness culture is en-US (PHASE4-FUNCTIONS-PURE.md, question 5).
        CultureInfo.DefaultThreadCurrentCulture = ServerCulture;
        CultureInfo.CurrentCulture = ServerCulture;
        // SceneHelpers loads the simulator service assemblies relative to the working directory.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        string defaults;
        string flood;
        string strings;
        string overflow;
        string reset;
        string permissions;
        string intValues;
        string intKill;
        string touchcollision;
        string sleeps;
        try
        {
            defaults = RunDefault(revision, yengine);
            flood = RunFlood(revision, yengine);
            strings = RunStrings(revision, yengine);
            overflow = RunOverflow(revision, yengine);
            reset = RunReset(revision, yengine);
            permissions = RunPermissions(revision, yengine);
            intValues = RunIntValues(revision, yengine);
            intKill = RunIntKill(revision, yengine);
            touchcollision = RunTouchCollision(revision, yengine);
            sleeps = RunSleeps(revision, yengine);
        }
        catch (Exception e)
        {
            Console.Error.WriteLine("script oracle: " + e);
            return 1;
        }

        var utf8 = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false);
        byte[] defaultBytes = utf8.GetBytes(defaults);
        byte[] floodBytes = utf8.GetBytes(flood);
        byte[] stringBytes = utf8.GetBytes(strings);
        byte[] overflowBytes = utf8.GetBytes(overflow);
        byte[] resetBytes = utf8.GetBytes(reset);
        byte[] permissionsBytes = utf8.GetBytes(permissions);
        byte[] intValuesBytes = utf8.GetBytes(intValues);
        byte[] intKillBytes = utf8.GetBytes(intKill);
        byte[] touchcollisionBytes = utf8.GetBytes(touchcollision);
        byte[] sleepsBytes = utf8.GetBytes(sleeps);
        string digest = Hex(
            SHA256.HashData(
                defaultBytes.Concat(floodBytes).Concat(stringBytes).Concat(overflowBytes).Concat(resetBytes).Concat(permissionsBytes).Concat(intValuesBytes).Concat(intKillBytes).Concat(touchcollisionBytes).Concat(sleepsBytes).ToArray()))
            + "\n";
        var files = new (string Name, byte[] Bytes)[]
        {
            ("default.txt", defaultBytes),
            ("flood.txt", floodBytes),
            ("flood.lsl", utf8.GetBytes(FloodScript)),
            ("strings.txt", stringBytes),
            ("strings.lsl", utf8.GetBytes(StringsScript)),
            ("overflow.txt", overflowBytes),
            ("overflow.lsl", utf8.GetBytes(OverflowScript)),
            ("reset.txt", resetBytes),
            ("reset.lsl", utf8.GetBytes(ResetLsl())),
            ("permissions.txt", permissionsBytes),
            ("permissions.lsl", utf8.GetBytes(PermissionsScript)),
            ("int.txt", intValuesBytes),
            ("int.lsl", utf8.GetBytes(IntScript())),
            ("int-cases.txt", utf8.GetBytes(IntCasesText())),
            ("int-kill.txt", intKillBytes),
            ("int-kill.lsl", utf8.GetBytes(KillScript)),
            ("touchcollision.txt", touchcollisionBytes),
            ("touchcollision.lsl", utf8.GetBytes(TouchLsl())),
            ("sleeps.txt", sleepsBytes),
            ("sleeps.lsl", utf8.GetBytes(SleepLsl())),
            ("digest.txt", utf8.GetBytes(digest)),
        };

        if (action == "generate")
        {
            Directory.CreateDirectory(directory);
            foreach (var (name, bytes) in files) File.WriteAllBytes(Path.Combine(directory, name), bytes);
            Console.WriteLine($"script oracle: wrote {directory} ({digest.Trim()})");
            return 0;
        }
        int failures = 0;
        foreach (var (name, bytes) in files)
        {
            string path = Path.Combine(directory, name);
            if (!SameBytes(path, bytes))
            {
                Console.Error.WriteLine($"script oracle: {name} differs from this run");
                failures++;
            }
        }
        if (failures != 0) return 1;
        Console.WriteLine($"script oracle: {directory} matches ({digest.Trim()})");
        return 0;
    }

    /// <summary>
    /// Whether the file at <paramref name="path"/> holds exactly <paramref name="want"/>. It reads at most one byte
    /// more than <paramref name="want"/>, so an oversized file is a mismatch and is never read whole.
    /// </summary>
    private static bool SameBytes(string path, byte[] want)
    {
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            byte[] got = new byte[want.Length + 1];
            int filled = 0;
            while (filled < got.Length)
            {
                int n = file.Read(got, filled, got.Length - filled);
                if (n == 0) break;
                filled += n;
            }
            return filled == want.Length && got.AsSpan(0, filled).SequenceEqual(want);
        }
        catch (IOException)
        {
            return false;
        }
        catch (UnauthorizedAccessException)
        {
            return false;
        }
    }

    // ── The default script ────────────────────────────────────────────────────

    private static string RunDefault(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        var near = Viewer(h, NearId, NearAt);
        var far = Viewer(h, FarId, FarAt);
        var nearChat = new List<ChatCall>();
        var farChat = new List<ChatCall>();
        near.OnReceivedChatMessage += (m, t, p, n, f, o, s, a) => { lock (nearChat) nearChat.Add(new ChatCall(m, t, p, n, f, o, s, a)); };
        far.OnReceivedChatMessage += (m, t, p, n, f, o, s, a) => { lock (farChat) farChat.Add(new ChatCall(m, t, p, n, f, o, s, a)); };

        string source = Constants.DefaultScriptText;
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.Said.Count > 0, Cap))
            throw new InvalidOperationException("the default script did not finish state_entry: " + h.Diagnose(item));
        // A fixed window after it, so an event or a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the default script is " + h.RunStateOf(item));

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        Line(sb, "prim " + PrimName + " " + Source + " owner " + Owner + " at " + V(PrimAt));
        Line(sb, "viewer near " + NearId + " at " + V(NearAt));
        Line(sb, "viewer far " + FarId + " at " + V(FarAt));
        foreach (string e in tap.Log) Line(sb, "event " + e);
        foreach (var (channel, message) in h.SaidOn) Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        ChatCall[] nearCalls;
        ChatCall[] farCalls;
        lock (nearChat) nearCalls = nearChat.ToArray();
        lock (farChat) farCalls = farChat.ToArray();
        foreach (ChatCall c in nearCalls) Line(sb, "chat near " + c.Fields());
        foreach (ChatCall c in farCalls) Line(sb, "chat far " + c.Fields());
        // TestClient takes SendChatMessage's arguments before any bytes are made. Each call is handed to the pin's
        // own LLClientView.SendChatMessage on a fresh circuit, and the datagram it puts on the socket is recorded.
        foreach (ChatCall c in nearCalls) Line(sb, "packet near " + Hex(c.Datagram()));
        foreach (ChatCall c in farCalls) Line(sb, "packet far " + Hex(c.Datagram()));
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    private static TestClient Viewer(SchedulerHarness h, UUID id, Vector3 at)
    {
        var sp = SceneHelpers.AddScenePresence(h.Scene, id);
        sp.AbsolutePosition = at;
        if (Vector3.Distance(sp.AbsolutePosition, at) > 0.01f)
            throw new InvalidOperationException("viewer " + id + " is at " + sp.AbsolutePosition + ", not " + at);
        return (TestClient)sp.ControllingClient;
    }

    /// <summary>One SendChatMessage call a viewer's TestClient received, with the arguments as passed.</summary>
    private sealed record ChatCall(
        string Message, byte Type, Vector3 From, string Name, UUID Source, UUID Owner, byte SourceType, byte Audible)
    {
        public string Fields()
            => "type " + Type + " source " + SourceType + " audible " + Audible
               + " from " + Source + " owner " + Owner + " at " + V(From)
               + " name " + Hex(Encoding.UTF8.GetBytes(Name ?? string.Empty))
               + " message " + Hex(Encoding.UTF8.GetBytes(Message ?? string.Empty));

        /// <summary>
        /// The datagram the pin's LLClientView.SendChatMessage sends for this call: the first reliable packet of a
        /// fresh LLUDPClient, sent through LLUDPServer to a loopback socket and read back from it.
        /// </summary>
        public byte[] Datagram()
        {
            using var listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            var remote = (IPEndPoint)listener.Client.LocalEndPoint!;
            using var serverSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            serverSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            var server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(server, "m_udpSocket", serverSocket);
            var rates = new ThrottleRates(new IniConfigSource(new StringReader("")));
            var parent = new TokenBucket(null, rates.Total, rates.Total);
            var client = new LLUDPClient(server, rates, parent, 1, UUID.Zero, remote, 0, 0);
            if (!client.IsConnected)
                throw new InvalidOperationException("the capture circuit is not connected");
            var view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(view, "m_udpServer", server);
            SetMember(view, "m_udpClient", client);
            view.SendChatMessage(Message, Type, From, Name, Source, Owner, SourceType, Audible);
            listener.Client.ReceiveTimeout = 2000;
            IPEndPoint from = new(IPAddress.Any, 0);
            byte[] got = listener.Receive(ref from);
            if (got.Length < 10 || got[0] != 0x40 || got[1] != 0 || got[2] != 0 || got[3] != 0 || got[4] != 1
                || got[6] != 0xff || got[7] != 0xff || got[8] != 0 || got[9] != 139)
                throw new InvalidOperationException(
                    "the chat datagram is not the first reliable ChatFromSimulator "
                    + Convert.ToHexString(got.AsSpan(0, Math.Min(10, got.Length))));
            if (client.CurrentSequence != 1)
                throw new InvalidOperationException("the capture circuit is at sequence " + client.CurrentSequence);
            listener.Client.ReceiveTimeout = 200;
            try
            {
                listener.Receive(ref from);
                throw new InvalidOperationException("SendChatMessage sent more than one datagram");
            }
            catch (SocketException e) when (e.SocketErrorCode == SocketError.TimedOut)
            {
            }
            return got;
        }
    }

    private static void SetMember(object target, string name, object value)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
            {
                field.SetValue(target, value);
                return;
            }
        }
        throw new InvalidOperationException(name + " was not found");
    }

    // ── The flood ─────────────────────────────────────────────────────────────

    private static string RunFlood(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        UUID item = h.RezScript(FloodScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the flood script did not reach llSleep: " + h.Diagnose(item));
        if (tap.Queue().Count != 0)
            throw new InvalidOperationException("the flood script's queue is not empty before the flood");

        var exe = h.Engine.GetType().GetField("m_ExeScheduler", BindingFlags.NonPublic | BindingFlags.Instance)!.GetValue(h.Engine)!;
        var post = exe.GetType().GetMethod("PostEvent")!;
        var posts = new List<(SupportedEventList.Events Type, PostedEvent Evt, Ref<bool> Completed)>();
        foreach (var (type, count) in FloodPosts)
        {
            for (int i = 0; i < count; i++)
            {
                var done = new Ref<bool>();
                var evt = new PostedEvent
                {
                    EventType = type,
                    Args = type switch
                    {
                        SupportedEventList.Events.TOUCH_START => new object[] { 1 },
                        SupportedEventList.Events.ON_REZ => new object[] { 0 },
                        _ => Array.Empty<object>(),
                    },
                    Completed = () => done.Value = true,
                };
                posts.Add((type, evt, done));
                post.Invoke(exe, new object[] { item, evt });
            }
        }
        // One pass of the execution scheduler takes the posts in; the script sleeps through it.
        tap.ExePass();
        if (h.RunStateOf(item) != "Sleeping")
            throw new InvalidOperationException("the flood script woke: " + h.RunStateOf(item));
        var exePending = exe.GetType().GetProperty("PendingEventCount", BindingFlags.NonPublic | BindingFlags.Instance)!;
        if ((int)exePending.GetValue(exe)! != 0)
            throw new InvalidOperationException("posts are still pending after the pass");

        List<PostedEvent> queue = tap.Queue();
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(FloodScript))));
        Line(sb, "busy " + h.RunStateOf(item));
        int dropped = 0;
        for (int i = 0; i < posts.Count; i++)
        {
            var (type, evt, completed) = posts[i];
            bool queued = queue.Any(q => ReferenceEquals(q, evt));
            if (queued == completed.Value)
                throw new InvalidOperationException($"post {i + 1} is {(queued ? "queued and completed" : "neither queued nor completed")}");
            if (!queued) dropped++;
            Line(sb, $"post {i + 1} {type} {(queued ? "queued" : "dropped")}");
        }
        Line(sb, "posted " + posts.Count);
        Line(sb, "dropped " + dropped);
        Line(sb, "queued " + queue.Count);
        foreach (var evt in queue)
        {
            int index = posts.FindIndex(p => ReferenceEquals(p.Evt, evt));
            if (index < 0) throw new InvalidOperationException("the queue holds an event the flood did not post: " + evt.EventType);
            Line(sb, $"queue {index + 1} {evt.EventType}");
        }
        return sb.ToString();
    }

    // ── The strings (P4.F1.7, Q341) ───────────────────────────────────────────

    private static string RunStrings(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        string source = StringsScript;
        UUID item = h.RezScript(source, StringsAsset, StringsItem);
        var tap = new EventTap(h, item);
        // The script ends in a throw: PhloxExecutionScheduler.TerminateWithError
        // sets RunState to Killed and shouts the error on DEBUG_CHANNEL. Either
        // signal ends the pump; the shout is the one that carries the pin's
        // exact wording, so it is recorded like every other say.
        if (!tap.PumpUntil(
                () => h.SaidOn.Any(s => s.Message.StartsWith("Script error:")) || h.RunStateOf(item) == "Killed",
                Cap))
        {
            throw new InvalidOperationException("the strings script did not reach its throw: " + h.Diagnose(item));
        }
        // A fixed window after the kill, so a line that comes late is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(200));

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        Line(sb, "asset " + StringsAsset + " item " + StringsItem);
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "queue " + (h.InterpreterFor(item) == null
            ? "(no interpreter)"
            : tap.Queue().Count.ToString(CultureInfo.InvariantCulture)));
        return sb.ToString();
    }

    // ── The overflow (Q341 review fix) ────────────────────────────────────────

    private static string RunOverflow(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        string source = OverflowScript;
        UUID item = h.RezScript(source, OverflowAsset, OverflowItem);
        var tap = new EventTap(h, item);
        // The script ends in a throw: PhloxExecutionScheduler.TerminateWithError
        // sets RunState to Killed and shouts the OverflowException on
        // DEBUG_CHANNEL. Either signal ends the pump; the shout is recorded
        // like every other say.
        if (!tap.PumpUntil(
                () => h.SaidOn.Any(s => s.Message.StartsWith("Script error:")) || h.RunStateOf(item) == "Killed",
                Cap))
        {
            throw new InvalidOperationException("the overflow script did not reach its throw: " + h.Diagnose(item));
        }
        // A fixed window after the kill, so a line that comes late is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(200));

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        Line(sb, "asset " + OverflowAsset + " item " + OverflowItem);
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "queue " + (h.InterpreterFor(item) == null
            ? "(no interpreter)"
            : tap.Queue().Count.ToString(CultureInfo.InvariantCulture)));
        return sb.ToString();
    }

    // ── Reset and state change (P4.19g) ───────────────────────────────────────

    /// <summary>One section of the reset run: the engine it ran on and its recorded lines.</summary>
    private sealed record Section(string Engine, string Body);

    /// <summary>
    /// P4.19g's recording. The engine clock is the pin's test seam (Clock.SetSourceForTesting), frozen and
    /// moved by hand, so a sleep, a timer wake and the reset throttle's one-second period are exact and the
    /// run is reproducible. Each section is its own harness, as the default and flood runs are, and the
    /// chat throttle is off so that only the reset throttle can put a script to sleep. Every section asserts
    /// the behavior the row names before it records what the engine did.
    /// </summary>
    private static string RunReset(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section[] sections =
            {
                RunStateChange(yengine, ref now),
                RunTimer(yengine, ref now),
                RunGlobalsReset(yengine, ref now),
                RunResetStorm(yengine, ref now),
            };
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the reset sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the reset run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in ResetScripts)
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>reset.lsl: the four scripts, each behind a "// == &lt;name> ==" marker line.</summary>
    private static string ResetLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in ResetScripts)
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// The state change (PhloxExecutionScheduler.OnStateChange): state_exit then state_entry, the event
    /// queue cleared with the touches waiting on it, and the listens released. Three touch_start posts
    /// queue while the script sleeps in state_entry; the first one to wake changes the state, and the
    /// other two are cleared with the queue instead of running.
    /// </summary>
    private static Section RunStateChange(bool yengine, ref ulong now)
    {
        using var h = ResetHarness(yengine);
        UUID item = h.RezScript(ResetScripts[0].Source);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the state-change script never slept: " + h.Diagnose(item));
        int armed = h.Engine.ListenManager.ListenCount;
        Require(armed == 1, "the state-change script has " + armed + " listens after state_entry");
        for (int i = 0; i < 3; i++)
            exe.PostEvent(item, new PostedEvent
            {
                EventType = SupportedEventList.Events.TOUCH_START,
                Args = new object[] { 1 },
            });
        if (!tap.PumpUntil(() => tap.Queue().Count == 3, Cap))
            throw new InvalidOperationException("the three touches never queued: " + h.Diagnose(item));

        now += 30_000;   // the llSleep(30.0) wake
        if (!tap.PumpUntil(() => CountSaid(h, "quiet") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the state change never finished: " + h.Diagnose(item));

        Require(h.Engine.ListenManager.ListenCount == 0, "listens survived the state change");
        Require(tap.Queue().Count == 0, "the event queue survived the state change");
        string[] said = ScriptLines(h);
        Require(said.SequenceEqual(new[] { "entry", "touched", "exit", "quiet" }),
            "the state change said [" + string.Join(",", said) + "]");
        string[] log = tap.Log.ToArray();
        Require(log[0] == "STATE_ENTRY ran", "the first event was not state_entry: " + string.Join(",", log));
        int exit = Array.FindIndex(log, e => e == "STATE_EXIT ran");
        int entry = Array.FindLastIndex(log, e => e == "STATE_ENTRY ran");
        Require(exit >= 0 && entry > exit, "state_exit did not run before state_entry: " + string.Join(",", log));
        Require(log.Count(e => e == "TOUCH_START dropped") == 2 && log.Count(e => e == "TOUCH_START ran") == 1,
            "the cleared touches are not two dropped and one ran: " + string.Join(",", log));

        var sb = new StringBuilder();
        Line(sb, "section state-change");
        Line(sb, "listens armed " + armed);
        Line(sb, "queued 3");
        for (int i = 1; i <= 3; i++) Line(sb, "queue " + i + " TOUCH_START");
        foreach (string e in log) Line(sb, "event " + e);
        foreach (string s in said) Line(sb, "said " + s);
        Line(sb, "listens after 0");
        Line(sb, "queue after 0");
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The timer across a state change (PhloxExecutionScheduler.FindEventHandler and CheckAndResetTimer):
    /// an armed timer carries into a new state that has timer() and is not re-armed into one that has
    /// none. The engine clock is moved by hand, so one 250 ms step is exactly one 0.2 s tick. Each tick's
    /// handler is captured as it runs, inside the pass that woke it, and its place in the event trace on
    /// each side of the two state changes is required before the section is recorded.
    /// </summary>
    private static Section RunTimer(bool yengine, ref ulong now)
    {
        using var h = ResetHarness(yengine);
        UUID item = h.RezScript(ResetScripts[1].Source);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the timer script never started: " + h.Diagnose(item));
        int armed = TimerHandles(exe);
        Require(armed == 1, "the armed timer has " + armed + " handles");

        now += 250;
        if (!tap.PumpUntil(() => CountSaid(h, "tick") >= 1, Cap))
            throw new InvalidOperationException("the armed timer never ticked: " + h.Diagnose(item));
        Require(CountSaid(h, "tick") == 1, "one 250 ms step ticked " + CountSaid(h, "tick") + " times");

        Drive(h, "d:keep");
        if (!tap.PumpUntil(() => CountSaid(h, "withtimer") == 1, Cap))
            throw new InvalidOperationException("the state with timer() never ran: " + h.Diagnose(item));
        int kept = TimerHandles(exe);
        Require(kept == 1, "the timer was not re-armed into the state that has timer(): " + kept + " handles");
        now += 250;
        if (!tap.PumpUntil(() => CountSaid(h, "tick") >= 2, Cap))
            throw new InvalidOperationException("the carried timer never ticked in the state that has timer()");
        Require(CountSaid(h, "tick") == 2, "the carried timer ticked " + CountSaid(h, "tick") + " times in one step");

        Drive(h, "d:drop");
        if (!tap.PumpUntil(() => CountSaid(h, "notimer") == 1, Cap))
            throw new InvalidOperationException("the state without timer() never ran: " + h.Diagnose(item));
        int dropped = TimerHandles(exe);
        Require(dropped == 0, "the timer survived into the state without timer(): " + dropped + " handles");
        now += 1000;
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        Require(CountSaid(h, "tick") == 2, "the dropped timer ticked " + CountSaid(h, "tick") + " times in total");

        // The event trace carries each timer handler where it ran: the first tick before
        // the listen that changes to the state that keeps it, and the carried tick
        // between that state's state_entry and the listen that changes to the state
        // that drops it. A timer wake posts its event inside a DoWork pass and the
        // same pass delivers it (CheckSleepingScripts, ProcessEventQueue), so the tap
        // wraps the handler's Completed as it is posted (EventTap's post hook); the
        // position below is the completion order the scheduler really ran.
        string[] log = tap.Log.ToArray();
        var tickAt = new List<int>();
        for (int i = 0; i < log.Length; i++)
            if (log[i] == "TIMER ran") tickAt.Add(i);
        Require(tickAt.Count == 2 && !log.Contains("TIMER dropped"),
            "the timer trace is not two ran timer handlers: " + string.Join(",", log));
        int keepListen = Array.FindIndex(log, e => e == "LISTEN ran");
        Require(keepListen >= 0 && tickAt[0] < keepListen,
            "the first tick did not run before the state change that keeps the timer: " + string.Join(",", log));
        int withEntry = -1;
        for (int i = tickAt[0] + 1; i < log.Length; i++)
            if (log[i] == "STATE_ENTRY ran") { withEntry = i; break; }
        int dropListen = -1;
        for (int i = withEntry + 1; i < log.Length; i++)
            if (log[i] == "LISTEN ran") { dropListen = i; break; }
        Require(withEntry >= 0 && dropListen >= 0 && tickAt[1] > withEntry && tickAt[1] < dropListen,
            "the carried tick did not run between the state that has timer() and the next listen: "
            + string.Join(",", log));

        var sb = new StringBuilder();
        Line(sb, "section timer");
        Line(sb, "timers armed " + armed);
        Line(sb, "ticks after arm 1");
        Line(sb, "timers kept " + kept);
        Line(sb, "ticks after keep 2");
        Line(sb, "timers dropped " + dropped);
        Line(sb, "ticks after drop 2");
        foreach (string e in tap.Log) Line(sb, "event " + e);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The reset (LSLSystemAPI.OnScriptReset and PhloxExecutionScheduler.ResetNow): a global does not
    /// survive llResetScript, and the events waiting on the queue are cleared with it. The script sleeps
    /// in a handler, two touches queue behind the sleep, and the handler's llResetScript clears them and
    /// starts the state again with the global back at its default.
    /// </summary>
    private static Section RunGlobalsReset(bool yengine, ref ulong now)
    {
        using var h = ResetHarness(yengine);
        UUID item = h.RezScript(ResetScripts[2].Source);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry g 0") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the globals script never started: " + h.Diagnose(item));

        Drive(h, "d:set");
        if (!tap.PumpUntil(() => CountSaid(h, "set 42") == 1, Cap))
            throw new InvalidOperationException("the global was never set: " + h.Diagnose(item));

        Drive(h, "d:go");
        if (!tap.PumpUntil(() => CountSaid(h, "busy") == 1 && h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the busy handler never slept: " + h.Diagnose(item));
        var signalled = new bool[2];
        for (int i = 0; i < 2; i++)
        {
            int slot = i;
            exe.PostEvent(item, new PostedEvent
            {
                EventType = SupportedEventList.Events.TOUCH_START,
                Args = new object[] { 1 },
                Completed = () => Volatile.Write(ref signalled[slot], true),
            });
        }
        if (!tap.PumpUntil(() => tap.Queue().Count == 2, Cap))
            throw new InvalidOperationException("the two touches never queued: " + h.Diagnose(item));

        now += 1000;   // the llSleep(1.0) wake, into the llResetScript
        if (!tap.PumpUntil(() => CountSaid(h, "entry g 0") == 2
                && Volatile.Read(ref signalled[0]) && Volatile.Read(ref signalled[1]), Cap))
            throw new InvalidOperationException("the reset never finished: " + h.Diagnose(item));

        Require(CountSaid(h, "touched") == 0, "a queued touch ran after the reset");
        Require(ResetSleeps(h, item) == 0, "one reset was throttled");
        string[] said = ScriptLines(h);
        Require(said.SequenceEqual(new[] { "entry g 0", "set 42", "busy", "entry g 0" }),
            "the reset said [" + string.Join(",", said) + "]");

        var sb = new StringBuilder();
        Line(sb, "section globals-reset");
        Line(sb, "said entry g 0");
        Line(sb, "said set 42");
        Line(sb, "said busy");
        Line(sb, "queued 2");
        Line(sb, "queue 1 TOUCH_START");
        Line(sb, "queue 2 TOUCH_START");
        Line(sb, "cleared 2");
        Line(sb, "said entry g 0");
        Line(sb, "touched 0");
        Line(sb, "reset-sleeps 0");
        foreach (string e in tap.Log) Line(sb, "event " + e);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The reset throttle (LSLSystemAPI.ThrottleScriptResets): more than 5 resets in one second of the
    /// engine clock and the sixth sleeps 5 s before its fresh state_entry, with one warning on the debug
    /// channel. The clock is frozen for the whole storm, so all six resets fall in one second, and is then
    /// moved by hand to show the sleep lasts the full 5 s.
    /// </summary>
    private static Section RunResetStorm(bool yengine, ref ulong now)
    {
        using var h = ResetHarness(yengine);
        UUID item = h.RezScript(ResetScripts[3].Source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the storm script never started: " + h.Diagnose(item));
        Require(ResetSleeps(h, item) == 0, "the storm script slept before the storm");

        for (int i = 1; i <= 5; i++)
        {
            Drive(h, "d:reset");
            if (!tap.PumpUntil(() => CountSaid(h, "entry") == i + 1, Cap))
                throw new InvalidOperationException(
                    "reset " + i + " never ran a fresh state_entry: " + h.Diagnose(item));
        }

        Drive(h, "d:reset");   // the sixth in the same frozen second
        if (!tap.PumpUntil(() => ResetSleeps(h, item) > 0 || h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the sixth reset was not throttled: " + h.Diagnose(item));
        var state = (RuntimeState)h.StateOf(item);
        ulong wake = state.NextWakeup - InWorldz.Phlox.Util.Clock.Now;
        Require(ResetSleeps(h, item) == 1, "reset sleeps: " + ResetSleeps(h, item));
        Require(wake == 5000, "the throttle wake is " + wake + " ms, not 5000");
        Require(h.RunStateOf(item) == "Sleeping", "the throttled script is " + h.RunStateOf(item));
        int warnings = h.SaidOn.Count(s => s.Channel == 0x7FFFFFFF && s.Message.Contains("too frequently"));
        Require(warnings == 1, "the storm warned " + warnings + " times, not once");
        int entries = CountSaid(h, "entry");
        Require(entries == 6, "the sixth reset ran state_entry before its sleep: " + entries + " entries");

        now += 4999;
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        Require(h.RunStateOf(item) == "Sleeping", "the script woke before the 5 s were up");
        Require(CountSaid(h, "entry") == 6, "state_entry ran before the 5 s were up");
        now += 1;
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 7, Cap))
            throw new InvalidOperationException("the script never woke from the throttle: " + h.Diagnose(item));

        var sb = new StringBuilder();
        Line(sb, "section reset-storm");
        Line(sb, "reset-sleeps before 0");
        Line(sb, "resets 6");
        Line(sb, "throttled-at 6");
        Line(sb, "reset-sleeps 1");
        Line(sb, "runstate Sleeping");
        Line(sb, "wake 5000");
        Line(sb, "warned " + (warnings == 1 ? "yes" : "no"));
        Line(sb, "warned-count " + warnings);
        Line(sb, "entries 6");
        Line(sb, "entries after wake 7");
        return new Section(h.Engine.Name, sb.ToString());
    }

    // ── The permission grants ─────────────────────────────────────────────────

    /// <summary>
    /// P4.19h: the same gated call twice. With the mask empty the pin refuses
    /// llTakeControls and shouts its text on DEBUG_CHANNEL (ShoutError,
    /// LSLSystemAPI.cs). The script then asks its owner for
    /// PERMISSION_TAKE_CONTROLS; the pin hooks the owner's client and sends the
    /// question (SendScriptQuestion, which the TestClient records), the owner
    /// answers with exactly what was asked (FireScriptAnswer, the viewer's
    /// ScriptAnswerYes path), and the pin grants the bit and posts
    /// run_time_permissions. The second llTakeControls proceeds and leaves the
    /// Control record (RuntimeState.MiscAttr.Control) the take writes. The
    /// granter line carries the granter the engine noted for the answer
    /// (NoteItemGrant notes it in the script's state), not the recorder's input
    /// constant, so the recording is evidence the pin attributed the grant to
    /// the owner that answered.
    /// </summary>
    private static string RunPermissions(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        // The owner answers as a resident, so the grant has a granter the scene knows.
        var granter = Viewer(h, Owner, GranterAt);

        UUID item = h.RezScriptInto(part, PermissionsScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && Questions(granter).Count > 0, Cap))
            throw new InvalidOperationException("the permission script did not finish state_entry: " + h.Diagnose(item));

        List<(UUID TaskID, UUID ItemID, int Question)> asked = Questions(granter);
        if (asked.Count != 1)
            throw new InvalidOperationException("the pin asked " + asked.Count + " questions, not one");
        (UUID taskID, UUID itemID, int question) = asked[0];
        if (taskID != Source || question != global::Phlox.ScriptEngine.SlConst.PERMISSION_TAKE_CONTROLS)
            throw new InvalidOperationException(
                "the question is not the prim's TAKE_CONTROLS request: " + taskID + " " + question);

        // The viewer allows exactly what the pin asked.
        granter.FireScriptAnswer(taskID, itemID, question);
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.RUN_TIME_PERMISSIONS), Cap))
            throw new InvalidOperationException("run_time_permissions did not run: " + h.Diagnose(item));
        // A fixed window after it, as the default run takes, so nothing later is left out.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the permission script is " + h.RunStateOf(item));

        // The Control record the proceeded call writes: controls, accept, pass_on.
        object state = h.StateOf(item) ?? throw new InvalidOperationException("the script has no state");
        var misc = (IDictionary)state.GetType().GetField("MiscAttributes")!.GetValue(state)!;
        int control = (int)RuntimeState.MiscAttr.Control;
        if (!misc.Contains(control))
            throw new InvalidOperationException("the granted call left no Control record");
        var record = (object[])misc[control]!;
        if (record.Length != 3)
            throw new InvalidOperationException("the Control record holds " + record.Length + " values, not three");

        // The granter the engine noted for the answer: PermsChange stores the
        // answering client's agent id on the item (LSLSystemAPI.cs 3317), and
        // GrantChanged notes the grant in the script's state through
        // NoteItemGrant (LSLSystemAPI.cs 1285). The granter line below carries
        // this observed value, not the recorder's input constant, so the
        // recording is evidence the pin attributed the grant to the owner that
        // answered; were the engine to attribute it elsewhere, the line would
        // record that and the match test's granter assertion would go red.
        object noted = state.GetType().GetField("PermsGranter")?.GetValue(state);
        string notedGranter = noted as string;
        if (string.IsNullOrEmpty(notedGranter))
            throw new InvalidOperationException("the engine noted no granter for the grant");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(PermissionsScript))));
        Line(sb, "prim " + PrimName + " " + Source + " owner " + Owner + " at " + V(PrimAt));
        Line(sb, "granter " + notedGranter + " at " + V(GranterAt));
        foreach (string e in tap.Log) Line(sb, "event " + e);
        foreach (var (channel, message) in h.SaidOn) Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "question " + taskID + " " + question);
        Line(sb, "answer " + question);
        Line(sb, "controls " + record[0] + " " + record[1] + " " + record[2]);
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    // ── The P4.F1.2 conversion cases ──────────────────────────────────────────

    private static string RunIntValues(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        string source = IntScript();
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= IntCases.Length && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the int script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the int script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != IntCases.Length)
            throw new InvalidOperationException($"the int script said {h.SaidOn.Count} lines, not {IntCases.Length}");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException("the int script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    private static string RunIntKill(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);

        // RezScript rez's into the harness prim and takes the asset id, so
        // the kill shout the pin records — TerminateWithError speaks the
        // script's asset key (PhloxExecutionScheduler.cs 3475) — carries the
        // fixed key below and the recording reproduces.
        UUID item = h.RezScript(KillScript, KillAsset);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap))
            throw new InvalidOperationException("the kill script was not killed: " + h.Diagnose(item));
        // A fixed window after it, so chat that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));

        // The stop the pin records for the dead script: RunState Killed, the
        // GeneralEnable flag off, and the termination reason the engine's
        // message (TerminateWithError, PhloxExecutionScheduler.cs 3452-3476).
        string status = h.StatusOf(item);
        if (!status.Contains("RunState=Killed") || !status.Contains("GeneralEnable=False") ||
            !status.Contains("terminated=Attempted to divide by zero."))
            throw new InvalidOperationException("the killed script's status is " + status);
        bool onRunQueue = h.IsOnRunQueue(item);
        if (onRunQueue)
            throw new InvalidOperationException("the killed script is still on the run queue");

        // Exactly two lines of chat: the "before" say and the shout on
        // DEBUG_CHANNEL. "after" was never said — the script died before it.
        if (h.SaidOn.Count != 2)
            throw new InvalidOperationException($"the kill run said {h.SaidOn.Count} lines, not two");
        var (firstChannel, firstMessage) = h.SaidOn[0];
        if (firstChannel != 0 || firstMessage != "before")
            throw new InvalidOperationException($"the first say is {firstChannel} {firstMessage}");
        var (shoutChannel, shoutMessage) = h.SaidOn[1];
        if (shoutChannel != global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL)
            throw new InvalidOperationException("the kill shout is on channel " + shoutChannel);
        string expected =
            "Script error: Script " + KillAsset +
            " encountered a problem and was stopped: Attempted to divide by zero.";
        if (shoutMessage != expected)
            throw new InvalidOperationException("the kill shout is " + shoutMessage);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(KillScript))));
        Line(sb, "asset " + KillAsset);
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "status " + status);
        Line(sb, "on-run-queue " + (onRunQueue ? "true" : "false"));
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    /// <summary>The permission questions the pin sent to this viewer, as recorded.</summary>
    private static List<(UUID TaskID, UUID ItemID, int Question)> Questions(TestClient client)
    {
        lock (client.ScriptQuestions) return client.ScriptQuestions.ToList();
    }


    // ── Touch and collision (P4.19m) ──────────────────────────────────────────

    /// <summary>
    /// P4.19m's recording. The engine clock is the pin's test seam (Clock.SetSourceForTesting),
    /// frozen and moved by hand as the reset run's is, so the touch repeat's 100 ms interval
    /// (PhloxExecutionScheduler.TOUCH_INTERVAL) is exact and the run is reproducible. Each
    /// section is its own harness, as the default, flood and reset runs are, and the chat
    /// throttle is off so a frozen clock cannot deadlock a throttled say's sleep. The touch
    /// sections drive the region's real grab path (Scene.ProcessObjectGrab and friends, what
    /// client.OnGrabObject and OnGrabUpdate are wired to) and the scene's real collision
    /// triggers (EventManager.TriggerScriptCollidingStart and TriggerScriptLandColliding, the
    /// calls SceneObjectPart's physics path makes); the harness has no physics, so those two
    /// triggers stand in for it. Every section asserts the behavior the row names before it
    /// records what the engine did.
    /// </summary>
    private static string RunTouchCollision(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section[] sections =
            {
                RunTouchSection(yengine, ref now),
                RunFoldSection(yengine, ref now),
                RunRepeatSection(yengine, ref now),
                RunNoHandlerSection(yengine, ref now),
                RunLandSection(yengine, ref now),
            };
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the touch sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the touch run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in TouchScripts)
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>touchcollision.lsl: the six scripts, each behind a "// == &lt;name> ==" marker line.</summary>
    private static string TouchLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in TouchScripts)
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// One touch event (PhloxEngine.OnObjectGrab): the region's grab path raises the engine's
    /// subscription, which posts touch_start with the toucher's detect record to the scripts of
    /// the touched prim. The script has no touch() handler, so nothing repeats: the recording
    /// holds exactly one TOUCH_START, ran, with one detect record carrying the toucher's key,
    /// name, type and position, a zero grab and the touched prim's link number. The frozen clock
    /// moves past the repeat's interval before the trace is read, so the section also controls
    /// for an implementation that arms a repeat for a handler-less script: its wake fires at the
    /// interval and the trace would carry the TOUCH it posted, ran or dropped.
    /// </summary>
    private static Section RunTouchSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        UUID item = h.RezScript(TouchScripts[0].Source);
        var tap = new EventTap(h, item);
        TestClient client = Toucher(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the touch script never started: " + h.Diagnose(item));

        Grab(h, client);
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "tstart 1") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the touch never ran: " + h.Diagnose(item));
        now += 100;   // the repeat's interval, elapsed: a script without a touch() handler arms no repeat, so nothing comes
        tap.PumpFor(TimeSpan.FromMilliseconds(300));   // a window for anything that should not come, inside and past the interval

        string[] log = tap.Log.ToArray();
        Require(log.SequenceEqual(new[] { "STATE_ENTRY ran", "TOUCH_START ran" }),
            "the touch trace is not one state_entry and one touch_start: " + string.Join(",", log));
        Require(ScriptLines(h).SequenceEqual(new[] { "entry", "tstart 1" }),
            "the touch said [" + string.Join(",", ScriptLines(h)) + "]");
        Require(tap.Queue().Count == 0, "the touch script's queue is not empty");
        Done start = tap.Dones.Single(d => d.Type == SupportedEventList.Events.TOUCH_START);
        Require(start.Evt.Args is { Length: 1 } && start.Evt.Args[0] is 1,
            "touch_start was posted with arguments [" + string.Join(",", start.Evt.Args ?? Array.Empty<object>()) + "]");
        DetectVariables[] vars = start.Evt.DetectVars ?? Array.Empty<DetectVariables>();
        Require(vars.Length == 1, "touch_start carries " + vars.Length + " detect records, not one");
        Require(vars[0].Key == ToucherId.ToString(), "touch_start detected " + vars[0].Key + ", not the toucher");
        Require(vars[0].Name == client.Name, "touch_start detected the name [" + vars[0].Name + "]");
        Require(vars[0].Type == DetectParams.AGENT, "touch_start detected type " + vars[0].Type);
        Require(SamePoint(vars[0].Pos, ToucherAt), "touch_start detected the position " + V(vars[0].Pos));
        Require(IsZero(vars[0].Grab), "touch_start detected the grab " + V(vars[0].Grab) + ", not a zero offset");
        Require(vars[0].LinkNumber == h.Prim.LinkNum, "touch_start detected link " + vars[0].LinkNumber);

        var sb = new StringBuilder();
        Line(sb, "section touch");
        Line(sb, "toucher " + ToucherId + " at " + V(ToucherAt));
        AppendEvents(sb, tap);
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "queue after " + tap.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A grab update folded onto the touch repeat already waiting (PhloxExecutionScheduler
    /// .FoldGrabUpdate, called from ProcessEventQueue): touch_start arms the 100 ms touch()
    /// repeat, the first repeat runs with the touch's own (zero) offset, and a grab update with
    /// a new offset then completes without becoming an event — FoldGrabUpdate takes its detect
    /// data for the next repeat, which runs 100 ms later carrying it. A wrong implementation
    /// that queued or ran the grab update would show an extra TOUCH event or say; one that took
    /// the data but not the re-arm discipline would move the second repeat.
    /// </summary>
    private static Section RunFoldSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        UUID item = h.RezScript(TouchScripts[1].Source);
        var tap = new EventTap(h, item);
        TestClient client = Toucher(h);
        Require(h.Prim.AbsolutePosition == Vector3.Zero,
            "the touch prim is at " + h.Prim.AbsolutePosition + ", not the origin the offset arithmetic assumes");
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the fold script never started: " + h.Diagnose(item));

        Grab(h, client);
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "tstart") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the fold script's touch_start never ran: " + h.Diagnose(item));

        now += 100;   // the first repeat, with the touch's own zero offset
        if (!tap.PumpUntil(() => CountSaid(h, "touch") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the first repeat never ran: " + h.Diagnose(item));

        GrabUpdate(h, client, FoldOffset);   // folded onto the repeat waiting for +200
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => tap.Dones.Count(d => d.Type == SupportedEventList.Events.TOUCH && !d.Ran) == 1, Cap))
            throw new InvalidOperationException("the grab update neither folded nor ran: " + h.Diagnose(item));
        Require(tap.Queue().Count == 0, "the folded grab update was queued, not folded");
        Require(CountSaid(h, "touch") == 1, "the folded grab update ran a handler");

        now += 100;   // the second repeat, carrying the folded offset
        if (!tap.PumpUntil(() => CountSaid(h, "touch") == 2 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the second repeat never ran: " + h.Diagnose(item));

        Done[] touches = tap.Dones.Where(d => d.Type == SupportedEventList.Events.TOUCH).ToArray();
        Require(touches.Length == 3 && touches[0].Ran && !touches[1].Ran && touches[2].Ran,
            "the touch trace is not repeat, folded grab update, repeat: " + string.Join(",", tap.Log));
        Require(IsZero(GrabOf(touches[0])), "the first repeat carried the grab " + V(GrabOf(touches[0])));
        Require(SamePoint(GrabOf(touches[1]), FoldOffset), "the folded grab update carried " + V(GrabOf(touches[1])));
        Require(SamePoint(GrabOf(touches[2]), FoldOffset),
            "the second repeat carried " + V(GrabOf(touches[2])) + ", not the folded offset");
        Require(ScriptLines(h).SequenceEqual(new[] { "entry", "tstart", "touch", "touch" }),
            "the fold said [" + string.Join(",", ScriptLines(h)) + "]");
        Require(tap.Queue().Count == 0, "the fold script's queue is not empty");

        var sb = new StringBuilder();
        Line(sb, "section fold");
        Line(sb, "toucher " + ToucherId + " at " + V(ToucherAt));
        Line(sb, "grab-offset " + V(FoldOffset));
        AppendEvents(sb, tap);
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "folded 1");
        Line(sb, "queue after " + tap.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The repeated touch held for its interval (PhloxExecutionScheduler.CheckAndResetTouchWait
    /// and ResetTouchInterval): with the clock frozen, a held touch repeats once per 100 ms —
    /// nothing at 99 ms, one repeat at 100, still one at 199, two at 200 — and touch_end stops
    /// it (ProcessObjectDeGrab routes on the touch_end flag a touch() script advertises, and the
    /// scheduler clears TouchActive and takes the wake off the heap), so nothing repeats at 400.
    /// </summary>
    private static Section RunRepeatSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        UUID item = h.RezScript(TouchScripts[2].Source);
        var tap = new EventTap(h, item);
        TestClient client = Toucher(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the repeat script never started: " + h.Diagnose(item));

        Grab(h, client);
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "tstart") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the repeat script's touch_start never ran: " + h.Diagnose(item));

        now += 99;
        tap.PumpFor(TimeSpan.FromMilliseconds(150));
        Require(CountSaid(h, "touch") == 0 && !tap.Dones.Any(d => d.Type == SupportedEventList.Events.TOUCH),
            "the repeat ran inside its 100 ms interval");

        now += 1;
        if (!tap.PumpUntil(() => CountSaid(h, "touch") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the first repeat never ran at the interval");

        now += 99;
        tap.PumpFor(TimeSpan.FromMilliseconds(150));
        Require(CountSaid(h, "touch") == 1, "the repeat ran twice inside one interval");

        now += 1;
        if (!tap.PumpUntil(() => CountSaid(h, "touch") == 2 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the second repeat never ran at the next interval");

        DeGrab(h, client);
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "tend") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("touch_end never ran: " + h.Diagnose(item));

        now += 200;
        tap.PumpFor(TimeSpan.FromMilliseconds(200));
        Require(CountSaid(h, "touch") == 2 && CountSaid(h, "tend") == 1,
            "the repeat outlived the touch: " + CountSaid(h, "touch") + " repeats");

        Require(tap.Log.SequenceEqual(new[]
            {
                "STATE_ENTRY ran", "TOUCH_START ran", "TOUCH ran", "TOUCH ran", "TOUCH_END ran",
            }),
            "the repeat trace is wrong: " + string.Join(",", tap.Log));
        Require(tap.Queue().Count == 0, "the repeat script's queue is not empty");

        var sb = new StringBuilder();
        Line(sb, "section repeat");
        Line(sb, "toucher " + ToucherId + " at " + V(ToucherAt));
        Line(sb, "touches at 99 0");
        Line(sb, "touches at 100 1");
        Line(sb, "touches at 199 1");
        Line(sb, "touches at 200 2");
        Line(sb, "touches after end 2");
        Line(sb, "touches at 400 2");
        AppendEvents(sb, tap);
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "queue after " + tap.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The dropped event when there is no handler (PhloxExecutionScheduler.ProcessEventQueue:
    /// FindEventHandler null signals the event completed and drops it). The collision trigger is
    /// the one SceneObjectPart's physics path raises for a prim that advertises collision_start;
    /// the prim here holds two scripts, one with the handler and one without, so the drop is the
    /// real region's: the post reaches every script in the prim and only the handler-less one
    /// drops it. The detect record both were posted with is the same, and the handler-less
    /// script's queue stays empty.
    /// </summary>
    private static Section RunNoHandlerSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        UUID handled = h.RezScript(TouchScripts[3].Source);
        var tapHandled = new EventTap(h, handled);
        if (!tapHandled.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(handled) == "Waiting", Cap))
            throw new InvalidOperationException("the collide script never started: " + h.Diagnose(handled));
        UUID idle = h.RezScript(TouchScripts[4].Source);
        var tapIdle = new EventTap(h, idle);
        if (!tapIdle.PumpUntil(() => h.RunStateOf(idle) == "Waiting" && tapIdle.Finished(SupportedEventList.Events.STATE_ENTRY), Cap))
            throw new InvalidOperationException("the idle script never finished its state_entry: " + h.Diagnose(idle));

        h.Scene.EventManager.TriggerScriptCollidingStart(h.Prim.LocalId, BoxCollider());
        WaitPrimLane(h);
        if (!tapHandled.PumpUntil(
                () => tapHandled.Finished(SupportedEventList.Events.COLLISION_START)
                    && tapIdle.Finished(SupportedEventList.Events.COLLISION_START)
                    && h.RunStateOf(handled) == "Waiting",
                Cap))
            throw new InvalidOperationException("the collision never reached both scripts: " + h.Diagnose(handled));
        tapHandled.PumpFor(TimeSpan.FromMilliseconds(300));

        Require(tapHandled.Log.SequenceEqual(new[] { "STATE_ENTRY ran", "COLLISION_START ran" }),
            "the handler's trace is wrong: " + string.Join(",", tapHandled.Log));
        Require(tapIdle.Log.SequenceEqual(new[] { "STATE_ENTRY ran", "COLLISION_START dropped" }),
            "the handler-less script's trace is wrong: " + string.Join(",", tapIdle.Log));
        Require(CountSaid(h, "collide 1") == 1 && CountSaid(h, "entry") == 1,
            "the collision said [" + string.Join(",", ScriptLines(h)) + "]");
        Require(tapHandled.Queue().Count == 0 && tapIdle.Queue().Count == 0, "a script's queue is not empty");
        Done done = tapIdle.Dones.Single(d => d.Type == SupportedEventList.Events.COLLISION_START);
        DetectVariables[] vars = done.Evt.DetectVars ?? Array.Empty<DetectVariables>();
        Require(vars.Length == 1, "the collision carries " + vars.Length + " detect records, not one");
        Require(vars[0].Key == ColliderId.ToString() && vars[0].Name == ColliderName,
            "the collision detected " + vars[0].Key + " [" + vars[0].Name + "]");
        Require(SamePoint(vars[0].Pos, ColliderAt), "the collision detected the position " + V(vars[0].Pos));

        var sb = new StringBuilder();
        Line(sb, "section no-handler");
        Line(sb, "collider " + ColliderId + " name " + ColliderName + " at " + V(ColliderAt));
        AppendEvents(sb, tapHandled, "collide");
        AppendEvents(sb, tapIdle, "idle");
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "queue collide after " + tapHandled.Queue().Count);
        Line(sb, "queue idle after " + tapIdle.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// Land collision with an empty detect array (PhloxEngine.OnScriptLandColliding): the trigger
    /// SceneObjectPart raises for a physical prim on the ground carries one ground DetectedObject
    /// at the root's position, and the engine posts one land_collision per collider with the
    /// position as its only argument and an empty detect array, so the script reads the position
    /// and no detect record.
    /// </summary>
    private static Section RunLandSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        // The prim moves off the origin before the script is rezzed, so the ground
        // argument the recording pins is a value only the prim's position can
        // produce: an implementation that posted Vector3.Zero instead of the root's
        // position would record zeros and fail the Require below and the Rust
        // test's literal. The move is the pin's own test pattern (ChatMessageRowTests.cs
        // 38); RezScript rezzes into this prim and does not move it, and the Require
        // reads the position back after the move.
        h.Prim.ParentGroup.AbsolutePosition = PrimAt;
        Require(h.Prim.AbsolutePosition == PrimAt,
            "the land prim is at " + h.Prim.AbsolutePosition + ", not " + V(PrimAt) + " the ground argument is pinned to");
        UUID item = h.RezScript(TouchScripts[5].Source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the land script never started: " + h.Diagnose(item));

        h.Scene.EventManager.TriggerScriptLandColliding(h.Prim.LocalId, GroundCollider(h));
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "land") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the land collision never ran: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(300));

        Require(tap.Log.SequenceEqual(new[] { "STATE_ENTRY ran", "LAND_COLLISION ran" }),
            "the land trace is wrong: " + string.Join(",", tap.Log));
        Require(ScriptLines(h).SequenceEqual(new[] { "entry", "land" }),
            "the land said [" + string.Join(",", ScriptLines(h)) + "]");
        Require(tap.Queue().Count == 0, "the land script's queue is not empty");
        Done done = tap.Dones.Single(d => d.Type == SupportedEventList.Events.LAND_COLLISION);
        Require(done.Evt.DetectVars != null && done.Evt.DetectVars.Length == 0,
            "land collision does not carry an empty detect array");
        Require(done.Evt.Args is { Length: 1 } && done.Evt.Args[0] is Vector3 at && SamePoint(at, h.Prim.AbsolutePosition),
            "land collision was posted with arguments other than the ground position");

        var sb = new StringBuilder();
        Line(sb, "section land");
        Line(sb, "prim at " + V(h.Prim.AbsolutePosition));
        AppendEvents(sb, tap);
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "queue after " + tap.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A harness for the touch run: the chat throttle off, so a frozen engine clock cannot
    /// deadlock a throttled say's sleep, as the reset run turns it off for its own reason.
    /// </summary>
    private static SchedulerHarness TouchHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"), withYEngine: yengine);
        RequireEngines(h, yengine);
        return h;
    }

    /// <summary>The grabbing avatar, placed where the detect record says it is.</summary>
    private static TestClient Toucher(SchedulerHarness h)
    {
        var sp = SceneHelpers.AddScenePresence(h.Scene, ToucherId);
        sp.AbsolutePosition = ToucherAt;
        if (Vector3.Distance(sp.AbsolutePosition, ToucherAt) > 0.01f)
            throw new InvalidOperationException("the toucher is at " + sp.AbsolutePosition + ", not " + ToucherAt);
        return (TestClient)sp.ControllingClient;
    }

    // The region's grab path, as client.OnGrabObject, OnGrabUpdate and the degrab are wired to it
    // (Scene.cs): the prim the viewer grabbed, the offset and the position the update moved to,
    // and the viewer's client. The surface arguments are null, as they are for a touch without
    // surface data: the detect record keeps TOUCH_INVALID_FACE and the invalid ST and UV.

    /// <summary>A grab on the harness prim: touch_start, as OnObjectGrab posts it.</summary>
    private static void Grab(SchedulerHarness h, TestClient client)
        => h.Scene.ProcessObjectGrab(h.Prim.LocalId, Vector3.Zero, client, null);

    /// <summary>
    /// A grab update moving the prim to <paramref name="pos"/>: the engine's handler computes the
    /// offset as pos minus the part's position, so the detect record it posts carries that offset.
    /// </summary>
    private static void GrabUpdate(SchedulerHarness h, TestClient client, Vector3 offset)
        => h.Scene.ProcessObjectGrabUpdate(h.Prim.UUID, offset, h.Prim.AbsolutePosition + offset, client, null);

    /// <summary>The viewer letting go: touch_end, as OnObjectDeGrab posts it.</summary>
    private static void DeGrab(SchedulerHarness h, TestClient client)
        => h.Scene.ProcessObjectDeGrab(h.Prim.LocalId, client, null);

    /// <summary>
    /// Waits for the prim's object-event lane to drain. PostObjectEvent defers the delivery to a
    /// thread-pool work item, and the tap wraps each post's Completed inside that item; pumping
    /// before the lane is empty could run an event whose Completed the tap has not wrapped yet.
    /// The lane is removed after its last post, so waiting it out orders every wrap before any
    /// pass, and the run stays deterministic.
    /// </summary>
    private static void WaitPrimLane(SchedulerHarness h)
    {
        object lanes = h.Engine.GetType().GetField("m_PrimLanes", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(h.Engine);
        var until = DateTime.UtcNow + Cap;
        while (true)
        {
            bool busy;
            lock (lanes) busy = ((IDictionary)lanes).Contains(h.Prim.LocalId);
            if (!busy) return;
            if (DateTime.UtcNow >= until)
                throw new InvalidOperationException("the prim's event lane never drained");
            Thread.Sleep(1);
        }
    }

    /// <summary>
    /// The collider the collision trigger carries: a detected object that is not in the scene, so
    /// the engine keeps what physics saw (PhloxEngine.FilteredColliders' FromDetectedObject path).
    /// </summary>
    private static ColliderArgs BoxCollider()
    {
        var col = new ColliderArgs();
        col.Colliders.Add(new DetectedObject
        {
            keyUUID = ColliderId,
            ownerUUID = UUID.Zero,
            groupUUID = UUID.Zero,
            posVector = ColliderAt,
            rotQuat = Quaternion.Identity,
            velVector = Vector3.Zero,
            nameStr = ColliderName,
            colliderType = 0,
            linkNumber = 0,
        });
        return col;
    }

    /// <summary>
    /// The ground object SceneObjectPart.CreateDetObjectForGround builds: a zero key, the root's
    /// position, and nothing else.
    /// </summary>
    private static ColliderArgs GroundCollider(SchedulerHarness h)
    {
        var col = new ColliderArgs();
        col.Colliders.Add(new DetectedObject
        {
            keyUUID = UUID.Zero,
            ownerUUID = UUID.Zero,
            groupUUID = UUID.Zero,
            posVector = h.Prim.AbsolutePosition,
            rotQuat = Quaternion.Identity,
            velVector = Vector3.Zero,
            nameStr = string.Empty,
            colliderType = 0,
            linkNumber = h.Prim.LinkNum,
        });
        return col;
    }

    /// <summary>
    /// The tap's completed events as recording lines: the event, then the detect records and the
    /// arguments it was posted with. <paramref name="prefix"/> names the script when a section
    /// drives more than one.
    /// </summary>
    private static void AppendEvents(StringBuilder sb, EventTap tap, string prefix = null)
    {
        string tag = prefix == null ? string.Empty : prefix + " ";
        foreach (Done d in tap.Dones)
        {
            Line(sb, "event " + tag + d.Type + (d.Ran ? " ran" : " dropped"));
            // No detect line at all means the post carried no detect data (the scheduler's own
            // posts, like state_entry's, do not); 0 is the engine's empty array, which the land
            // collision posts on purpose.
            if (d.Evt.DetectVars != null)
            {
                Line(sb, "detect " + tag + d.Type + " " + d.Evt.DetectVars.Length);
                for (int i = 0; i < d.Evt.DetectVars.Length; i++)
                {
                    DetectVariables v = d.Evt.DetectVars[i];
                    Line(sb, "record " + tag + i
                        + " key " + v.Key
                        + " name " + Hex(Encoding.UTF8.GetBytes(v.Name ?? string.Empty))
                        + " type " + v.Type
                        + " pos " + V(v.Pos)
                        + " grab " + V(v.Grab)
                        + " link " + v.LinkNumber);
                }
            }
            object[] args = d.Evt.Args ?? Array.Empty<object>();
            if (args.Length > 0)
                Line(sb, "arg " + tag + d.Type + " " + string.Join(" ", args.Select(ArgString)));
        }
    }

    /// <summary>One posted argument: an integer on its own, a vector as its three numbers.</summary>
    private static string ArgString(object a) => a switch
    {
        int i => i.ToString(CultureInfo.InvariantCulture),
        Vector3 v => V(v),
        _ => Convert.ToString(a, CultureInfo.InvariantCulture) ?? string.Empty,
    };

    private static Vector3 GrabOf(Done d)
    {
        DetectVariables[] vars = d.Evt.DetectVars ?? Array.Empty<DetectVariables>();
        Require(vars.Length == 1, "the touch event carries " + vars.Length + " detect records, not one");
        return vars[0].Grab;
    }

    private static bool SamePoint(Vector3 a, Vector3 b)
        => F(a.X) == F(b.X) && F(a.Y) == F(b.Y) && F(a.Z) == F(b.Z);

    private static bool IsZero(Vector3 v) => SamePoint(v, Vector3.Zero);

    // ── Function sleeps (P4.19o) ──────────────────────────────────────────────

    /// <summary>
    /// P4.19o's recording. The engine clock is the pin's test seam
    /// (Clock.SetSourceForTesting), frozen and moved by hand as the reset and
    /// touch runs move it, so every sleep is read back exactly. The engine runs
    /// its shipped anti-abuse defaults for this run — every throttle on,
    /// NotecardPause at sl — because those are the numbers a region runs; the
    /// sections whose control needs a throttle off say so in their harness and
    /// in the recording. Every section asserts the behavior the row names before
    /// it records what the engine left: the wake the call put on the frozen
    /// clock and the run state it left the script in.
    /// </summary>
    private static string RunSleeps(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section[] sections =
            {
                RunSaySection(yengine),
                RunMoveSection(yengine),
                RunEmailSection(yengine),
                RunImSection(yengine),
                RunLinkSection(yengine),
                RunNotecardSection(yengine),
                RunStormSection(yengine, ref now),
                RunHttpCappedSection(yengine),
                RunHttpPressureSection(yengine, ref now),
            };
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the sleep sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the sleeps run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in SleepScripts)
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>sleeps.lsl: the scripts, each behind a "// == &lt;name> ==" marker line.</summary>
    private static string SleepLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in SleepScripts)
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// A harness for a sleeps section: the engine's shipped anti-abuse defaults,
    /// with the section's own settings added by <paramref name="configure"/>
    /// before the engine reads them. The listen rate cap is off as the reset run
    /// turns it off, so no driving post is refused whatever the frozen clock
    /// does to a rate window.
    /// </summary>
    private static SchedulerHarness SleepHarness(bool yengine, Action<IConfigSource> configure = null)
    {
        var h = new SchedulerHarness(cfg => configure?.Invoke(cfg), withYEngine: yengine);
        RequireEngines(h, yengine);
        h.Engine.ListenManager.MaxListenEventsPerSecond = 0;
        return h;
    }

    /// <summary>
    /// A harness for an HTTP section: the module's rate stopped and the pin's
    /// HttpRequestModule on the scene, so llHTTPRequest finds one and its bucket
    /// empties at the call the section means it to empty at. The bucket refills
    /// on the wall clock (Util.GetTimeStamp), which the frozen engine clock
    /// cannot stop, so PrimRequestsPerSec goes to 0; the burst stays the pin's
    /// default 3. The statics the module reads at its first Initialise per
    /// process are the same for both HTTP sections, so the order cannot change
    /// them. <paramref name="inFlightThrottle"/> false is the control's setting.
    /// </summary>
    private static SchedulerHarness HttpHarness(bool yengine, bool inFlightThrottle = true)
    {
        var h = SleepHarness(yengine, cfg =>
        {
            // The harness config carries [InWorldz.Phlox], [Startup] and [YEngine] only. The
            // module's Initialise reads Configs["Network"].GetInt with no null check (the
            // outbound filter null-checks it), so an empty [Network] gives both their defaults.
            cfg.AddConfig("Network");
            cfg.AddConfig("ScriptsHttpRequestModule").Set("PrimRequestsPerSec", "0");
            if (!inFlightThrottle)
                cfg.Configs["InWorldz.Phlox"].Set("HttpInFlightThrottle", "false");
        });
        var module = new HttpRequestModule();
        module.Initialise(h.Config);
        module.AddRegion(h.Scene);
        return h;
    }

    /// <summary>
    /// The sleep a call left on the frozen clock: the milliseconds from now to
    /// the script's NextWakeup and its run state. "none" is the control's
    /// reading — the script is not Sleeping, so no sleep was left.
    /// </summary>
    private static (string Wake, string State) SleepRead(SchedulerHarness h, UUID item)
    {
        string state = h.RunStateOf(item);
        if (state != "Sleeping") return ("none", state);
        var rs = (RuntimeState)h.StateOf(item);
        return ((rs.NextWakeup - InWorldz.Phlox.Util.Clock.Now).ToString(CultureInfo.InvariantCulture), state);
    }

    /// <summary>How many events of one type the tap saw run.</summary>
    private static int Ran(EventTap tap, SupportedEventList.Events type)
        => tap.Dones.Count(d => d.Type == type && d.Ran);

    /// <summary>One touch_start post, as the reset and touch runs drive handlers.</summary>
    private static void PostTouch(PhloxExecutionScheduler exe, UUID item)
        => exe.PostEvent(item, new PostedEvent
        {
            EventType = SupportedEventList.Events.TOUCH_START,
            Args = new object[] { 1 },
        });

    /// <summary>
    /// The throttled say (LSLSystemAPI.ChatSleep at the end of llSay and of
    /// llOwnerSay, PhloxEngine.ChatThrottle default true): 15 ms after each
    /// while the throttle is on, and none with it off — the control the row's
    /// word "throttled" rests on. Both measured calls are state_entry's last
    /// statement, so the two scripts of the first harness are read back
    /// together; the control rez's the same say script with the throttle off.
    /// </summary>
    private static Section RunSaySection(bool yengine)
    {
        // The two harnesses are scoped one after the other: YEngine keeps process-wide
        // state and the harness gate lets only one up at a time, so the first is disposed
        // before its control comes up. What the recording needs is read off the first
        // harness inside its scope.
        string engine;
        string sayWake, sayState, ownerWake, ownerState;
        string[] said;
        {
            using var h = SleepHarness(yengine);
            engine = h.Engine.Name;
            UUID say = h.RezScript(SleepScripts[0].Source);
            UUID owner = h.RezScript(SleepScripts[1].Source);
            var tapSay = new EventTap(h, say);
            var tapOwner = new EventTap(h, owner);
            // Both handlers end in ChatSleep, so each is suspended mid-handler and its
            // Completed never fires (TransitionToWait runs only for a handler that finished);
            // the pump waits for the run state the sleep leaves, not for the finished event.
            if (!tapSay.PumpUntil(() => h.RunStateOf(say) == "Sleeping", Cap))
                throw new InvalidOperationException("the say script never slept: " + h.Diagnose(say));
            if (!tapOwner.PumpUntil(() => h.RunStateOf(owner) == "Sleeping", Cap))
                throw new InvalidOperationException("the owner-say script never slept: " + h.Diagnose(owner));
            (sayWake, sayState) = SleepRead(h, say);
            (ownerWake, ownerState) = SleepRead(h, owner);
            Require(sayWake == "15" && sayState == "Sleeping",
                "the throttled say left wake " + sayWake + " state " + sayState + ", not 15 Sleeping");
            Require(ownerWake == "15" && ownerState == "Sleeping",
                "the throttled owner say left wake " + ownerWake + " state " + ownerState + ", not 15 Sleeping");
            said = ScriptLines(h);
            Require(said.SequenceEqual(new[] { "say" }),
                "the harness heard [" + string.Join(",", said) + "]");
        }

        string offWake, offState;
        {
            using var off = SleepHarness(yengine,
                cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"));
            UUID plain = off.RezScript(SleepScripts[0].Source);
            var tapPlain = new EventTap(off, plain);
            if (!tapPlain.PumpUntil(() => tapPlain.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && off.RunStateOf(plain) == "Waiting", Cap))
                throw new InvalidOperationException(
                    "the chat-throttle-off say did not finish waiting: " + off.Diagnose(plain));
            (offWake, offState) = SleepRead(off, plain);
            Require(offWake == "none" && offState == "Waiting",
                "the chat throttle off still slept: wake " + offWake + " state " + offState);
        }

        var sb = new StringBuilder();
        Line(sb, "section say");
        Line(sb, "chat-throttle true");
        Line(sb, "say wake " + sayWake);
        Line(sb, "say state " + sayState);
        Line(sb, "owner-say wake " + ownerWake);
        Line(sb, "owner-say state " + ownerState);
        foreach (string s in said) Line(sb, "said " + s);
        Line(sb, "chat-throttle false");
        Line(sb, "say-off wake " + offWake);
        Line(sb, "say-off state " + offState);
        return new Section(engine, sb.ToString());
    }

    /// <summary>
    /// The 200 ms move sleeps (LSLSystemAPI.llSetPos, llSetRot and
    /// llSetLocalRot: ScriptSleep(200) after each move): three scripts, one per
    /// call, on the harness prim, read back on the same frozen clock.
    /// </summary>
    private static Section RunMoveSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        UUID pos = h.RezScript(SleepScripts[2].Source);
        UUID rot = h.RezScript(SleepScripts[3].Source);
        UUID lrot = h.RezScript(SleepScripts[4].Source);
        var tapPos = new EventTap(h, pos);
        var tapRot = new EventTap(h, rot);
        var tapLrot = new EventTap(h, lrot);
        // Each handler ends in its move's ScriptSleep, so it is suspended and Completed
        // never fires; the pump waits for the run state.
        if (!tapPos.PumpUntil(() => h.RunStateOf(pos) == "Sleeping", Cap))
            throw new InvalidOperationException("llSetPos never slept: " + h.Diagnose(pos));
        if (!tapRot.PumpUntil(() => h.RunStateOf(rot) == "Sleeping", Cap))
            throw new InvalidOperationException("llSetRot never slept: " + h.Diagnose(rot));
        if (!tapLrot.PumpUntil(() => h.RunStateOf(lrot) == "Sleeping", Cap))
            throw new InvalidOperationException("llSetLocalRot never slept: " + h.Diagnose(lrot));
        (string posWake, string posState) = SleepRead(h, pos);
        (string rotWake, string rotState) = SleepRead(h, rot);
        (string lrotWake, string lrotState) = SleepRead(h, lrot);
        Require(posWake == "200" && rotWake == "200" && lrotWake == "200",
            "the move sleeps are " + posWake + "/" + rotWake + "/" + lrotWake + ", not 200 each");
        Require(posState == "Sleeping" && rotState == "Sleeping" && lrotState == "Sleeping",
            "a move left the script awake: " + posState + "/" + rotState + "/" + lrotState);

        var sb = new StringBuilder();
        Line(sb, "section moves");
        Line(sb, "set-pos wake " + posWake);
        Line(sb, "set-pos state " + posState);
        Line(sb, "set-rot wake " + rotWake);
        Line(sb, "set-rot state " + rotState);
        Line(sb, "set-local-rot wake " + lrotWake);
        Line(sb, "set-local-rot state " + lrotState);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// Email's 20 s (LSLSystemAPI.llEmail: the delay is in a finally, so it
    /// applies with no email module too, as the faithfulness comment citing
    /// Halcyon says): one script, read back on the frozen clock.
    /// </summary>
    private static Section RunEmailSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        UUID item = h.RezScript(SleepScripts[5].Source);
        var tap = new EventTap(h, item);
        // The handler ends in llEmail's sleep, so it is suspended and Completed never fires.
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("llEmail never slept: " + h.Diagnose(item));
        (string wake, string state) = SleepRead(h, item);
        Require(wake == "20000" && state == "Sleeping",
            "llEmail left wake " + wake + " state " + state + ", not 20000 Sleeping");

        var sb = new StringBuilder();
        Line(sb, "section email");
        Line(sb, "email wake " + wake);
        Line(sb, "email state " + state);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// An IM's 2 s (LSLSystemAPI.llInstantMessage: ScriptSleep(2000) is the
    /// call's first statement, before the transfer module is looked for): one
    /// script, read back on the frozen clock.
    /// </summary>
    private static Section RunImSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        UUID item = h.RezScript(SleepScripts[6].Source);
        var tap = new EventTap(h, item);
        // The handler ends in the IM's ScriptSleep, so it is suspended and Completed never fires.
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("llInstantMessage never slept: " + h.Diagnose(item));
        (string wake, string state) = SleepRead(h, item);
        Require(wake == "2000" && state == "Sleeping",
            "llInstantMessage left wake " + wake + " state " + state + ", not 2000 Sleeping");

        var sb = new StringBuilder();
        Line(sb, "section im");
        Line(sb, "im wake " + wake);
        Line(sb, "im state " + state);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The 50 ms link back-pressure (LSLSystemAPI.LinkMessageBackPressure: with
    /// LinkMessageThrottle on, the sender sleeps 50 ms when any receiving
    /// script's event queue has 20% or less free). One prim, a sender and a
    /// receiver: the first drive, with the receiver's queue holding only the
    /// link message itself, leaves the sender waiting — the control — and with
    /// 63 of 64 queued the sender sleeps 50. The receiver stays asleep in its
    /// llSleep(600) on the frozen clock, so its queue holds every post.
    /// </summary>
    private static Section RunLinkSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        UUID sender = h.RezScript(SleepScripts[7].Source);
        UUID receiver = h.RezScript(SleepScripts[8].Source);
        var tapSender = new EventTap(h, sender);
        var tapReceiver = new EventTap(h, receiver);
        var exe = ExeScheduler(h);
        if (!tapReceiver.PumpUntil(() => h.RunStateOf(receiver) == "Sleeping", Cap))
            throw new InvalidOperationException("the receiver never slept: " + h.Diagnose(receiver));
        if (!tapSender.PumpUntil(() => tapSender.Finished(SupportedEventList.Events.STATE_ENTRY), Cap))
            throw new InvalidOperationException("the sender never finished starting: " + h.Diagnose(sender));

        PostTouch(exe, sender);
        if (!tapSender.PumpUntil(() => Ran(tapSender, SupportedEventList.Events.TOUCH_START) >= 1
                && h.RunStateOf(sender) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the sender with an empty receiver did not stay waiting: " + h.Diagnose(sender));
        (string emptyWake, string emptyState) = SleepRead(h, sender);
        Require(emptyWake == "none" && emptyState == "Waiting",
            "the sender slept with an empty receiver: wake " + emptyWake + " state " + emptyState);

        // The receiver's queue: 63 touches — 63 of 64, one short of full, the
        // back-pressure's threshold. The first drive's link message is dropped on the
        // receiver (it carries no link_message handler), so the queue is the touches alone.
        for (int i = 0; i < 63; i++) PostTouch(exe, receiver);
        if (!tapReceiver.PumpUntil(() => tapReceiver.Queue().Count == 63, Cap))
            throw new InvalidOperationException(
                "the receiver's queue is " + tapReceiver.Queue().Count + ", not 63");

        PostTouch(exe, sender);
        // The second drive's handler ends in the back-pressure sleep, so it is suspended and
        // Completed never fires; the sender was Waiting after the first drive, so the move to
        // Sleeping is the second handler's own back-pressure sleep.
        if (!tapSender.PumpUntil(() => h.RunStateOf(sender) == "Sleeping", Cap))
            throw new InvalidOperationException(
                "the sender with a full receiver did not sleep: " + h.Diagnose(sender));
        (string fullWake, string fullState) = SleepRead(h, sender);
        Require(fullWake == "50" && fullState == "Sleeping",
            "the back-pressure left wake " + fullWake + " state " + fullState + ", not 50 Sleeping");

        var sb = new StringBuilder();
        Line(sb, "section link");
        Line(sb, "drive 1 wake " + emptyWake);
        Line(sb, "drive 1 state " + emptyState);
        Line(sb, "receiver-queue 63");
        Line(sb, "drive 2 wake " + fullWake);
        Line(sb, "drive 2 state " + fullState);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The notecard pauses (LSLSystemAPI.NotecardCountSleep and
    /// NotecardLineSleep under NotecardThrottle, default on, with the shipped
    /// NotecardPause = sl: SL's 0.1 s for every call, cached or fetched):
    /// llGetNumberOfNotecardLines and llGetNotecardLine each leave a 100 ms
    /// sleep. The card is in the prim's inventory before the scripts rez, so
    /// both reads find it; the dataserver answers run on the thread pool after
    /// the reads and are not part of the recording.
    /// </summary>
    private static Section RunNotecardSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        TaskInventoryHelpers.AddNotecard(
            h.Scene.AssetService, h.Prim, "card", UUID.Random(), UUID.Random(), SleepNotecardText);
        UUID count = h.RezScript(SleepScripts[9].Source);
        UUID line = h.RezScript(SleepScripts[10].Source);
        var tapCount = new EventTap(h, count);
        var tapLine = new EventTap(h, line);
        // Each handler ends in its notecard pause, so it is suspended and Completed never fires.
        if (!tapCount.PumpUntil(() => h.RunStateOf(count) == "Sleeping", Cap))
            throw new InvalidOperationException(
                "llGetNumberOfNotecardLines never slept: " + h.Diagnose(count));
        if (!tapLine.PumpUntil(() => h.RunStateOf(line) == "Sleeping", Cap))
            throw new InvalidOperationException("llGetNotecardLine never slept: " + h.Diagnose(line));
        (string countWake, string countState) = SleepRead(h, count);
        (string lineWake, string lineState) = SleepRead(h, line);
        Require(countWake == "100" && countState == "Sleeping",
            "the notecard count left wake " + countWake + " state " + countState + ", not 100 Sleeping");
        Require(lineWake == "100" && lineState == "Sleeping",
            "the notecard line left wake " + lineWake + " state " + lineState + ", not 100 Sleeping");

        var sb = new StringBuilder();
        Line(sb, "section notecard");
        Line(sb, "notecard-pause sl");
        Line(sb, "count wake " + countWake);
        Line(sb, "count state " + countState);
        Line(sb, "line wake " + lineWake);
        Line(sb, "line state " + lineState);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The reset-storm sleep (LSLSystemAPI.ThrottleScriptResets: more than 5
    /// resets in one clock second and the sixth sleeps 5 s, with one warning on
    /// the debug channel). The chat throttle is off for this section, as the
    /// reset run turns it off, so the frozen clock cannot stall a throttled say
    /// between resets and all six fall in one clock second; the 5 s sleep is the
    /// reset throttle's and does not depend on the chat throttle. The drives are
    /// touch posts, each resetting the script from its handler, and the clock is
    /// moved past the sleep to show the entry waits the full 5 s.
    /// </summary>
    private static Section RunStormSection(bool yengine, ref ulong now)
    {
        using var h = SleepHarness(yengine,
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"));
        UUID item = h.RezScript(SleepScripts[11].Source);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the storm script never started: " + h.Diagnose(item));
        Require(ResetSleeps(h, item) == 0, "the storm script slept before the storm");

        for (int i = 1; i <= 5; i++)
        {
            PostTouch(exe, item);
            if (!tap.PumpUntil(() => CountSaid(h, "entry") == i + 1, Cap))
                throw new InvalidOperationException(
                    "reset " + i + " never ran a fresh state_entry: " + h.Diagnose(item));
        }

        PostTouch(exe, item);   // the sixth in the same frozen second
        if (!tap.PumpUntil(() => ResetSleeps(h, item) > 0 || h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the sixth reset was not throttled: " + h.Diagnose(item));
        var state = (RuntimeState)h.StateOf(item);
        ulong wake = state.NextWakeup - InWorldz.Phlox.Util.Clock.Now;
        Require(ResetSleeps(h, item) == 1, "reset sleeps: " + ResetSleeps(h, item));
        Require(wake == 5000, "the throttle wake is " + wake + " ms, not 5000");
        Require(h.RunStateOf(item) == "Sleeping", "the throttled script is " + h.RunStateOf(item));
        int warnings = h.SaidOn.Count(s => s.Channel == 0x7FFFFFFF && s.Message.Contains("too frequently"));
        Require(warnings == 1, "the storm warned " + warnings + " times, not once");
        int entries = CountSaid(h, "entry");
        Require(entries == 6, "the sixth reset ran state_entry before its sleep: " + entries + " entries");
        string stormState = h.RunStateOf(item);

        now += 4999;
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        Require(h.RunStateOf(item) == "Sleeping", "the script woke before the 5 s were up");
        Require(CountSaid(h, "entry") == 6, "state_entry ran before the 5 s were up");
        now += 1;
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 7, Cap))
            throw new InvalidOperationException("the script never woke from the throttle: " + h.Diagnose(item));
        int entriesAfter = CountSaid(h, "entry");

        var sb = new StringBuilder();
        Line(sb, "section storm");
        Line(sb, "chat-throttle false");
        Line(sb, "resets 6");
        Line(sb, "throttled-at 6");
        Line(sb, "reset-sleeps " + ResetSleeps(h, item));
        Line(sb, "storm state " + stormState);
        Line(sb, "storm wake " + wake);
        Line(sb, "warned-count " + warnings);
        Line(sb, "entries " + entries);
        Line(sb, "entries after wake " + entriesAfter);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The llHTTPRequest sleep on the core throttle's refusal (LSLSystemAPI:
    /// HTTP_CAPPED_DELAY 80 under HttpInFlightThrottle, default on). The pin's
    /// HttpRequestModule keeps a per-prim burst of 3, so the fourth request from
    /// the prim in a stopped-rate second is refused: the refusal is shouted on
    /// DEBUG_CHANNEL and the call sleeps 80 ms. The control turns
    /// HttpInFlightThrottle off — the same refusal, shouted the same, and no
    /// sleep. The three calls that pass request a reserved TLD no resolver
    /// answers, so the filter lets them through on the DNS error, the requests
    /// fail on the job engine's thread, and no response event reaches the script
    /// before the reads.
    /// </summary>
    private static Section RunHttpCappedSection(bool yengine)
    {
        // The two harnesses are scoped one after the other: the YEngine harness gate lets
        // only one up at a time, so the first is disposed before its control comes up, and
        // what the recording needs is read off each inside its own scope.
        string engine;
        string wake, state, shouted;
        {
            using var h = HttpHarness(yengine);
            engine = h.Engine.Name;
            UUID item = h.RezScript(SleepScripts[12].Source);
            var tap = new EventTap(h, item);
            var exe = ExeScheduler(h);
            if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException("the http script never started: " + h.Diagnose(item));
            for (int i = 1; i <= 3; i++)
            {
                PostTouch(exe, item);
                if (!tap.PumpUntil(() => Ran(tap, SupportedEventList.Events.TOUCH_START) >= i
                        && h.RunStateOf(item) == "Waiting", Cap))
                    throw new InvalidOperationException(
                        "request " + i + " did not pass the throttle: " + h.Diagnose(item));
            }
            PostTouch(exe, item);   // the fourth: the burst is empty
            // The refused call's handler ends in the cap sleep, so it is suspended and Completed
            // never fires; the script was Waiting after the third, so the move to Sleeping is the
            // fourth handler's own refusal sleep.
            if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
                throw new InvalidOperationException("the fourth request was not throttled: " + h.Diagnose(item));
            (wake, state) = SleepRead(h, item);
            Require(wake == "80" && state == "Sleeping",
                "the capped request left wake " + wake + " state " + state + ", not 80 Sleeping");
            var shouts = h.SaidOn.Where(s => s.Channel == 0x7FFFFFFF).ToList();
            Require(shouts.Count == 1 && shouts[0].Message.Contains("too many HTTP requests"),
                "the refusal was not shouted once on DEBUG_CHANNEL: " + shouts.Count);
            shouted = Hex(Encoding.UTF8.GetBytes(shouts[0].Message));
        }

        string offWake, offState, shoutedOff;
        {
            using var off = HttpHarness(yengine, inFlightThrottle: false);
            UUID plain = off.RezScript(SleepScripts[12].Source);
            var tapOff = new EventTap(off, plain);
            var exeOff = ExeScheduler(off);
            if (!tapOff.PumpUntil(() => off.RunStateOf(plain) == "Waiting", Cap))
                throw new InvalidOperationException("the control http script never started: " + off.Diagnose(plain));
            for (int i = 1; i <= 4; i++)
            {
                PostTouch(exeOff, plain);
                if (!tapOff.PumpUntil(() => Ran(tapOff, SupportedEventList.Events.TOUCH_START) >= i
                        && off.RunStateOf(plain) == "Waiting", Cap))
                    throw new InvalidOperationException(
                        "control request " + i + " did not leave the script waiting: " + off.Diagnose(plain));
            }
            (offWake, offState) = SleepRead(off, plain);
            Require(offWake == "none" && offState == "Waiting",
                "the in-flight throttle off still slept: wake " + offWake + " state " + offState);
            var offShouts = off.SaidOn.Where(s => s.Channel == 0x7FFFFFFF).ToList();
            Require(offShouts.Count == 1 && offShouts[0].Message.Contains("too many HTTP requests"),
                "the control's refusal was not shouted once: " + offShouts.Count);
            shoutedOff = Hex(Encoding.UTF8.GetBytes(offShouts[0].Message));
        }

        var sb = new StringBuilder();
        Line(sb, "section http-capped");
        Line(sb, "in-flight-throttle true");
        Line(sb, "requests 4");
        Line(sb, "said 2147483647 " + shouted);
        Line(sb, "capped wake " + wake);
        Line(sb, "capped state " + state);
        Line(sb, "in-flight-throttle false");
        Line(sb, "said-off 2147483647 " + shoutedOff);
        Line(sb, "capped-off wake " + offWake);
        Line(sb, "capped-off state " + offState);
        return new Section(engine, sb.ToString());
    }

    /// <summary>
    /// The llHTTPRequest queue-pressure sleep (LSLSystemAPI.HttpQueuePressureSleep
    /// under HttpInFlightThrottle, default on): when the calling script's own
    /// event queue has 40% or less free, the request sleeps first and the delay
    /// grows to 50 ms as the queue fills. Three fills of three scripts asleep in
    /// llSleep(600) on the frozen clock, each woken to run one touch whose
    /// handler requests once and no later touch does (the guard): 64 posted
    /// leaves 63 queued at the call — free 1/64, the delay 48; 40 leaves 39 —
    /// free 25/64, the delay 1; and 39 leaves 38 — free 26/64, past the
    /// threshold, no sleep at all, the threshold's edge. The three requests are
    /// the prim bucket's three passes, so none is refused over the pressure
    /// sleep, and the third script's queue drains to empty behind it.
    /// </summary>
    private static Section RunHttpPressureSection(bool yengine, ref ulong now)
    {
        using var h = HttpHarness(yengine);
        UUID first = h.RezScript(SleepScripts[13].Source);
        UUID second = h.RezScript(SleepScripts[13].Source);
        UUID third = h.RezScript(SleepScripts[13].Source);
        var tapFirst = new EventTap(h, first);
        var tapSecond = new EventTap(h, second);
        var tapThird = new EventTap(h, third);
        var exe = ExeScheduler(h);
        foreach ((EventTap tap, UUID item) in new[] { (tapFirst, first), (tapSecond, second), (tapThird, third) })
            if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
                throw new InvalidOperationException("the pressure script never slept: " + h.Diagnose(item));

        for (int i = 0; i < 64; i++) PostTouch(exe, first);
        for (int i = 0; i < 40; i++) PostTouch(exe, second);
        for (int i = 0; i < 39; i++) PostTouch(exe, third);
        if (!tapFirst.PumpUntil(() => tapFirst.Queue().Count == 64, Cap))
            throw new InvalidOperationException("the first script's queue is " + tapFirst.Queue().Count + ", not 64");
        if (!tapSecond.PumpUntil(() => tapSecond.Queue().Count == 40, Cap))
            throw new InvalidOperationException("the second script's queue is " + tapSecond.Queue().Count + ", not 40");
        if (!tapThird.PumpUntil(() => tapThird.Queue().Count == 39, Cap))
            throw new InvalidOperationException("the third script's queue is " + tapThird.Queue().Count + ", not 39");

        now += 600_000;   // the llSleep(600.0) wake — 600 s is 600000 ms: each script delivers its first touch
        // The first and second handlers end in their pressure sleep, so they are suspended and
        // Completed never fires; the queue dropping by the one delivered touch is the delivery,
        // and the run state is the sleep behind it. The third handler does not sleep, so its
        // touch completes and the whole queue drains behind it.
        if (!tapFirst.PumpUntil(() => tapFirst.Queue().Count == 63
                && h.RunStateOf(first) == "Sleeping", Cap))
            throw new InvalidOperationException("the first request never slept: " + h.Diagnose(first));
        if (!tapSecond.PumpUntil(() => tapSecond.Queue().Count == 39
                && h.RunStateOf(second) == "Sleeping", Cap))
            throw new InvalidOperationException("the second request never slept: " + h.Diagnose(second));
        if (!tapThird.PumpUntil(() => Ran(tapThird, SupportedEventList.Events.TOUCH_START) >= 1
                && tapThird.Queue().Count == 0 && h.RunStateOf(third) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the third request neither slept nor drained: " + h.Diagnose(third));
        (string firstWake, string firstState) = SleepRead(h, first);
        (string secondWake, string secondState) = SleepRead(h, second);
        (string thirdWake, string thirdState) = SleepRead(h, third);
        Require(firstWake == "48" && firstState == "Sleeping",
            "the pressure sleep at 63 queued is " + firstWake + ", not 48");
        Require(secondWake == "1" && secondState == "Sleeping",
            "the pressure sleep at 39 queued is " + secondWake + ", not 1");
        Require(thirdWake == "none" && thirdState == "Waiting",
            "the script past the threshold slept: wake " + thirdWake + " state " + thirdState);
        Require(tapFirst.Queue().Count == 63 && tapSecond.Queue().Count == 39,
            "the queues after the wake are " + tapFirst.Queue().Count + "/" + tapSecond.Queue().Count
                + ", not 63/39");

        var sb = new StringBuilder();
        Line(sb, "section http-pressure");
        Line(sb, "fill 64");
        Line(sb, "queued 63 wake " + firstWake + " state " + firstState);
        Line(sb, "fill 40");
        Line(sb, "queued 39 wake " + secondWake + " state " + secondState);
        Line(sb, "fill 39");
        Line(sb, "queued 38 wake " + thirdWake + " state " + thirdState);
        Line(sb, "queue drained 0");
        return new Section(h.Engine.Name, sb.ToString());
    }

    // ── Helpers ───────────────────────────────────────────────────────────────

    /// <summary>
    /// A harness for the reset run: the chat throttle off, so that only the reset throttle can put a
    /// script to sleep, and no per-script listen-event cap, so the few driving lines are never refused
    /// whatever the frozen clock does to a rate window.
    /// </summary>
    private static SchedulerHarness ResetHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"), withYEngine: yengine);
        RequireEngines(h, yengine);
        h.Engine.ListenManager.MaxListenEventsPerSecond = 0;
        return h;
    }

    /// <summary>One line of chat on the driving channel, as a resident would say it.</summary>
    private static void Drive(SchedulerHarness h, string message)
        => h.Scene.SimChat(message, ChatTypeEnum.Region, 7, h.Prim.AbsolutePosition, "tester", UUID.Random(), false);

    /// <summary>The lines the script said on channel 0, in order. The driving lines are on channel 7.</summary>
    private static string[] ScriptLines(SchedulerHarness h)
        => h.SaidOn.Where(s => s.Channel == 0).Select(s => s.Message).ToArray();

    private static int CountSaid(SchedulerHarness h, string line)
        => h.SaidOn.Count(s => s.Channel == 0 && s.Message == line);

    private static PhloxExecutionScheduler ExeScheduler(SchedulerHarness h)
        => (PhloxExecutionScheduler)h.Engine.GetType()
            .GetField("m_ExeScheduler", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(h.Engine)!;

    private static int TimerHandles(PhloxExecutionScheduler exe)
    {
        var handles = exe.GetType().GetField("m_TimerHandles", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(exe);
        return ((System.Collections.ICollection)handles).Count;
    }

    private static int ResetSleeps(SchedulerHarness h, UUID item) => h.ApiFor(item).ResetSleepCount;

    private static void Require(bool ok, string problem)
    {
        if (!ok) throw new InvalidOperationException("script oracle run: " + problem);
    }

    private static void RequireEngines(SchedulerHarness h, bool yengine)
    {
        if (yengine != (h.YEngine != null))
            throw new InvalidOperationException("YEngine is " + (h.YEngine != null ? "up" : "not up") + " on the scene");
        if (yengine) Console.WriteLine("script oracle: YEngine is on the scene, registered before Phlox");
    }

    private static void Line(StringBuilder sb, string line) => sb.Append(line).Append('\n');

    private static string V(Vector3 v) => F(v.X) + " " + F(v.Y) + " " + F(v.Z);

    private static string F(float f) => f.ToString("R", CultureInfo.InvariantCulture);

    private static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    private sealed class Ref<T> { public T Value; }
}

/// <summary>
/// Pumps the harness's two schedulers by hand and sees every event posted to one script. After the loader's DoWork
/// (which posts a fresh script's state_entry, PhloxExecutionScheduler.FinishedLoading) and before the execution
/// scheduler's, the pending posts are read and each one's Completed is wrapped. The scheduler calls Completed once,
/// when the handler finished (the event is then the script's RunningEvent, TransitionToWait) or when the event was
/// dropped. After every pass the running event is checked against what was seen, so an event that bypassed the tap
/// stops the run.
/// <para>
/// Reading the pending list between passes is not enough on its own: a timer wake posts its event inside an
/// execution-scheduler pass (CheckSleepingScripts) and ProcessEventQueue delivers it in that same pass, so the
/// handler would run unseen. The tap therefore also wraps the scheduler's work-arrived callback, which PostEvent
/// calls once the post is in the pending list, and taps there too. An event is wrapped the moment it is posted,
/// whether the post came from between passes or from inside one; the passes themselves are untouched.
/// </para>
/// </summary>
internal sealed class EventTap
{
    private readonly SchedulerHarness m_h;
    private readonly UUID m_item;
    private readonly object m_loader;
    private readonly object m_exe;
    private readonly MethodInfo m_loaderWork;
    private readonly MethodInfo m_exeWork;
    private readonly FieldInfo m_pending;
    private readonly HashSet<PostedEvent> m_seen = new(ReferenceEqualityComparer.Instance);
    private readonly List<Done> m_done = new();

    public EventTap(SchedulerHarness h, UUID item)
    {
        m_h = h;
        m_item = item;
        m_loader = Field(h.Engine, "m_ScriptLoader");
        m_exe = Field(h.Engine, "m_ExeScheduler");
        m_loaderWork = m_loader.GetType().GetMethod("DoWork")!;
        m_exeWork = m_exe.GetType().GetMethod("DoWork")!;
        m_pending = m_exe.GetType().GetField("m_PendingEvents", BindingFlags.NonPublic | BindingFlags.Instance)!;
        HookPostedEvents();
    }

    /// <summary>
    /// Wraps the execution scheduler's work-arrived callback so <see cref="Tap" /> also runs the moment
    /// <c>PostEvent</c> has put a post in the pending list. A timer wake posts its event inside a pass
    /// (CheckSleepingScripts) and the same pass delivers it, so between-pass sampling would never see it;
    /// with the hook the timer's Completed is wrapped as it is posted, and the scheduler calls it when
    /// the handler finished or the event was dropped. The hook only observes: the original callback runs
    /// first and the passes are untouched.
    /// </summary>
    private void HookPostedEvents()
    {
        FieldInfo field = m_exe.GetType().GetField("m_WorkArrived", BindingFlags.NonPublic | BindingFlags.Instance)!;
        WorkArrivedDelegate original = (WorkArrivedDelegate)field.GetValue(m_exe) ?? (() => { });
        WorkArrivedDelegate hooked = () =>
        {
            original();
            Tap();
        };
        field.SetValue(m_exe, hooked);
    }

    /// <summary>Completed events in order: the type, and "ran" or "dropped".</summary>
    public IEnumerable<string> Log
    {
        get { lock (m_done) return m_done.Select(d => d.Type + (d.Ran ? " ran" : " dropped")).ToArray(); }
    }

    /// <summary>
    /// The completed events in order, each with the posted event itself: its detect records and
    /// arguments, which the touch run's sections record beside the event line. The posted event
    /// is the one the scheduler completed — for a ran event, the one its handler read.
    /// </summary>
    public IReadOnlyList<Done> Dones
    {
        get { lock (m_done) return m_done.ToArray(); }
    }

    public bool Finished(SupportedEventList.Events type)
    {
        lock (m_done) return m_done.Any(d => d.Type == type);
    }

    public bool PumpUntil(Func<bool> done, TimeSpan cap)
    {
        var until = DateTime.UtcNow + cap;
        while (!done())
        {
            if (DateTime.UtcNow >= until) return false;
            if (!PumpOnce()) Thread.Sleep(1);
        }
        return true;
    }

    public void PumpFor(TimeSpan how)
    {
        var until = DateTime.UtcNow + how;
        while (DateTime.UtcNow < until)
            if (!PumpOnce()) Thread.Sleep(1);
    }

    /// <summary>One DoWork of the execution scheduler alone.</summary>
    public void ExePass()
    {
        m_exeWork.Invoke(m_exe, null);
        CheckRunning();
    }

    private bool PumpOnce()
    {
        object l = m_loaderWork.Invoke(m_loader, null);
        Tap();
        object e = m_exeWork.Invoke(m_exe, null);
        CheckRunning();
        return Pending(l) || Pending(e);
    }

    private void Tap()
    {
        object queue = m_pending.GetValue(m_exe)!;
        lock (queue)
        {
            foreach (object pe in (IEnumerable)queue)
            {
                var item = (UUID)pe.GetType().GetField("ItemId")!.GetValue(pe)!;
                var evt = (PostedEvent)pe.GetType().GetField("Evt")!.GetValue(pe)!;
                if (item != m_item || !m_seen.Add(evt)) continue;
                Action earlier = evt.Completed;
                evt.Completed = () =>
                {
                    bool ran = ReferenceEquals(RunningEvent(), evt);
                    lock (m_done) m_done.Add(new Done(evt.EventType, ran, evt));
                    earlier?.Invoke();
                };
            }
        }
    }

    private void CheckRunning()
    {
        PostedEvent running = RunningEvent();
        if (running != null && !m_seen.Contains(running))
            throw new InvalidOperationException("an event ran that the tap did not see: " + running.EventType);
    }

    private object State()
    {
        object interp = m_h.InterpreterFor(m_item);
        return interp?.GetType().GetProperty("ScriptState")?.GetValue(interp);
    }

    private PostedEvent RunningEvent()
    {
        object state = State();
        return state == null ? null : (PostedEvent)state.GetType().GetField("RunningEvent")!.GetValue(state);
    }

    /// <summary>The script's own queue (RuntimeState.EventQueue), front first.</summary>
    public List<PostedEvent> Queue()
    {
        object state = State() ?? throw new InvalidOperationException("no interpreter");
        object lockObj = state.GetType().GetField("EventQueueLock")!.GetValue(state)!;
        var queue = (IEnumerable)state.GetType().GetField("EventQueue")!.GetValue(state)!;
        lock (lockObj) return queue.Cast<PostedEvent>().ToList();
    }

    private static object Field(object o, string name)
        => o.GetType().GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)!.GetValue(o)!;

    private static bool Pending(object status)
        => (bool)(status.GetType().GetField("WorkIsPending")?.GetValue(status)
                  ?? status.GetType().GetProperty("WorkIsPending")?.GetValue(status)
                  ?? false);
}

/// <summary>
/// One event the tap saw completed: its type, whether its handler ran (the event was the
/// script's RunningEvent when Completed was called), and the posted event itself, whose
/// DetectVars and Args the touch run's sections record.
/// </summary>
internal sealed record Done(SupportedEventList.Events Type, bool Ran, PostedEvent Evt);
