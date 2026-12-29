// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! P4.F2.4b (Q358), the list statistics and randomize, against the Phlox
//! recording in fixtures/script-oracle/stats.txt. The recording is a real
//! Phlox run at the pin in docs/REFERENCES.md: the verdict script stats.lsl
//! says the thirty-six deterministic lines in one llSay on channel 0 — the
//! statistics values are the six-digit text of the float results, the
//! sort-order anchors are the llAtan2 of the MIN, RANGE, MEDIAN and MAX over
//! "0"/"-0"/"nan" element lists, which prints the pin's deterministic
//! List<double>.Sort() zero and NaN orders as 3.141593 / -3.141593 and NaN,
//! three longer lists (twenty, eighteen and twenty elements) anchor the
//! partition path past the runtime's 16-element threshold, the last of them
//! reading one of the two zeros: the pin's partition puts -0 first where the
//! input carries +0 first,
//! the key line is the sum of [(key)"3", 1], which is 4 because Phlox stores
//! a key in a list as its string (LSLSystemAPI.cs 16126-16129), and the
//! randomize lines compare the entry type and the length and say
//! whether the chunks came back in order or as a permutation of them. This
//! test runs the same source on the Ferroan engine and compares every line
//! byte for byte; the order a random seed gives is not compared, and neither
//! is any random value.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;

const RECORDING: &str = include_str!("../../../fixtures/script-oracle/stats.txt");
const LSL: &str = include_str!("../../../fixtures/script-oracle/stats.lsl");

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

struct Recording {
    script: String,
    verdicts: Vec<String>,
}

fn parse(text: &str) -> Recording {
    let mut rec = Recording {
        script: String::new(),
        verdicts: Vec::new(),
    };
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") | Some("engine") => {}
            Some("script") => rec.script = words.next().unwrap_or("").to_owned(),
            Some("verdict") => rec.verdicts.push(line["verdict ".len()..].to_owned()),
            _ => panic!("unknown line in stats.txt: {line}"),
        }
    }
    rec
}

/// The thirty-six recorded lines, replayed on the Ferroan engine from the
/// same source: every line must match the recording exactly, in order. The
/// eight sort-order lines anchor the pin's deterministic List<double>.Sort():
/// the zero orders print as 3.141593 / -3.141593 through llAtan2, and the
/// NaN orders as NaN and 2.000000. The eight past-threshold lines
/// (`sort.big.*`, `sort.mixed.*` and `sort.zeros.min`) anchor the partition
/// path: all three lists run past the runtime's 16-element threshold, where
/// median-of-three partitions and the insertion sort replace the small-case
/// networks, and the last reads the order the partition gives the two zeros —
/// -0 first, where the input carries +0 first and any stable sort keeps it. The key line anchors the key
/// element's text going through the parser.
#[test]
fn the_list_stats_match_the_phlox_recording() {
    let rec = parse(RECORDING);
    assert_eq!(rec.script, sha256(LSL.as_bytes()), "stats.lsl drifted");
    assert_eq!(
        rec.verdicts.len(),
        36,
        "the recording holds thirty-six verdicts"
    );

    // The digest is this set's own (`stats.sha256`, written by the oracle
    // beside the recording), so no other set's files are joined here.
    let digest = include_str!("../../../fixtures/script-oracle/stats.sha256");
    assert_eq!(
        sha256(RECORDING.as_bytes()),
        digest.trim(),
        "stats.sha256 does not cover the recording"
    );

    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(LSL.as_bytes(), true)
        .expect("the stats script ran");
    assert_eq!(said.channel, 0, "the stats script did not say on channel 0");
    let message = String::from_utf8(said.message).unwrap();
    let lines: Vec<&str> = message.split('\n').collect();
    assert_eq!(
        lines.len(),
        rec.verdicts.len(),
        "the script said a different number of lines"
    );
    for (got, want) in lines.iter().zip(&rec.verdicts) {
        assert_eq!(
            *got,
            want.as_str(),
            "a verdict line differs from the recording"
        );
    }
    worker.stop().unwrap();
}

/// The same two functions in SLua mode, on the `ll` and `llcompat` tables:
/// the mean of an integer and a float list, the harmonic mean of [2, 4]
/// through operation 100, and a non-dividing randomize that leaves the order.
/// The verdict words are computed in the script with a tolerance: an SLua
/// script prints through Luau's own `tostring`, not the pin's six-digit cast,
/// so no float text is compared here.
#[test]
fn the_slua_mode_functions_answer_the_same_values() {
    const SLUA: &[u8] = b"local stats = ll.ListStatistics(3, {3, 1, 4, 1.5, 2})\n\
        local compat = llcompat.ListStatistics(100, {2, 4})\n\
        local r = ll.ListRandomize({10, 20, 30, 40, 50}, 3)\n\
        local same = #r == 5 and r[1] == 10 and r[2] == 20 and r[3] == 30 and r[4] == 40 and r[5] == 50\n\
        local hop = math.abs(compat - 2.6666667) < 0.0001\n\
        if math.abs(stats - 2.3) < 0.0001 and same and hop then\n\
            ll.Say(0, \"slua-ok\")\n\
        else\n\
            ll.Say(0, \"slua-bad \" .. tostring(stats) .. \" \" .. tostring(compat) .. \" \" .. tostring(same))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker.run_script(SLUA, false).expect("the SLua script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, "slua-ok", "the SLua-mode answers differ");
    worker.stop().unwrap();
}

/// The parser and the zero forms the recording does not carry, plus the three
/// branches a wrong implementation would otherwise match the recording on:
/// the even-count median (the recorded list has five elements, so its median
/// takes the odd branch), the NUM_COUNT of a list whose only element does not
/// parse (a SUM cannot tell "dropped by the catch" from "counted as zero",
/// 16405-16407 can), and the randomize whose length equals the stride (the
/// recording's two cases are a non-dividing stride and a dividing one). The
/// expected values are anchored in compiled .NET, not in a Ferroan round
/// trip: the string forms are the .NET 10 probe under the culture the harness
/// runs, recorded case by case in docs/found/Q358.md ("2.5" parses, "1e3" is
/// 1000, "  +1,234.56e-7  " is 0.000123456, ".5" and "5." and "1,234" parse,
/// "NaN" parses and sums to NaN, "nan " parses the same after the
/// trailing-space trim the probe records, a zero element makes the harmonic
/// mean 0),
/// and the empty and no-number lists are 0 as the pin's body returns (16403
/// and 16407). The median, NUM_COUNT and randomize anchors come from a
/// literal port of the pin's two bodies (16401-16437 and 16189-16208) with
/// its FloatToStringWith6FractionalDigits (Util/Encoding.cs 128-160), run on
/// .NET 10.0.114 under the invariant culture; the same port reproduces the
/// recording's mean, median, standard deviation, geometric and harmonic
/// means, and docs/found/Q358.md carries the outputs. The len==stride
/// randomize is a same-order copy, so its verdict holds for every seed. The
/// six-digit text is the engine's own cast, the same one the recording
/// compares.
#[test]
fn the_parser_forms_match_the_net_probe() {
    const SOURCE: &[u8] = b"default\n\
        {\n\
            state_entry()\n\
            {\n\
                string verdicts = \"\";\n\
                verdicts = verdicts + \"pfraction \" + (string)llListStatistics(LIST_STAT_SUM, [\"2.5\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pexponent \" + (string)llListStatistics(LIST_STAT_SUM, [\"1e3\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pcompound \" + (string)llListStatistics(LIST_STAT_SUM, [\"  +1,234.56e-7  \"]) + \"\\n\";\n\
                verdicts = verdicts + \"pleaddot \" + (string)llListStatistics(LIST_STAT_SUM, [\".5\"]) + \"\\n\";\n\
                verdicts = verdicts + \"ptrailingdot \" + (string)llListStatistics(LIST_STAT_SUM, [\"5.\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pcomma \" + (string)llListStatistics(LIST_STAT_SUM, [\"1,234\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pnansum \" + (string)llListStatistics(LIST_STAT_MEAN, [\"NaN\", 2]) + \"\\n\";\n\
                verdicts = verdicts + \"pnanspace \" + (string)llListStatistics(LIST_STAT_MEAN, [\"nan \", 2]) + \"\\n\";\n\
                verdicts = verdicts + \"pzeroharmonic \" + (string)llListStatistics(100, [0, 2]) + \"\\n\";\n\
                verdicts = verdicts + \"pnonumbers \" + (string)llListStatistics(LIST_STAT_SUM, [\"abc\"]) + \"\\n\";\n\
                verdicts = verdicts + \"pempty \" + (string)llListStatistics(LIST_STAT_SUM, []) + \"\\n\";\n\
                verdicts = verdicts + \"pmedianeven \" + (string)llListStatistics(LIST_STAT_MEDIAN, [1, 2, 3, 4]) + \"\\n\";\n\
                verdicts = verdicts + \"pnumcountnone \" + (string)llListStatistics(LIST_STAT_NUM_COUNT, [\"abc\"]) + \"\\n\";\n\
                list eq = [10, 20, 30, 40, 50, 60];\n\
                list rq = llListRandomize(eq, 6);\n\
                integer es = 1;\n\
                integer q = 0;\n\
                for (; q < 6; q = q + 1)\n\
                {\n\
                    if (llList2Integer(rq, q) != llList2Integer(eq, q)) es = 0;\n\
                }\n\
                string eqv = \"diff\";\n\
                if (es == 1) eqv = \"same\";\n\
                integer rt2 = llGetListEntryType(rq, 0);\n\
                string rtv = \"type\" + (string)rt2;\n\
                if (rt2 == 1) rtv = \"int\";\n\
                verdicts = verdicts + \"rand.eqstride \" + rtv + \" \" + (string)llGetListLength(rq) + \" \" + eqv;\n\
                llSay(0, verdicts);\n\
            }\n\
        }";
    const EXPECTED: &str = "pfraction 2.500000\n\
        pexponent 1000.000000\n\
        pcompound 0.000123\n\
        pleaddot 0.500000\n\
        ptrailingdot 5.000000\n\
        pcomma 1234.000000\n\
        pnansum NaN\n\
        pnanspace NaN\n\
        pzeroharmonic 0.000000\n\
        pnonumbers 0.000000\n\
        pempty 0.000000\n\
        pmedianeven 2.500000\n\
        pnumcountnone 0.000000\n\
        rand.eqstride int 6 same";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SOURCE, true)
        .expect("the parser script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message, EXPECTED,
        "the parser answers differ from the probe"
    );
    worker.stop().unwrap();
}

/// The randomize lines hold for every seed: a stride that does not divide
/// leaves the order, and a stride that divides comes back as a permutation of
/// the chunks with the type and the length exact. The seed is Ferroan's own
/// stream, so the runs below draw new orders every time.
#[test]
fn the_randomize_verdicts_hold_for_every_seed() {
    let mut worker = ScriptThread::start().unwrap();
    for round in 0..25 {
        let (said, _) = worker
            .run_script(LSL.as_bytes(), true)
            .expect("the stats script ran");
        let message = String::from_utf8(said.message).unwrap();
        let lines: Vec<&str> = message.split('\n').collect();
        assert_eq!(
            lines.len(),
            36,
            "round {round} said a different number of lines"
        );
        assert_eq!(
            lines[34], "rand.nondiv int 5 same",
            "round {round}: the non-dividing run changed order"
        );
        assert_eq!(
            lines[35], "rand.div int 6 perm",
            "round {round}: the dividing run lost the permutation"
        );
    }
    worker.stop().unwrap();
}

/// The stride guard: a stride of 0 or less becomes 1 (LSLSystemAPI.cs 16192),
/// and without it the call would divide the length by zero or build a vector
/// of a negative chunk count, both straight from script input. The
/// normalized stride divides every length, so the calls come back as a
/// shuffled copy of the six elements for every seed: length six, every
/// element exactly once, on the `ll` and `llcompat` tables. The recording
/// keeps the plan's two randomize cases; this is the guard's own coverage,
/// and deleting the guard fails it.
#[test]
fn the_stride_guard_makes_zero_and_negative_strides_safe() {
    const SLUA: &[u8] = b"local function perm6(t)\n\
        if #t ~= 6 then return false end\n\
        local s = {10, 20, 30, 40, 50, 60}\n\
        for j = 1, 6 do\n\
            local n = 0\n\
            for i = 1, 6 do\n\
                if t[i] == s[j] then n = n + 1 end\n\
            end\n\
            if n ~= 1 then return false end\n\
        end\n\
        return true\n\
        end\n\
        local z0 = ll.ListRandomize({10, 20, 30, 40, 50, 60}, 0)\n\
        local z1 = ll.ListRandomize({10, 20, 30, 40, 50, 60}, -2)\n\
        local c0 = llcompat.ListRandomize({10, 20, 30, 40, 50, 60}, 0)\n\
        if perm6(z0) and perm6(z1) and perm6(c0) then\n\
            ll.Say(0, \"guard-ok\")\n\
        else\n\
            ll.Say(0, \"guard-bad \" .. tostring(#z0) .. \" \" .. tostring(#z1) .. \" \" .. tostring(#c0))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the stride-guard script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, "guard-ok", "the stride guard did not normalize");
    worker.stop().unwrap();
}

/// The pin's null branches: `llListStatistics` of a null list is 0
/// (LSLSystemAPI.cs 16403, `src == null || src.Length == 0` returns 0f
/// before the switch) and `llListRandomize` of a null list is a new empty
/// list (16191, `src ?? new LSLList()`). The engine reaches them through
/// `stat_list_length`'s nil arm, and deleting that arm turns both calls
/// into a script error through `luaL_checktype` instead of an answer —
/// this test is the guard's red, the nil counterpart of the stride guard
/// above. Anchored on the pin's literal port run on .NET 10.0.114 under
/// the harness culture (the probe recorded in docs/found/Q358.md):
/// statistics of null is float 0 for the sum and the mean, and
/// randomize of null is a zero-count list for stride 2 and stride 0.
/// Both tables, the same registration the stride-guard test covers.
#[test]
fn the_nil_list_follows_the_pins_null_branches() {
    const SLUA: &[u8] = b"local a = ll.ListStatistics(6, nil)\n\
        local b = llcompat.ListStatistics(3, nil)\n\
        local r1 = ll.ListRandomize(nil, 2)\n\
        local r2 = llcompat.ListRandomize(nil, 0)\n\
        if a == 0 and b == 0 and #r1 == 0 and #r2 == 0 then\n\
            ll.Say(0, \"nil-ok\")\n\
        else\n\
            ll.Say(0, \"nil-bad \" .. tostring(a) .. \" \" .. tostring(b) .. \" \" .. tostring(#r1) .. \" \" .. tostring(#r2))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker.run_script(SLUA, false).expect("the nil script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, "nil-ok", "the nil list did not follow the pin");
    worker.stop().unwrap();
}

/// The decimal conversion's divergences where the row's float cast does not
/// hide them, each anchored on the pin's literal port run on .NET 10.0.114
/// under the harness culture (the probe and its table are in
/// docs/found/Q358.md): a zero mantissa with an overflowing exponent is the
/// pin's zero, not the old code's 0 * infinity = NaN — "0e999999" sums to 0,
/// "-0e999999" and "0.0e999999" sum to 0, and the mean of "0e999999" and 2
/// is 1 because the element parses as 0 and is counted (16405-16407), while
/// its NUM_COUNT is 1; the smallest subnormal survives the conversion
/// ("5e-324" is 0x0000000000000001), which the geometric mean of
/// ["5e-324", "1e300"] shows — the pin's product is a normal double and its
/// mean is float 0x2c1c69a9 = 2.2227587E-12 where a zero element would give
/// exp(-inf) = 0, so the assertion is the pin's magnitude band; and the
/// conversion rounds the full digit string the way the pin's runtime does —
/// "1.000000178813934326171875" is exactly 1 + 3*2^-24, the midpoint of two
/// floats, so the pin's cast is the tie-to-even one up, float 0x3f800002 =
/// 1 + 2^-22, where the old pow-multiply landed an ulp below and cast to
/// 0x3f800001. The expected tie value is built in the script from exact
/// IEEE arithmetic (1 + 1/4194304), never from a float literal, so the
/// comparison does not depend on Luau's number parser. The llcompat call
/// covers the second table. The simple fractions the old code also got wrong
/// ("2.9", "0.3") are not observable through this row's float-cast return —
/// the cast erases the last double bits — which is why the tie point, the
/// only short observable rounding case the 142-case probe search found,
/// carries that coverage; docs/found/Q358.md records the whole table.
#[test]
fn the_conversion_forms_match_the_net_probe() {
    const SLUA: &[u8] = b"local z1 = ll.ListStatistics(6, {\"0e999999\"})\n\
        local z2 = ll.ListStatistics(6, {\"-0e999999\"})\n\
        local z3 = ll.ListStatistics(6, {\"0.0e999999\"})\n\
        local z4 = ll.ListStatistics(3, {\"0e999999\", 2})\n\
        local z5 = ll.ListStatistics(8, {\"0e999999\"})\n\
        local g1 = ll.ListStatistics(9, {\"5e-324\", \"1e300\"})\n\
        local t1 = ll.ListStatistics(6, {\"1.000000178813934326171875\"})\n\
        local t2 = llcompat.ListStatistics(6, {\"1.000000178813934326171875\"})\n\
        local tie = 1 + 1/4194304\n\
        if z1 == 0 and z2 == 0 and z3 == 0 and z4 == 1 and z5 == 1\n\
            and g1 > 1e-12 and g1 < 1e-11\n\
            and t1 == tie and t2 == tie then\n\
            ll.Say(0, \"conv-ok\")\n\
        else\n\
            ll.Say(0, \"conv-bad \" .. tostring(z1) .. \" \" .. tostring(z4) .. \" \" .. tostring(z5) .. \" \" .. tostring(g1) .. \" \" .. tostring(t1) .. \" \" .. tostring(t2))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the conversion script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message, "conv-ok",
        "the conversion forms differ from the probe"
    );
    worker.stop().unwrap();
}

/// The conversion's magnitude boundaries on the side the row can see. The
/// pin's `Convert.ToDouble` gives Infinity past the double's range and zero
/// below the half-subnormal; the element converts through the shared
/// `Convert.ToDouble` body the prim rules read — `ferroan_list_stat_convert`,
/// whose digit arm hands the mantissa to Rust's correctly rounded `f64` parse
/// — and that parse answers the infinity on overflow and zero on underflow:
/// the same two values the shim's short-circuits and its exact conversion
/// returned before Q877's review round took them, and without the work behind
/// them. The row casts once at the push, so the float's own range is what
/// shows: "3.4e38" is finite and "3.5e38" is Infinity through the cast, and
/// "1e-45" is the smallest float subnormal rather than zero. The probe in
/// docs/found/Q358.md measured every form below on the installed runtime
/// under the harness culture, and also the ones the cast hides — every
/// magnitude from 1e39 to 1e400 is Infinity and every one from 1e-320 to
/// 1e-400 is zero — so a threshold moved inside that band cannot be seen from
/// a statistics call at all. What these cases pin is the two answers themselves
/// (Infinity and zero, not the NaN the old conversion gave for a zero
/// mantissa, and counted rather than dropped) and the edge of the band the cast
/// does show: a conversion that saturated the magnitude at 30 would zero
/// "3.4e38", and one that floored it at -30 would zero "1e-45". Operation 6 is
/// LIST_STAT_SUM and 8 is LIST_STAT_NUM_COUNT (DefaultConstants.cs 583 and
/// 585); the `llcompat` call covers the second table on an overflowing form.
#[test]
fn the_magnitude_boundaries_match_the_net_probe() {
    const SLUA: &[u8] = b"local f1 = ll.ListStatistics(6, {\"3.4e38\"})\n\
        local f2 = ll.ListStatistics(6, {\"3.5e38\"})\n\
        local f3 = ll.ListStatistics(6, {\"1e-45\"})\n\
        local a1 = ll.ListStatistics(6, {\"1e400\"})\n\
        local a2 = ll.ListStatistics(6, {\"1.8e308\"})\n\
        local a3 = ll.ListStatistics(6, {\"1e-400\"})\n\
        local c1 = ll.ListStatistics(8, {\"1e400\"})\n\
        local c2 = ll.ListStatistics(8, {\"1e-400\"})\n\
        local n1 = llcompat.ListStatistics(6, {\"1e400\"})\n\
        if f1 > 3.3e38 and f1 < 3.5e38 and f2 == math.huge and f3 > 0 and f3 < 1e-44\n\
            and a1 == math.huge and a2 == math.huge and a3 == 0\n\
            and c1 == 1 and c2 == 1 and n1 == math.huge then\n\
            ll.Say(0, \"bound-ok\")\n\
        else\n\
            ll.Say(0, \"bound-bad \" .. tostring(f1) .. \" \" .. tostring(f2) .. \" \" .. tostring(f3)\n\
                .. \" \" .. tostring(a1) .. \" \" .. tostring(a2) .. \" \" .. tostring(a3)\n\
                .. \" \" .. tostring(c1) .. \" \" .. tostring(c2) .. \" \" .. tostring(n1))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the boundary script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message, "bound-ok",
        "the magnitude boundaries differ from the probe"
    );
    worker.stop().unwrap();
}

/// An embedded NUL in a keyword string element: the pin's catch drops
/// "nan\0", "infinity\0", "nan\0x", "Infinity\0x" and "\0nan" — .NET
/// 10.0.114's Convert.ToDouble throws a FormatException on all five under
/// the harness culture, and the word compare must reject them without
/// indexing past the word's terminator (docs/found/Q358.md carries the
/// probe). The control element "nan" still parses, so the drops are the
/// NULs' doing and not the string path's; the llcompat call covers the
/// second table. The decimal forms the probe accepts ("3\0" is 3 and
/// "3 \0" is 3) are pinned against the probe's own values by the next
/// test, not by a drop of the port's.
#[test]
fn an_embedded_nul_in_a_string_element_is_dropped() {
    const SLUA: &[u8] = b"local nanul = string.char(110, 97, 110, 0)\n\
        local infnul = string.char(105, 110, 102, 105, 110, 105, 116, 121, 0)\n\
        local nanulx = string.char(110, 97, 110, 0, 120)\n\
        local infnulx = string.char(73, 110, 102, 105, 110, 105, 116, 121, 0, 120)\n\
        local leadnul = string.char(0, 110, 97, 110)\n\
        local a = ll.ListStatistics(6, {nanul})\n\
        local b = ll.ListStatistics(6, {infnul})\n\
        local c = llcompat.ListStatistics(6, {nanul})\n\
        local e = ll.ListStatistics(6, {nanulx})\n\
        local f = ll.ListStatistics(6, {infnulx})\n\
        local h = ll.ListStatistics(6, {leadnul})\n\
        local d = ll.ListStatistics(6, {\"nan\"})\n\
        if a == 0 and b == 0 and c == 0 and e == 0 and f == 0 and h == 0 and d ~= d then\n\
            ll.Say(0, \"nul-ok\")\n\
        else\n\
            ll.Say(0, \"nul-bad \" .. tostring(a) .. \" \" .. tostring(b) .. \" \" .. tostring(c) .. \" \" .. tostring(e) .. \" \" .. tostring(f) .. \" \" .. tostring(h) .. \" \" .. tostring(d))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker.run_script(SLUA, false).expect("the NUL script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, "nul-ok", "the NUL forms differ from the probe");
    worker.stop().unwrap();
}

/// The probe's trailing-NUL decimal forms, each asserted against the value
/// .NET 10.0.114's Convert.ToDouble returned for it under the harness
/// culture (docs/found/Q358.md carries the table): the pin's decimal path
/// takes a trailing NUL as a terminator, so "3\0", "3\0\0", "3.5\0",
/// "1e3\0", "-3\0", "+3\0", ".5\0", "5.\0", "1,234\0", " 3\0" and "3 \0"
/// are the number, while "3\0x", "1,234x", "0x10\0", "\03" and "abc\0"
/// throw and the catch drops them, so their list sums to 0. The rule is
/// whitespace, then NULs, in that order and nothing else: a whitespace
/// after a NUL throws too — "3\0 ", "3\0\t", "3 \0 ", " 3\0 " and "3\0\0 "
/// are refused by the same probe run (the 2026-12-08 review-fix probe), and
/// their sums are 0 as well. Operation 6 is
/// LIST_STAT_SUM; every accepted value is exact in a double, so the
/// tolerance is only the SLua scripts' usual float-text guard. The
/// llcompat call covers the second table on one accepted form.
#[test]
fn the_nul_decimal_forms_match_the_net_probe() {
    const SLUA: &[u8] = b"local forms = {\n\
        {\"pnultail\", string.char(51, 0), 3},\n\
        {\"pnultails\", string.char(51, 0, 0), 3},\n\
        {\"pnulfrac\", string.char(51, 46, 53, 0), 3.5},\n\
        {\"pnulexp\", string.char(49, 101, 51, 0), 1000},\n\
        {\"pnulneg\", string.char(45, 51, 0), -3},\n\
        {\"pnulplus\", string.char(43, 51, 0), 3},\n\
        {\"pnuleaddot\", string.char(46, 53, 0), 0.5},\n\
        {\"pnultraildot\", string.char(53, 46, 0), 5},\n\
        {\"pnulcomma\", string.char(49, 44, 50, 51, 52, 0), 1234},\n\
        {\"pnulspacenu\", string.char(32, 51, 0), 3},\n\
        {\"pnulnulspace\", string.char(51, 32, 0), 3},\n\
        {\"pnultailnulsp\", string.char(51, 0, 32), 0},\n\
        {\"pnultailnultab\", string.char(51, 0, 9), 0},\n\
        {\"pnulspacenulsp\", string.char(51, 32, 0, 32), 0},\n\
        {\"pnulleadspacenulsp\", string.char(32, 51, 0, 32), 0},\n\
        {\"pnulnulnulsp\", string.char(51, 0, 0, 32), 0},\n\
        {\"pnuljunk\", string.char(51, 0, 120), 0},\n\
        {\"pnulcommax\", string.char(49, 44, 50, 51, 52, 120), 0},\n\
        {\"pnulhex\", string.char(48, 120, 49, 48, 0), 0},\n\
        {\"pnulleadnul\", string.char(0, 51), 0},\n\
        {\"pnulabc\", string.char(97, 98, 99, 0), 0},\n\
        }\n\
        local bad = \"\"\n\
        for i = 1, #forms do\n\
            local f = forms[i]\n\
            local v = ll.ListStatistics(6, {f[2]})\n\
            if math.abs(v - f[3]) >= 0.000001 then\n\
                bad = bad .. \" \" .. f[1]\n\
            end\n\
        end\n\
        local c = llcompat.ListStatistics(6, {string.char(51, 0)})\n\
        if math.abs(c - 3) >= 0.000001 then\n\
            bad = bad .. \" pnulcompat\"\n\
        end\n\
        if bad == \"\" then\n\
            ll.Say(0, \"nuldec-ok\")\n\
        else\n\
            ll.Say(0, \"nuldec-bad\" .. bad)\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the NUL-decimal script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message, "nuldec-ok",
        "the NUL decimal forms differ from the probe"
    );
    worker.stop().unwrap();
}

/// A key element is its text: Phlox stores a key in a list as a string
/// (LSLSystemAPI.cs 16126-16129, and PhloxExecutionScheduler.cs 3419's
/// default key is `UUID.Zero.ToString()`), so `Convert.ToDouble` parses it
/// like any string and the pin counts `(key)"3"` as 3. The recording carries
/// that form, because a cast is LSL-mode syntax and the Luau frontend this
/// test runs has none; a key a Luau script can hold is one `llGenerateKey`
/// made, and its text is the 36-character UUID, which does not parse and
/// drops the way the pin's catch drops a UUID string. Both tables and both
/// operations are covered here, with a string that parses as the control:
/// the sum is 1 and the count is 1 for a key on each table, and 4 for a
/// string on each, so an implementation that counted an unparsable key as
/// zero fails the counts and one that dropped a parsing string fails the
/// sums. Operation 6 is LIST_STAT_SUM and 8 is LIST_STAT_NUM_COUNT
/// (DefaultConstants.cs 583 and 585).
#[test]
fn a_key_element_is_its_text_on_both_tables() {
    const SLUA: &[u8] = b"local a = ll.ListStatistics(6, {ll.GenerateKey(), 1})\n\
        local b = llcompat.ListStatistics(6, {llcompat.GenerateKey(), 1})\n\
        local c = ll.ListStatistics(8, {ll.GenerateKey(), 1})\n\
        local d = llcompat.ListStatistics(8, {llcompat.GenerateKey(), 1})\n\
        local e = ll.ListStatistics(6, {\"3\", 1})\n\
        local f = llcompat.ListStatistics(6, {\"3\", 1})\n\
        if a == 1 and b == 1 and c == 1 and d == 1 and e == 4 and f == 4 then\n\
            ll.Say(0, \"key-ok\")\n\
        else\n\
            ll.Say(0, \"key-bad \" .. tostring(a) .. \" \" .. tostring(b) .. \" \" .. tostring(c)\n\
                .. \" \" .. tostring(d) .. \" \" .. tostring(e) .. \" \" .. tostring(f))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker.run_script(SLUA, false).expect("the key script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message, "key-ok",
        "the key element's text differs from the pin's rule"
    );
    worker.stop().unwrap();
}

/// The refusals `ferroan_diag::metrics` counts for one id, the shape the
/// region tests read (simulation.rs). Zero when the id has no row yet.
fn refuse_count(metrics: &str, id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    for line in metrics.lines() {
        if let Some(count) = line.strip_prefix(&prefix) {
            return count.trim().parse().unwrap_or(0);
        }
    }
    0
}

/// The digit budget of the statistics element, `script.stat-digits`
/// (kStatDigitBudget in executor.cpp, docs/LIMITS.md). Q358 wrote the budget
/// against its own exact conversion, whose accumulation was quadratic in the
/// collected digit count and so was refused before the work ran; the element
/// converts through the shared `Convert.ToDouble` body now, whose parse is
/// linear, and the budget stays where it was — on the shim's side of the
/// boundary, with the reporter the Rust wrappers install — so an element past
/// it is still refused and reported while an element at the budget still
/// converts. The two elements below sit either side of 4,096 digits and carry
/// the same exponent, so the only difference the port can see is the budget.
/// The exponent -4065 reads the 4,096-digit mantissa down to a finite double
/// of about 2×10^30, inside the row's single float cast (LSLSystemAPI.cs 16436):
/// the at-budget element converts to a finite ~2e30 (SUM over 1e29 and under
/// 1e31, NUM_COUNT 2), the over-budget one is dropped the way an unparsable
/// string is (SUM stays 2, NUM_COUNT 1) — an inf or a second magnitude would
/// fail the band, and a drop would fail it too. Operation 6 is LIST_STAT_SUM
/// and 8 is LIST_STAT_NUM_COUNT (DefaultConstants.cs 583 and 585 at the pin).
/// The two calls that carry the over-budget element each refuse it once, so
/// the counter rises by exactly 2 — the refusal leaves a readout, and the
/// at-budget element leaves none.
#[test]
fn the_digit_budget_refuses_an_element_past_it_and_reports() {
    const SLUA: &[u8] = b"local at = \"1\" .. string.rep(\"9\", 4095) .. \"e-4065\"\n\
        local over = \"1\" .. string.rep(\"9\", 4096) .. \"e-4065\"\n\
        local a = ll.ListStatistics(6, {at, 2})\n\
        local o = ll.ListStatistics(6, {over, 2})\n\
        local ca = ll.ListStatistics(8, {at, 2})\n\
        local co = ll.ListStatistics(8, {over, 2})\n\
        if a > 1e29 and a < 1e31 and o == 2 and ca == 2 and co == 1 then\n\
            ll.Say(0, \"budget-ok\")\n\
        else\n\
            ll.Say(0, \"budget-bad \" .. tostring(a) .. \" \" .. tostring(o) .. \" \" .. tostring(ca) .. \" \" .. tostring(co))\n\
        end";
    let before = refuse_count(&ferroan_diag::metrics(), ferroan_diag::SCRIPT_STAT_DIGITS);
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the digit-budget script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    worker.stop().unwrap();
    assert_eq!(message, "budget-ok", "the digit budget answers differ");
    let after = refuse_count(&ferroan_diag::metrics(), ferroan_diag::SCRIPT_STAT_DIGITS);
    assert_eq!(
        after,
        before + 2,
        "the two over-budget refusals did not report script.stat-digits"
    );
}
