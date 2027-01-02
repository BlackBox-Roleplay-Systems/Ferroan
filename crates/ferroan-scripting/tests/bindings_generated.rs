// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The generated host-binding tables of Q432b, the scene-call tables of
//! Q432c and the lane-call list of Q370 against the sources they are generated
//! from.
//!
//! `build.rs` scans `src/bindings/` and writes five files under `OUT_DIR`:
//! the C++ include the shim compiles (the pure, scene and lane id enums, the
//! binding fragments, `register_pure`, `register_scene` and the
//! `FERROAN_LANE_ENTRIES` list), the Rust `PURE_*` constants, the Rust
//! dispatch `ferroan_pure_call` includes, the scene `SCENE_*` constants the
//! frame's handler reads from `scene_ids`, and the scene dispatch
//! `ferroan_scene_call` includes. This test re-runs the one scan and the one
//! generator — the same `bindings_gen.rs` the build script includes — over the
//! same directory and holds every artifact byte for byte against what is on
//! disk, so a binding file edited without a regeneration, a stale `OUT_DIR`
//! and a nondeterministic generator all fail here. The parsers' refusals are
//! checked on synthetic markers: a repeated id, a repeated name, a trampoline
//! defined twice, a name registered twice on one table, an argument list past
//! `FerroanPureArgs` or `FerroanSceneArgs`, a scene marker carrying `rust`, a
//! scene value that is neither read nor write, a lane marker carrying any of
//! the other kinds' keys or sitting outside the lane's own grammar, and the
//! malformed fields.
//!
//! What this test does not prove is that the generated code is correct C++
//! or Rust: the conformance suite and the script-oracle recordings run every
//! binding through a real script, and those are the pass rule for the
//! behaviour. This test holds the artifacts to the sources.
//!
//! Four of its tests tie the generated registration to the shim that calls
//! it, because a table mismatch registers nothing and fails nowhere: the
//! `register_pure` call sites against the pure markers' `tables`, per call
//! site and against the three environments the shim makes; the
//! `register_scene` call sites against the scene markers' `tables` the same
//! way, and against the environments installing the pure bindings; the
//! hand-written `register_iw` against the markers that belong on the `iw`
//! table; and the lane list's expansion against the scope `register_lane` is
//! defined in and the one populate site the hand-written lane lines sit in.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bindings_gen {
    include!("../bindings_gen.rs");
}

use bindings_gen::{
    Arg, BindingFile, Gate, LaneMark, Marker, MarkerKind, ResultKind, SceneArg, SceneMark,
    SceneResult,
};
use std::collections::BTreeSet;
use std::path::Path;

// A valid pure marker with the fields a test varies.
fn marker(
    id: i64,
    name: &str,
    rust: &str,
    args: &str,
    result: ResultKind,
    lsl: &str,
    cfn: &str,
) -> Marker {
    Marker {
        line: 1,
        id,
        name: name.to_string(),
        kind: MarkerKind::Pure {
            rust: rust.to_string(),
            args: args
                .chars()
                .map(|c| match c {
                    's' => Arg::Str,
                    'f' => Arg::Float,
                    'v' => Arg::Vector,
                    'l' => Arg::List,
                    _ => Arg::Int,
                })
                .collect(),
            result,
        },
        lsl: lsl.to_string(),
        cfn: cfn.to_string(),
        tables: vec!["ll".to_string()],
        gate: Gate::Checked,
    }
}

// A valid scene marker with the fields a test varies.
fn scene_marker(
    id: i64,
    name: &str,
    mark: SceneMark,
    args: Vec<SceneArg>,
    result: SceneResult,
    lsl: &str,
    cfn: &str,
) -> Marker {
    Marker {
        line: 1,
        id,
        name: name.to_string(),
        kind: MarkerKind::Scene { mark, args, result },
        lsl: lsl.to_string(),
        cfn: cfn.to_string(),
        tables: vec!["ll".to_string()],
        gate: Gate::Checked,
    }
}

fn file(name: &str, markers: Vec<Marker>) -> BindingFile {
    BindingFile {
        file: name.to_string(),
        markers,
    }
}

#[test]
fn the_generated_artifacts_match_the_binding_files() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("bindings");
    let out = Path::new(env!("OUT_DIR"));
    let files = bindings_gen::scan_dir(&dir).expect("the shipped bindings scan cleanly");
    assert!(
        files.len() >= 2,
        "the bindings directory holds only {} files",
        files.len()
    );
    let generated = [
        ("ferroan_bindings.inc", bindings_gen::generate_inc(&files)),
        ("ferroan_pure_ids.rs", bindings_gen::generate_ids(&files)),
        (
            "ferroan_pure_dispatch.rs",
            bindings_gen::generate_dispatch(&files),
        ),
        (
            "ferroan_scene_ids.rs",
            bindings_gen::generate_scene_ids(&files),
        ),
        (
            "ferroan_scene_dispatch.rs",
            bindings_gen::generate_scene_dispatch(&files),
        ),
    ];
    for (name, text) in generated {
        let path = out.join(name);
        let on_disk = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
        assert_eq!(
            text, on_disk,
            "{name} under OUT_DIR is not what the scan of src/bindings generates; \
             the build script writes it, so a mismatch means a stale artifact"
        );
    }
}

#[test]
fn the_parser_reads_a_shipped_marker() {
    let line = "// ferroan-binding id=5 name=INSERT_STRING rust=insert_string args=sis result=str lsl=InsertString cfn=ll_insert_string tables=ll";
    let parsed = bindings_gen::parse_marker_line(line, 21).expect("the shipped form parses");
    assert_eq!(parsed.line, 21);
    assert_eq!(parsed.id, 5);
    assert_eq!(parsed.name, "INSERT_STRING");
    assert_eq!(
        parsed.kind,
        MarkerKind::Pure {
            rust: "insert_string".to_string(),
            args: vec![Arg::Str, Arg::Int, Arg::Str],
            result: ResultKind::Str,
        }
    );
    assert_eq!(parsed.lsl, "InsertString");
    assert_eq!(parsed.cfn, "ll_insert_string");
    assert_eq!(parsed.tables, vec!["ll".to_string()]);
}

#[test]
fn the_parser_reads_a_shipped_scene_marker() {
    // The two shipped scene markers, as they stand in src/bindings.
    let get = bindings_gen::parse_marker_line(
        "// ferroan-binding id=43200 name=GET_SCALE args= result=vector lsl=GetScale cfn=ll_get_scale tables=ll scene=read",
        1,
    )
    .expect("the shipped scene form parses");
    assert_eq!(
        get.kind,
        MarkerKind::Scene {
            mark: SceneMark::Read,
            args: Vec::new(),
            result: SceneResult::Vector,
        }
    );
    let set = bindings_gen::parse_marker_line(
        "// ferroan-binding id=43201 name=SET_SCALE args=v result=void lsl=SetScale cfn=ll_set_scale tables=ll scene=write",
        1,
    )
    .expect("the shipped scene form parses");
    assert_eq!(
        set.kind,
        MarkerKind::Scene {
            mark: SceneMark::Write,
            args: vec![SceneArg::Vector],
            result: SceneResult::Void,
        }
    );
    // The argument alphabet, one of each letter, in the order the grammar
    // names it: the counts tuple the generated arm checks reads them in the
    // text, integer, float, vector, rotation, list order, not the signature's.
    let all = bindings_gen::parse_marker_line(
        "// ferroan-binding id=43210 name=ALL args=sikfvrl result=list lsl=All cfn=ll_all tables=ll scene=read",
        1,
    )
    .expect("one of each argument letter parses");
    assert_eq!(
        all.kind,
        MarkerKind::Scene {
            mark: SceneMark::Read,
            args: vec![
                SceneArg::Text,
                SceneArg::Int,
                SceneArg::Key,
                SceneArg::Float,
                SceneArg::Vector,
                SceneArg::Rotation,
                SceneArg::List,
            ],
            result: SceneResult::List,
        }
    );
}

#[test]
fn the_parser_reads_the_ungated_ossl_marker() {
    // The shipped wall-clock marker's own line from get_pst_wallclock.cpp
    // (Q546's review round): `gate=none` parses as `Gate::None` on the
    // `ossl` table, and the same marker without the key parses as
    // `Gate::Checked` — the default every other `ossl`-table scene marker
    // takes, the pin's `OsslCheck()` at the top of the body answered by the
    // generated arm's master-switch test (Q530).
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bindings/get_pst_wallclock.cpp"),
    )
    .expect("could not read get_pst_wallclock.cpp");
    let line = text
        .lines()
        .find(|line| line.trim().starts_with("// ferroan-binding "))
        .expect("the binding file carries no marker");
    let marker =
        bindings_gen::parse_marker_line(line, 1).expect("the shipped wall-clock marker parses");
    assert_eq!(marker.gate, Gate::None);
    assert_eq!(marker.id, 54603);
    assert_eq!(marker.name, "GET_PST_WALLCLOCK");
    assert_eq!(marker.tables, vec!["ossl".to_string()]);
    let without = line.replace(" gate=none", "");
    let checked = bindings_gen::parse_marker_line(&without, 1)
        .expect("the same marker without the gate key parses");
    assert_eq!(checked.gate, Gate::Checked);
}

#[test]
fn the_parser_refuses_a_malformed_marker() {
    // Every line below is a marker the build must not accept.
    let bad = [
        "no marker prefix here",
        "// ferroan-binding id=0 name=X rust=f args=s result=int lsl=L cfn=c tables=ll extra=1",
        "// ferroan-binding id=0 name=X rust=f args=s result=int lsl=L cfn=c",
        "// ferroan-binding id id=0 name=X rust=f args=s result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 id=1 name=X rust=f args=s result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=-1 name=X rust=f args=s result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=99999999999999 name=X rust=f args=s result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 name=x rust=f args=s result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 name=X rust=Function args=s result=int lsl=L cfn=c tables=ll",
        // The argument lists past the widened pure block: five strings,
        // five integers, three floats, two vectors, three lists. Q344
        // raised the string bound to four for `llVerifyRSA`, so four
        // strings is a valid list now — the shipped marker's — and one
        // over each remaining bound is refused here.
        "// ferroan-binding id=0 name=X rust=f args=sssss result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 name=X rust=f args=ssiiiii result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 name=X rust=f args=sfff result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 name=X rust=f args=svv result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 name=X rust=f args=slll result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 name=X rust=f args=x result=int lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 name=X rust=f args=s result=string lsl=L cfn=c tables=ll",
        "// ferroan-binding id=0 name=X rust=f args=s result=int lsl=L cfn=c tables=",
        "// ferroan-binding id=0 name=X rust=f args=s result=int lsl=L cfn=c tables=ll,ll",
        "// ferroan-binding id=0 name=X rust=f args=s result=int lsl=L cfn=ll-string tables=ll",
        // `gate` on a pure marker: its body runs the pin's gate test itself,
        // and the key suppresses nothing a pure arm carries.
        "// ferroan-binding id=0 name=X rust=f args=s result=int lsl=L cfn=c tables=ossl gate=none",
    ];
    for line in bad {
        assert!(
            bindings_gen::parse_marker_line(line, 1).is_err(),
            "the parser accepted a malformed marker: {line}"
        );
    }
}

#[test]
fn the_parser_refuses_a_malformed_scene_marker() {
    // Every line below is a scene marker the build must not accept: the
    // scene grammar's own refusals, on top of the malformed-marker refusals
    // above, which the scene branch shares.
    let bad = [
        // A scene marker carrying `rust`: a scene call has no Rust body.
        "// ferroan-binding id=43200 name=X rust=f args= result=void lsl=L cfn=c tables=ll scene=read",
        // A scene value that is neither read nor write.
        "// ferroan-binding id=43200 name=X args= result=void lsl=L cfn=c tables=ll scene=sideways",
        // A scene marker lacking `scene`'s companions.
        "// ferroan-binding id=43200 name=X lsl=L cfn=c tables=ll scene=read",
        "// ferroan-binding id=43200 name=X args= lsl=L cfn=c tables=ll scene=read",
        // A pure result word on a scene marker.
        "// ferroan-binding id=43200 name=X args= result=str lsl=L cfn=c tables=ll scene=read",
        "// ferroan-binding id=43200 name=X args= result=outcome lsl=L cfn=c tables=ll scene=read",
        // An argument letter outside the scene alphabet.
        "// ferroan-binding id=43200 name=X args=q result=void lsl=L cfn=c tables=ll scene=read",
        // Argument counts past FerroanSceneArgs: four and five vectors, six
        // integers, five floats, five texts (`s` and `k` between them),
        // three rotations, three lists. Q511a lifted the vector bound from
        // two to three for `osLocalTeleportAgent`, so four is the first
        // refusal in that family now and five stays past it.
        "// ferroan-binding id=43200 name=X args=vvvv result=void lsl=L cfn=c tables=ll scene=read",
        "// ferroan-binding id=43200 name=X args=vvvvv result=void lsl=L cfn=c tables=ll scene=read",
        "// ferroan-binding id=43200 name=X args=iiiiii result=void lsl=L cfn=c tables=ll scene=read",
        "// ferroan-binding id=43200 name=X args=fffff result=void lsl=L cfn=c tables=ll scene=read",
        "// ferroan-binding id=43200 name=X args=skksk result=void lsl=L cfn=c tables=ll scene=read",
        "// ferroan-binding id=43200 name=X args=rrr result=void lsl=L cfn=c tables=ll scene=read",
        "// ferroan-binding id=43200 name=X args=lll result=void lsl=L cfn=c tables=ll scene=read",
        // `gate=none` off the `ossl` table: those arms carry no generated
        // master-switch test, so the key would suppress nothing.
        "// ferroan-binding id=43200 name=X args= result=void lsl=L cfn=c tables=ll scene=read gate=none",
        // A gate value outside the grammar; the two values are `none`
        // and `handler`.
        "// ferroan-binding id=43200 name=X args= result=void lsl=L cfn=c tables=ossl scene=read gate=off",
        "// ferroan-binding id=43200 name=X args= result=void lsl=L cfn=c tables=ossl scene=read gate=",
    ];
    for line in bad {
        assert!(
            bindings_gen::parse_marker_line(line, 1).is_err(),
            "the parser accepted a malformed scene marker: {line}"
        );
    }
}

#[test]
fn the_parser_reads_a_scene_marker_at_its_bounds() {
    // The bounds the grammar allows, each at its limit: the parser accepts
    // them, and the generated arm's counts tuple is what refuses a call that
    // arrives with a different shape. One over each limit is refused above.
    let at_bounds = [
        "",                // no arguments
        "s",               // one text
        "k",               // one key
        "sk",              // text and key share the text budget
        "ssss",            // four texts
        "skks",            // four text and key between them
        "iiiii",           // five integers, the cap Q432d lifted it to
        "ffff",            // four floats, the cap Q469 lifted it to
        "vvv",             // three vectors, the cap Q511a lifted it to
        "rr",              // two rotations
        "ll",              // two lists
        "iiiiffffvvvrrll", // five integers, four floats, three vectors and two of each of the rest
    ];
    for args in at_bounds {
        let line = format!(
            "// ferroan-binding id=43200 name=X args={args} result=void lsl=L cfn=c tables=ll scene=read"
        );
        assert!(
            bindings_gen::parse_marker_line(&line, 1).is_ok(),
            "the parser refused a scene marker at its bound: {line}"
        );
    }
}

#[test]
fn the_scene_vector_cap_refuses_a_fourth() {
    // Q511a's halves at the build, on a probe marker and nothing shipped: a
    // marker at the widened bound parses and reads three vector slots, the
    // counts tuple the generated arm checks carries three in the vector
    // position, and a marker one over is refused with a message naming the
    // bound the block holds. The tuple and the refusal come from the one
    // parse, so the cap cannot name one number to the marker reader and
    // another to the arm. The mutation that proves it is
    // `MAX_SCENE_VECTOR_ARGS` back at two, which reddens this test and
    // `the_parser_reads_a_scene_marker_at_its_bounds` together (measured).
    let line = |args: &str| {
        format!(
            "// ferroan-binding id=43200 name=THREE_VECTOR_PROBE args={args} result=void lsl=ThreeVectorProbe cfn=ll_three_vector_probe tables=ll scene=read"
        )
    };
    let parsed =
        bindings_gen::parse_marker_line(&line("svvvrl"), 1).expect("the widened bound parses");
    let MarkerKind::Scene { args, .. } = &parsed.kind else {
        panic!("the marker did not parse as a scene marker");
    };
    assert_eq!(
        args.iter().filter(|arg| **arg == SceneArg::Vector).count(),
        3,
        "the marker's three vectors did not read as three slots"
    );

    let dispatch =
        bindings_gen::generate_scene_dispatch(&[file("three_vector_probe.cpp", vec![parsed])]);
    assert!(
        dispatch.contains(
            "crate::scene_ids::SCENE_THREE_VECTOR_PROBE => scene_arm(args, owner, session, item, &bridge, func, (1, 0, 0, 3, 1, 1), crate::scene::SceneExpect::Void, err, err_cap),"
        ),
        "the arm's counts tuple does not read the marker's three vectors:\n{dispatch}"
    );

    let error = bindings_gen::parse_marker_line(&line("svvvvrl"), 1)
        .expect_err("a fourth vector is past the block");
    assert!(
        error.contains("3 vector"),
        "the refusal does not name the block's vector slots: {error}"
    );
    assert!(
        error.contains("4 text and key")
            && error.contains("5 integer")
            && error.contains("4 float")
            && error.contains("2 rotation")
            && error.contains("2 list"),
        "the refusal does not name the block's other caps: {error}"
    );
}

#[test]
fn validate_refuses_repeats_and_double_definitions() {
    // A repeated id: two files, one id.
    let repeated_id = vec![
        file(
            "a.cpp",
            vec![marker(0, "A", "fa", "s", ResultKind::Int, "LA", "ca")],
        ),
        file(
            "b.cpp",
            vec![marker(0, "B", "fb", "s", ResultKind::Str, "LB", "cb")],
        ),
    ];
    let error = bindings_gen::validate(&repeated_id).expect_err("a repeated id is refused");
    assert!(error.contains("id 0 is already taken"), "{error}");

    // A repeated symbolic name: it would name two enumerators.
    let repeated_name = vec![
        file(
            "a.cpp",
            vec![marker(0, "SAME", "fa", "s", ResultKind::Int, "LA", "ca")],
        ),
        file(
            "b.cpp",
            vec![marker(1, "SAME", "fb", "s", ResultKind::Str, "LB", "cb")],
        ),
    ];
    let error = bindings_gen::validate(&repeated_name).expect_err("a repeated name is refused");
    assert!(error.contains("the name SAME is already taken"), "{error}");

    // One trampoline defined in two files: the translation unit would
    // define the C function twice.
    let double_cfn = vec![
        file(
            "a.cpp",
            vec![marker(0, "A", "fa", "s", ResultKind::Int, "LA", "shared")],
        ),
        file(
            "b.cpp",
            vec![marker(1, "B", "fb", "s", ResultKind::Str, "LB", "shared")],
        ),
    ];
    let error = bindings_gen::validate(&double_cfn).expect_err("a double trampoline is refused");
    assert!(
        error.contains("defined in more than one binding file"),
        "{error}"
    );

    // Two markers of one file naming two trampolines.
    let two_in_one = vec![file(
        "a.cpp",
        vec![
            marker(0, "A", "fa", "s", ResultKind::Int, "LA", "c1"),
            marker(1, "B", "fb", "s", ResultKind::Str, "LB", "c2"),
        ],
    )];
    let error =
        bindings_gen::validate(&two_in_one).expect_err("two trampolines in one file are refused");
    assert!(error.contains("two trampolines"), "{error}");

    // One name registered by two trampolines on one table: the second would
    // silently replace the first.
    let double_registration = vec![
        file(
            "a.cpp",
            vec![marker(0, "A", "fa", "s", ResultKind::Int, "Same", "ca")],
        ),
        file(
            "b.cpp",
            vec![marker(1, "B", "fb", "s", ResultKind::Str, "Same", "cb")],
        ),
    ];
    let error =
        bindings_gen::validate(&double_registration).expect_err("a double registration is refused");
    assert!(
        error.contains("is registered on `ll` by two trampolines"),
        "{error}"
    );
}

#[test]
fn two_ids_sharing_a_trampoline_register_once() {
    // The shipped `SubStringIndex` shape: one trampoline, two ids, one
    // registration. The enum carries both ids and the dispatch both arms;
    // the table takes the entry once, at the smaller id's place.
    let files = vec![file(
        "substring_index.cpp",
        vec![
            marker(
                7,
                "SUB_STRING_INDEX",
                "sub_string_index",
                "ss",
                ResultKind::Int,
                "SubStringIndex",
                "ll_substring_index",
            ),
            marker(
                11,
                "IW_SUB_STRING_INDEX",
                "sub_string_index_iw_entry",
                "ssii",
                ResultKind::Outcome,
                "SubStringIndex",
                "ll_substring_index",
            ),
        ],
    )];
    bindings_gen::validate(&files).expect("the shared-trampoline shape validates");
    let inc = bindings_gen::generate_inc(&files);
    assert_eq!(
        inc.matches("pure_set(L, \"SubStringIndex\", ll_substring_index);")
            .count(),
        1,
        "the entry is registered once:\n{inc}"
    );
    assert!(
        inc.contains("FERROAN_PURE_SUB_STRING_INDEX = 7,")
            && inc.contains("FERROAN_PURE_IW_SUB_STRING_INDEX = 11,")
    );
    let dispatch = bindings_gen::generate_dispatch(&files);
    assert!(
        dispatch.contains("PURE_SUB_STRING_INDEX => checked(2, 0, 0, 0, 0)"),
        "{dispatch}"
    );
    assert!(
        dispatch.contains("PURE_IW_SUB_STRING_INDEX => checked(2, 2, 0, 0, 0)"),
        "{dispatch}"
    );
    assert!(
        dispatch.contains("crate::functions::sub_string_index_iw_entry(str_at(0), str_at(1), int_at(0), int_at(1))"),
        "{dispatch}"
    );
}

#[test]
fn the_generator_orders_by_id_and_reads_the_argument_order() {
    // The enum, the constants and the arms come out in id order whatever
    // order the files and markers are listed in, and an interleaved
    // signature reads the slots the way the LSL order says.
    let files = vec![
        file(
            "z.cpp",
            vec![marker(
                4,
                "FOUR",
                "f4",
                "sis",
                ResultKind::Str,
                "Four",
                "c4",
            )],
        ),
        file(
            "a.cpp",
            vec![
                marker(0, "ZERO", "f0", "s", ResultKind::Int, "Zero", "c0"),
                marker(2, "TWO", "f2", "i", ResultKind::Str, "Two", "c2"),
            ],
        ),
    ];
    let inc = bindings_gen::generate_inc(&files);
    let zero = inc.find("FERROAN_PURE_ZERO").expect("the zero enumerator");
    let two = inc.find("FERROAN_PURE_TWO").expect("the two enumerator");
    let four = inc.find("FERROAN_PURE_FOUR").expect("the four enumerator");
    assert!(zero < two && two < four, "the enum is in id order:\n{inc}");
    assert!(!inc.contains("FERROAN_PURE_ONE"), "no invented enumerator");
    let dispatch = bindings_gen::generate_dispatch(&files);
    assert!(
        dispatch.contains("PURE_FOUR => checked(2, 1, 0, 0, 0).map(|()| Outcome::Str(crate::functions::f4(str_at(0), int_at(0), str_at(1))))"),
        "the interleaved slots follow the args order:\n{dispatch}"
    );
    assert!(
        dispatch.contains(
            "PURE_ZERO => checked(1, 0, 0, 0, 0).map(|()| Outcome::Int(crate::functions::f0(str_at(0))))"
        ),
        "{dispatch}"
    );
    assert!(
        dispatch.contains(
            "PURE_TWO => checked(0, 1, 0, 0, 0).map(|()| Outcome::Str(crate::functions::f2(int_at(0))))"
        ),
        "{dispatch}"
    );
    let ids = bindings_gen::generate_ids(&files);
    assert!(
        ids.contains("pub(crate) const PURE_ZERO: std::ffi::c_int = 0;"),
        "{ids}"
    );
    assert!(
        ids.contains("pub(crate) const PURE_FOUR: std::ffi::c_int = 4;"),
        "{ids}"
    );
}

#[test]
fn the_pure_grammar_reads_the_widened_kinds() {
    // Q432d's widened pure alphabet: one marker taking the float, vector
    // and list kinds at the caps the block holds, and the arm the generator
    // writes for it — the five counts the `checked` closure takes in kind
    // order, the slots `render_call` fills in the signature's order, and
    // the decoded-list bindings a list arm makes before its call.
    let files = vec![file(
        "draw.cpp",
        vec![marker(
            43203,
            "DRAW_LINE",
            "draw_line",
            "siiiiffvll",
            ResultKind::Str,
            "DrawLine",
            "c_draw",
        )],
    )];
    bindings_gen::validate(&files).expect("the widened grammar validates");
    let dispatch = bindings_gen::generate_dispatch(&files);
    assert!(
        dispatch.contains("PURE_DRAW_LINE => checked(1, 4, 2, 1, 2).and_then(|()| {\n        let l0 = list_at(0)?;\n        let l1 = list_at(1)?;\n        Ok(Outcome::Str(crate::functions::draw_line(str_at(0), int_at(0), int_at(1), int_at(2), int_at(3), float_at(0), float_at(1), vector_at(0), &l0, &l1)))\n    }),"),
        "the widened arm is not the shape the grammar names:\n{dispatch}"
    );
    // One over each of the widened caps is refused, beside the malformed
    // list above's five-string and five-integer cases.
    for args in ["iiiii", "sfff", "vv", "lll"] {
        let line = format!(
            "// ferroan-binding id=0 name=X rust=f args={args} result=int lsl=L cfn=c tables=ll"
        );
        assert!(
            bindings_gen::parse_marker_line(&line, 1).is_err(),
            "the parser accepted an argument list past the pure block: {line}"
        );
    }
}

#[test]
fn the_scene_generators_emit_the_ids_arms_and_registration() {
    // The two shipped scene markers' shape, on synthetic files: the scene
    // enum and the `register_scene` entries in the include, the `SCENE_*`
    // constants, and the dispatch arms with the counts tuple and the
    // expected answer kind the markers' `args` and `result` name. A scene
    // marker never appears in the pure artifacts, and a pure marker never
    // appears in the scene ones.
    let files = vec![file(
        "scale.cpp",
        vec![
            scene_marker(
                43200,
                "GET_SCALE",
                SceneMark::Read,
                Vec::new(),
                SceneResult::Vector,
                "GetScale",
                "ll_get_scale",
            ),
            scene_marker(
                43201,
                "SET_SCALE",
                SceneMark::Write,
                vec![
                    SceneArg::Text,
                    SceneArg::Int,
                    SceneArg::Key,
                    SceneArg::Float,
                    SceneArg::Vector,
                    SceneArg::Rotation,
                    SceneArg::List,
                ],
                SceneResult::Void,
                "SetScale",
                "ll_set_scale",
            ),
        ],
    )];
    let inc = bindings_gen::generate_inc(&files);
    assert!(
        inc.contains("FERROAN_SCENE_GET_SCALE = 43200,")
            && inc.contains("FERROAN_SCENE_SET_SCALE = 43201,"),
        "the scene enum is missing:\n{inc}"
    );
    assert!(
        !inc.contains("FERROAN_PURE_GET_SCALE") && !inc.contains("FERROAN_PURE_SET_SCALE"),
        "a scene marker leaked into the pure enum:\n{inc}"
    );
    assert!(
        inc.contains("void register_scene(lua_State *L, const char *table) {"),
        "no register_scene in the include:\n{inc}"
    );
    assert!(
        inc.contains("scene_set(L, \"GetScale\", ll_get_scale);")
            && inc.contains("scene_set(L, \"SetScale\", ll_set_scale);"),
        "the scene registration entries are missing:\n{inc}"
    );
    assert!(
        !inc.contains("pure_set(L, \"GetScale\"") && !inc.contains("pure_set(L, \"SetScale\""),
        "a scene marker leaked into the pure registration:\n{inc}"
    );
    let ids = bindings_gen::generate_scene_ids(&files);
    assert!(
        ids.contains("pub const SCENE_GET_SCALE: std::ffi::c_int = 43200;")
            && ids.contains("pub const SCENE_SET_SCALE: std::ffi::c_int = 43201;"),
        "{ids}"
    );
    assert!(
        !bindings_gen::generate_ids(&files).contains("GET_SCALE"),
        "a scene marker leaked into the pure ids"
    );
    let dispatch = bindings_gen::generate_scene_dispatch(&files);
    // The counts tuple reads text (s and k between them), integer, float,
    // vector, rotation, list — the order `scene_arm` checks the block in.
    assert!(
        dispatch.contains(
            "crate::scene_ids::SCENE_GET_SCALE => scene_arm(args, owner, session, item, &bridge, func, (0, 0, 0, 0, 0, 0), crate::scene::SceneExpect::Vector, err, err_cap),"
        ),
        "{dispatch}"
    );
    assert!(
        dispatch.contains(
            "crate::scene_ids::SCENE_SET_SCALE => scene_arm(args, owner, session, item, &bridge, func, (2, 1, 1, 1, 1, 1), crate::scene::SceneExpect::Void, err, err_cap),"
        ),
        "{dispatch}"
    );
    assert!(
        dispatch.contains("scene call without a function id")
            && dispatch.contains("Err(SCENE_INTERNAL)"),
        "{dispatch}"
    );
    assert!(
        !bindings_gen::generate_dispatch(&files).contains("GET_SCALE"),
        "a scene marker leaked into the pure dispatch"
    );
}

#[test]
fn the_ossl_scene_arms_run_the_master_switch_first() {
    // Q530: the pin's `os*` bodies open with `OsslCheck()`, and a scene call
    // has no Rust body to run it in, so the generator puts the master-switch
    // test in front of every `ossl`-table scene arm — before the count check,
    // so a denied call dies with the pin's thrown text without decoding the
    // block or asking the frame. An `ll`-table arm keeps the plain shape, and
    // so does an `ossl`-table arm whose marker carries `gate=none` (Q546):
    // the pin's body for `osGetPSTWallclock` reaches neither the gate nor a
    // helper that does (`LSLSystemAPI.cs` 14144-14148 at Pin10), and a test
    // the pin's body never runs would kill the script under
    // `AllowOSFunctions = false` where the pin answers the reading.
    let mut ossl = scene_marker(
        53001,
        "SET_INERTIA",
        SceneMark::Write,
        vec![
            SceneArg::Float,
            SceneArg::Vector,
            SceneArg::Vector,
            SceneArg::Rotation,
        ],
        SceneResult::Void,
        "osSetInertia",
        "os_set_inertia",
    );
    ossl.tables = vec!["ossl".to_string()];
    let mut ungated = scene_marker(
        54603,
        "GET_PST_WALLCLOCK",
        SceneMark::Read,
        Vec::new(),
        SceneResult::Float,
        "osGetPSTWallclock",
        "os_get_pst_wallclock",
    );
    ungated.tables = vec!["ossl".to_string()];
    ungated.gate = Gate::None;
    let files = vec![file(
        "set_inertia.cpp",
        vec![
            ossl,
            ungated,
            scene_marker(
                43200,
                "GET_SCALE",
                SceneMark::Read,
                Vec::new(),
                SceneResult::Vector,
                "GetScale",
                "ll_get_scale",
            ),
        ],
    )];
    let dispatch = bindings_gen::generate_scene_dispatch(&files);
    assert!(
        dispatch.contains(
            "    crate::scene_ids::SCENE_SET_INERTIA => {\n        if let Err(text) = ossl_scene_gate_check() {\n            write_err(err, err_cap, &text);\n            return Err(SCENE_KILL);\n        }\n        scene_arm(args, owner, session, item, &bridge, func, (0, 0, 1, 2, 1, 0), crate::scene::SceneExpect::Void, err, err_cap)\n    },"
        ),
        "the ossl arm does not run the gate first:\n{dispatch}"
    );
    assert!(
        dispatch.contains(
            "crate::scene_ids::SCENE_GET_PST_WALLCLOCK => scene_arm(args, owner, session, item, &bridge, func, (0, 0, 0, 0, 0, 0), crate::scene::SceneExpect::Float, err, err_cap),"
        ),
        "the gate=none ossl arm grew the master-switch test the pin's body never runs:\n{dispatch}"
    );
    assert!(
        !dispatch.contains("SCENE_GET_PST_WALLCLOCK => {\n"),
        "the gate=none arm took the gated arm's shape:\n{dispatch}"
    );
    assert!(
        dispatch.contains(
            "crate::scene_ids::SCENE_GET_SCALE => scene_arm(args, owner, session, item, &bridge, func, (0, 0, 0, 0, 0, 0), crate::scene::SceneExpect::Vector, err, err_cap),"
        ),
        "an ll arm grew a gate or lost its shape:\n{dispatch}"
    );
}

#[test]
fn the_gate_handler_marker_omits_the_master_switch_test() {
    // Q531's third merge onto Q530's generator gate: the pin's
    // `osGetPhysicsEngineType` body is the non-throwing one — a denial
    // answers the empty string, the pin's own "High, but NON-throwing"
    // note at LSLSystemAPI.cs 11828 — and its frame handler carries both
    // non-throwing shapes, so the marker's `gate=handler` keeps the
    // generated master-switch denial, which would kill the script, from
    // reaching it. The other `ossl` arms keep the gate; the test above
    // pins that. The shipped marker line the binding file carries is the
    // first line parsed here.
    let parsed = bindings_gen::parse_marker_line(
        "// ferroan-binding id=53100 name=GET_PHYSICS_ENGINE_TYPE args= result=text lsl=osGetPhysicsEngineType cfn=os_get_physics_engine_type tables=ossl scene=read gate=handler",
        1,
    )
    .expect("the shipped gate=handler form parses");
    assert_eq!(
        parsed.gate,
        Gate::Handler,
        "the parsed marker dropped the key"
    );
    assert!(
        bindings_gen::parse_marker_line(
            "// ferroan-binding id=5 name=INSERT_STRING rust=insert_string args=s result=str lsl=InsertString cfn=ll_insert_string tables=ll gate=handler",
            1,
        )
        .is_err(),
        "a pure marker grew the scene-only key"
    );
    assert!(
        bindings_gen::parse_marker_line(
            "// ferroan-binding id=53100 name=GET_PHYSICS_ENGINE_TYPE args= result=text lsl=osGetPhysicsEngineType cfn=os_get_physics_engine_type tables=ossl scene=read gate=throw",
            1,
        )
        .is_err(),
        "a gate value outside the grammar parsed"
    );
    let mut exempt = scene_marker(
        53100,
        "GET_PHYSICS_ENGINE_TYPE",
        SceneMark::Read,
        Vec::new(),
        SceneResult::Text,
        "osGetPhysicsEngineType",
        "os_get_physics_engine_type",
    );
    exempt.tables = vec!["ossl".to_string()];
    exempt.gate = Gate::Handler;
    let mut gated = scene_marker(
        53000,
        "GET_INERTIA_DATA",
        SceneMark::Read,
        Vec::new(),
        SceneResult::List,
        "osGetInertiaData",
        "os_get_inertia_data",
    );
    gated.tables = vec!["ossl".to_string()];
    let files = vec![file("type.cpp", vec![exempt, gated])];
    let dispatch = bindings_gen::generate_scene_dispatch(&files);
    assert!(
        dispatch.contains(
            "crate::scene_ids::SCENE_GET_PHYSICS_ENGINE_TYPE => scene_arm(args, owner, session, item, &bridge, func, (0, 0, 0, 0, 0, 0), crate::scene::SceneExpect::Text, err, err_cap),"
        ),
        "the gate=handler arm grew the master-switch test:\n{dispatch}"
    );
    assert!(
        dispatch.contains(
            "    crate::scene_ids::SCENE_GET_INERTIA_DATA => {\n        if let Err(text) = ossl_scene_gate_check() {\n            write_err(err, err_cap, &text);\n            return Err(SCENE_KILL);\n        }\n        scene_arm(args, owner, session, item, &bridge, func, (0, 0, 0, 0, 0, 0), crate::scene::SceneExpect::List, err, err_cap)\n    },"
        ),
        "the unmarked ossl arm lost its gate:\n{dispatch}"
    );
}

// The three script environments the shim makes, and the tables each fills
// with the pure bindings: the default-script run (`populate_say`), the region
// start (`populate_start`) and the quanta sessions (`populate_print`). Each
// calls `register_pure(L, "ll")` beside `register_iw(L)` and, since Q353,
// `register_pure(L, "ossl")` after `register_ossl` for the four `osAES`
// entries, and executor.cpp's own comments name the three. The list is this
// test's statement of where the bindings install, and the comparison against
// the call sites is per site rather than per set: each environment is one
// row per table, so a set still reads `["ll"] == ["ll"]` when a setup stops
// calling `register_pure` — the omission the past reviews keep re-finding,
// where a scheduled and a region-start setup each dropped bindings and
// `ll.Log(0)` diverged.
const REGISTRATION_SITES: &[(&str, &str)] = &[
    ("populate_print", "ll"),
    ("populate_print", "ossl"),
    ("populate_say", "ll"),
    ("populate_say", "ossl"),
    ("populate_start", "ll"),
    ("populate_start", "ossl"),
];

// The shim the generated registration is called from.
fn executor_cpp() -> String {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(manifest.join("src/executor.cpp")).expect("could not read executor.cpp")
}

// The shipped binding files, scanned the way build.rs scans them.
fn shipped_bindings() -> Vec<BindingFile> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    bindings_gen::scan_dir(&manifest.join("src/bindings"))
        .expect("the shipped bindings scan cleanly")
}

// One call site of a registration function in the shim.
#[derive(Debug)]
struct Site {
    // The function the call sits in.
    function: String,
    // The table the call passes, where the call passes one.
    table: Option<String>,
    // The one-based line, for a failure message.
    line: usize,
}

// The name of the function a line sits in: the nearest preceding column-0 line
// holding a `(` and ending in `{`, the form every definition in the shim
// takes. The scan fails loudly when it finds none rather than attributing a
// site to a guessed function, so a layout change cannot pass as a match.
fn enclosing_function(lines: &[&str], at: usize) -> String {
    for index in (0..at).rev() {
        let line = lines[index];
        let trimmed = line.trim_end();
        let at_column_zero = line.chars().next().is_some_and(|c| !c.is_whitespace());
        if at_column_zero && trimmed.contains('(') && trimmed.ends_with('{') {
            let head = trimmed.split('(').next().unwrap_or_default();
            return head
                .rsplit(|c: char| c.is_whitespace())
                .next()
                .unwrap_or_default()
                .to_string();
        }
    }
    panic!(
        "no function definition above line {} of executor.cpp",
        at + 1
    );
}

// Every call site of `needle`, comment lines skipped so a comment quoting the
// call is not a site. A `needle` ending in `(L, "` also reads the table the
// call passes.
fn call_sites(lines: &[&str], needle: &str) -> Vec<Site> {
    let mut out = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        let Some(at) = trimmed.find(needle) else {
            continue;
        };
        let mut table = None;
        if needle.ends_with("(L, \"") {
            let rest = &trimmed[at + needle.len()..];
            let close = rest.find('"').unwrap_or_else(|| {
                panic!(
                    "line {}: a {needle} call site whose table name is not closed",
                    index + 1
                )
            });
            table = Some(rest[..close].to_string());
        }
        out.push(Site {
            function: enclosing_function(lines, index),
            table,
            line: index + 1,
        });
    }
    out
}

// The `pure_set(L, "Name", trampoline);` and `scene_set(L, "Name",
// trampoline);` entries `register_iw` writes, in the order the function
// writes them — Q432d's need 4 places the two `iwGetLinkInventory*` scene
// reads beside the pure entries as `scene_set` lines, and the tie below
// reads both shapes alike: the pair is what matters, not the installer. The
// body ends at the first column-0 `}`, the function's own closing brace in
// the shim's layout: an indented one closes the `lua_istable` guard inside
// it, and stopping there read no entry at all. An entry-shaped call of any
// other shape inside the function fails the test instead of being skipped,
// so an entry the scan did not read cannot pass unnoticed.
fn register_iw_entries(lines: &[&str]) -> Vec<(String, String)> {
    let start = lines
        .iter()
        .position(|line| line.starts_with("void register_iw("))
        .expect("no register_iw definition in executor.cpp");
    let mut out = Vec::new();
    for (offset, line) in lines[start + 1..].iter().enumerate() {
        if line.starts_with('}') {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        let prefix = if trimmed.contains("pure_set(L,") {
            "pure_set(L, \""
        } else if trimmed.contains("scene_set(L,") {
            "scene_set(L, \""
        } else {
            continue;
        };
        let line_no = start + offset + 2;
        let rest = trimmed
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(");"))
            .unwrap_or_else(|| {
                panic!("executor.cpp line {line_no}: a register_iw entry that is not `pure_set(L, \"Name\", trampoline);` or `scene_set(L, \"Name\", trampoline);`")
            });
        let (name, cfn) = rest.split_once("\", ").unwrap_or_else(|| {
            panic!("executor.cpp line {line_no}: a register_iw entry with no name and trampoline")
        });
        out.push((name.to_string(), cfn.trim().to_string()));
    }
    out
}

#[test]
fn the_markers_tables_are_the_tables_the_call_sites_fill() {
    // The generated register_pure fills an entry only for the tables its
    // marker lists, through the strcmp filter. A table a call site passes
    // that no marker names therefore registers nothing, and a marker
    // naming a table no call site passes is never filled — either way a
    // pure function is silently missing from an environment, with no build
    // error and nothing else to catch it. The tie runs per call site: each
    // site's function and table against the three environments, and each
    // marker's tables against the tables the sites pass.
    let cpp = executor_cpp();
    let lines: Vec<&str> = cpp.lines().collect();
    let sites = call_sites(&lines, "register_pure(L, \"");
    assert!(
        !sites.is_empty(),
        "no register_pure call site parsed from executor.cpp; the needle is stale"
    );
    let mut expected: Vec<(&str, &str)> = REGISTRATION_SITES.to_vec();
    expected.sort();
    let mut found: Vec<(&str, &str)> = Vec::new();
    let mut parsed: Vec<String> = Vec::new();
    for site in &sites {
        found.push((
            site.function.as_str(),
            site.table.as_deref().unwrap_or_default(),
        ));
        parsed.push(format!(
            "{} at line {} passes {:?}",
            site.function, site.line, site.table
        ));
    }
    found.sort();
    assert_eq!(
        found, expected,
        "the register_pure call sites are not the environments the shim makes: \
         parsed {parsed:?}, expected {expected:?}. A setup that stops calling \
         register_pure leaves its scripts without the seventeen pure functions, with \
         no build error and nothing else to catch it."
    );

    let files = shipped_bindings();
    let mut marker_tables: BTreeSet<&str> = BTreeSet::new();
    for file in &files {
        for marker in &file.markers {
            // Only the pure markers ride `register_pure`: the scene markers'
            // tables are tied by the scene test below.
            if !matches!(marker.kind, MarkerKind::Pure { .. }) {
                continue;
            }
            for table in &marker.tables {
                marker_tables.insert(table.as_str());
            }
        }
    }
    let site_tables: BTreeSet<&str> = sites
        .iter()
        .filter_map(|site| site.table.as_deref())
        .collect();
    assert_eq!(
        marker_tables, site_tables,
        "a call site whose table no marker names fills nothing, and a marker naming a table no call site passes is never filled"
    );
}

#[test]
fn the_scene_tables_are_the_tables_the_call_sites_fill() {
    // The same tie for the scene markers (Q432c): the generated
    // `register_scene` fills an entry only for the tables its marker lists,
    // through the strcmp filter, and the shim calls it beside
    // `register_pure` in the same three environments. A setup that stops
    // calling `register_scene` leaves its scripts without the scene call in
    // that environment, with no build error and nothing else to catch it —
    // the omission the past reviews keep re-finding on the pure side.
    let cpp = executor_cpp();
    let lines: Vec<&str> = cpp.lines().collect();
    let sites = call_sites(&lines, "register_scene(L, \"");
    assert!(
        !sites.is_empty(),
        "no register_scene call site parsed from executor.cpp; the needle is stale"
    );
    let files = shipped_bindings();
    let mut marker_tables: BTreeSet<&str> = BTreeSet::new();
    let mut scene_markers = 0;
    for file in &files {
        for marker in &file.markers {
            if !matches!(marker.kind, MarkerKind::Scene { .. }) {
                continue;
            }
            scene_markers += 1;
            for table in &marker.tables {
                marker_tables.insert(table.as_str());
            }
        }
    }
    assert!(
        scene_markers > 0,
        "no shipped scene marker, so the tie proves nothing; Q432c ships llGetScale and llSetScale"
    );

    // Since Q353 the pure bindings fill two tables in every
    // environment (`ll` and `ossl`), so `REGISTRATION_SITES` carries
    // one row per environment per pure table, while `register_scene`
    // fills only the tables the scene markers name. The expected
    // scene sites are therefore the environments times the scene
    // markers' own tables: the tie stays per site, and its table side
    // is the markers', so a scene marker naming a table the shim does
    // not call and a call site no marker names both still fail here.
    let environments: BTreeSet<&str> = REGISTRATION_SITES
        .iter()
        .map(|(fn_name, _)| *fn_name)
        .collect();
    let mut expected: Vec<(&str, &str)> = environments
        .iter()
        .flat_map(|fn_name| marker_tables.iter().map(move |table| (*fn_name, *table)))
        .collect();
    expected.sort();
    let mut found: Vec<(&str, &str)> = Vec::new();
    let mut parsed: Vec<String> = Vec::new();
    for site in &sites {
        found.push((
            site.function.as_str(),
            site.table.as_deref().unwrap_or_default(),
        ));
        parsed.push(format!(
            "{} at line {} passes {:?}",
            site.function, site.line, site.table
        ));
    }
    found.sort();
    assert_eq!(
        found, expected,
        "the register_scene call sites are not the environments the shim makes: \
         parsed {parsed:?}, expected {expected:?}"
    );

    let site_tables: BTreeSet<&str> = sites
        .iter()
        .filter_map(|site| site.table.as_deref())
        .collect();
    assert_eq!(
        marker_tables, site_tables,
        "a register_scene call site whose table no scene marker names fills nothing, and a scene marker naming a table no call site passes is never filled"
    );

    // The scene bindings install where the pure bindings do: a region-start
    // script's `state_entry` can make a scene call, and the quanta and
    // eval sessions register the names too — the call itself is refused
    // there without a host context, which is the Rust entry's answer, not a
    // missing registration.
    let scene_functions: Vec<&str> = {
        let mut names: Vec<&str> = sites.iter().map(|site| site.function.as_str()).collect();
        names.sort();
        names.dedup();
        names
    };
    let pure_sites = call_sites(&lines, "register_pure(L, \"");
    let mut pure_functions: Vec<&str> = pure_sites
        .iter()
        .map(|site| site.function.as_str())
        .collect();
    pure_functions.sort();
    // Each environment registers the pure bindings through two calls
    // since Q353 (the `ll` and `ossl` tables) and the scene bindings
    // through one, so a function appears once per call; the tie is
    // over environments, not calls, the reading the `iw` tie takes
    // for the same reason.
    pure_functions.dedup();
    assert_eq!(
        scene_functions, pure_functions,
        "the environments installing the scene bindings are {scene_functions:?} and the environments installing the pure bindings are {pure_functions:?}"
    );
}

#[test]
fn the_iw_table_carries_the_entries_the_markers_name() {
    // `register_iw` creates the `iw` global the engine does not make (D124)
    // and writes its entries by hand, so it sits outside both the generated
    // registration and the tie above, which parses `register_pure(L, "…")`
    // only. Since D167 (Q418) each `iw` function sits under two keys: the
    // cut name SLua scripts call and the full name the patched LSL compiler
    // imports (`iw.iwReverseString`). An entry dropped from it, or a
    // marker's `lsl` or `cfn` renamed, leaves the `iw` namespace silently
    // short with nothing to catch it. The two sides are tied here: the
    // entries `register_iw` writes are, for every marker whose symbolic name
    // carries the `IW_` prefix — the convention the four P4.F1.7 entries
    // follow, and the only field that says an entry belongs on the second
    // namespace — the (lsl, cfn) pair and the pair whose name prefixes the
    // cut name with `iw`, the full name the compiler imports, and the table
    // installs where the pure bindings do. The scene entries come in the
    // two conventions the merge carries: Q432d's two `iwGetLinkInventory*`
    // reads are the IW_ convention's first scene entries — `scene_set`
    // lines beside the pure ones, tied over the same pair — and Q375's four
    // notecard reads name the table outright instead (`tables=iw`, the lsl
    // already carrying the prefix, no `IW_` name), each written as the
    // single `scene_set` line of the stripped name.
    let cpp = executor_cpp();
    let lines: Vec<&str> = cpp.lines().collect();
    let entries = register_iw_entries(&lines);
    assert!(
        !entries.is_empty(),
        "no entry parsed from register_iw; the needle is stale"
    );
    let files = shipped_bindings();
    let mut expected: Vec<(String, String)> = Vec::new();
    let mut iw_names: Vec<&str> = Vec::new();
    for file in &files {
        for marker in &file.markers {
            if marker.name.starts_with("IW_") {
                iw_names.push(marker.name.as_str());
                expected.push((marker.lsl.clone(), marker.cfn.clone()));
                // D167: the compiler strips two characters from an `iw*`
                // name to import it, so the full name the patched compiler
                // imports is the cut name prefixed with `iw`, and
                // register_iw binds the same trampoline under it.
                expected.push((format!("iw{}", marker.lsl), marker.cfn.clone()));
            } else if marker.tables.iter().any(|table| table == "iw") {
                // Q375's convention: the marker names the `iw` table
                // outright and its lsl already carries the prefix, so
                // register_iw writes the single scene_set line of the
                // stripped name — one entry, no compiler-import twin. A
                // marker on that table whose lsl lacks the prefix follows
                // neither convention, and the tie refuses to guess.
                let Some(stripped) = marker.lsl.strip_prefix("iw") else {
                    panic!(
                        "marker {} names the iw table without an iw-prefixed lsl; neither iw convention covers it",
                        marker.name
                    );
                };
                iw_names.push(marker.name.as_str());
                expected.push((stripped.to_string(), marker.cfn.clone()));
            }
        }
    }
    assert!(
        !expected.is_empty(),
        "no marker carries the IW_ prefix, so no entry is expected on the `iw` table; the convention the four P4.F1.7 bindings follow is stale"
    );
    expected.sort();
    let mut written = entries;
    written.sort();
    assert_eq!(
        written,
        expected,
        "the `iw` table does not carry the entries the markers name: register_iw writes {written:?}, the IW_ markers ({}) name {expected:?}",
        iw_names.join(", ")
    );

    // A setup that drops `register_iw` leaves its SLua scripts without the
    // `iw` names the markers carry, in the same three environments the pure
    // bindings install.
    // Each environment installs two tables since Q353 (the four `osAES`
    // entries ride `ossl`), so a function appears once per `register_pure`
    // call; the tie is over environments, not calls. A setup that drops
    // `register_iw` while keeping both `register_pure` calls still diverges,
    // and a dropped call is the per-site tie of
    // `the_markers_tables_are_the_tables_the_call_sites_fill`.
    let iw_sites = call_sites(&lines, "register_iw(L)");
    let mut iw_functions: Vec<&str> = iw_sites.iter().map(|site| site.function.as_str()).collect();
    iw_functions.sort();
    iw_functions.dedup();
    let pure_sites = call_sites(&lines, "register_pure(L, \"");
    let mut pure_functions: Vec<&str> = pure_sites
        .iter()
        .map(|site| site.function.as_str())
        .collect();
    pure_functions.sort();
    pure_functions.dedup();
    assert_eq!(
        iw_functions, pure_functions,
        "the environments installing the pure bindings are {pure_functions:?} and the environments installing the `iw` table are {iw_functions:?}"
    );
}

// A valid lane marker with the fields a test varies (Q370).
fn lane_marker(
    id: i64,
    name: &str,
    lane: LaneMark,
    args: &str,
    result: SceneResult,
    lsl: &str,
) -> Marker {
    Marker {
        line: 1,
        id,
        name: name.to_string(),
        kind: MarkerKind::Lane {
            lane,
            args: args
                .chars()
                .map(|c| match c {
                    's' => SceneArg::Text,
                    'k' => SceneArg::Key,
                    _ => SceneArg::Int,
                })
                .collect(),
            result,
        },
        lsl: lsl.to_string(),
        cfn: String::new(),
        tables: vec!["ll".to_string(), "llcompat".to_string()],
        gate: Gate::Checked,
    }
}

#[test]
fn the_parser_reads_a_shipped_lane_marker() {
    // The three markers the email family ships, as they stand in
    // src/bindings/email.cpp and src/bindings/targeted_email.cpp.
    let email = bindings_gen::parse_marker_line(
        "// ferroan-binding id=37000 name=EMAIL args=sss result=void lsl=Email tables=ll,llcompat lane=async",
        39,
    )
    .expect("the shipped lane form parses");
    assert_eq!(email.line, 39);
    assert_eq!(email.id, 37000);
    assert_eq!(email.name, "EMAIL");
    assert_eq!(
        email.kind,
        MarkerKind::Lane {
            lane: LaneMark::Async,
            args: vec![SceneArg::Text, SceneArg::Text, SceneArg::Text],
            result: SceneResult::Void,
        }
    );
    assert_eq!(email.lsl, "Email");
    // A lane marker carries no trampoline: the one C entry that crosses the
    // boundary serves every deferred call and names the body by its LSL name.
    assert_eq!(email.cfn, "");
    assert_eq!(email.tables, vec!["ll".to_string(), "llcompat".to_string()]);
    // The two overloads of one LSL name, on the service lane.
    let three = bindings_gen::parse_marker_line(
        "// ferroan-binding id=37001 name=TARGETED_EMAIL args=iss result=void lsl=TargetedEmail tables=ll,llcompat lane=service",
        37,
    )
    .expect("the three-argument form parses");
    let four = bindings_gen::parse_marker_line(
        "// ferroan-binding id=37002 name=TARGETED_EMAIL4 args=isss result=void lsl=TargetedEmail tables=ll,llcompat lane=service",
        38,
    )
    .expect("the four-argument form parses");
    assert_eq!(three.id, 37001);
    assert_eq!(four.id, 37002);
    assert_eq!(three.lsl, four.lsl);
    for marker in [&three, &four] {
        assert_eq!(
            marker.kind,
            MarkerKind::Lane {
                lane: LaneMark::Service,
                args: match marker.id {
                    37001 => vec![SceneArg::Int, SceneArg::Text, SceneArg::Text],
                    _ => vec![
                        SceneArg::Int,
                        SceneArg::Text,
                        SceneArg::Text,
                        SceneArg::Text,
                    ],
                },
                result: SceneResult::Void,
            },
            "id {} is not the shape its marker names",
            marker.id
        );
    }
}

#[test]
fn the_parser_refuses_a_malformed_lane_marker() {
    // The lane grammar's own refusals, on top of the malformed-marker refusals
    // `the_parser_refuses_a_malformed_marker` holds: a lane value that is not
    // one of the pin's two shims, and the four keys the other two kinds own.
    let refused = [
        "// ferroan-binding id=37000 name=EMAIL args=sss result=void lsl=Email tables=ll lane=worker",
        "// ferroan-binding id=37000 name=EMAIL args=sss result=void lsl=Email tables=ll lane=async rust=email_body",
        "// ferroan-binding id=37000 name=EMAIL args=sss result=void lsl=Email tables=ll lane=async cfn=ll_email",
        "// ferroan-binding id=37000 name=EMAIL args=sss result=void lsl=Email tables=ll lane=async gate=none",
        "// ferroan-binding id=37000 name=EMAIL args=sss result=void lsl=Email tables=ll lane=async scene=read",
        "// ferroan-binding id=37000 name=EMAIL args=sss result=void lsl=Email tables=ll",
    ];
    for line in refused {
        assert!(
            bindings_gen::parse_marker_line(line, 1).is_err(),
            "the parser accepted a malformed lane marker: {line}"
        );
    }
}

// The argument list a lane marker's `args` spelling names, in the scene
// alphabet's six lane letters. Panicking on any other letter is the point: the
// lane's wire parses text, key, integer, float, vector and rotation and nothing
// else, so a spelling carrying a list is a test-authoring error and not a marker
// to compare.
fn lane_args(spelling: &str) -> Vec<SceneArg> {
    spelling
        .chars()
        .map(|c| match c {
            's' => SceneArg::Text,
            'k' => SceneArg::Key,
            'i' => SceneArg::Int,
            'f' => SceneArg::Float,
            'v' => SceneArg::Vector,
            'r' => SceneArg::Rotation,
            other => panic!("`{other}` is not a lane argument"),
        })
        .collect()
}

#[test]
fn the_shipped_lane_markers_match_the_signatures_they_name() {
    // The five shipped markers read off the disk and held against the
    // signatures the pin declares. Nothing generated reads a lane marker's
    // `args` — a lane call has no dispatch arm to check a count in — so a marker
    // whose `args` did not match the signature it names would ship as a lie and
    // fail nowhere; this is the check that catches one. The signatures are the
    // engine's `builtins.txt` 75 and 502 and the pin's `Defaults.cs`
    // 4617-4622 for the three email markers, and the pin's `LSLSystemAPI.cs`
    // 6403-6407 with the shim order at `SyscallShim.cs` 2198-2204 and 3869-3875
    // for the two rez markers of Q450f, quoted in each binding file's own
    // comment.
    let expected: [(i64, &str, &str, &str, LaneMark, SceneResult); 5] = [
        // `void llEmail( string address, string subject, string msg )`
        (
            37000,
            "EMAIL",
            "Email",
            "sss",
            LaneMark::Async,
            SceneResult::Void,
        ),
        // `void llTargetedEmail( integer target, string subject, string msg )`
        (
            37001,
            "TARGETED_EMAIL",
            "TargetedEmail",
            "iss",
            LaneMark::Service,
            SceneResult::Void,
        ),
        // `void llTargetedEmail( integer target_type, string address, string
        //  subject, string message )`
        (
            37002,
            "TARGETED_EMAIL4",
            "TargetedEmail",
            "isss",
            LaneMark::Service,
            SceneResult::Void,
        ),
        // `public void llRezObject(string inventory, Vector3 pos, Vector3 vel,
        //  Quaternion rot, int param)` (Q450f).
        (
            45000,
            "REZ_OBJECT",
            "RezObject",
            "svvri",
            LaneMark::Async,
            SceneResult::Void,
        ),
        // `public void llRezAtRoot(string inventory, Vector3 pos, Vector3 vel,
        //  Quaternion rot, int param)` — the same five parameters, and the wire
        //  order both shims pop last-argument-first gives (`SyscallShim.cs`
        //  2198-2204, 3869-3875), which is why the two spellings are alike.
        (
            45001,
            "REZ_AT_ROOT",
            "RezAtRoot",
            "svvri",
            LaneMark::Async,
            SceneResult::Void,
        ),
    ];
    let scanned = shipped_bindings();
    let shipped: Vec<(&str, &Marker)> = scanned
        .iter()
        .flat_map(|file| {
            file.markers
                .iter()
                .filter(|marker| matches!(marker.kind, MarkerKind::Lane { .. }))
                .map(move |marker| (file.file.as_str(), marker))
        })
        .collect();
    assert_eq!(
        shipped.len(),
        expected.len(),
        "the bindings directory ships {} lane markers and this test names {}",
        shipped.len(),
        expected.len()
    );
    for (id, name, lsl, args, lane, want_result) in expected {
        let (source, marker) = *shipped
            .iter()
            .find(|(_, marker)| marker.id == id)
            .unwrap_or_else(|| panic!("no shipped lane marker carries id {id}"));
        assert_eq!(marker.name, name, "id {id}");
        assert_eq!(marker.lsl, lsl, "id {id}");
        assert_eq!(
            marker.tables,
            vec!["ll".to_string(), "llcompat".to_string()],
            "id {id} is not on both tables the generated registration derives an LSL name for"
        );
        let MarkerKind::Lane {
            lane: got_lane,
            args: got_args,
            result,
        } = &marker.kind
        else {
            panic!("id {id} is not a lane marker");
        };
        assert_eq!(*got_lane, lane, "id {id} is on the wrong lane");
        assert_eq!(
            got_args,
            &lane_args(args),
            "id {id}'s `args` do not match the signature {source} names"
        );
        assert_eq!(*result, want_result, "id {id}");
    }
}

#[test]
fn the_lane_grammar_refuses_what_the_scene_grammar_admits() {
    // The three bounds a lane marker sits under, each one over its bound: the
    // tables the generated registration derives the LSL name by prefixing `ll`,
    // the argument kinds the lane's wire parses, and the answers the lane can
    // push. The scene grammar admits every one of them, so each refusal below is
    // the lane kind's own and not `parse_scene_args`'s or `parse_scene_result`'s,
    // and each names the lane in its text.
    let base = "// ferroan-binding id=37000 name=EMAIL result=void lsl=Email tables={tables} lane=async args={args}";
    let refused = [
        ("the `iw` table", base.replace("{tables}", "iw").replace("{args}", "s")),
        ("the `bot` table", base.replace("{tables}", "bot").replace("{args}", "s")),
        ("a list argument", base.replace("{tables}", "ll").replace("{args}", "sl")),
        (
            "a float answer",
            "// ferroan-binding id=37000 name=EMAIL args=s result=float lsl=Email tables=ll lane=async"
                .to_string(),
        ),
        (
            "a list answer",
            "// ferroan-binding id=37000 name=EMAIL args=s result=list lsl=Email tables=ll lane=async"
                .to_string(),
        ),
        (
            "a rotation answer",
            "// ferroan-binding id=37000 name=EMAIL args=s result=rotation lsl=Email tables=ll lane=async"
                .to_string(),
        ),
    ];
    for (what, line) in refused {
        let error = bindings_gen::parse_marker_line(&line, 1)
            .expect_err(&format!("a lane marker over its {what} bound was accepted"));
        assert!(
            error.contains("lane"),
            "the refusal for {what} does not name the lane kind: {error}"
        );
    }
    // The bounds each one is over, admitted: both tables, the six kinds the
    // lane's wire carries — text, key, integer, and since Q474 and Q450f float,
    // vector and rotation — and void int text and key. The argument kinds are
    // admitted at both ends of the range and refused past it: `sl` above is the
    // one kind `LaneArg` does not hold.
    //
    // Every admitted kind appears here, including the two Q474 added and the
    // two Q450f adds, because a kind the guard admits and no admitted line
    // carries is a kind the guard could drop and nothing would notice: the float
    // below is the Q474 `llDamage` shape (`key target, float damage`), which is
    // hand-registered and so ships no marker of its own, and the id is the next
    // free one in that family's range rather than a real binding's.
    let admitted = [
        "// ferroan-binding id=37000 name=EMAIL args=s result=void lsl=Email tables=ll lane=async",
        "// ferroan-binding id=37001 name=TARGETED_EMAIL args=kis result=int lsl=TargetedEmail tables=ll,llcompat lane=service",
        "// ferroan-binding id=37002 name=TARGETED_EMAIL4 args=ssss result=text lsl=TargetedEmail tables=ll,llcompat lane=service",
        "// ferroan-binding id=37003 name=KEYED args=k result=key lsl=Keyed tables=llcompat lane=async",
        "// ferroan-binding id=37004 name=DAMAGE args=kf result=void lsl=Damage tables=ll,llcompat lane=async",
        "// ferroan-binding id=45000 name=REZ_OBJECT args=svvri result=void lsl=RezObject tables=ll,llcompat lane=async",
        "// ferroan-binding id=45001 name=REZ_AT_ROOT args=svvri result=void lsl=RezAtRoot tables=ll,llcompat lane=async",
    ];
    for line in admitted {
        bindings_gen::parse_marker_line(line, 1).unwrap_or_else(|error| {
            panic!("the lane marker was refused at its bound: {error}: {line}")
        });
    }
}

#[test]
fn the_lane_generators_emit_the_ids_and_the_registration() {
    // The three shipped ids on synthetic files: the lane enum, and one
    // `register_lane` entry per (table, LSL name) pair. The two
    // `llTargetedEmail` overloads are one entry per table, because the pin has
    // one LSL name and the compiler picks the form by the call's argument
    // count; a lane marker never appears in the pure or the scene artifacts.
    let files = vec![file(
        "email.cpp",
        vec![lane_marker(
            37000,
            "EMAIL",
            LaneMark::Async,
            "sss",
            SceneResult::Void,
            "Email",
        )],
    )];
    let two = vec![file(
        "targeted_email.cpp",
        vec![
            lane_marker(
                37001,
                "TARGETED_EMAIL",
                LaneMark::Service,
                "isi",
                SceneResult::Void,
                "TargetedEmail",
            ),
            lane_marker(
                37002,
                "TARGETED_EMAIL4",
                LaneMark::Service,
                "isis",
                SceneResult::Void,
                "TargetedEmail",
            ),
        ],
    )];
    let inc = bindings_gen::generate_inc(&two);
    assert!(
        inc.contains("FERROAN_LANE_TARGETED_EMAIL = 37001,")
            && inc.contains("FERROAN_LANE_TARGETED_EMAIL4 = 37002,"),
        "the lane enum is missing:\n{inc}"
    );
    assert!(
        !inc.contains("FERROAN_PURE_TARGETED_EMAIL")
            && !inc.contains("FERROAN_SCENE_TARGETED_EMAIL"),
        "a lane marker leaked into the pure or scene enum:\n{inc}"
    );
    let entries = inc
        .lines()
        .filter(|line| line.contains("register_lane((L)"))
        .count();
    assert_eq!(
        entries, 2,
        "the two overloads of one LSL name register twice per table:\n{inc}"
    );
    for table in ["ll", "llcompat"] {
        assert!(
            inc.contains(&format!(
                "register_lane((L), \"{table}\", \"llTargetedEmail\", \"TargetedEmail\");"
            )),
            "the {table} table is missing its one entry:\n{inc}"
        );
    }
    // One marker on one table is one entry, and the full name is the `ll`
    // prefix the registration derives.
    let alone = bindings_gen::generate_inc(&files);
    assert!(
        alone.contains("register_lane((L), \"ll\", \"llEmail\", \"Email\");"),
        "{alone}"
    );
    assert!(
        !alone.contains("FERROAN_LANE_TARGETED_EMAIL"),
        "a lane marker from another file leaked into this scan:\n{alone}"
    );
    // The pure and scene ids and dispatches stay empty for a scan of lane
    // markers only, and the empty lane list is the no-op macro.
    for pure in [
        bindings_gen::generate_ids(&two),
        bindings_gen::generate_dispatch(&two),
        bindings_gen::generate_scene_ids(&two),
        bindings_gen::generate_scene_dispatch(&two),
    ] {
        assert!(
            !pure.contains("TARGETED_EMAIL"),
            "a lane marker leaked into another artifact:\n{pure}"
        );
    }
    let empty = bindings_gen::generate_inc(&[file("nothing.cpp", Vec::new())]);
    // The no-op macro's semicolon is held here and not only in the generator:
    // `register_lane_bindings` expands the macro as a bare statement with no
    // semicolon after it (`executor.cpp`, the include's one expansion), so a
    // form that does not terminate its own replacement leaves a tree with no
    // lane marker unable to compile — which is the state this branch exists for,
    // since the three shipped markers are what keeps the other form alive. The
    // assertion is the whole line and not a substring, so a form that lost the
    // semicolon to a later edit fails here.
    assert!(
        empty
            .lines()
            .any(|line| line == "#define FERROAN_LANE_ENTRIES(L) ((void)(L));"),
        "a scan with no lane marker is not a terminated no-op macro:\n{empty}"
    );
}

#[test]
fn the_lane_registration_sits_at_register_lanes_own_scope() {
    // The tie the first shape of the generated lane list broke: `register_lane`
    // is defined at column 0 far below the include that carries the list, so a
    // function the include generated named it in the anonymous namespace above
    // and the link failed with an undefined symbol. The list is therefore a
    // macro, expanded once at `register_lane`'s own scope, and the expansion is
    // called from the one populate site the hand-written lane lines sit in.
    let shim = executor_cpp();
    let lines: Vec<&str> = shim.lines().collect();
    let definition = lines
        .iter()
        .position(|line| line.starts_with("void register_lane_bindings(lua_State *L) {"))
        .unwrap_or_else(|| panic!("executor.cpp defines no register_lane_bindings"));
    let register_lane = lines
        .iter()
        .position(|line| line.starts_with("void register_lane(lua_State *L"))
        .unwrap_or_else(|| panic!("executor.cpp defines no register_lane"));
    assert!(
        definition > register_lane,
        "register_lane_bindings is defined at line {} and register_lane at line {}, so the \
         macro it expands cannot see the function",
        definition + 1,
        register_lane + 1
    );
    let sites = call_sites(&lines, "register_lane_bindings(L)");
    assert_eq!(
        sites.len(),
        1,
        "register_lane_bindings is called from {} sites, and the lane entries must be \
         installed once per environment",
        sites.len()
    );
    let hand_written = call_sites(&lines, "register_lane(L, \"");
    assert!(
        !hand_written.is_empty(),
        "the hand-written lane lines moved, and this tie needs one to compare against"
    );
    for site in &hand_written {
        assert_eq!(
            site.function, sites[0].function,
            "a hand-written lane registration sits in {} and the generated one in {}, so a \
             table that fills one does not fill the other",
            site.function, sites[0].function
        );
    }
    // The macro the include carries, and the one the definition expands.
    assert!(
        shim.contains("FERROAN_LANE_ENTRIES(L)"),
        "executor.cpp does not expand the generated lane list"
    );
}
