// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask alpha-pack` — Q501's alpha-pack adjudication, re-derived, so
//! the record in `docs/found/Q501.md` can be re-run from a clean checkout
//! instead of resting on the scratch programs the review round took it with
//! (the way `frame-split` does for Q795).
//!
//! The PRIM_TEXT pack multiplies the clamped alpha in double because the
//! pin's `SetText` takes it so: `SceneObjectPart.cs` 4307 declares
//! `double newalpha` and 4312 packs `(int)(newalpha * 0xff)`, and
//! `LSLSystemAPI.cs` 7571 clamps the float alpha with `Math.Clamp(alpha, 0f,
//! 1f)` and widens it exactly to that double parameter. A first-pass review
//! asked to narrow the multiply to the f32 the colour components use; the
//! rejection is measured, and this command is the measurement.
//!
//! Four parts, each answering the record's own numbers:
//!
//! - the clamped-domain scan: every f32 in (0, 1] — bit patterns 1 through
//!   `0x3F800000`, 1,065,353,216 values — through both forms with the pin's
//!   clamp in front of them, requiring the record's zero divergences;
//! - the (1, 2) control band: every f32 in the open interval (1, 2), the
//!   unclamped forms, requiring the record's 127 divergences with the
//!   record's first witness (bits `0x3f810101`, the pin's 256 against the
//!   f32 form's 257) — the detector's positive control, the values the
//!   pin's clamp reduces to 1.0 before any pack;
//! - the integer cross-check: an independent scan that computes both floors
//!   in integer arithmetic — the exact product's floor and the
//!   round-to-nearest-even f32 product's floor — over every f32 alpha in
//!   [2^-9, 2) (the ten octaves the record's scan took), requiring the
//!   record's 127 witnesses, all in (1, 2), plus a seeded self-test of the
//!   integer rounding against the hardware multiply, requiring zero
//!   mismatches;
//! - the chain: the record's eight alphas through the pin's whole chain
//!   (clamp, then each form), requiring the record's bytes.
//!
//! The two languages compute the same values here, not approximations of
//! each other: C#'s `(int)` cast and Rust's `as` cast both truncate toward
//! zero (Rust saturates, where every product in the scanned domains stays
//! far inside the range and the one NaN chain value answers 0 masked, as
//! the record's masked `int.MinValue` byte answers 0 too), `Math.Clamp` and
//! `f32::clamp` both answer NaN for NaN and reduce every other input to
//! [0, 1], and the f32-to-f64 widening is exact — so the double form's
//! product of an f32 and 255 is the exact 32-bit product the pin's own
//! multiply computes.
//!
//! The domains are fixed constants and nothing comes from outside: no pin,
//! no server, no fixture, no unbounded collection — the witness list is
//! bounded by its octave and asserted to the record's count. It is not part
//! of `cargo xtask check`.

use std::process::ExitCode;

/// The record's numbers, `docs/found/Q501.md`'s pack bullet and the two
/// runs it quotes. The command fails if any of them does not re-derive.
const CLAMPED_CHECKED: u64 = 1_065_353_216;
const CLAMPED_DIVERGENCES: u64 = 0;
const CONTROL_DIVERGENCES: u64 = 127;
const CONTROL_FIRST_BITS: u32 = 0x3f810101;
const CONTROL_FIRST_PIN: i64 = 256;
const CONTROL_FIRST_F32: i64 = 257;
const INTEGER_WITNESSES: u64 = 127;
const SELFTEST_SAMPLES: usize = 2_000;

/// The pin's alpha-path expression on the clamped double:
/// `(int)(newalpha * 0xff)`, `SceneObjectPart.cs` 4312.
fn pin_form(clamped: f32) -> i64 {
    ((clamped as f64) * 255.0).trunc() as i64
}

/// The review's narrowed form: the same clamp, the multiply in f32.
fn f32_form(clamped: f32) -> i64 {
    (clamped * 255.0f32).trunc() as i64
}

/// One integer-scan witness: an alpha whose exact product and f32-rounded
/// product floor to different bytes.
struct Witness {
    octave: u32,
    a: f64,
    floor_exact: u64,
    floor_f32: u64,
}

/// The clamped-domain scan: every f32 bit pattern from 1 through
/// `0x3F800000` — every value in (0, 1], subnormals included — through both
/// forms behind the pin's clamp. Returns the checked count, the divergences
/// and the first diverging pattern, if any.
fn clamped_domain_scan() -> (u64, u64, Option<u32>) {
    let mut checked = 0u64;
    let mut divergences = 0u64;
    let mut first = None;
    for bits in 1u64..=0x3F800000u64 {
        let x = f32::from_bits(bits as u32);
        let c = x.clamp(0.0, 1.0);
        checked += 1;
        if pin_form(c) != f32_form(c) {
            divergences += 1;
            if first.is_none() {
                first = Some(bits as u32);
            }
        }
    }
    (checked, divergences, first)
}

/// The (1, 2) control band: every f32 bit pattern from `0x3F800001` through
/// `0x3FFFFFFF` — the open interval (1, 2) — through the unclamped forms,
/// the way the review round's control ran. Returns the divergences and the
/// first witness's bits, alpha and two bytes.
fn control_band_scan() -> (u64, Option<(u32, f32, i64, i64)>) {
    let mut divergences = 0u64;
    let mut first = None;
    for bits in 0x3F800001u64..=0x3FFFFFFFu64 {
        let a = f32::from_bits(bits as u32);
        let p = pin_form(a);
        let f = f32_form(a);
        if p != f {
            divergences += 1;
            if first.is_none() {
                first = Some((bits as u32, a, p, f));
            }
        }
    }
    (divergences, first)
}

/// The integer cross-check's scan of one octave: every 24-bit mantissa
/// `m` with `a = m * 2^-e`, `e = t + 23`, where the exact product
/// `255 * m * 2^-e` and its round-to-nearest-even f32 rounding floor to
/// different values. The floors and the rounding are integer arithmetic —
/// no floating point but the final `a` the record prints — which is what
/// makes the scan independent of the hardware multiply it cross-checks.
fn scan_octave(t: u32, out: &mut Vec<Witness>) {
    // t is one of the record's ten octave indices (0..10), so e fits an
    // i32, and every shift below casts a positive bounded value: e >= 23,
    // s >= 1 where it is used, 23 - k >= 15 (k <= 8) and k - 23 > 0 in the
    // branch that needs it.
    let e = t as i32 + 23;
    for m in (1u64 << 23)..(1u64 << 24) {
        let i = 255 * m;
        // p = i * 2^-e lies in [2^k, 2^(k+1)); k < -1 is p < 0.5, where
        // both floors are 0 and no crossing is possible.
        let k = (64 - i.leading_zeros() as i32) - 1 - e;
        if k < -1 {
            continue;
        }
        // s <= 0 is the exact product already representable in f32.
        let s = e + k - 23;
        if s <= 0 {
            continue;
        }
        let floor_exact = i >> (e as u32);
        // Round i * 2^-e's mantissa to nearest, ties to even.
        let q = i >> (s as u32);
        let r = i & ((1u64 << (s as u32)) - 1);
        let half = 1u64 << ((s - 1) as u32);
        let g = if r > half || (r == half && q & 1 == 1) {
            q + 1
        } else {
            q
        };
        // floor(g * 2^(k-23)); k <= 23 always holds for the octaves taken
        // (k <= 8), and the other branch is the record's scan's own shape.
        let floor_f32 = if k <= 23 {
            g >> ((23 - k) as u32)
        } else {
            g << ((k - 23) as u32)
        };
        if floor_f32 != floor_exact {
            out.push(Witness {
                octave: t,
                a: (m as f64) * 2f64.powi(-e),
                floor_exact,
                floor_f32,
            });
        }
    }
}

/// The self-test the record's scan ran before trusting its integer path:
/// seeded samples of the octaves, the integer rounding against the hardware
/// f32 multiply's rounding. Returns the mismatch count.
fn rounding_self_test() -> usize {
    // The LCG stands in for the record scan's seeded Python RNG: the
    // samples need not be the same draws, only seeded, independent of the
    // scan they test and fixed across runs.
    let mut state = 7u64;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        state
    };
    let mut mismatches = 0usize;
    for _ in 0..SELFTEST_SAMPLES {
        // The octave is a residue of 7 and s is positive where the shifts
        // use it, so the casts are of positive bounded values.
        let t = (next() % 7) as u32;
        let e = t as i32 + 23;
        let m = (1u64 << 23) | (next() & ((1u64 << 23) - 1));
        let i = 255 * m;
        let k = (64 - i.leading_zeros() as i32) - 1 - e;
        let s = e + k - 23;
        let pf = if s > 0 {
            let q = i >> (s as u32);
            let r = i & ((1u64 << (s as u32)) - 1);
            let half = 1u64 << ((s - 1) as u32);
            let g = if r > half || (r == half && q & 1 == 1) {
                q + 1
            } else {
                q
            };
            (g as f64) * 2f64.powi(k - 23)
        } else {
            (i as f64) * 2f64.powi(-e)
        };
        let a = (m as f64) * 2f64.powi(-e);
        // a is an exact f32 in these octaves, so the hardware product of
        // the two exact operands is the correctly-rounded product the
        // integer path simulated. Both sides are exact finite values, so
        // the bit patterns compare equal exactly when the values do —
        // the equality this self-test wants, as an integer comparison.
        let hardware = (a as f32) * 255.0f32;
        if pf.to_bits() != (hardware as f64).to_bits() {
            mismatches += 1;
        }
    }
    mismatches
}

/// Runs the four parts, prints the record's own lines, and fails on any
/// number that does not re-derive.
fn derive() -> Result<(), String> {
    let mut problems: Vec<String> = Vec::new();

    let (checked, divergences, first) = clamped_domain_scan();
    println!("clamped domain (0,1]: checked {checked}, divergences {divergences}");
    if checked != CLAMPED_CHECKED {
        problems.push(format!(
            "the clamped domain checked {checked}, the record says {CLAMPED_CHECKED}"
        ));
    }
    if divergences != CLAMPED_DIVERGENCES {
        problems.push(format!(
            "the clamped domain has {divergences} divergences, the record says {CLAMPED_DIVERGENCES}{}",
            match first {
                Some(bits) => format!(" (first at bits {bits:#010x})"),
                None => String::new(),
            }
        ));
    }

    let (control, first_witness) = control_band_scan();
    match first_witness {
        Some((bits, a, p, f)) => println!(
            "unclamped (1,2) control: divergences {control} bits {bits:#010x} a={a} pin={p} f32form={f}"
        ),
        None => println!("unclamped (1,2) control: divergences {control}"),
    }
    if control != CONTROL_DIVERGENCES {
        problems.push(format!(
            "the control band has {control} divergences, the record says {CONTROL_DIVERGENCES}"
        ));
    }
    match first_witness {
        Some((bits, _a, p, f)) => {
            if bits != CONTROL_FIRST_BITS || p != CONTROL_FIRST_PIN || f != CONTROL_FIRST_F32 {
                problems.push(format!(
                    "the control's first witness is bits {bits:#010x} pin {p} f32 {f}, the record says bits {CONTROL_FIRST_BITS:#010x} pin {CONTROL_FIRST_PIN} f32 {CONTROL_FIRST_F32}"
                ));
            }
        }
        None => problems.push(format!(
            "the control band found no first witness, the record's is bits {CONTROL_FIRST_BITS:#010x}"
        )),
    }

    for (a, want) in [
        (0.0f32, (0, 0)),
        (1.0, (255, 255)),
        (0.5, (127, 127)),
        (127.0 / 255.0, (127, 127)),
        (128.0 / 255.0, (128, 128)),
        (1.5, (255, 255)),
        (f32::NAN, (0, 0)),
        (-0.5, (0, 0)),
    ] {
        let c = a.clamp(0.0, 1.0);
        let pin = pin_form(c) & 0xff;
        let f32byte = f32_form(c) & 0xff;
        println!("chain alpha {a}: pin byte {pin}, f32form byte {f32byte}");
        if pin != want.0 || f32byte != want.1 {
            problems.push(format!(
                "chain alpha {a} answers pin {pin} f32 {f32byte}, the record says {} {}",
                want.0, want.1
            ));
        }
    }

    let mismatches = rounding_self_test();
    println!("self-test mismatches: {mismatches}");
    if mismatches != 0 {
        problems.push(format!(
            "the integer rounding self-test has {mismatches} mismatches, the record says 0"
        ));
    }

    let mut witnesses: Vec<Witness> = Vec::new();
    for t in 0..10u32 {
        scan_octave(t, &mut witnesses);
    }
    let outside = witnesses.iter().filter(|w| w.octave != 0).count();
    println!("integer scan witnesses t in [0,9]: {}", witnesses.len());
    if witnesses.len() as u64 != INTEGER_WITNESSES {
        problems.push(format!(
            "the integer scan found {} witnesses, the record says {INTEGER_WITNESSES}",
            witnesses.len()
        ));
    }
    if outside != 0 {
        problems.push(format!(
            "{outside} integer-scan witnesses sit outside (1, 2), the record's are all inside it"
        ));
    }
    match witnesses.first() {
        Some(w) => {
            let bits = (w.a as f32).to_bits();
            if bits != CONTROL_FIRST_BITS
                || w.floor_exact != CONTROL_FIRST_PIN as u64
                || w.floor_f32 != CONTROL_FIRST_F32 as u64
            {
                problems.push(format!(
                    "the integer scan's first witness is bits {bits:#010x} floors {} {}, the record says bits {CONTROL_FIRST_BITS:#010x} floors {CONTROL_FIRST_PIN} {CONTROL_FIRST_F32}",
                    w.floor_exact, w.floor_f32
                ));
            }
        }
        None => problems.push(
            "the integer scan found no witness, the record's first is bits 0x3f810101".into(),
        ),
    }

    if problems.is_empty() {
        println!("alpha-pack: the record's numbers re-derive");
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

/// The task's entry: `cargo xtask alpha-pack`.
pub(crate) fn run() -> ExitCode {
    match derive() {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("alpha-pack: {problem}");
            ExitCode::FAILURE
        }
    }
}
