// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The P4.F2.4 list sort cases (Q357, the `ll` half) against the Phlox
//! recording. The recording is `fixtures/script-oracle/sort.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the pin: every case said
//! with `llSay` on channel 0 as the case name and the whole answer list, the
//! elements rendered by the script's own `R`, `F`, `V` and `Q` functions so a
//! float, a vector and a rotation are compared bit for bit. `sort.lsl` is the
//! script the recording is of, `sort-replay.lsl` the same script with the cases
//! the pinned engine cannot parse dropped, and `sort-cases.txt` the name and
//! expression of every said line, all three from the tool's one case list.
//!
//! The replay script runs here on the Ferroan engine through the
//! default-script entry and every said line must match the recording byte for
//! byte. That is the end-to-end compare: the list crosses the boundary as a
//! Lua table, the shim marshals it, `functions/list_sort.rs` sorts it with
//! .NET's introspective sort, the answer crosses back as a Lua table and the
//! script renders it. A case whose order, element type or element text
//! differs from the pin's fails here.
//!
//! The row installs the three names at three sites — `populate_say`'s,
//! `populate_print`'s and `populate_start`'s — and this file replays all
//! three. The default-script replay above covers `populate_say`. The quanta
//! replay covers `populate_print`, and with it the scheduled run:
//! `begin_script`'s open reaches the same `populate_print` callback
//! `run_quanta` does, so one replay is that site's proof for both entries.
//! The region-start replay at the file's end covers `populate_start`, the
//! production path for a loaded prim's scripts, where an earlier row's
//! review found this environment omitting a registration the other two
//! carried and a region start faulting where the default run answered. The
//! region start runs LSL under the compiler's builtin table, so that replay
//! says the two names the table declares and the third key's proof stays the
//! quanta replay, whose entry parses Luau and not LSL.
//!
//! Nineteen of the seventy recorded cases call `llSortListStrided`, the Phlox
//! spelling of the strided body. The pinned SLua engine's builtin table declares
//! `llListSort` and `llListSortStrided` but not that name (`builtins.txt`
//! 295-296 at a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1), and the engine parses
//! the whole script before it runs any of it, so one undeclared name refuses
//! every case. Those nineteen are recorded at the pin under their own name and
//! replayed nowhere. Two tests hold them: one to the same answer as the
//! `llListSortStrided` case they were generated from, and one to the replay
//! script being `sort.lsl` less exactly those nineteen lines, so neither half can
//! drift from the other.
//!
//! "Replayed nowhere" is a claim about this entry, and the quanta replay near
//! the end of this file is the exception: it executes the Phlox spelling once,
//! through the table key `register_list_sort` installs, and pins it to the answer
//! the recording gives for that case. It has to be a different entry to mean
//! anything. The refusal above is the LSL compiler's builtin table, and the
//! quanta entry parses Luau rather than LSL, so that table is not what governs
//! it: a key a dropped install left unregistered is a nil call there and the
//! script fails when it runs. The two entries therefore fail differently, and
//! only this one can show the install is present.
//!
//! The recording is the pin's, and its own digest (`sort.sha256`, written by the
//! oracle beside it) covers it, so the comparison is against Phlox's answers and
//! not a Ferroan round trip.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;

use ferroan_scripting::{
    CHANGED_REGION_START, EngineLayout, HostSay, RegionNote, RegionSink, ScriptThread, StartRouting,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The suffix the tool gives the case recorded under the Phlox spelling.
const TWIN: &str = "_via_phlox";

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// One recorded case: the name, the expression that produced it and the said
/// bytes.
struct Case {
    name: String,
    expr: String,
    said: Vec<u8>,
}

impl Case {
    /// Whether this is the case recorded under the Phlox spelling rather than
    /// the one the pinned engine can parse.
    fn is_twin(&self) -> bool {
        self.name.ends_with(TWIN)
    }

    /// The name of the case this twin was generated from.
    fn base_name(&self) -> &str {
        self.name
            .strip_suffix(TWIN)
            .expect("a twin has its base name")
    }
}

/// The pin's recording of the sort run, its case list and the two scripts.
struct SortRecording {
    script: &'static str,
    replay: &'static str,
    cases: Vec<Case>,
}

impl SortRecording {
    fn by_name(&self) -> HashMap<&str, &Case> {
        self.cases
            .iter()
            .map(|case| (case.name.as_str(), case))
            .collect()
    }

    /// The cases in recording order that the pinned engine can parse.
    fn replayable(&self) -> Vec<&Case> {
        self.cases.iter().filter(|case| !case.is_twin()).collect()
    }

    /// The cases recorded under the Phlox spelling, in recording order.
    fn twins(&self) -> Vec<&Case> {
        self.cases.iter().filter(|case| case.is_twin()).collect()
    }
}

fn sort_recording() -> SortRecording {
    let text = include_str!("../../../fixtures/script-oracle/sort.txt");
    let digest = include_str!("../../../fixtures/script-oracle/sort.sha256");
    assert_eq!(
        sha256_hex(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let cases = include_str!("../../../fixtures/script-oracle/sort-cases.txt");
    let script = include_str!("../../../fixtures/script-oracle/sort.lsl");
    let replay = include_str!("../../../fixtures/script-oracle/sort-replay.lsl");

    let mut script_hash: Option<String> = None;
    let mut queue: Option<usize> = None;
    let mut said: Vec<(i32, Vec<u8>)> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => assert_eq!(
                words.next(),
                Some(PIN),
                "sort.txt is not the recording at the pin"
            ),
            Some("engine") => assert_eq!(
                words.next(),
                Some("InWorldz.Phlox"),
                "sort.txt was not recorded on the pinned Phlox engine"
            ),
            Some("script") => script_hash = words.next().map(str::to_owned),
            Some("said") => {
                let channel: i32 = words.next().unwrap().parse().unwrap();
                let bytes = hex_decode(words.next().unwrap());
                assert!(words.next().is_none(), "a said line has extra words");
                said.push((channel, bytes));
            }
            Some("queue") => queue = words.next().and_then(|n| n.parse::<usize>().ok()),
            _ => panic!("unknown line in sort.txt: {line}"),
        }
    }
    assert_eq!(
        script_hash.as_deref(),
        Some(sha256_hex(script.as_bytes()).as_str()),
        "sort.txt is not the recording of sort.lsl"
    );
    assert_eq!(queue, Some(0), "the recording left events in the queue");
    // The renderers the recording's text depends on sit before `default`, and
    // the whole script is what the pin ran.
    for (what, script) in [("sort.lsl", script), ("sort-replay.lsl", replay)] {
        let prelude = &script[..script
            .find("default\n")
            .expect("the script has no default state")];
        for wanted in [
            "string F(float f)",
            "string V(vector v)",
            "string Q(rotation q)",
            "string R(list l)",
        ] {
            assert!(
                prelude.contains(wanted),
                "{what} does not start with the exact-text and list renderers: \
                 no {wanted}"
            );
        }
    }

    let names: Vec<(&str, &str)> = cases
        .lines()
        .map(|line| {
            line.split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"))
        })
        .collect();
    assert_eq!(names.len(), said.len(), "one recording line per case");
    assert!(!names.is_empty(), "the recording carries no cases");
    let mut seen = std::collections::HashSet::new();
    let cases = names
        .iter()
        .zip(said.iter())
        .map(|((name, expr), (channel, bytes))| {
            assert_eq!(*channel, 0, "the case {name} was not said on channel 0");
            assert!(
                seen.insert(*name),
                "the recording names the case {name} twice"
            );
            Case {
                name: (*name).to_owned(),
                expr: (*expr).to_owned(),
                said: bytes.clone(),
            }
        })
        .collect();
    SortRecording {
        script,
        replay,
        cases,
    }
}

/// Every case the pinned engine can parse, replayed on the Ferroan engine
/// through the default-script entry: the whole replay script runs once and its
/// said lines must match the recording in order, byte for byte.
#[test]
fn the_sort_cases_match_the_phlox_recording() {
    let recording = sort_recording();
    let expected = recording.replayable();
    let mut worker = ScriptThread::start().unwrap();
    let run = worker
        .run_script_says(recording.replay.as_bytes(), true)
        .expect("the run was refused");
    worker.stop().unwrap();
    assert_eq!(
        run.fault, None,
        "the script faulted, and a fault stops the run before the rest of the \
         cases are said"
    );
    assert_eq!(
        run.says.len(),
        expected.len(),
        "the script said {} lines and the recording holds {} cases it can parse",
        run.says.len(),
        expected.len()
    );
    for (case, got) in expected.iter().zip(run.says.iter()) {
        assert_eq!(
            got.channel, 0,
            "the case {} did not say on channel 0",
            case.name
        );
        assert_eq!(
            got.message,
            case.said,
            "case {} ({}): Ferroan says {:?}, the Phlox recording says {:?}",
            case.name,
            case.expr,
            String::from_utf8_lossy(&got.message),
            String::from_utf8_lossy(&case.said)
        );
        let line = String::from_utf8(case.said.clone()).unwrap();
        assert!(
            line.starts_with(&case.name),
            "the recorded line of {} does not start with its name",
            case.name
        );
    }
}

/// The nineteen cases recorded under `llSortListStrided` — the name this row
/// lists and the pinned engine does not declare — answer exactly what their
/// `llListSortStrided` twin answers, and were generated from the same argument
/// list. The pin forwards one to the other (`LSLSystemAPI.cs` 21554-21555), so
/// this is the recording proving that forward rather than the Rust port proving
/// it; `list_sort.rs`'s unit tests cover the port.
#[test]
fn the_phlox_spelling_records_what_the_sl_spelling_records() {
    let recording = sort_recording();
    let by_name = recording.by_name();
    let twins = recording.twins();
    assert!(
        !twins.is_empty(),
        "the recording carries no Phlox-spelling case"
    );
    for twin in twins {
        let base = by_name.get(twin.base_name()).unwrap_or_else(|| {
            panic!(
                "the recording holds {} but no {} case for it",
                twin.name,
                twin.base_name()
            )
        });
        // One argument list generated both expressions, so the two differ in the
        // name they call and nowhere else. Without this the equal answers below
        // would only show that two different inputs happened to agree.
        let renamed = twin
            .expr
            .replace("llSortListStrided(", "llListSortStrided(");
        assert_ne!(
            renamed, twin.expr,
            "{} does not call llSortListStrided: {}",
            twin.name, twin.expr
        );
        assert_eq!(
            renamed, base.expr,
            "{} and {} were not generated from one argument list",
            twin.name, base.name
        );
        // The said line is the case name, a space and the answer, so the names
        // are cut off before the answers are compared: the twin's own name is
        // eleven bytes longer than its base's and would otherwise differ.
        let answer = |case: &Case| {
            let line = String::from_utf8(case.said.clone()).unwrap();
            let prefix = format!("{} ", case.name);
            assert!(
                line.starts_with(&prefix),
                "the recorded line of {} does not start with {:?}: {:?}",
                case.name,
                prefix,
                line
            );
            line[prefix.len()..].to_owned()
        };
        assert_eq!(
            answer(twin),
            answer(base),
            "{} and {} answer different lists from the same arguments",
            twin.name,
            base.name
        );
    }
}

/// `sort-replay.lsl` is `sort.lsl` with the undeclared cases' lines dropped and
/// nothing else changed, so the script Ferroan runs is the script the pin ran
/// less exactly the nineteen names its engine cannot parse.
#[test]
fn the_replay_script_is_the_recording_minus_the_undeclared_cases() {
    let recording = sort_recording();
    let twins = recording.twins();
    let mut kept: Vec<&str> = Vec::new();
    let mut dropped = 0;
    for line in recording.script.lines() {
        let is_twin_line = twins
            .iter()
            .any(|twin| line.contains(&format!("llSay(0, \"{} \"", twin.name)));
        if is_twin_line {
            dropped += 1;
        } else {
            kept.push(line);
        }
    }
    assert_eq!(
        dropped,
        twins.len(),
        "sort.lsl holds {} lines for the {} undeclared cases",
        dropped,
        twins.len()
    );
    let mut rebuilt = String::new();
    for line in kept {
        rebuilt.push_str(line);
        rebuilt.push('\n');
    }
    assert_eq!(
        rebuilt, recording.replay,
        "sort-replay.lsl is not sort.lsl less the undeclared cases' lines"
    );
    // The partition is by the name the engine declares, not by the suffix: every
    // case the replay script keeps calls one of the two `builtins.txt` declares
    // (295-296), and every case it drops calls the one it does not.
    for case in recording.replayable() {
        assert!(
            case.expr.contains("llListSort(") || case.expr.contains("llListSortStrided("),
            "{} calls no name the engine declares: {}",
            case.name,
            case.expr
        );
    }
    for twin in twins {
        assert!(
            twin.expr.contains("llSortListStrided("),
            "{} does not call the undeclared name it was dropped for: {}",
            twin.name,
            twin.expr
        );
    }
}

/// The cases the recording carries are the ones the row names, so a case lost
/// from the list is a failure and not a shorter run. The three names of the
/// `ll` half must each appear, and the plan's oracle cases must each be present.
#[test]
fn the_recording_carries_every_case_the_row_names() {
    let recording = sort_recording();
    let names: Vec<&str> = recording
        .cases
        .iter()
        .map(|case| case.name.as_str())
        .collect();
    for wanted in [
        // llListSort: the guards, the direction and the two branches.
        "sort_empty",
        "sort_one",
        "sort_stride_zero_is_one",
        "sort_stride_negative_is_one",
        "sort_stride_wider_than_source",
        "sort_ints_ascending_1",
        "sort_ints_ascending_2",
        "sort_ints_ascending_negative",
        "sort_ints_descending_0",
        "sort_mixed_ascending_1",
        "sort_mixed_ascending_2",
        "sort_mixed_descending",
        "sort_numeric_strings",
        "sort_grouped_number",
        "sort_words_ordinal",
        "sort_floats_and_ints",
        "sort_float_text_scientific",
        "sort_float_text_scientific_reversed",
        "sort_float_text_parses_both",
        "sort_pairs_ascending",
        "sort_pairs_descending",
        "sort_ragged_tail_dropped",
        "sort_ragged_tail_kept_when_stride_is_one",
        // The instability: equal keys above and at the threshold, and the
        // comparator that is not a total preorder.
        "sort_equal_keys",
        "sort_equal_keys_descending",
        "sort_sixteen_equal_keys",
        // Forty chunks, past twice the threshold, so the parts the first
        // partition leaves are partitions in their own right: the permutation
        // below the single level the eighteen above reach. The descending twin
        // negates Equal, which is Equal, so the two answer the same list.
        "sort_forty_equal_keys",
        "sort_forty_equal_keys_descending",
        "sort_branch_mix",
        "sort_branch_mix_descending",
        // The width of the numeric branch and its NaN: keys past f32's
        // significand, which are different doubles, and the word the double
        // parse takes back as NaN, which .NET orders below every value.
        "sort_width_past_the_significand",
        "sort_nan_key_sorts_first",
        // The strided body (llSortListStrided, 16323-16362): the guards, the
        // direction and the type arms, under both spellings.
        "strided_ragged_length_unchanged",
        "strided_index_at_the_stride",
        "strided_index_past_negative_stride",
        "strided_stride_zero_delegates",
        "strided_stride_negative_delegates",
        "strided_index_negative_counts_from_the_end",
        "strided_index_zero_ascending_2",
        "strided_index_zero_ascending_0",
        "strided_ascending_1",
        "strided_ascending_2",
        "strided_ascending_0",
        "strided_ascending_negative",
        "strided_ints_by_value",
        "strided_floats_by_value",
        "strided_float_and_int",
        "strided_float_text_scientific",
        "strided_vector_keys",
        "strided_vector_keys_descending",
        "strided_rotation_keys",
        // llListSortStrided (21554-21555) forwards to llSortListStrided, and the
        // pinned engine declares only this spelling.
        "strided_ragged_length_unchanged_via_phlox",
        "strided_index_at_the_stride_via_phlox",
        "strided_index_past_negative_stride_via_phlox",
        "strided_stride_zero_delegates_via_phlox",
        "strided_stride_negative_delegates_via_phlox",
        "strided_index_negative_counts_from_the_end_via_phlox",
        "strided_index_zero_ascending_2_via_phlox",
        "strided_index_zero_ascending_0_via_phlox",
        "strided_ascending_1_via_phlox",
        "strided_ascending_2_via_phlox",
        "strided_ascending_0_via_phlox",
        "strided_ascending_negative_via_phlox",
        "strided_ints_by_value_via_phlox",
        "strided_floats_by_value_via_phlox",
        "strided_float_and_int_via_phlox",
        "strided_float_text_scientific_via_phlox",
        "strided_vector_keys_via_phlox",
        "strided_vector_keys_descending_via_phlox",
        "strided_rotation_keys_via_phlox",
    ] {
        assert!(
            names.contains(&wanted),
            "the recording carries no {wanted} case"
        );
    }
    assert_eq!(
        names.len(),
        70,
        "the recording carries {} cases and the case list holds 70",
        names.len()
    );
    assert_eq!(
        recording.twins().len(),
        19,
        "the recording holds {} Phlox-spelling cases and the list carries 19",
        recording.twins().len()
    );
}

/// The three recorded cases the quanta replay runs, one per key
/// `register_list_sort` installs. The third is the Phlox twin of the second,
/// which is how the recording says one body answers under both spellings;
/// replaying it is what proves the `SortListStrided` key reaches that body
/// through the quanta table and not only the first.
const QUANTA_CASES: [&str; 3] = [
    "sort_ints_ascending_1",
    "strided_ints_by_value",
    "strided_ints_by_value_via_phlox",
];

/// The table key `register_list_sort` installs for the LSL name the recorded
/// expression calls.
///
/// The three keys are the ones this row installs and the only three the rewrite
/// accepts, so an expression calling any other name panics here rather than
/// producing a script the entry would refuse.
fn quanta_key(expr: &str) -> &'static str {
    let inner = expr
        .strip_prefix("R(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("the case is not an R() of one call: {expr}"));
    let open = inner
        .find('(')
        .unwrap_or_else(|| panic!("the case calls no name: {expr}"));
    match &inner[..open] {
        "llListSort" => "ListSort",
        "llListSortStrided" => "ListSortStrided",
        "llSortListStrided" => "SortListStrided",
        other => panic!("the case calls a name this row does not install: {other}"),
    }
}

/// The recorded expression rewritten into the form the quanta entry parses.
///
/// The entry runs a Luau chunk rather than the LSL the default-script entry
/// takes, so `R(llListSort([3,1,2], 1, 1))` becomes `ll.ListSort({3,1,2}, 1, 1)`:
/// the `R` renderer comes off because the script prints the elements itself, the
/// `ll` prefix becomes the table access `register_list_sort` installs the name
/// under — the prefix chopped, under the rule the LSL compiler's imports follow —
/// and the bracketed LSL list literal becomes a braced table constructor. The
/// scalars after it are carried across untouched.
///
/// Rewriting the recording's own expression, rather than writing the result down,
/// is what ties the script to the pin: if the recorded expression moves, the
/// script the test runs moves with it and the expected lines fail.
fn quanta_call(expr: &str) -> String {
    let key = quanta_key(expr);
    let inner = expr
        .strip_prefix("R(")
        .and_then(|rest| rest.strip_suffix(')'))
        .expect("quanta_key already required an R() of one call");
    let open = inner.find('(').expect("quanta_key already found the name");
    let args = &inner[open + 1..inner.len() - 1];
    // The first argument is the bracketed list and the rest are scalars. No
    // recorded case nests a list, so the first closing bracket closes it, and the
    // assertion below is what stops a future case that does.
    let close = args
        .find(']')
        .unwrap_or_else(|| panic!("the case's first argument is not a list: {expr}"));
    let list = &args[1..close];
    assert!(
        !list.contains('[') && !list.contains(']'),
        "the recorded list nests, which this rewrite does not handle: {expr}"
    );
    let mut out = String::from("ll.");
    out.push_str(key);
    out.push_str("({");
    out.push_str(list);
    out.push('}');
    out.push_str(&args[close + 1..]);
    out.push(')');
    out
}

/// The input elements the recorded expression's list literal carries, in order,
/// with the quotes the recording's text carries stripped.
///
/// Stripping is what makes the comparison with `recorded_lines` possible: the
/// expression writes `"x"` and the `R` rendering writes `x`, because `R` prints a
/// string with `llList2String` and not with its own quoting.
fn recorded_input(expr: &str) -> Vec<String> {
    let open = expr
        .find('[')
        .expect("the case's expression carries no list");
    let close = expr.find(']').expect("the case's list is not closed");
    let body = &expr[open + 1..close];
    assert!(
        !body.contains('[') && !body.contains(']'),
        "the recorded list nests, which this comparison does not handle: {expr}"
    );
    body.split(',')
        .map(|part| part.trim().trim_matches('"').to_owned())
        .collect()
}

/// The pin's answer for one case, as the lines the quanta script prints: the
/// length the recording's `R` renderer stated, then every element it stated, in
/// order.
///
/// `R` prints a float through `F`, a vector through `V` and a rotation through
/// `Q`, each with a convention of its own — `F` renders `+10485760p-22` and a
/// vector `<+8388608p-23,+0,+0>` — which Luau's `tostring` does not reproduce. A
/// case carrying one of those three types is therefore refused here rather than
/// compared against text this row does not pin.
fn recorded_lines(case: &Case) -> Vec<String> {
    let text = std::str::from_utf8(&case.said).expect("the recording is not UTF-8");
    let body = text
        .strip_prefix(case.name.as_str())
        .and_then(|rest| rest.strip_prefix(' '))
        .unwrap_or_else(|| panic!("the said line does not start with the case name: {text}"));
    let mut parts = body.split('|');
    let length = parts.next().expect("the rendering states no length");
    let mut lines = vec![length.to_owned()];
    for part in parts {
        let (kind, value) = part
            .split_once(':')
            .unwrap_or_else(|| panic!("the rendering has no type separator: {part}"));
        assert!(
            !matches!(kind, "2" | "5" | "6"),
            "the case {} carries a float, vector or rotation, whose text this row \
             does not pin: {part}",
            case.name
        );
        lines.push(value.to_owned());
    }
    assert_eq!(
        length
            .parse::<usize>()
            .expect("the stated length is not a number"),
        lines.len() - 1,
        "the case {} states a length it has no elements for",
        case.name
    );
    lines
}

/// The quanta install. `populate_print` carries `populate_list_sort(L);` beside
/// the JSON getters `json_host.rs` replays through the same two entries, and the
/// replay above runs the default-script entry only, so a `populate_list_sort`
/// call lost at the quanta site would leave every test in this file green while a
/// quanta or scheduled script's `ll.ListSort` resolved to nothing.
///
/// The entry takes Luau, not the LSL the default-script entry takes, so the three
/// names arrive as the table keys `register_list_sort` installs — `ListSort`,
/// `ListSortStrided` and `SortListStrided` — and the script is the recording's own
/// expression rewritten into that form. A dropped install leaves `ll.ListSort`
/// nil, so the call fails when the script runs and `first_status` is what catches
/// it. The LSL entry cannot catch it that way: there the builtin table refuses an
/// undeclared name before the script runs, so an install that dropped a name the
/// compiler does declare is invisible on that entry and visible only here.
///
/// Neither the script nor the expectation is a literal. Both come out of
/// `sort_recording()`, which reads `fixtures/script-oracle/sort.txt` and
/// `sort-cases.txt` and checks the recording's digest and its pin line, so this
/// test is tied to the pin at run time the way every other test in this file is,
/// and a recording that moves fails here rather than drifting out of step with
/// it. The three cases are `QUANTA_CASES`, and two properties of them are asserted
/// rather than assumed: the keys they reach are the three this row installs, one
/// each, so the replay cannot quietly stop covering one of them; and each one's
/// recorded answer differs from its own input order, so a body that returned its
/// argument unchanged fails here instead of passing on a case that could not tell
/// the two apart.
#[test]
fn a_quanta_script_sees_the_three_list_sorts() {
    let recording = sort_recording();
    let by_name = recording.by_name();
    let cases: Vec<&Case> = QUANTA_CASES
        .iter()
        .map(|name| {
            // `get` answers `Option<&&Case>` — a reference to the map's own value
            // — so the deref is what makes the vector the recording's cases rather
            // than references to those references.
            *by_name
                .get(name)
                .unwrap_or_else(|| panic!("the recording has no case {name}"))
        })
        .collect();
    // One case per installed key, and all three keys: a replay covering two names
    // twice would satisfy every assertion below and prove less than its name says.
    let keys: Vec<&str> = cases.iter().map(|case| quanta_key(&case.expr)).collect();
    assert_eq!(
        keys,
        ["ListSort", "ListSortStrided", "SortListStrided"],
        "the three cases do not reach the three keys this row installs"
    );

    // Every case has to be one whose recorded answer is not its input's own order.
    // A case that answered its own order would pass on a body that returned its
    // argument unchanged, and the replay would then prove less than its name says.
    // The generator that chose the three cases asserted this once and off tree;
    // here it is asserted every run, against the recording this test reads rather
    // than against a copy of it.
    let answers: Vec<Vec<String>> = cases.iter().map(|case| recorded_lines(case)).collect();
    for (case, answer) in cases.iter().zip(&answers) {
        assert_ne!(
            recorded_input(&case.expr),
            answer[1..],
            "the case {} is recorded answering its own input order, so it does not \
             tell a sort from a pass-through",
            case.name
        );
    }

    let mut lines: Vec<String> = [
        "local function show(src)",
        "    print(tostring(#src))",
        "    for i = 1, #src do",
        "        print(tostring(src[i]))",
        "    end",
        "end",
    ]
    .iter()
    .map(|&line| line.to_owned())
    .collect();
    // Built line by line rather than as one escaped literal: a Rust string
    // continuation strips the indentation of the line after it, so the alternative
    // is an escape for every leading space, and the indentation is what makes the
    // generated script readable in the output of a run that fails.
    lines.extend(
        cases
            .iter()
            .map(|case| format!("show({})", quanta_call(&case.expr))),
    );
    let source = lines.join("\n") + "\n";
    let expected: Vec<String> = answers.concat();

    let mut worker = ScriptThread::start().unwrap();
    // The script neither sleeps nor shouts, so the first resume finishes it.
    let run = worker
        .run_quanta(source.as_bytes(), 0.001, 1.0)
        .expect("the run was refused");
    worker.stop().unwrap();
    assert_eq!(
        run.first_status, 0,
        "the script did not finish, which is how a name the quanta install \
         dropped shows: {}",
        run.printed
    );
    let printed: Vec<String> = run.printed.lines().map(str::to_owned).collect();
    assert_eq!(printed, expected, "printed: {:?}", run.printed);
}

/// The routing a region-start test hands the script thread, as the sibling
/// recording tests' own `routing()` does (Q294's argument): no stored
/// choice, on a region with the shipped ini's layout.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The window the ran trace may ride in after the says, as the sibling
/// region-start tests' own: the drive hands its says over first and its ran
/// trace after them, and nothing else may arrive in the window.
const SETTLE: Duration = Duration::from_millis(200);

/// The two recorded cases the region-start replay runs, one per LSL name the
/// builtin table declares and this row installs. The third key,
/// `SortListStrided`, is reached only by the Phlox spelling the table does not
/// declare, so no LSL entry can say it; its install proof stays the quanta
/// replay, whose entry parses Luau and not LSL.
const REGION_START_CASES: [&str; 2] = ["sort_ints_ascending_1", "strided_ints_by_value"];

/// The region-start install. `populate_start` carries `populate_list_sort(L);`
/// where the production region start runs a loaded prim's user LSL, and no
/// other test in this file reaches that site: the replays above run the
/// default-script and quanta entries, so a `populate_list_sort` call lost at
/// the region-start site would leave every test here green while a rez'd
/// script's `state_entry` calling `llListSort` resolved to nothing — the fault
/// shape `populate_start`'s own comment records from an earlier row, where the
/// environment omitted a registration the other two carried and the region
/// start faulted where the default run answered the pin's values.
///
/// The script is the recording's own: `sort.lsl`'s prelude, sliced at its
/// `default` exactly as the loader above does, then one `llSay` per selected
/// case in the form the recording's said lines have. The expected says are the
/// recording's recorded bytes on channel 0, byte for byte, so the comparison
/// is against Phlox's answers and not a Ferroan round trip. The two
/// properties the quanta replay asserts are asserted here rather than assumed:
/// each case's expression reaches the key its name maps to, one case per
/// declared name, and each recorded answer differs from its own input order,
/// so a body that returned its argument unchanged fails here.
#[test]
fn a_region_start_sees_the_phlox_sort_values() {
    let recording = sort_recording();
    let by_name = recording.by_name();
    let cases: Vec<&Case> = REGION_START_CASES
        .iter()
        .map(|name| {
            *by_name
                .get(name)
                .unwrap_or_else(|| panic!("the recording has no case {name}"))
        })
        .collect();
    // One case per declared name, and the keys the two expressions reach.
    let keys: Vec<&str> = cases.iter().map(|case| quanta_key(&case.expr)).collect();
    assert_eq!(
        keys,
        ["ListSort", "ListSortStrided"],
        "the two cases do not reach the two declared names this row installs"
    );

    // Every case has to be one whose recorded answer is not its input's own
    // order, as the quanta replay requires of its three.
    let answers: Vec<Vec<String>> = cases.iter().map(|case| recorded_lines(case)).collect();
    for (case, answer) in cases.iter().zip(&answers) {
        assert_ne!(
            recorded_input(&case.expr),
            answer[1..],
            "the case {} is recorded answering its own input order, so it does not \
             tell a sort from a pass-through",
            case.name
        );
    }

    // The recording's own renderers, then the two cases in the recording's own
    // say form.
    let script = recording.script;
    let prelude = &script[..script
        .find("default\n")
        .expect("the script has no default state")];
    let mut source = String::from(prelude);
    source.push_str("default\n{\n    state_entry()\n    {\n");
    for case in &cases {
        source.push_str(&format!(
            "        llSay(0, \"{} \" + {});\n",
            case.name, case.expr
        ));
    }
    source.push_str("    }\n}\n");
    let expected: Vec<HostSay> = cases
        .iter()
        .map(|case| HostSay {
            channel: 0,
            message: case.said.clone(),
        })
        .collect();

    let mut worker = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x35701);
    let asset = Uuid::from_u128(0x935701);
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let start = worker
        .region_start(
            item,
            asset,
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
        )
        .unwrap();
    assert!(start.finished, "the region start did not finish");
    assert!(start.ran_state_entry, "state_entry did not run");
    assert_eq!(start.says, expected, "the says the start recorded");
    match rx.recv_timeout(WAIT) {
        Ok(RegionNote::Says(says)) => {
            assert_eq!(says, expected, "the says the sink was handed")
        }
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    }
    let mut traced = 0;
    while let Ok(note) = rx.recv_timeout(SETTLE) {
        match note {
            RegionNote::Ran(events) => {
                assert!(traced == 0, "the start handed its ran trace over twice");
                traced = events.len();
            }
            other => panic!("a note arrived inside the settle window: {other:?}"),
        }
    }
    assert!(
        traced > 0,
        "state_entry ran, so the drive hands its trace over"
    );
    assert!(
        worker.region_state(item).unwrap().is_some(),
        "the finished start stays held"
    );
    worker.stop().unwrap();
}
