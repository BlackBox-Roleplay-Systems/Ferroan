// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The host-binding scan and the generators of Q432b and Q432c, shared by
// `build.rs` and `tests/bindings_generated.rs`.
//
// Every host binding of a script function is one file under `src/bindings/`:
// the C++ trampoline plus one machine-readable marker line per function id it
// serves. A pure binding (Q432b) names its safe Rust body,
//
//     // ferroan-binding id=0 name=STRING_LENGTH rust=string_length args=s result=int lsl=StringLength cfn=ll_string_length tables=ll
//
// and a scene binding (Q432c) carries the `scene` key instead of `rust`: the
// frame thread answers the call over the request channel, so there is no Rust
// body on this side,
//
//     // ferroan-binding id=43200 name=GET_SCALE args= result=vector lsl=GetScale cfn=ll_get_scale tables=ll scene=read
//
// The fields:
//
// - `id` — the explicit stable function id. A row never changes an id once
//   it has shipped, and two ids are never equal: the scan fails the build
//   when two are. A pure binding takes its ids from the low range, a scene
//   binding from its own row's block (the item number times 100 up to +99:
//   Q432c is 43200-43299).
// - `name` — the symbolic name in capitals. It becomes `FERROAN_PURE_<name>`
//   or `FERROAN_SCENE_<name>` in the generated C++ enum and `PURE_<name>` or
//   `SCENE_<name>` in the generated Rust constants from the one scan, so the
//   two mirrors cannot drift.
// - `rust` — the safe Rust body the pure dispatch calls, a name re-exported
//   from `crate::functions`. A scene marker carrying it is refused: a scene
//   call has no Rust body here.
// - `args` — the LSL argument order, in the order the LSL signature takes
//   them. A pure marker takes one `s` per string argument, one `i` per
//   integer argument, one `f` per float, one `v` per vector and one `l` per
//   list argument (at most four `s`, four `i`, two `f`, one `v` and two
//   `l`: `FerroanPureArgs` holds that many), and the counts are the
//   `checked(strs, ints, floats, vectors, lists)` the generated arm runs.
//   The fourth string slot is Q344's — `llVerifyRSA` takes four strings and
//   no binding before it did — and the float, vector and list slots are
//   Q432d's (Q522's draw calls, Q523's pen, font and transform calls), the
//   bound and the struct mirrors having moved together. A scene marker
//   takes `s` text, `i` integer, `k` key, `f` float, `v` vector, `r`
//   rotation and `l` list arguments (at most four `s` and `k` between them,
//   five `i`, four `f`, three `v`, two `r` and two `l`: `FerroanSceneArgs`
//   holds that many), and the counts are the tuple the generated arm
//   checks. The third vector slot is Q511a's — `osLocalTeleportAgent`
//   declares three vectors and no marker before it took more than two —
//   the bound, the two struct mirrors and the shim's slot guard having
//   moved together.
// - `result` — what the binding answers. A pure body answers `int` or `str`,
//   which the generated arm wraps in `Outcome::Int`/`Outcome::Str`, or
//   `outcome`, for a body that answers an `Outcome` itself, a binding whose
//   pin throws carrying its own throw text. A scene call answers `void`,
//   `int`, `float`, `vector`, `rotation`, `text`, `key` or `list`, and the
//   generated arm refuses a frame answer of any other kind.
// - `scene` — the scene marker's kind: `read` for a call that reads scene
//   state, `write` for one whose state change the frame thread applies in
//   frame order (D39). Its presence is what makes a marker a scene marker.
// - `gate` — the one optional key a scene marker may also carry, with
//   its two values: `none` for a pin body that reaches neither the gate
//   nor a helper that does (`osGetPSTWallclock`, `LSLSystemAPI.cs
//   14144-14148 at Pin10), so the generated arm runs no master-switch
//   test in front of the count check; and `handler` for a pin body that
//   runs the gate test itself and answers a denial instead of throwing
//   (Q531's `osGetPhysicsEngineType`, the pin's "High, but
//   NON-throwing" one), so the frame handler carries the test and the
//   generated arm omits the master-switch denial the other `ossl` scene
//   arms run in front. Both are refused on a pure marker (its body runs
//   the pin's own test) and off the `ossl` table (those arms carry no
//   generated test). A scene marker without the key on an `ossl` table
//   takes the master-switch test the generator puts in front of it, as
//   Q530's six and the three stamps' do.
// - `lsl` — the name the entry is registered under on the Lua table, the
//   stripped builtin name the LSL compiler imports.
// - `cfn` — the trampoline's C function name. One file defines one.
// - `tables` — the comma-separated Lua tables the generated `register_pure`
//   (pure markers) or `register_scene` (scene markers) fills with this entry.
//
// This file is included, never compiled as a module of its own: `build.rs`
// writes `mod bindings_gen { include!("bindings_gen.rs"); }` and the test
// writes the same with `"../bindings_gen.rs"`, so the build and the test run
// one parser and one generator, and the artifacts under `OUT_DIR` cannot
// drift from the sources. It must therefore compile in both contexts: only
// `std`, and nothing from either including crate.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;

// The prefix of a marker line, after leading whitespace.
const MARKER_PREFIX: &str = "// ferroan-binding ";

// The most string slots `FerroanPureArgs` holds. Q344 raised it from three to
// four for `llVerifyRSA`, the only entry in the engine that takes four, and
// `FerroanPureArgs` in executor.cpp and executor.rs moved with it.
const MAX_STR_ARGS: usize = 4;

// The most integer slots `FerroanPureArgs` holds. Q522's five-argument
// `osDrawLine` takes four integers (startX, startY, endX, endY), so the
// block holds four; the cap stayed at two until that row named the first
// consumer, as the scene block's float and integer caps did.
const MAX_INT_ARGS: usize = 4;

// The most float slots `FerroanPureArgs` holds. Q523's transform calls take
// two (`osDrawScaleTransform`, `osDrawTranslationTransform`), so the block
// holds two; Q523's pen-colour alpha is the one-float case inside it.
const MAX_PURE_FLOAT_ARGS: usize = 2;

// The most vector slots `FerroanPureArgs` holds. Q523's `osSetPenColor`
// vector form takes one, so the block holds one.
const MAX_PURE_VECTOR_ARGS: usize = 1;

// The most list slots `FerroanPureArgs` holds. Q522's polygon calls take
// two (the x and y lists), so the block holds two.
const MAX_PURE_LIST_ARGS: usize = 2;

// The most text slots `FerroanSceneArgs` holds, `s` and `k` between them:
// a key crosses as its text.
const MAX_SCENE_TEXT_ARGS: usize = 4;

// The most integer slots `FerroanSceneArgs` holds. Q500's
// `llSetLinkTextureAnim` takes five (link, mode, face, sizex, sizey), so the
// block holds five; the cap stayed at four until that row named the first
// consumer, as Q530's three floats did.
const MAX_SCENE_INT_ARGS: usize = 5;

// The most float slots `FerroanSceneArgs` holds. Q530's
// `osSetInertiaAsCylinder` takes three (mass, radius, length) and Q469's
// `llSetPhysicsMaterial` takes four (mask, gravity multiplier, restitution,
// friction, density of which the four floats are the last), so the block
// holds four; the cap stayed at two until the first row named a consumer, and
// at three until Q469 named the next.
const MAX_SCENE_FLOAT_ARGS: usize = 4;

// The most vector slots `FerroanSceneArgs` holds. Q432c set it at two and no
// marker needed a third until Q511a's `osLocalTeleportAgent`, whose pin
// declaration takes three vectors (`position`, `velocity` and `lookat`,
// `ISystemAPI.cs` 614). The bound, the two struct mirrors and the shim's slot
// guard moved together here; each mirror carries a size and an offset assert
// per field, so a later widening that leaves one behind fails the build.
const MAX_SCENE_VECTOR_ARGS: usize = 3;

// The most rotation slots `FerroanSceneArgs` holds.
const MAX_SCENE_ROTATION_ARGS: usize = 2;

// The most list slots `FerroanSceneArgs` holds.
const MAX_SCENE_LIST_ARGS: usize = 2;

// The largest function id. The C++ enum is `int32_t`, and the generated
// enumerators stay positive.
const MAX_ID: i64 = i32::MAX as i64 - 1;

// One LSL argument slot of a pure binding, in the order the LSL signature
// takes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    Str,
    Int,
    // `f`: a float argument (Q432d).
    Float,
    // `v`: a vector argument, three components (Q432d).
    Vector,
    // `l`: a list argument, nested lists included (Q432d). It crosses as
    // the scene walk's own flat preorder, charged against the same budgets
    // (`script.scene-list-bytes`, `script.scene-list-depth`) and decoded
    // into the same `crate::scene::ListValue`.
    List,
}

// One LSL argument slot of a scene binding, in the order the LSL signature
// takes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneArg {
    // `s`: a text argument.
    Text,
    // `i`: an integer argument.
    Int,
    // `k`: a key argument. It crosses as its text, bounded by
    // `script.scene-key-bytes`.
    Key,
    // `f`: a float argument.
    Float,
    // `v`: a vector argument, three components.
    Vector,
    // `r`: a rotation argument, four components.
    Rotation,
    // `l`: a list argument, nested lists included.
    List,
}

// What a scene call answers, and the kind the generated arm admits from the
// frame's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneResult {
    Void,
    Int,
    Float,
    Vector,
    Rotation,
    Text,
    Key,
    List,
}

// What the Rust body answers, and how the generated dispatch arm wraps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultKind {
    // The body answers an integer; the arm wraps it in `Outcome::Int`.
    Int,
    // The body answers a string; the arm wraps it in `Outcome::Str`.
    Str,
    // The body answers an `Outcome` itself, throw texts included.
    Outcome,
}

// What a scene call is: the frame thread answers it over the request
// channel, and the marker says which way round it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneMark {
    // The call reads scene state (Q432c's `llGetScale`).
    Read,
    // The call writes scene state (Q432c's `llSetScale`): the frame thread
    // applies the change in frame order, as D39 gives it scene state.
    Write,
}

// Which lane the pin's shim routes a lane call to (Q370), the marker's `lane`
// key: `service` for the `Defer` shims that may reach a service, `async` for
// the `RunAsync` ones. `ferroan_scripting::LaneKind` is the runtime's own
// pair; this is the declaration's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneMark {
    // `Defer` with the needs-service argument true (`SyscallShim.cs`
    // 6350-6356 and 7148-7155 at Pin10): the deadline, the failure value and
    // the sweep.
    Service,
    // `RunAsync` (`SyscallShim.cs` 2331-2343 and 2345-2357): no deadline, and
    // the failure value is never used.
    Async,
}

// What one marker is. The three kinds never mix: a pure marker names the Rust
// body the dispatch calls, a scene marker names the frame's handler the
// request path calls, and a lane marker names the one C entry every deferred
// call shares and the lane the pin's shim routes it to, so the generated
// registration is a `register_lane` and the file carries no trampoline. The
// generators, the enums and the dispatches are per kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    Pure {
        rust: String,
        args: Vec<Arg>,
        result: ResultKind,
    },
    Scene {
        mark: SceneMark,
        args: Vec<SceneArg>,
        result: SceneResult,
    },
    Lane {
        lane: LaneMark,
        args: Vec<SceneArg>,
        result: SceneResult,
    },
}

// Whether the generated scene arm runs the pin's bare master-switch test in
// front of the count check. The pin's `os*` bodies mostly open with
// `OsslCheck()` — the master switch alone (Q530's six) or `OsslCheck(level,
// …)` (the three stamps' `TlLow`) — and a scene call has no Rust body to run
// it in, so the generator puts the test here. The exception is a body that
// reaches neither the gate nor a helper that does (`osGetPSTWallclock`,
// `LSLSystemAPI.cs` 14144-14148 at Pin10): its marker carries `gate=none`
// and the arm stays plain, because a test the pin's body never runs would
// kill the script under `AllowOSFunctions = false` where the pin answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    // The pin's body opens with the gate: the arm runs the master-switch
    // test first (Q530's shape).
    Checked,
    // The marker carries `gate=none`: the pin's body is ungated and the arm
    // runs no test (Q546's `osGetPSTWallclock`).
    None,
    // The marker carries `gate=handler`: the pin's body runs the gate test
    // itself and answers a denial instead of throwing (Q531's
    // `osGetPhysicsEngineType`), so its frame handler carries the test and
    // the arm runs no generated one.
    Handler,
}

// One marker line: one function id of one binding file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    // The line the marker came from, for an error message.
    pub line: usize,
    pub id: i64,
    pub name: String,
    pub kind: MarkerKind,
    pub lsl: String,
    pub cfn: String,
    pub tables: Vec<String>,
    // The master-switch test the generated arm runs: `Gate::None` on an
    // `ossl`-table scene marker whose pin body is ungated (`gate=none`),
    // `Gate::Handler` on one whose pin body runs the gate itself and
    // answers a denial instead of throwing (`gate=handler`),
    // `Gate::Checked` otherwise.
    pub gate: Gate,
}

// One binding file: its markers, in the order they appear in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingFile {
    // The file name, for the generated `#include` and an error message.
    pub file: String,
    pub markers: Vec<Marker>,
}

// The marker keys. `scene` and `gate` are the optional keys: a marker
// carrying `scene` is a scene marker, and every other key except `gate` is
// required. `rust` is required of a pure marker and refused on a scene one;
// `gate` — whose two values are `none` and `handler` — is refused on a pure
// marker and off the `ossl` table, the only kind whose generated arm would
// otherwise carry a test to suppress.
const KEYS: [&str; 11] = [
    "id",
    "name",
    "rust",
    "args",
    "result",
    "lsl",
    "cfn",
    "tables",
    "scene",
    "lane",
    "gate",
];

// The two tables a lane marker may name (Q370). The generated registration
// derives the LSL name the lane looks its body up by — the name the engine's
// `builtins.txt` declares and the compiler imports — by prefixing the marker's
// stripped `lsl` with `ll`, which is right on both of these and wrong on an
// `iw` or `ossl` table, where the prefix is the table's own. A row that needs
// one extends this list and the derivation with it.
const LANE_TABLES: [&str; 2] = ["ll", "llcompat"];

// Parses one marker line and validates its fields. `text` is the whole line
// as it stands in the file and `line` its one-based number, both for the
// error message.
pub fn parse_marker_line(text: &str, line: usize) -> Result<Marker, String> {
    let trimmed = text.trim();
    let Some(rest) = trimmed.strip_prefix(MARKER_PREFIX) else {
        return Err(format!("line {line}: not a `{MARKER_PREFIX}`marker"));
    };
    let mut fields: BTreeMap<&str, &str> = BTreeMap::new();
    for token in rest.split_whitespace() {
        let Some((key, value)) = token.split_once('=') else {
            return Err(format!("line {line}: marker token `{token}` is not `key=value`"));
        };
        if !KEYS.contains(&key) {
            return Err(format!("line {line}: unknown marker key `{key}`"));
        }
        if fields.insert(key, value).is_some() {
            return Err(format!("line {line}: marker key `{key}` appears twice"));
        }
    }
    let need = |key: &str| -> Result<&str, String> {
        fields
            .get(key)
            .copied()
            .ok_or_else(|| format!("line {line}: marker lacks `{key}`"))
    };
    let is_scene = fields.contains_key("scene");
    // A lane marker is its own kind and carries none of the others' keys
    // (Q370): the lane's one C entry serves every deferred call, so there is
    // no per-function trampoline to name, no Rust body to dispatch and no
    // generated master-switch test to suppress.
    if fields.contains_key("lane") {
        if is_scene {
            return Err(format!(
                "line {line}: a lane marker carries `scene`; a lane call runs on the lane's worker and the frame does not answer it"
            ));
        }
        if fields.contains_key("rust") {
            return Err(format!(
                "line {line}: a lane marker carries `rust`; a lane call's body is registered per session and the dispatch does not name it"
            ));
        }
        if fields.contains_key("cfn") {
            return Err(format!(
                "line {line}: a lane marker carries `cfn`; the lane's one C entry `ferroan_lane_call` serves every deferred call and the generated registration names it by the LSL name, so there is no per-function trampoline"
            ));
        }
        if fields.contains_key("gate") {
            return Err(format!(
                "line {line}: a lane marker carries `gate`; the generated arm runs no master-switch test for a lane call"
            ));
        }
    }
    let kind = match fields.get("scene").copied() {
        Some(scene) => {
            if fields.contains_key("rust") {
                return Err(format!(
                    "line {line}: a scene marker carries `rust`; a scene call has no Rust body, the frame thread answers it"
                ));
            }
            MarkerKind::Scene {
                mark: parse_scene_mark(scene, line)?,
                args: parse_scene_args(need("args")?, line)?,
                result: parse_scene_result(need("result")?, line)?,
            }
        }
        None if fields.contains_key("lane") => MarkerKind::Lane {
            lane: parse_lane_mark(need("lane")?, line)?,
            args: parse_scene_args(need("args")?, line)?,
            result: parse_scene_result(need("result")?, line)?,
        },
        None => {
            if fields.contains_key("gate") {
                return Err(format!(
                    "line {line}: a pure marker carries `gate`; a pure body runs the gate in its own Rust code"
                ));
            }
            MarkerKind::Pure {
                rust: parse_word(need("rust")?, line, "rust", Word::Lower)?,
                args: parse_args(need("args")?, line)?,
                result: parse_result(need("result")?, line)?,
            }
        }
    };
    let tables = parse_tables(need("tables")?, line)?;
    // `gate` suppresses the master-switch test the generator would put in
    // front of an `ossl`-table scene arm, for a pin body whose own shape the
    // generated test would break: `none` for a body that reaches neither the
    // gate nor a helper that does, and `handler` for one that runs the gate
    // test itself and answers a denial instead of throwing. The key exists
    // for those suppressions, so it is refused everywhere else: a pure
    // marker's body runs the pin's test itself, and a scene marker off the
    // `ossl` table gets no generated test to suppress — on either, the key
    // would claim a shape nothing reads.
    let gate = match fields.get("gate").copied() {
        Some(gate) if gate == "none" || gate == "handler" => {
            if !is_scene {
                return Err(format!(
                    "line {line}: `gate` is a scene marker's key; a pure marker's body runs the pin's gate test itself"
                ));
            }
            if !tables.iter().any(|table| table == "ossl") {
                return Err(format!(
                    "line {line}: `gate` is refused off the `ossl` table; the generator gives those arms no master-switch test to suppress"
                ));
            }
            if gate == "none" {
                Gate::None
            } else {
                Gate::Handler
            }
        }
        Some(other) => {
            return Err(format!(
                "line {line}: marker gate value `{other}` is not `none` or `handler`, the gate's two values"
            ));
        }
        None => Gate::Checked,
    };
    // A lane marker carries no trampoline, so it carries no `cfn` either: the
    // scan refuses the key above and the generated registration names the
    // lane's one C entry itself (Q370).
    let cfn = match &kind {
        MarkerKind::Lane { .. } => String::new(),
        _ => parse_word(need("cfn")?, line, "cfn", Word::Any)?,
    };
    let marker = Marker {
        line,
        id: parse_id(need("id")?, line)?,
        name: parse_word(need("name")?, line, "name", Word::Caps)?,
        kind,
        lsl: parse_word(need("lsl")?, line, "lsl", Word::Any)?,
        cfn,
        tables,
        gate,
    };
    validate_lane(&marker, line)?;
    Ok(marker)
}

// The shape a lane marker's own keys admit (Q370): the tables the generated
// registration can derive an LSL name for, the argument kinds the lane's wire
// carries — which is every kind `LaneArg` holds, widened twice since Q370
// wrote this guard (Q474 added the float for the hand-registered `llDamage`,
// Q450f the vector and the rotation the two rez calls carry) and still short
// of a list — and the answer kinds the lane can push back (`LaneAnswer` is
// void, string, key and integer).
fn validate_lane(marker: &Marker, line: usize) -> Result<(), String> {
    let MarkerKind::Lane { args, result, .. } = &marker.kind else {
        return Ok(());
    };
    for table in &marker.tables {
        if !LANE_TABLES.contains(&table.as_str()) {
            return Err(format!(
                "line {line}: a lane marker names the table `{table}`; the generated registration derives the LSL name by prefixing `ll`, which is right on {} and wrong elsewhere",
                LANE_TABLES.join("` and `")
            ));
        }
    }
    for arg in args {
        if !matches!(
            arg,
            SceneArg::Text | SceneArg::Int | SceneArg::Key | SceneArg::Float | SceneArg::Vector | SceneArg::Rotation
        ) {
            return Err(format!(
                "line {line}: a lane marker's `args` carries an argument the lane's wire does not; the lane parses text, key, integer, float, vector and rotation and nothing else, and a list is not among them"
            ));
        }
    }
    if !matches!(
        result,
        SceneResult::Void | SceneResult::Int | SceneResult::Text | SceneResult::Key
    ) {
        return Err(format!(
            "line {line}: a lane marker's `result` is not one the lane can answer; the lane pushes void, text, key and integer and nothing else"
        ));
    }
    Ok(())
}

fn parse_id(value: &str, line: usize) -> Result<i64, String> {
    let id: i64 = value
        .parse()
        .map_err(|_| format!("line {line}: id `{value}` is not an integer"))?;
    if !(0..=MAX_ID).contains(&id) {
        return Err(format!("line {line}: id {id} is outside 0..={MAX_ID}"));
    }
    Ok(id)
}

// A bare word with no separator: `upper` asks for the capitals of a symbolic
// name, and the rest take the identifiers of a C or Rust name.
// The shape a word field takes: the capitals of a symbolic name, the lower
// snake of a Rust function name, or the identifiers of a C or Lua name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Word {
    Caps,
    Lower,
    Any,
}

fn parse_word(value: &str, line: usize, field: &str, word: Word) -> Result<String, String> {
    let bad = || {
        format!(
            "line {line}: {field} `{value}` is not a {}word",
            match word {
                Word::Caps => "capitalised ",
                Word::Lower => "lower snake case ",
                Word::Any => "",
            }
        )
    };
    let mut chars = value.chars();
    let first_ok = match (chars.next(), word) {
        (Some(first), Word::Caps) => first.is_ascii_uppercase(),
        (Some(first), Word::Lower) => first.is_ascii_lowercase(),
        (Some(first), Word::Any) => first.is_ascii_alphabetic() || first == '_',
        (None, _) => return Err(bad()),
    };
    let rest_ok = value.chars().all(|c| match word {
        Word::Caps => c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_',
        Word::Lower => c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_',
        Word::Any => c.is_ascii_alphanumeric() || c == '_',
    });
    if !first_ok || !rest_ok {
        return Err(bad());
    }
    Ok(value.to_string())
}

fn parse_args(value: &str, line: usize) -> Result<Vec<Arg>, String> {
    let mut args = Vec::new();
    let mut strs = 0;
    let mut ints = 0;
    let mut floats = 0;
    let mut vectors = 0;
    let mut lists = 0;
    for c in value.chars() {
        match c {
            's' => {
                strs += 1;
                args.push(Arg::Str);
            }
            'i' => {
                ints += 1;
                args.push(Arg::Int);
            }
            'f' => {
                floats += 1;
                args.push(Arg::Float);
            }
            'v' => {
                vectors += 1;
                args.push(Arg::Vector);
            }
            'l' => {
                lists += 1;
                args.push(Arg::List);
            }
            other => {
                return Err(format!(
                    "line {line}: args `{value}` carries `{other}`, which is not `s`, `i`, `f`, `v` or `l`"
                ));
            }
        }
    }
    if strs > MAX_STR_ARGS
        || ints > MAX_INT_ARGS
        || floats > MAX_PURE_FLOAT_ARGS
        || vectors > MAX_PURE_VECTOR_ARGS
        || lists > MAX_PURE_LIST_ARGS
    {
        return Err(format!(
            "line {line}: args `{value}` overflows FerroanPureArgs (at most {MAX_STR_ARGS} string, {MAX_INT_ARGS} integer, {MAX_PURE_FLOAT_ARGS} float, {MAX_PURE_VECTOR_ARGS} vector and {MAX_PURE_LIST_ARGS} list slots)"
        ));
    }
    Ok(args)
}

fn parse_result(value: &str, line: usize) -> Result<ResultKind, String> {
    match value {
        "int" => Ok(ResultKind::Int),
        "str" => Ok(ResultKind::Str),
        "outcome" => Ok(ResultKind::Outcome),
        other => Err(format!(
            "line {line}: result `{other}` is not `int`, `str` or `outcome`"
        )),
    }
}

fn parse_scene_mark(value: &str, line: usize) -> Result<SceneMark, String> {
    match value {
        "read" => Ok(SceneMark::Read),
        "write" => Ok(SceneMark::Write),
        other => Err(format!(
            "line {line}: scene `{other}` is not `read` or `write`"
        )),
    }
}

fn parse_scene_args(value: &str, line: usize) -> Result<Vec<SceneArg>, String> {
    let mut args = Vec::new();
    let mut texts = 0;
    let mut ints = 0;
    let mut floats = 0;
    let mut vectors = 0;
    let mut rotations = 0;
    let mut lists = 0;
    for c in value.chars() {
        match c {
            's' => {
                texts += 1;
                args.push(SceneArg::Text);
            }
            'k' => {
                texts += 1;
                args.push(SceneArg::Key);
            }
            'i' => {
                ints += 1;
                args.push(SceneArg::Int);
            }
            'f' => {
                floats += 1;
                args.push(SceneArg::Float);
            }
            'v' => {
                vectors += 1;
                args.push(SceneArg::Vector);
            }
            'r' => {
                rotations += 1;
                args.push(SceneArg::Rotation);
            }
            'l' => {
                lists += 1;
                args.push(SceneArg::List);
            }
            other => {
                return Err(format!(
                    "line {line}: args `{value}` carries `{other}`, which is not `s`, `i`, `k`, `f`, `v`, `r` or `l`"
                ));
            }
        }
    }
    if texts > MAX_SCENE_TEXT_ARGS
        || ints > MAX_SCENE_INT_ARGS
        || floats > MAX_SCENE_FLOAT_ARGS
        || vectors > MAX_SCENE_VECTOR_ARGS
        || rotations > MAX_SCENE_ROTATION_ARGS
        || lists > MAX_SCENE_LIST_ARGS
    {
        return Err(format!(
            "line {line}: args `{value}` overflows FerroanSceneArgs (at most {MAX_SCENE_TEXT_ARGS} text and key, {MAX_SCENE_INT_ARGS} integer, {MAX_SCENE_FLOAT_ARGS} float, {MAX_SCENE_VECTOR_ARGS} vector, {MAX_SCENE_ROTATION_ARGS} rotation and {MAX_SCENE_LIST_ARGS} list slots)"
        ));
    }
    Ok(args)
}

// The marker's `lane` value: which of the pin's two lanes runs the call.
fn parse_lane_mark(value: &str, line: usize) -> Result<LaneMark, String> {
    match value {
        "service" => Ok(LaneMark::Service),
        "async" => Ok(LaneMark::Async),
        other => Err(format!(
            "line {line}: lane `{other}` is not `service` or `async`, the pin's two lanes"
        )),
    }
}

fn parse_scene_result(value: &str, line: usize) -> Result<SceneResult, String> {
    match value {
        "void" => Ok(SceneResult::Void),
        "int" => Ok(SceneResult::Int),
        "float" => Ok(SceneResult::Float),
        "vector" => Ok(SceneResult::Vector),
        "rotation" => Ok(SceneResult::Rotation),
        "text" => Ok(SceneResult::Text),
        "key" => Ok(SceneResult::Key),
        "list" => Ok(SceneResult::List),
        other => Err(format!(
            "line {line}: result `{other}` is not a scene result (`void`, `int`, `float`, `vector`, `rotation`, `text`, `key` or `list`)"
        )),
    }
}

fn parse_tables(value: &str, line: usize) -> Result<Vec<String>, String> {
    let mut tables = Vec::new();
    for table in value.split(',') {
        if table.is_empty() {
            return Err(format!("line {line}: tables `{value}` carries an empty name"));
        }
        parse_word(table, line, "tables", Word::Any)?;
        if tables.contains(&table.to_string()) {
            return Err(format!("line {line}: tables `{value}` names `{table}` twice"));
        }
        tables.push(table.to_string());
    }
    Ok(tables)
}

// Parses one binding file's text into its markers.
fn parse_file(name: &str, text: &str) -> Result<BindingFile, String> {
    let mut markers = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().starts_with(MARKER_PREFIX) {
            markers.push(parse_marker_line(line, index + 1)?);
        }
    }
    if markers.is_empty() {
        return Err(format!("{name}: no `{MARKER_PREFIX}marker line"));
    }
    Ok(BindingFile {
        file: name.to_string(),
        markers,
    })
}

// Reads every `*.cpp` under `dir` in file-name order, parses each one's
// markers and runs the cross-file checks. The error names the file and the
// line, so a bad marker fails the build where it can still be read.
pub fn scan_dir(dir: &Path) -> Result<Vec<BindingFile>, String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|error| format!("could not read {}: {error}", dir.display()))?;
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("could not read a binding file: {error}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) == Some("cpp") {
            let name = path
                .file_name()
                .and_then(|file| file.to_str())
                .ok_or_else(|| format!("{}: the file name is not UTF-8", path.display()))?;
            names.push(name.to_string());
        }
    }
    if names.is_empty() {
        return Err(format!(
            "no binding files under {}; the crate ships none",
            dir.display()
        ));
    }
    names.sort();
    let mut files = Vec::new();
    for name in &names {
        let path = dir.join(name);
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        files.push(parse_file(name, &text)?);
    }
    validate(&files)?;
    Ok(files)
}

// The cross-file checks: every id unique, every symbolic name unique, one
// definition per trampoline, and no name registered twice on one table.
pub fn validate(files: &[BindingFile]) -> Result<(), String> {
    let mut ids: BTreeSet<i64> = BTreeSet::new();
    let mut names: BTreeSet<&str> = BTreeSet::new();
    // Each (table, name) pair, mapped to the trampoline that registers it:
    // two trampolines on one name would silently replace each other, while
    // two markers of one trampoline are the shared-entry case and agree.
    let mut registrations: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    // The trampoline of every marker, mapped to the file that defines it: a
    // second definition would define the same C function twice in the one
    // translation unit the generated include produces.
    let mut trampolines: BTreeMap<&str, &str> = BTreeMap::new();
    for file in files {
        let mut file_cfn: Option<&str> = None;
        for marker in &file.markers {
            if !ids.insert(marker.id) {
                return Err(format!(
                    "{}:{}: id {} is already taken",
                    file.file, marker.line, marker.id
                ));
            }
            if !names.insert(marker.name.as_str()) {
                return Err(format!(
                    "{}:{}: the name {} is already taken",
                    file.file, marker.line, marker.name
                ));
            }
            // A lane marker has no trampoline of its own: the lane's one C
            // entry serves every deferred call and the generated registration
            // names it, so there is nothing here to collide (Q370). The id and
            // the name above are still checked, which is what reserves the
            // band.
            if is_lane(marker) {
                continue;
            }
            // One file holds one trampoline; its markers may serve several
            // ids of it (the `iw` arity dispatch does).
            match file_cfn {
                None => file_cfn = Some(marker.cfn.as_str()),
                Some(cfn) if cfn == marker.cfn.as_str() => {}
                Some(cfn) => {
                    return Err(format!(
                        "{}: the markers name two trampolines, {cfn} and {}",
                        file.file, marker.cfn
                    ));
                }
            }
            if let Some(other) = trampolines.insert(marker.cfn.as_str(), file.file.as_str())
                && other != file.file
            {
                return Err(format!(
                    "{}: the trampoline {} is defined in more than one binding file ({other})",
                    file.file, marker.cfn
                ));
            }
            for table in &marker.tables {
                // `insert` hands back the claim that was there: the same
                // trampoline claiming it again is the shared-entry case, and
                // any other trampoline is the silent replacement to refuse.
                match registrations.insert(
                    (table.as_str(), marker.lsl.as_str()),
                    marker.cfn.as_str(),
                ) {
                    None => {}
                    Some(previous) if previous == marker.cfn.as_str() => {}
                    Some(previous) => {
                        return Err(format!(
                            "{}:{}: {} is registered on `{table}` by two trampolines, {previous} and {}",
                            file.file, marker.line, marker.lsl, marker.cfn
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

// Every marker of every file, ordered by id: the order of the generated enum,
// of the generated constants and of the generated dispatch arms.
fn markers_by_id(files: &[BindingFile]) -> Vec<(&Marker, &str)> {
    let mut all: Vec<(&Marker, &str)> = Vec::new();
    for file in files {
        for marker in &file.markers {
            all.push((marker, file.file.as_str()));
        }
    }
    all.sort_by_key(|(marker, _)| marker.id);
    all
}

// Whether a marker is a scene marker: the generators, the enums and the
// dispatches are per kind, and the one scan tells them apart by the `scene`
// key alone.
fn is_scene(marker: &Marker) -> bool {
    matches!(marker.kind, MarkerKind::Scene { .. })
}

// Whether a marker is a lane marker: the generators, the enums and the
// registration are per kind, and the one scan tells them apart by the `lane`
// key alone (Q370).
fn is_lane(marker: &Marker) -> bool {
    matches!(marker.kind, MarkerKind::Lane { .. })
}

// Whether the marker is an `ossl`-table scene marker whose pin body opens
// with the gate: the generated arm runs the master-switch test in front of
// it (Q530's shape), and the entry's frameless path runs the same test
// through the `scene_ids::ossl_gate_check` generated from this one
// condition (Q545), so the two paths name the same id set. The two
// exceptions keep the plain arm — `gate=handler` (the pin's body runs the
// gate itself and answers a denial instead of throwing, Q531) and
// `gate=none` (the pin's body is ungated, Q546).
fn ossl_gate_checked(marker: &Marker) -> bool {
    marker.tables.iter().any(|table| table == "ossl") && marker.gate == Gate::Checked
}

// The marker's scene fields, for a scene marker; `None` for a pure or a lane
// one, neither of which has a frame handler.
fn scene_fields(marker: &Marker) -> Option<(&SceneMark, &[SceneArg], &SceneResult)> {
    match &marker.kind {
        MarkerKind::Scene {
            mark,
            args,
            result,
        } => Some((mark, args, result)),
        MarkerKind::Pure { .. } | MarkerKind::Lane { .. } => None,
    }
}

// The counts tuple the generated scene arm checks: the marker's text,
// integer, float, vector, rotation and list argument counts, in that order.
fn scene_counts(args: &[SceneArg]) -> (usize, usize, usize, usize, usize, usize) {
    let mut counts = (0, 0, 0, 0, 0, 0);
    for arg in args {
        match arg {
            SceneArg::Text | SceneArg::Key => counts.0 += 1,
            SceneArg::Int => counts.1 += 1,
            SceneArg::Float => counts.2 += 1,
            SceneArg::Vector => counts.3 += 1,
            SceneArg::Rotation => counts.4 += 1,
            SceneArg::List => counts.5 += 1,
        }
    }
    counts
}

// The `crate::scene::SceneExpect` variant the generated scene arm admits,
// from the marker's result word.
fn scene_expect(result: &SceneResult) -> &'static str {
    match result {
        SceneResult::Void => "Void",
        SceneResult::Int => "Int",
        SceneResult::Float => "Float",
        SceneResult::Vector => "Vector",
        SceneResult::Rotation => "Rotation",
        SceneResult::Text => "Text",
        SceneResult::Key => "Key",
        SceneResult::List => "List",
    }
}

// The generated C++ include: the id enums, one `#include` per binding file
// and the generated `register_pure` and `register_scene`.
pub fn generate_inc(files: &[BindingFile]) -> String {
    let mut out = String::new();
    out.push_str(
        "// Generated by build.rs from the files in src/bindings/. Do not edit:\n\
         // every change belongs in a binding file or in the generators.\n\
         //\n\
         // The pure script functions' ids, trampolines and registration table\n\
         // (P4.F1.7, Q341; the generated layout, Q432b) and the scene call ids,\n\
         // trampolines and registration table (Q432c). executor.cpp includes\n\
         // this file once, at the site the hand-written enum and register_pure\n\
         // used to sit. Each src/bindings/<name>.cpp is a fragment of this one\n\
         // translation unit, not a standalone source: it sees FerroanPureArgs,\n\
         // pure_string, pure_int, pure_invoke, the pure readers of Q432d's\n\
         // widened grammar (pure_float, pure_vector, pure_list) and the scene\n\
         // section's FerroanSceneArgs, FerroanSceneElement, FerroanSceneList,\n\
         // scene_invoke and the scene readers, defined above the include, and\n\
         // the ids below.\n\
         // build.rs scans the\n\
         // directory, fails on a repeated id, a repeated name, a second\n\
         // definition of a trampoline or a name registered twice on one table,\n\
         // and regenerates all of this from the markers.\n\
         //\n\
         // The code is plain C++17 with no compiler-specific construct: g++,\n\
         // c++ and cl all compile it, and the CI's macOS and Windows jobs are\n\
         // the gate for those hosts.\n",
    );
    out.push_str(
        "\n// The pure function ids, matching `PURE_*` in executor.rs. The ids are\n\
         // the markers' explicit `id` fields and the names their `name` fields.\n\
         enum : int32_t {\n",
    );
    for (marker, _) in markers_by_id(files) {
        if is_scene(marker) || is_lane(marker) {
            continue;
        }
        out.push_str(&format!(
            "    FERROAN_PURE_{} = {},\n",
            marker.name, marker.id
        ));
    }
    out.push_str("};\n");
    out.push_str(
        "\n// The scene-call ids, matching `SCENE_*` in `crate::scene_ids` (the\n\
         // generated ferroan_scene_ids.rs the frame's handler reads). One id\n\
         // space serves both kinds: the scan refuses a repeated id across all\n\
         // markers.\n\
         enum : int32_t {\n",
    );
    for (marker, _) in markers_by_id(files) {
        if !is_scene(marker) {
            continue;
        }
        out.push_str(&format!(
            "    FERROAN_SCENE_{} = {},\n",
            marker.name, marker.id
        ));
    }
    out.push_str("};\n");
    out.push_str(
        "\n// The lane call ids (Q370), matching the band the item took. No\n\
         // dispatch reads them: a lane call is looked up by its LSL name on\n\
         // the script thread's registration map, and the one C entry that\n\
         // carries it across the boundary serves every deferred call. The\n\
         // scan reserves them the way it reserves the other two kinds', so a\n\
         // repeated id still fails the build and a row's band is still the\n\
         // row's own.\n\
         enum : int32_t {\n",
    );
    for (marker, _) in markers_by_id(files) {
        if !is_lane(marker) {
            continue;
        }
        out.push_str(&format!(
            "    FERROAN_LANE_{} = {},\n",
            marker.name, marker.id
        ));
    }
    out.push_str("};\n");
    out.push_str("\n// One fragment per binding file, in file order.\n");
    for file in files {
        out.push_str(&format!("#include \"bindings/{}\"\n", file.file));
    }
    out.push_str("\n// Registers the stripped names the LSL compiler imports on a table:\n");
    out.push_str("// each entry whose marker lists the table the call passes. The four\n");
    out.push_str("// `iw` functions also go on the SLua `iw` table through register_iw,\n");
    out.push_str("// which creates that table and stays hand-written.\n");
    out.push_str("void register_pure(lua_State *L, const char *table) {\n");
    out.push_str("    lua_getglobal(L, table);\n");
    out.push_str("    if (lua_istable(L, -1)) {\n");
    for (table, entries) in registration_entries(files, false) {
        out.push_str(&format!("        if (std::strcmp(table, \"{table}\") == 0) {{\n"));
        for (lsl, cfn) in entries {
            out.push_str(&format!("            pure_set(L, \"{lsl}\", {cfn});\n"));
        }
        out.push_str("        }\n");
    }
    out.push_str("    }\n");
    out.push_str("    lua_pop(L, 1);\n");
    out.push_str("}\n");
    out.push_str("\n// Registers the scene-call entries the way register_pure registers\n");
    out.push_str("// the pure ones: each scene marker's table, through the scene readers'\n");
    out.push_str("// own `scene_set`. A scene call without a host context — a script the\n");
    out.push_str("// region did not start on a part — is refused by the Rust entry with\n");
    out.push_str("// its own text, so the registration is the same everywhere the pure\n");
    out.push_str("// bindings go.\n");
    out.push_str("void register_scene(lua_State *L, const char *table) {\n");
    out.push_str("    lua_getglobal(L, table);\n");
    out.push_str("    if (lua_istable(L, -1)) {\n");
    for (table, entries) in registration_entries(files, true) {
        out.push_str(&format!("        if (std::strcmp(table, \"{table}\") == 0) {{\n"));
        for (lsl, cfn) in entries {
            out.push_str(&format!("            scene_set(L, \"{lsl}\", {cfn});\n"));
        }
        out.push_str("        }\n");
    }
    out.push_str("    }\n");
    out.push_str("    lua_pop(L, 1);\n");
    out.push_str("}\n");
    out.push_str("\n// The lane entries of the scan (Q370), as a list and not as a\n");
    out.push_str("// function: `register_lane` is defined below this include, at a scope\n");
    out.push_str("// the generated function could not see, so executor.cpp expands the\n");
    out.push_str("// list once at that scope. A lane call has no per-function trampoline:\n");
    out.push_str("// `register_lane` pushes the one `ferroan_lane_call` entry with the LSL\n");
    out.push_str("// name as its upvalue, the name the lane looks its body up by on the\n");
    out.push_str("// script thread, and the argument read is the wire's own. Two markers of\n");
    out.push_str("// one LSL name — the two `llTargetedEmail` overloads — are one entry\n");
    out.push_str("// here, and the body reads the arity off the wire.\n");
    let entries = lane_entries(files);
    if entries.is_empty() {
        // The semicolon is the form's: `register_lane_bindings` in
        // `executor.cpp` expands the macro as a bare statement with no
        // semicolon after it, so every form terminates its own replacement —
        // the list's lines each end in one, and this one has to as well or a
        // tree with no lane marker does not compile.
        out.push_str("#define FERROAN_LANE_ENTRIES(L) ((void)(L));\n");
    } else {
        let mut lines: Vec<String> = Vec::new();
        for (table, list) in &entries {
            for (lsl, short) in list {
                lines.push(format!(
                    "    register_lane((L), \"{table}\", \"{lsl}\", \"{short}\");"
                ));
            }
        }
        out.push_str("#define FERROAN_LANE_ENTRIES(L) \\\n");
        // Every line but the last ends in the continuation, which is what keeps
        // the expansion one statement list rather than one statement per line.
        let last = lines.len() - 1;
        for (index, line) in lines.iter().enumerate() {
            if index == last {
                out.push_str(line);
                out.push('\n');
            } else {
                out.push_str(line);
                out.push_str(" \\\n");
            }
        }
    }
    out
}

// The distinct (table, LSL name) pairs the lane markers register, tables in
// order and entries within a table by the smallest id among the markers that
// produced the pair. The full name the lane looks up is the marker's stripped
// `lsl` prefixed with `ll`, which is what `LANE_TABLES` admits.
fn lane_entries(files: &[BindingFile]) -> Vec<(String, Vec<(String, String)>)> {
    let mut kept: BTreeMap<(String, String), i64> = BTreeMap::new();
    for (marker, _) in markers_by_id(files) {
        if !is_lane(marker) {
            continue;
        }
        for table in &marker.tables {
            kept.entry((table.clone(), marker.lsl.clone()))
                .and_modify(|id| *id = (*id).min(marker.id))
                .or_insert(marker.id);
        }
    }
    let mut tables: BTreeMap<String, Vec<(i64, String)>> = BTreeMap::new();
    for ((table, lsl), id) in &kept {
        tables
            .entry(table.clone())
            .or_default()
            .push((*id, lsl.clone()));
    }
    let mut out: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (table, mut entries) in tables {
        entries.sort_by_key(|entry| entry.0);
        out.push((
            table,
            entries
                .into_iter()
                .map(|(_, lsl)| (format!("ll{lsl}"), lsl))
                .collect(),
        ));
    }
    out
}

// The generated Rust constants, in id order.
pub fn generate_ids(files: &[BindingFile]) -> String {
    let mut out = String::new();
    out.push_str(
        "// Generated by build.rs from the files in src/bindings/. Do not edit.\n\
         //\n\
         // The function ids the shim passes. They match the FERROAN_PURE_*\n\
         // enumerators in the generated ferroan_bindings.inc, from the one\n\
         // marker scan, so the two mirrors cannot drift.\n",
    );
    for (marker, _) in markers_by_id(files) {
        if is_scene(marker) || is_lane(marker) {
            continue;
        }
        out.push_str(&format!(
            "pub(crate) const PURE_{}: std::ffi::c_int = {};\n",
            marker.name, marker.id
        ));
    }
    out
}

// The generated scene-call constants, in id order, and the master-switch
// test keyed by id. `lib.rs` wraps them in the public `scene_ids` module
// the frame's handler matches on, so the frame and the generated dispatch
// read the one scan's ids.
pub fn generate_scene_ids(files: &[BindingFile]) -> String {
    let mut out = String::new();
    out.push_str(
        "// Generated by build.rs from the files in src/bindings/. Do not edit.\n\
         //\n\
         // The scene-call function ids the shim passes. They match the\n\
         // FERROAN_SCENE_* enumerators in the generated ferroan_bindings.inc,\n\
         // from the one marker scan, so the two mirrors cannot drift.\n",
    );
    for (marker, _) in markers_by_id(files) {
        if !is_scene(marker) {
            continue;
        }
        out.push_str(&format!(
            "pub const SCENE_{}: std::ffi::c_int = {};\n",
            marker.name, marker.id
        ));
    }
    // The master-switch test the `ossl`-table scene arms run, keyed by the
    // function id: the one scan and the one `gate=Checked` condition the
    // arms were generated from, so the entry's frameless path and the arms
    // name the same id set (Q545).
    let gated: Vec<String> = markers_by_id(files)
        .into_iter()
        .filter(|(marker, _)| is_scene(marker) && ossl_gate_checked(marker))
        .map(|(marker, _)| format!("SCENE_{}", marker.name))
        .collect();
    out.push_str(
        "\n/// The master-switch test the `ossl`-table scene arms run, keyed\n\
         /// by the function id. The scene-call entry runs it where the\n\
         /// thread has no scene context and the dispatch never runs: the\n\
         /// pin's bodies open with the gate before any host fact, so a\n\
         /// frameless call dies with the master switch's text as the\n\
         /// recording carries (Q545), and a thread that never received a\n\
         /// gate passes, as the pin's `OsslGate(null)` does. The ids are the\n\
         /// one scan's, from the same `gate=Checked` condition the arms\n\
         /// carry, so the two paths test the same set.\n\
         pub(crate) fn ossl_gate_check(func: std::ffi::c_int) -> Result<(), String> {\n",
    );
    if gated.is_empty() {
        out.push_str("    let _ = func;\n    Ok(())\n}\n");
    } else {
        out.push_str("    match func {\n");
        out.push_str(&format!(
            "        {} => crate::executor::ossl_scene_gate_check(),\n",
            gated.join(" | ")
        ));
        out.push_str("        _ => Ok(()),\n    }\n}\n");
    }
    out
}

// The generated `ferroan_pure_call` dispatch: one arm per pure id, in id
// order, and the unknown-id fallback. The arm bodies are the markers' `rust`
// functions called with the argument block's slots in the `args` order.
pub fn generate_dispatch(files: &[BindingFile]) -> String {
    let mut out = String::new();
    out.push_str(
        "// Generated by build.rs from the files in src/bindings/. Do not edit.\n\
         //\n\
         // The ferroan_pure_call dispatch, one arm per pure binding id in id\n\
         // order. `checked`, `str_at`, `int_at`, `float_at`, `vector_at` and\n\
         // `list_at` are ferroan_pure_call's closures over the argument\n\
         // block; each arm's body is the safe Rust function the marker's\n\
         // `rust` field names, called with the argument block's slots in the\n\
         // marker's `args` order. An arm whose marker carries list arguments\n\
         // binds each decoded list first: `list_at` refuses the malformed\n\
         // shape the charged walk cannot produce with the internal status,\n\
         // as the count check does.\n",
    );
    out.push_str("\nmatch func {\n");
    for (marker, _) in markers_by_id(files) {
        let MarkerKind::Pure {
            rust,
            args,
            result,
        } = &marker.kind
        else {
            continue;
        };
        let strs = args.iter().filter(|arg| **arg == Arg::Str).count();
        let ints = args.iter().filter(|arg| **arg == Arg::Int).count();
        let floats = args.iter().filter(|arg| **arg == Arg::Float).count();
        let vectors = args.iter().filter(|arg| **arg == Arg::Vector).count();
        let lists = args.iter().filter(|arg| **arg == Arg::List).count();
        let call = render_call(rust, args);
        let body = match result {
            ResultKind::Int => format!("Outcome::Int({call})"),
            ResultKind::Str => format!("Outcome::Str({call})"),
            ResultKind::Outcome => call,
        };
        if lists == 0 {
            out.push_str(&format!(
                "    PURE_{name} => checked({strs}, {ints}, {floats}, {vectors}, {lists}).map(|()| {body}),\n",
                name = marker.name,
            ));
        } else {
            // The list arm: each list argument's decoded slot is bound
            // before the call, `list_at` refusing a malformed one, and the
            // body takes the bindings by reference in the marker's order.
            let mut arm = format!(
                "    PURE_{name} => checked({strs}, {ints}, {floats}, {vectors}, {lists}).and_then(|()| {{\n",
                name = marker.name,
            );
            for slot in 0..lists {
                arm.push_str(&format!("        let l{slot} = list_at({slot})?;\n"));
            }
            arm.push_str(&format!("        Ok({body})\n    }}),\n"));
            out.push_str(&arm);
        }
    }
    out.push_str("    _ => {\n");
    out.push_str("        write_err(err, err_cap, \"pure call without a function id\");\n");
    out.push_str("        Err(PURE_INTERNAL)\n");
    out.push_str("    }\n");
    out.push_str("}\n");
    out
}

// The generated `ferroan_scene_call` dispatch: one arm per scene id, in id
// order, and the unknown-id fallback. Each arm calls `scene_arm`, which
// checks the argument block's counts against the marker's `args`, decodes
// it, hands the call to the installed bridge and admits the frame's answer
// only in the kind the marker's `result` names.
pub fn generate_scene_dispatch(files: &[BindingFile]) -> String {
    let mut out = String::new();
    out.push_str(
        "// Generated by build.rs from the files in src/bindings/. Do not edit.\n\
         //\n\
         // The ferroan_scene_call dispatch, one arm per scene binding id in id\n\
         // order. `args` is the argument block, `owner`, `session`, `item`\n\
         // and `bridge` the thread's scene context, and the counts tuple the\n\
         // marker's `args` reads (text, integer, float, vector, rotation,\n\
         // list); the arm refuses a block whose counts differ and an answer\n\
         // the marker's\n\
         // `result` does not name. A `ValueDelayed` answer's pause — the\n\
         // sleep and the shout (Q375, Q432d) — rides the thread's slot,\n\
         // which the entry reads back into the result slot after the\n\
         // dispatch.\n",
    );
    out.push_str("\nmatch func {\n");
    for (marker, _) in markers_by_id(files) {
        let Some((_mark, args, result)) = scene_fields(marker) else {
            continue;
        };
        let counts = scene_counts(args);
        // The pin's `os*` bodies open with their gate test (`OsslCheck()`),
        // and a scene call has no Rust body to run it in: an `ossl`-table
        // scene marker gets the master-switch test here, in front of the
        // count check, so a denied call dies with the pin's thrown text
        // before the block is decoded or the frame is asked (Q530). Two
        // markers are the exception and keep the plain arm: one whose
        // `gate=handler` names a pin body that runs the gate itself and
        // answers a denial instead of throwing — Q531's
        // `osGetPhysicsEngineType`, the pin's "High, but NON-throwing"
        // one, whose frame handler carries both non-throwing shapes, so
        // its denial must reach the handler, not die here — and one whose
        // `gate=none` names a pin body that reaches neither the gate nor a
        // helper that does (`osGetPSTWallclock`, Q546), because a test the
        // pin's body never runs would kill the script under
        // `AllowOSFunctions = false` where the pin answers the reading. The
        // entry runs the same test for the gated ids where the dispatch
        // never runs — a thread with no scene context — through
        // `scene_ids::ossl_gate_check`, generated from this one condition
        // (Q545).
        let arm = if ossl_gate_checked(marker) {
            format!(
                "    crate::scene_ids::SCENE_{name} => {{\n        if let Err(text) = ossl_scene_gate_check() {{\n            write_err(err, err_cap, &text);\n            return Err(SCENE_KILL);\n        }}\n        scene_arm(args, owner, session, item, &bridge, func, {counts:?}, crate::scene::SceneExpect::{expect}, err, err_cap)\n    }},",
                name = marker.name,
                counts = counts,
                expect = scene_expect(result),
            )
        } else {
            format!(
                "    crate::scene_ids::SCENE_{name} => scene_arm(args, owner, session, item, &bridge, func, {counts:?}, crate::scene::SceneExpect::{expect}, err, err_cap),",
                name = marker.name,
                counts = counts,
                expect = scene_expect(result),
            )
        };
        out.push_str(&arm);
        out.push('\n');
    }
    out.push_str("    _ => {\n");
    out.push_str("        write_err(err, err_cap, \"scene call without a function id\");\n");
    out.push_str("        Err(SCENE_INTERNAL)\n");
    out.push_str("    }\n");
    out.push_str("}\n");
    out
}

// The call the generated pure arm makes: the marker's Rust function with the
// argument block's slots, strings, integers, floats, vectors and decoded
// lists in their own order, in the LSL signature's order. A list argument's
// slot is the arm's own `l<slot>` binding, made by `list_at` before the
// call and passed by reference.
fn render_call(rust: &str, args: &[Arg]) -> String {
    let mut slots: Vec<String> = Vec::new();
    let mut next_str = 0;
    let mut next_int = 0;
    let mut next_float = 0;
    let mut next_vector = 0;
    let mut next_list = 0;
    for arg in args {
        match arg {
            Arg::Str => {
                slots.push(format!("str_at({next_str})"));
                next_str += 1;
            }
            Arg::Int => {
                slots.push(format!("int_at({next_int})"));
                next_int += 1;
            }
            Arg::Float => {
                slots.push(format!("float_at({next_float})"));
                next_float += 1;
            }
            Arg::Vector => {
                slots.push(format!("vector_at({next_vector})"));
                next_vector += 1;
            }
            Arg::List => {
                slots.push(format!("&l{next_list}"));
                next_list += 1;
            }
        }
    }
    format!("crate::functions::{rust}({})", slots.join(", "))
}

// The registration entries grouped by table, for one kind of marker: each
// distinct (table, name, trampoline) once, at the smallest id among the
// markers that produced it, tables in order and entries within a table by
// id. Two ids can share one entry — the `iw` arity dispatch registers
// `SubStringIndex` once for both — and the smallest id places it where the
// first of them sits.
fn registration_entries(
    files: &[BindingFile],
    scene: bool,
) -> Vec<(String, Vec<(String, String)>)> {
    // Each distinct (table, name, trampoline) once, at the smallest id among
    // the markers that produced it.
    let mut kept: BTreeMap<(String, String, String), i64> = BTreeMap::new();
    for (marker, _) in markers_by_id(files) {
        // A lane marker has no trampoline and is not registered here: the
        // generated `register_lane_bindings` below carries it (Q370).
        if is_lane(marker) || is_scene(marker) != scene {
            continue;
        }
        for table in &marker.tables {
            let key = (table.clone(), marker.lsl.clone(), marker.cfn.clone());
            kept.entry(key)
                .and_modify(|id| *id = (*id).min(marker.id))
                .or_insert(marker.id);
        }
    }
    // Tables in order, entries within a table by id.
    let mut tables: BTreeMap<String, Vec<(i64, String, String)>> = BTreeMap::new();
    for ((table, lsl, cfn), id) in &kept {
        tables
            .entry(table.clone())
            .or_default()
            .push((*id, lsl.clone(), cfn.clone()));
    }
    let mut out: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (table, mut entries) in tables {
        entries.sort_by_key(|entry| entry.0);
        out.push((
            table,
            entries
                .into_iter()
                .map(|(_, lsl, cfn)| (lsl, cfn))
                .collect(),
        ));
    }
    out
}