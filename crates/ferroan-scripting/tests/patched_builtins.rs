// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The patched `builtins.txt` the engine compiles against (Q370, D167).
//!
//! `build.rs` copies the pinned SLua engine into `{OUT_DIR}/slua-patched`,
//! applies the seven `slua-patch/` diffs in `PATCH_FILES` order and then
//! appends `slua-patch/ossl-builtins.txt` and `slua-patch/ll-builtins.txt` to
//! the copy's own `builtins.txt`. That table is what the LSL compiler resolves a
//! call against, so it is the only thing that decides whether a script's call
//! compiles at all. Q370's whole compile surface is one line appended there: the
//! engine declares the three-argument `llTargetedEmail` alone, so the pin's
//! four-argument form did not compile in Ferroan while the pin compiles it
//! (`Defaults.cs` 4617-4622 at Pin10 `7dbaf74dd6`).
//!
//! `PATCH_FINGERPRINT` already refuses *any* edit to those files until the
//! constant is recomputed, so deleting the line or mis-typing it fails the build
//! before a test runs. What nothing held is **what the line says**. A declaration
//! recomputed around a wrong parameter list, a wrong parameter name or a wrong
//! return type would build, ship, and fail no test: no dispatch arm reads a lane
//! marker's `args` (the marker test holds the marker against the signature and
//! nothing else), the bodies' own tests feed hand-built `LaneArg` vectors
//! straight past the compiler, and no test compiles a script that makes the
//! call. This reads the table the build wrote and holds both forms against the
//! signatures the pin declares, so a spelling that compiles to the wrong
//! signature fails here.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

/// The patched table `build.rs` writes and the engine compiles against.
fn patched_builtins() -> String {
    let path = Path::new(env!("OUT_DIR")).join("slua-patched/builtins.txt");
    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "cannot read the patched builtins table at {}: {error}",
            path.display()
        )
    })
}

/// Every declaration of one LSL name in the table, in the table's order, with
/// the comment lines the patch files append excluded — those quote signatures
/// and are not declarations.
fn declarations_of(table: &str, name: &str) -> Vec<String> {
    table
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//"))
        .filter(|line| line.contains(&format!("{name}(")))
        .map(str::to_owned)
        .collect()
}

/// Both `llTargetedEmail` forms are in the table the engine compiles against,
/// each spelled as the pin declares it, and `llEmail` is there once from the
/// engine's own table and not from the row's append.
#[test]
fn the_patched_table_declares_both_targeted_email_forms_as_the_pin_spells_them() {
    let table = patched_builtins();

    // The engine declares the three-argument form at `builtins.txt` 502, and the
    // pin declares the four-argument one at `Defaults.cs` 4617-4622:
    // `VarType.Void`, then `Integer, String, String, String`, named
    // `target_type`, `address`, `subject`, `message`. Both spellings are held
    // whole and not by substring, so a parameter renamed, reordered or typed
    // differently fails here.
    let three = "void llTargetedEmail( integer target, string subject, string msg )";
    let four = "void llTargetedEmail( integer target_type, string address, string subject, string message )";
    let found = declarations_of(&table, "llTargetedEmail");
    assert_eq!(
        found.len(),
        2,
        "the patched table declares {} `llTargetedEmail` signatures and the pin has two: \
         {found:?}",
        found.len()
    );
    assert!(
        found.iter().any(|line| line == three),
        "the engine's own three-argument declaration is gone or mis-spelled; the table \
         carries {found:?}"
    );
    assert!(
        found.iter().any(|line| line == four),
        "the four-argument declaration Q370 appended is gone or mis-spelled; the table \
         carries {found:?}"
    );

    // `llEmail` resolves from the engine's table and not from the append, so
    // exactly one declaration: a second would be a name the table declares twice
    // for no reason the row's notice gives.
    let email = declarations_of(&table, "llEmail");
    assert_eq!(
        email.len(),
        1,
        "the table declares {} `llEmail` signatures and the engine declares one: {email:?}",
        email.len()
    );

    // The table read here is the one built from the file in the tree, so a stale
    // `OUT_DIR` fails on this rather than reporting the engine's own table as
    // though the append had landed.
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/slua-patch/ll-builtins.txt"
    ))
    .expect("slua-patch/ll-builtins.txt");
    assert!(
        source.lines().any(|line| line.trim() == four),
        "slua-patch/ll-builtins.txt does not carry the four-argument declaration the \
         patched table was built with"
    );
}
