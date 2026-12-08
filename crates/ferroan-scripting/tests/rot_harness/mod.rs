// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The shared harness of the two rotation bits tests (Q338).
//!
//! `BITS_SCRIPT` is the one Luau source that runs the twenty-five recorded
//! cases through the engine's own `quaternion.create` and `vector.create`
//! and reads every result component back as big-endian float32 hex, in both
//! builtin tables. `tests/expr_rot.rs` compares the host's arithmetic path
//! against the recording of that path; `tests/expr_rot_scalar.rs` forces the
//! scalar path and compares it against `rot-bits-scalar.txt`, so one host
//! exercises both of the pin's recordings. The script and the recording
//! parser live here so the two tests cannot drift.
//!
//! The script is not in the executor's print cap problem: 50 lines, the
//! longest 65 characters, inside the 4096-byte cap docs/found/Q338.md
//! records.

use ferroan_scripting::ScriptThread;

/// The pin the bits recordings are of.
pub const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// One parsed bits recording: the arithmetic path it recorded and the case
/// name with every component's lowercase hex float32 bits. The pin line is
/// checked against [`PIN`] here, so the struct does not carry it.
pub struct BitsRecording {
    pub arithmetic: String,
    pub cases: Vec<(String, Vec<String>)>,
}

/// Parses one bits recording and checks its shape: the pin line, the
/// arithmetic line, then one case per line with three or four components.
pub fn parse(text: &str) -> BitsRecording {
    let mut pin: Option<String> = None;
    let mut arithmetic: Option<String> = None;
    let mut cases: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if let Some(revision) = line.strip_prefix("pin ") {
            assert!(pin.is_none(), "a bits recording has two pin lines");
            pin = Some(revision.to_owned());
            continue;
        }
        if let Some(path) = line.strip_prefix("arithmetic ") {
            assert!(
                arithmetic.is_none(),
                "a bits recording has two arithmetic lines"
            );
            arithmetic = Some(path.to_owned());
            continue;
        }
        let mut words = line.split(' ');
        let name = words.next().unwrap();
        let bits: Vec<String> = words.by_ref().map(str::to_owned).collect();
        assert!(
            words.next().is_none(),
            "a bits line has extra words: {line}"
        );
        assert!(
            matches!(bits.len(), 3 | 4),
            "a bits line has neither three nor four components: {line}"
        );
        cases.push((name.to_owned(), bits));
    }
    assert_eq!(
        pin.as_deref(),
        Some(PIN),
        "the bits recording is not of the pin"
    );
    assert!(
        arithmetic.is_some(),
        "the bits recording carries no arithmetic path line"
    );
    BitsRecording {
        arithmetic: arithmetic.unwrap(),
        cases,
    }
}

/// The bits script: the case table in the tool's `RotBitCases` order, each
/// case run through both builtin tables, every result component printed as
/// eight hex digits of its big-endian float32 bits.
pub const BITS_SCRIPT: &str = r#"local function hex(bytes)
    local out = {}
    for i = 1, #bytes do
        out[#out + 1] = string.format("%02x", string.byte(bytes, i))
    end
    return table.concat(out)
end
local function f(value)
    return hex(string.pack(">f", value))
end
local function vec(v)
    return f(v.x) .. " " .. f(v.y) .. " " .. f(v.z)
end
local function quat(q)
    return f(q.x) .. " " .. f(q.y) .. " " .. f(q.z) .. " " .. f(q.s)
end
local function vec3(x, y, z)
    return vector.create(x, y, z)
end
local ZERO = vec3(0, 0, 0)
local UP_Y = vec3(0, 1, 0)
local UP_Z = vec3(0, 0, 1)
local SQ2 = 0.7071067811865476
local PI_2 = 1.5707963267948966
local cases = {
    { "rot2euler_zero_quat", function(T) return vec(T.Rot2Euler(quaternion.create(0, 0, 0, 0))) end },
    { "rot2euler_identity", function(T) return vec(T.Rot2Euler(quaternion.create(0, 0, 0, 1))) end },
    { "rot2euler_z90", function(T) return vec(T.Rot2Euler(quaternion.create(0, 0, SQ2, SQ2))) end },
    { "rot2euler_180diag", function(T) return vec(T.Rot2Euler(quaternion.create(SQ2, SQ2, 0, 0))) end },
    { "rot2euler_m0", function(T) return vec(T.Rot2Euler(quaternion.create(0.5, 0.5, 0, 0))) end },
    { "rot2euler_x90", function(T)
        return vec(T.Rot2Euler(T.Euler2Rot(vector.create(PI_2, 0, 0))))
    end },
    { "rot2euler_ypole", function(T) return vec(T.Rot2Euler(quaternion.create(0, SQ2, 0, SQ2))) end },
    { "rot2fwd_scaled", function(T) return vec(T.Rot2Fwd(quaternion.create(0.3, -0.4, 0.15, 0.86))) end },
    { "rot2fwd_pathsplit", function(T) return vec(T.Rot2Fwd(quaternion.create(0.1, -0.87, 0.38, 0.29))) end },
    { "rot2left_z90", function(T) return vec(T.Rot2Left(quaternion.create(0, 0, SQ2, SQ2))) end },
    { "rot2up_identity", function(T) return vec(T.Rot2Up(quaternion.create(0, 0, 0, 1))) end },
    { "rotbetween_zero_pair", function(T) return quat(T.RotBetween(ZERO, ZERO)) end },
    { "rotbetween_parallel", function(T) return quat(T.RotBetween(vec3(1, 0, 0), vec3(2, 0, 0))) end },
    { "rotbetween_generic", function(T) return quat(T.RotBetween(vec3(1, 2, 3), vec3(-0.5, 0.25, 2))) end },
    { "rotbetween_inf_cross", function(T) return quat(T.RotBetween(vec3(0, 1e30, 0), vec3(0, 0, 1e30))) end },
    { "euler2rot_z90", function(T) return quat(T.Euler2Rot(vec3(0, 0, PI_2))) end },
    { "euler2rot_generic", function(T) return quat(T.Euler2Rot(vec3(0.3, -1.1, 2.2))) end },
    { "euler2rot_pairwise", function(T) return quat(T.Euler2Rot(vec3(0.12621915340423584, 0.9259252548217773, -0.0014971954515203834))) end },
    { "euler2rot_reciprocal", function(T) return quat(T.Euler2Rot(vec3(1.0158886909484863, 0.7627138495445251, -2.2605390548706055))) end },
    { "axes2rot_scaled", function(T) return quat(T.Axes2Rot(vec3(2, 0, 0), UP_Y, UP_Z)) end },
    { "axes2rot_xbranch", function(T) return quat(T.Axes2Rot(vec3(0.9, 0, 0), vec3(0, -0.5, 0), vec3(0, 0, -0.5))) end },
    { "axisangle_z90", function(T) return quat(T.AxisAngle2Rot(vec3(0, 0, 1), PI_2)) end },
    { "axisangle_zero_axis", function(T) return quat(T.AxisAngle2Rot(ZERO, PI_2)) end },
    { "axisangle_pairwise", function(T) return quat(T.AxisAngle2Rot(vec3(0.8102707266807556, -1.0263676643371582, -0.3743351697921753), PI_2)) end },
    { "axisangle_reciprocal", function(T) return quat(T.AxisAngle2Rot(vec3(-3.664957284927368, 3.8575472831726074, 3.718062162399292), PI_2)) end },
}
for _, tbl in ipairs({ "ll", "llcompat" }) do
    local api = _G[tbl]
    for _, case in ipairs(cases) do
        print(tbl .. " " .. case[1] .. " " .. case[2](api))
    end
end
"#;

/// Runs [`BITS_SCRIPT`] through the scheduled entry and returns the printed
/// lines. The script runs both builtin tables, so the lines are the cases
/// twice, `ll` first.
pub fn run_bits(worker: &mut ScriptThread) -> Vec<String> {
    let mut slice = worker
        .begin_script(1, BITS_SCRIPT.as_bytes(), 0.001, 1.0)
        .unwrap();
    let mut steps = 0;
    while slice.status == 1 && steps < 64 {
        slice = worker.resume_script(1).unwrap();
        steps += 1;
    }
    assert_eq!(
        slice.status, 0,
        "the script did not finish: {}",
        slice.printed
    );
    slice.printed.lines().map(str::to_owned).collect()
}

/// Compares every printed line with one recording. The script prints the
/// cases through the `ll` table first and the `llcompat` table second, so
/// each line's table is pinned by its half of the record, and each line's
/// name and bits with the case of the same index in the recording. A zip
/// against the cases alone would stop at the first half and leave every
/// `llcompat` line unchecked but for the count, which a `llcompat`-only
/// install regression would pass.
pub fn compare(lines: &[String], recording: &BitsRecording) {
    let half = recording.cases.len();
    assert_eq!(
        lines.len(),
        half * 2,
        "printed: {:?}",
        lines
            .iter()
            .take(4)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" | ")
    );
    for (index, line) in lines.iter().enumerate() {
        let (name, bits) = &recording.cases[index % half];
        let mut words = line.split(' ');
        let table = words.next().unwrap();
        let expected_table = if index < half { "ll" } else { "llcompat" };
        assert_eq!(
            table, expected_table,
            "line {index} is not the {expected_table} table: {line}"
        );
        assert_eq!(
            words.next(),
            Some(name.as_str()),
            "the script did not print {name} in that order: {line}"
        );
        let got: Vec<&str> = words.by_ref().collect();
        assert!(
            words.next().is_none(),
            "a printed line has extra words: {line}"
        );
        let want: Vec<&str> = bits.iter().map(String::as_str).collect();
        assert_eq!(
            got, want,
            "case {name} through {table}: the scheduled script's bits differ from the pinned methods"
        );
    }
}
