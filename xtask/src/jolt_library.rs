// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The deterministic Jolt 5.7 library a `--physics jolt` live run overlays
//! (Q153a, Q153b).
//!
//! The library is not in this repository. What Git carries is the recipe, the
//! forced-include header and the record under
//! [`tools/jolt-native/linux-x64`](../../tools/jolt-native/README.md), and this
//! module is the harness's half of [D-Q153](../../docs/decisions/D-Q153-deterministic-joltc-5-7.md):
//! build it once per machine into a cache keyed by the recipe's own bytes, check
//! the bytes against the record before the region starts, and overlay the result
//! over the stock `libjoltc.so` the published region output carries. Pin10's
//! loader records only the JoltPhysics.Native package's files
//! (`JoltNative.cs` 149-159 at `7dbaf74dd6`) and refuses an unrecorded one
//! unless the region runs with `[Jolt] AllowUnrecordedNative = true`
//! (`JoltConfig.cs` 107, 238 and 510, `JoltScene.cs` 453), which is the key the
//! module's own refusal names for a build you made yourself.
//!
//! Three things here are checks rather than plumbing, and each names why.
//!
//! **The record is read from two files and the two must agree.** The recipe
//! holds `EXPECTED_SHA` and `EXPECTED_SIZE` and refuses its own output against
//! them; `PROVENANCE.txt` carries the same two numbers as a record. Reading
//! only one of them means a harness that checks a number nobody enforces, or a
//! number the harness cannot find; reading both and refusing a disagreement is
//! the drift guard the two witnesses exist for. Neither file's prose is parsed:
//! the script's two constants are anchored assignments at the start of a line,
//! and the record's pair is the one `SHA-256` line whose next line is a `Size`
//! line, because `PROVENANCE.txt` also quotes the stock package's hash in a
//! sentence and a first-match parse would take that one.
//!
//! **The cache key is the recipe's bytes, not its name.** A recipe edit changes
//! what the build produces, so a cache entry keyed by anything else would hand
//! back a library the edited recipe would refuse. The key is a SHA-256 over the
//! two recipe files with a length-prefixed framing, so a file whose content
//! contains another's name cannot collide with it, and the entry directory is
//! also the scratch directory the recipe writes into - the recipe's own output
//! name is the library's name, so a warm hit needs no copy and no move.
//!
//! **The overlay is checked on both sides of the copy.** The cache entry is
//! verified before it is copied and the published file is verified after, so a
//! truncated copy, a cache entry from another toolchain and a publish tree that
//! already held something else are each refused with the found and the recorded
//! hashes in one message. `Locate` (`JoltNative.cs` 236-243) checks
//! `runtimes/<rid>/native/` first and the flat copy beside the assemblies
//! second, and the harness publishes with `-r linux-x64`
//! ([`xtask/src/live.rs`](../src/live.rs), the `publish` call), which puts the
//! package's file in the output folder itself; a `runtimes/linux-x64/native/
//! libjoltc.so` would therefore win over the file this module overlays, so its
//! presence is a refusal rather than a file the harness steps over.
//!
//! Nothing here runs on a build that is not `--physics jolt`, and nothing here
//! is reached from `cargo xtask check`: the recipe fetches two pinned commits
//! and compiles Jolt, which is a run's work and not a gate's. The guards the
//! recipe makes over its own configure are probed by
//! [`xtask/src/jolt_native.rs`](../src/jolt_native.rs).
#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

/// The recipe folder, relative to the repository root.
const RECIPE_DIR: &str = "tools/jolt-native/linux-x64";
/// The two recipe files the cache key is taken over, in this order.
const RECIPE_KEY_FILES: [&str; 2] = ["build-deterministic.sh", "glibc-fmodf-symver.h"];
/// The recipe itself, which the cache entry directory also is.
const RECIPE_SCRIPT: &str = "build-deterministic.sh";
/// The record beside it.
const RECORD: &str = "PROVENANCE.txt";
/// The library's name, which is the recipe's own output name.
const LIBRARY: &str = "libjoltc.so";
/// The log the recipe's two streams go to inside the cache entry.
const BUILD_LOG: &str = "build.log";
/// The framing the cache key opens with.
const KEY_DOMAIN: &[u8] = b"ferroan-jolt-native-recipe-v1\0";
/// `live.jolt-native-bytes`: the cap on one file read off this path.
const NATIVE_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// `live.jolt-recipe-output`: the cap on the retained recipe log tail.
const RECIPE_OUTPUT_BYTES: u64 = 1024 * 1024;
/// The route every refusal on this path names.
const ROUTE: &str = "live --physics jolt";
/// The cache entry's directory name under the root, the recipe key.
const KEY_HEX_LEN: usize = 64;

/// The two numbers the record and the recipe both carry, and the only two the
/// harness checks a library against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Record {
    /// Lower-case hex, the shape `PROVENANCE.txt` carries. The C# loader prints
    /// upper-case hex (`JoltNative.cs` 248, `Convert.ToHexString`), so the
    /// harness's evidence check compares it with `eq_ignore_ascii_case`.
    pub sha256: String,
    /// Bytes.
    pub size: u64,
}

/// Read at most `NATIVE_FILE_BYTES` from `path`, refusing an over-length file
/// through `live.jolt-native-bytes` before its bytes are retained.
fn read_capped(path: &Path) -> Result<Vec<u8>, String> {
    let file =
        File::open(path).map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(NATIVE_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > NATIVE_FILE_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::LIVE_JOLT_NATIVE_BYTES,
            ferroan_diag::Kind::Hard,
            NATIVE_FILE_BYTES,
            bytes.len() as u64,
            ROUTE,
        );
        return Err(format!(
            "{} exceeds {} ({NATIVE_FILE_BYTES} bytes)",
            path.display(),
            ferroan_diag::LIVE_JOLT_NATIVE_BYTES
        ));
    }
    Ok(bytes)
}

/// The SHA-256 and the length of `path`, charging the budget before each chunk
/// is hashed so an over-length file is refused rather than hashed in part.
fn sha256_and_size(path: &Path) -> Result<(String, u64), String> {
    let mut file =
        File::open(path).map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut chunk = [0u8; 8192];
    let mut total = 0u64;
    loop {
        let read = file
            .read(&mut chunk)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        let read = read as u64;
        if total.saturating_add(read) > NATIVE_FILE_BYTES {
            ferroan_diag::refuse(
                ferroan_diag::LIVE_JOLT_NATIVE_BYTES,
                ferroan_diag::Kind::Hard,
                NATIVE_FILE_BYTES,
                total.saturating_add(read),
                ROUTE,
            );
            return Err(format!(
                "{} exceeds {} ({NATIVE_FILE_BYTES} bytes)",
                path.display(),
                ferroan_diag::LIVE_JOLT_NATIVE_BYTES
            ));
        }
        total += read;
        hasher.update(&chunk[..read as usize]);
    }
    Ok((hex(&hasher.finalize()), total))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 15) as usize] as char);
    }
    out
}

/// The record's two numbers, read from `PROVENANCE.txt` and from the recipe's
/// own two constants, and refused when the two disagree.
pub(crate) fn record(repo: &Path) -> Result<Record, String> {
    let provenance_path = repo.join(RECIPE_DIR).join(RECORD);
    let provenance = read_capped(&provenance_path)?;
    let provenance = String::from_utf8(provenance)
        .map_err(|_| format!("{} is not utf-8", provenance_path.display()))?;
    let from_provenance = parse_provenance(&provenance)?;
    let recipe_path = repo.join(RECIPE_DIR).join(RECIPE_SCRIPT);
    let recipe = read_capped(&recipe_path)?;
    let recipe =
        String::from_utf8(recipe).map_err(|_| format!("{} is not utf-8", recipe_path.display()))?;
    let from_recipe = Record {
        sha256: anchored_constant(&recipe, "EXPECTED_SHA", KEY_HEX_LEN)?,
        size: anchored_constant(&recipe, "EXPECTED_SIZE", 0)?
            .parse()
            .map_err(|_| {
                format!("{RECIPE_SCRIPT} carries an EXPECTED_SIZE that is not a number")
            })?,
    };
    if from_provenance != from_recipe {
        return Err(format!(
            "the Jolt native record disagrees with itself: {} carries sha256 {} at {} bytes and {} carries sha256 {} at {} bytes; the harness will not check a library against two records that differ",
            RECORD,
            from_provenance.sha256,
            from_provenance.size,
            RECIPE_SCRIPT,
            from_recipe.sha256,
            from_recipe.size,
        ));
    }
    Ok(from_recipe)
}

/// The one `SHA-256` line whose next line is a `Size` line. `PROVENANCE.txt`
/// also quotes the stock package's hash inside a sentence and on a line of its
/// own, so a first match is the wrong number and the adjacency is what tells
/// the record's pair from the package's.
fn parse_provenance(text: &str) -> Result<Record, String> {
    let mut found: Option<Record> = None;
    let mut pairs = 0;
    let lines: Vec<&str> = text.lines().collect();
    for window in lines.windows(2) {
        let (sha_line, size_line) = (window[0], window[1]);
        let mut sha_tokens = sha_line.split_whitespace();
        let mut size_tokens = size_line.split_whitespace();
        if sha_tokens.next() != Some("SHA-256") || size_tokens.next() != Some("Size") {
            continue;
        }
        // The record's line is exactly `SHA-256 <64 hex>`; a prose line that
        // opens with the token and carries more is not it, and is not counted
        // as a pair either, so one such line beside the real pair still reads.
        let Some(hash) = sha_tokens.next() else {
            continue;
        };
        if sha_tokens.next().is_some()
            || hash.len() != KEY_HEX_LEN
            || !hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            continue;
        }
        let Some(bytes) = size_tokens.next() else {
            continue;
        };
        if size_tokens.next() != Some("bytes") || size_tokens.next().is_some() {
            return Err(format!(
                "{RECORD} carries a Size line that is not `Size <bytes>`: {size_line}"
            ));
        }
        pairs += 1;
        if found.is_some() {
            continue;
        }
        found = Some(Record {
            sha256: hash.to_ascii_lowercase(),
            size: bytes
                .parse()
                .map_err(|_| format!("{RECORD} carries a Size that is not a number: {bytes}"))?,
        });
    }
    if pairs == 0 {
        return Err(format!(
            "{RECORD} carries no `SHA-256` line beside a `Size` line, so there is no record to check a library against"
        ));
    }
    if pairs > 1 {
        return Err(format!(
            "{RECORD} carries {pairs} `SHA-256` lines beside a `Size` line, so the record is not the one pair this reads"
        ));
    }
    found.ok_or_else(|| format!("{RECORD} carries no record"))
}

/// The value of a `NAME=value` assignment at the start of one line, which is
/// the shape the recipe's two constants have. `min_len` is the length a
/// non-numeric constant must have; `0` asks for digits only.
fn anchored_constant(text: &str, name: &str, min_len: usize) -> Result<String, String> {
    let prefix = format!("{name}=");
    let mut found: Option<String> = None;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix(&prefix) else {
            continue;
        };
        if found.is_some() {
            return Err(format!(
                "{RECIPE_SCRIPT} carries more than one {name}= assignment, so the record is not the one constant this reads"
            ));
        }
        let value = rest.trim();
        if min_len == 0 {
            if value.parse::<u64>().is_err() {
                return Err(format!(
                    "{RECIPE_SCRIPT} carries {name}={value}, which is not a number"
                ));
            }
        } else if value.len() != min_len || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "{RECIPE_SCRIPT} carries {name}={value}, which is not {min_len} hex digits"
            ));
        }
        found = Some(value.to_string());
    }
    found.ok_or_else(|| format!("{RECIPE_SCRIPT} carries no {name}= assignment"))
}

/// The cache entry's key: a SHA-256 over the recipe's two files, each framed by
/// its path and its length so no content can imitate another file's boundary.
fn recipe_key(repo: &Path) -> Result<String, String> {
    let mut digest = Sha256::new();
    digest.update(KEY_DOMAIN);
    for name in RECIPE_KEY_FILES {
        let relative = format!("{RECIPE_DIR}/{name}");
        let bytes = read_capped(&repo.join(&relative))?;
        digest.update(relative.as_bytes());
        digest.update([0]);
        digest.update(format!("{}\u{0}", bytes.len()).as_bytes());
        digest.update(&bytes);
        digest.update([0]);
    }
    Ok(hex(&digest.finalize()))
}

/// The cache root, in the order the three sources are tried. A root that is set
/// but not absolute is refused through `live.jolt-cache-root` rather than
/// resolved against the run's working directory.
pub(crate) fn cache_root() -> Result<PathBuf, String> {
    resolve_cache_root(
        set("FERROAN_JOLT_NATIVE_CACHE"),
        set("CARGO_TARGET_DIR"),
        set("XDG_CACHE_HOME"),
        set("HOME"),
    )
}

/// One of the four environment values, with an empty value counting as unset.
fn set(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

/// The four values `cache_root` reads, resolved. It takes them as arguments so
/// a test can drive it without writing the process environment, which every
/// other test in the crate is reading at the same time.
fn resolve_cache_root(
    cache: Option<OsString>,
    target: Option<OsString>,
    xdg: Option<OsString>,
    home: Option<OsString>,
) -> Result<PathBuf, String> {
    if let Some(value) = cache {
        return absolute("FERROAN_JOLT_NATIVE_CACHE", value);
    }
    if let Some(value) = target {
        let path = PathBuf::from(&value);
        if path.is_absolute()
            && let Some(parent) = path.parent()
        {
            return Ok(parent.join("jolt-native"));
        }
    }
    match xdg.or(home) {
        Some(base) if PathBuf::from(&base).is_absolute() => {
            Ok(PathBuf::from(base).join("ferroan").join("jolt-native"))
        }
        _ => Err(broken_root(
            "no absolute cache root: set FERROAN_JOLT_NATIVE_CACHE to an absolute path on the build disk",
        )),
    }
}

fn absolute(name: &str, value: OsString) -> Result<PathBuf, String> {
    let path = PathBuf::from(&value);
    if path.is_absolute() && path.to_str().is_some() {
        return Ok(path);
    }
    Err(broken_root(&format!(
        "{name} is set to a value that is not an absolute UTF-8 path; unset it or give an absolute path, because the recipe writes a library and its build tree into that root"
    )))
}

fn broken_root(message: &str) -> String {
    ferroan_diag::refuse(
        ferroan_diag::LIVE_JOLT_CACHE_ROOT,
        ferroan_diag::Kind::Hard,
        1,
        1,
        ROUTE,
    );
    message.to_string()
}

/// The cache entry's directory: the root, the recipe key, and nothing else. It
/// is also the scratch directory the recipe is given, because the recipe writes
/// its library to `<scratch>/libjoltc.so` and a warm hit is then a file that is
/// already there.
fn cache_entry(repo: &Path) -> Result<(PathBuf, PathBuf, Record), String> {
    let record = record(repo)?;
    let key = recipe_key(repo)?;
    let root = cache_root()?;
    let dir = root.join(&key);
    let library = dir.join(LIBRARY);
    Ok((dir, library, record))
}

/// Build the library when the cache does not hold it, verify it against the
/// record either way, and return its path. One run of the recipe per machine
/// per recipe: a warm hit reads one file and hashes it.
pub(crate) fn ensure_library(repo: &Path) -> Result<PathBuf, String> {
    let (dir, library, record) = cache_entry(repo)?;
    if library.is_file() {
        let (sha, size) = sha256_and_size(&library)?;
        if sha == record.sha256 && size == record.size {
            println!(
                "jolt: reusing the cached library {} (recipe {})",
                library.display(),
                &sha[..12]
            );
            return Ok(library);
        }
        println!(
            "jolt: the cached library {} is not the record (found sha256 {sha} at {size} bytes, recorded sha256 {} at {} bytes); removing it and rebuilding",
            library.display(),
            record.sha256,
            record.size,
        );
        fs::remove_file(&library)
            .map_err(|error| format!("could not remove {}: {error}", library.display()))?;
    }
    fs::create_dir_all(&dir)
        .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    let log_path = dir.join(BUILD_LOG);
    let log = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)
        .map_err(|error| format!("could not open {}: {error}", log_path.display()))?;
    let out = log
        .try_clone()
        .map_err(|error| format!("could not clone {}: {error}", log_path.display()))?;
    let script = repo.join(RECIPE_DIR).join(RECIPE_SCRIPT);
    println!(
        "jolt: building the library from {} into {}",
        script.display(),
        dir.display()
    );
    let status = Command::new("bash")
        .arg(&script)
        .arg(&dir)
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(log))
        .status()
        .map_err(|error| format!("could not run bash {}: {error}", script.display()))?;
    if !status.success() {
        return Err(format!(
            "the Jolt native recipe failed for {} (exit {status:?}); its log is {}\n{}",
            dir.display(),
            log_path.display(),
            recipe_tail(&log_path),
        ));
    }
    verify(&library, &record)?;
    Ok(library)
}

/// The last `RECIPE_OUTPUT_BYTES` of a log file on a UTF-8 boundary, which is
/// what a refusal keeps and what `live.jolt-recipe-output` bounds.
fn recipe_tail(path: &Path) -> String {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(_) => return String::new(),
    };
    let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let skip = len.saturating_sub(RECIPE_OUTPUT_BYTES);
    if skip > 0 {
        // The build wrote more than a refusal keeps. The whole log is on disk
        // in the cache entry and the recipe's own message is in it; this
        // reports what the refusal gave up, the way every other bound on this
        // path reports. A recorded cold build's log is 35,894 bytes, so nothing
        // here fires on a run that succeeded.
        ferroan_diag::drop_bound(
            ferroan_diag::LIVE_JOLT_RECIPE_OUTPUT,
            ferroan_diag::Kind::Hard,
            RECIPE_OUTPUT_BYTES,
            len,
            ROUTE,
        );
    }
    if skip > 0 && file.seek(SeekFrom::Start(skip)).is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    if file
        .take(RECIPE_OUTPUT_BYTES)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return String::new();
    }
    let mut start = 0;
    while start < bytes.len() && (bytes[start] & 0xC0) == 0x80 {
        start += 1;
    }
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

/// Refuse unless `path` is the recorded library, with the found and the
/// recorded hashes in one message.
pub(crate) fn verify(path: &Path, record: &Record) -> Result<(), String> {
    let (sha, size) = sha256_and_size(path)?;
    if sha == record.sha256 && size == record.size {
        return Ok(());
    }
    Err(format!(
        "{} is not the recorded Jolt library: found sha256 {sha} at {size} bytes, recorded sha256 {} at {} bytes ({} and {})",
        path.display(),
        record.sha256,
        record.size,
        RECORD,
        RECIPE_SCRIPT,
    ))
}

/// Overlay the built library over the published region output's `libjoltc.so`,
/// checking the record on both sides of the copy, and refuse a
/// `runtimes/linux-x64/native/` copy that `Locate` would take first.
pub(crate) fn overlay(publish: &Path, library: &Path, record: &Record) -> Result<PathBuf, String> {
    let under_runtimes = publish
        .join("runtimes")
        .join("linux-x64")
        .join("native")
        .join(LIBRARY);
    if under_runtimes.is_file() {
        return Err(format!(
            "{} exists, so the region would load it ahead of the overlaid file {}; the overlay cannot prove which one the region runs. Remove it and re-publish, or overlay it too",
            under_runtimes.display(),
            publish.join(LIBRARY).display(),
        ));
    }
    verify(library, record)?;
    let dest = publish.join(LIBRARY);
    let before = match sha256_and_size(&dest) {
        Ok((sha, size)) => format!("sha256 {sha} at {size} bytes"),
        // The error's own words rather than "no file": a destination that is
        // missing, one over `live.jolt-native-bytes` and one that cannot be read
        // are three different refusals. Either way the copy is verified against
        // the record after it, so this line describes and does not decide.
        Err(error) => format!("not a readable file - {error}"),
    };
    fs::copy(library, &dest).map_err(|error| {
        format!(
            "could not copy {} to {}: {error}",
            library.display(),
            dest.display()
        )
    })?;
    verify(&dest, record)?;
    println!(
        "jolt: overlaid {} over the published region output, which held {before}",
        dest.display()
    );
    Ok(dest)
}

/// The whole of what a `--physics jolt` run needs from this module: the library
/// built or reused, and overlaid over the published region output.
///
/// The publish directory is checked before the recipe runs. A cold recipe is
/// minutes of work and a download of two pinned commits, and a run whose region
/// server was never published would otherwise pay for both and then fail at the
/// copy, which is the one failure here no build can fix.
pub(crate) fn overlay_for_run(repo: &Path, publish: &Path) -> Result<(), String> {
    if !publish.is_dir() {
        return Err(format!(
            "{} is not a directory, so there is no published region output to overlay; run cargo xtask live build first",
            publish.display()
        ));
    }
    let record = record(repo)?;
    let library = ensure_library(repo)?;
    overlay(publish, &library, &record)?;
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;

    /// The record this repository carries, read from the two committed files
    /// rather than written into the test: the parser is proved on the real
    /// `PROVENANCE.txt` and the real recipe, and the two witnesses' agreement is
    /// the assertion.
    #[test]
    fn the_committed_record_is_the_one_pair_and_the_recipe_agrees() {
        let repo = crate::repo_root();
        let parsed = record(&repo).expect("the committed record parses");
        assert_eq!(
            parsed.sha256,
            "3afbf34508d824a2272658b17b8ec58a5b95b3721812972714124ed40ae8aee5"
        );
        assert_eq!(parsed.size, 2709968);
        assert_eq!(parsed.sha256.len(), KEY_HEX_LEN);
    }

    /// The parser takes the pair at the foot of the record and not the stock
    /// package's hash, which `PROVENANCE.txt` quotes in prose and on a line of
    /// its own at 34.
    #[test]
    fn the_provenance_parser_takes_the_pair_and_not_the_package_hash() {
        let stock = "1ACCF71DC32C4125C161C989AF26D1EDAC9C8361AD7B3DA0EF23B55EC5D43232";
        let text = format!(
            "Pin10 records its own hash:\nSHA-256 {stock}\n(JoltNative.cs 152 at 7dbaf74dd6)\n\nSHA-256 and the script's check at the end fails; that is the check saying the\nbytes are not the recorded ones.\n\nSHA-256 3afbf34508d824a2272658b17b8ec58a5b95b3721812972714124ed40ae8aee5\nSize   2709968 bytes\n"
        );
        let parsed = parse_provenance(&text).expect("the pair");
        assert_eq!(
            parsed.sha256,
            "3afbf34508d824a2272658b17b8ec58a5b95b3721812972714124ed40ae8aee5"
        );
        assert_eq!(parsed.size, 2709968);

        // The stock hash is upper-case in the file and is not the pair, so the
        // parsed number is neither of them.
        assert_ne!(parsed.sha256, stock.to_ascii_lowercase());

        // Two pairs are not a record, and neither is no pair.
        let pair = |hash: &str, size: &str| format!("SHA-256 {hash}\nSize   {size} bytes\n");
        let a = "a".repeat(KEY_HEX_LEN);
        let b = "b".repeat(KEY_HEX_LEN);
        assert!(parse_provenance(&format!("{}{}", pair(&a, "1"), pair(&b, "2"))).is_err());
        assert!(parse_provenance("SHA-256 aaaa\n").is_err());
        assert!(parse_provenance("SHA-256 aaaa\nSize   big bytes\n").is_err());
        // A prose line that opens with the token is not counted as a pair.
        assert!(
            parse_provenance(&format!(
                "SHA-256 and the script's check fails\n{}\n",
                pair(&a, "1")
            ))
            .is_ok()
        );
    }

    #[test]
    fn the_recipe_constants_are_anchored_and_unique() {
        let hash = "3afbf34508d824a2272658b17b8ec58a5b95b3721812972714124ed40ae8aee5";
        let text = format!(
            "# comment EXPECTED_SHA=cccc\nEXPECTED_SHA={hash}\nEXPECTED_SIZE=2709968\nprintln!(\"recorded $EXPECTED_SHA, size $EXPECTED_SIZE.\")\n"
        );
        assert_eq!(
            anchored_constant(&text, "EXPECTED_SHA", KEY_HEX_LEN).expect("hex"),
            hash
        );
        assert_eq!(
            anchored_constant(&text, "EXPECTED_SIZE", 0).expect("digits"),
            "2709968"
        );
        // A constant inside a comment, a short value, a second assignment and a
        // non-numeric size are each refused.
        assert!(anchored_constant("# EXPECTED_SHA=cccc\n", "EXPECTED_SHA", KEY_HEX_LEN).is_err());
        assert!(anchored_constant("EXPECTED_SHA=abcd\n", "EXPECTED_SHA", KEY_HEX_LEN).is_err());
        assert!(
            anchored_constant(
                &format!("EXPECTED_SHA={hash}\nEXPECTED_SHA={hash}\n"),
                "EXPECTED_SHA",
                KEY_HEX_LEN
            )
            .is_err()
        );
        assert!(anchored_constant("EXPECTED_SIZE=big\n", "EXPECTED_SIZE", 0).is_err());
    }

    #[test]
    fn the_record_refuses_two_witnesses_that_disagree() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q153a-record");
        let repo = dir.path();
        fs::create_dir_all(repo.join(RECIPE_DIR)).expect("dirs");
        let hash = "3afbf34508d824a2272658b17b8ec58a5b95b3721812972714124ed40ae8aee5";
        let other = "1accf71dc32c4125c161c989af26d1edac9c8361ad7b3da0ef23b55ec5d43232";
        fs::write(
            repo.join(RECIPE_DIR).join(RECORD),
            format!("SHA-256 {hash}\nSize   2709968 bytes\n"),
        )
        .expect("write");
        fs::write(
            repo.join(RECIPE_DIR).join(RECIPE_SCRIPT),
            format!("EXPECTED_SHA={other}\nEXPECTED_SIZE=2709968\n"),
        )
        .expect("write");
        let error = record(repo).expect_err("a disagreeing record is refused");
        assert!(
            error.contains(RECORD) && error.contains(RECIPE_SCRIPT),
            "{error}"
        );
        assert!(error.contains(hash) && error.contains(other), "{error}");
    }

    #[test]
    fn the_cache_key_frames_each_file_and_moves_with_its_bytes() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q153a-key");
        let repo = dir.path();
        fs::create_dir_all(repo.join(RECIPE_DIR)).expect("dirs");
        for name in RECIPE_KEY_FILES {
            fs::write(repo.join(RECIPE_DIR).join(name), b"one").expect("write");
        }
        let first = recipe_key(repo).expect("key");
        assert_eq!(first.len(), KEY_HEX_LEN);
        // The same bytes under the same names key the same.
        assert_eq!(recipe_key(repo).expect("key"), first);
        // A header edit changes the key, which is the point of keying the cache
        // by the recipe and not by its name.
        fs::write(repo.join(RECIPE_DIR).join(RECIPE_KEY_FILES[1]), b"two").expect("write");
        let second = recipe_key(repo).expect("key");
        assert_ne!(second, first);
        // Swapping the two files' contents between the two names keys
        // differently, so the framing carries the path and not only the bytes.
        fs::write(repo.join(RECIPE_DIR).join(RECIPE_KEY_FILES[0]), b"two").expect("write");
        fs::write(repo.join(RECIPE_DIR).join(RECIPE_KEY_FILES[1]), b"one").expect("write");
        assert_ne!(recipe_key(repo).expect("key"), first);
    }

    #[test]
    fn the_verifier_accepts_the_record_and_refuses_one_changed_byte() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q153a-verify");
        let mut bytes = vec![0u8; 4096];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }
        let record = record_for(&bytes);
        let good = dir.path().join(LIBRARY);
        fs::write(&good, &bytes).expect("write");
        verify(&good, &record).expect("the recorded file verifies");

        // One changed byte in the middle, so the length is still the record's
        // and only the hash differs.
        let mut changed = bytes.clone();
        let middle = changed.len() / 2;
        changed[middle] ^= 0x01;
        let bad = dir.path().join("changed.so");
        fs::write(&bad, &changed).expect("write");
        let error = verify(&bad, &record).expect_err("one changed byte is refused");
        assert!(
            error.contains(&hex(&Sha256::digest(&changed))),
            "the refusal must carry the found hash: {error}"
        );
        assert!(
            error.contains(&record.sha256),
            "the refusal must carry the recorded hash: {error}"
        );
        assert!(error.contains(&record.size.to_string()), "{error}");

        // One byte shorter, which the size half of the record catches on its own.
        let short = dir.path().join("short.so");
        fs::write(&short, &bytes[..bytes.len() - 1]).expect("write");
        let error = verify(&short, &record).expect_err("a short file is refused");
        assert!(error.contains(&record.sha256), "{error}");
        assert!(
            error.contains("2709968") || error.contains(&record.size.to_string()),
            "{error}"
        );
    }

    #[test]
    fn the_verifier_refuses_an_over_length_file_through_its_limit_id() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q153a-cap");
        let path = dir.path().join("huge.so");
        let mut file = File::create(&path).expect("create");
        // One byte past the cap, written as a sparse hole so the test costs no
        // memory; the read still sees the length.
        file.seek(SeekFrom::Start(NATIVE_FILE_BYTES + 1))
            .expect("seek");
        file.write_all(&[0]).expect("write");
        drop(file);
        let error = sha256_and_size(&path).expect_err("an over-length file is refused");
        assert!(
            error.contains(ferroan_diag::LIVE_JOLT_NATIVE_BYTES),
            "{error}"
        );
    }

    #[test]
    fn the_overlay_refuses_a_runtimes_copy_it_cannot_prove() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q153a-overlay");
        let publish = dir.path().join("publish");
        let nested = publish.join("runtimes").join("linux-x64").join("native");
        fs::create_dir_all(&nested).expect("dirs");
        fs::write(nested.join(LIBRARY), b"stock").expect("write");
        let bytes = vec![7u8; 64];
        let record = record_for(&bytes);
        let library = dir.path().join("built.so");
        fs::write(&library, &bytes).expect("write");
        let error = overlay(&publish, &library, &record).expect_err("the nested copy wins");
        assert!(error.contains("runtimes/linux-x64/native"), "{error}");
        // With it gone the overlay lands, and the published file verifies.
        fs::remove_file(nested.join(LIBRARY)).expect("remove");
        let dest = overlay(&publish, &library, &record).expect("overlay");
        assert_eq!(dest, publish.join(LIBRARY));
        assert_eq!(fs::read(&dest).expect("read"), bytes);
        // A library that is not the record is refused before the copy.
        let wrong = dir.path().join("wrong.so");
        fs::write(&wrong, vec![8u8; 64]).expect("write");
        assert!(overlay(&publish, &wrong, &record).is_err());
    }

    #[test]
    fn the_recipe_tail_keeps_the_end_on_a_character_boundary() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q153a-tail");
        let path = dir.path().join(BUILD_LOG);
        let mut text = String::new();
        for _ in 0..400 {
            text.push_str("0123456789 ");
        }
        text.push('\u{e9}');
        text.push_str("the last line\n");
        fs::write(&path, text.as_bytes()).expect("write");
        let tail = recipe_tail(&path);
        assert!(tail.ends_with("the last line\n"), "{tail}");
        // An absent log is an empty tail, not a panic.
        assert_eq!(recipe_tail(&dir.path().join("absent.log")), "");
    }

    #[test]
    fn the_cache_root_resolution_reads_the_four_sources_in_order() {
        let absolute_cache = OsString::from("/mnt/example/jolt-cache");
        assert_eq!(
            resolve_cache_root(
                Some(absolute_cache.clone()),
                Some(OsString::from("/mnt/example/target")),
                Some(OsString::from("/home/example/.cache")),
                Some(OsString::from("/home/example")),
            )
            .expect("the explicit root wins"),
            PathBuf::from("/mnt/example/jolt-cache")
        );
        // An explicit but relative root is refused rather than resolved against
        // the run's working directory.
        let error = resolve_cache_root(
            Some(OsString::from("jolt-cache")),
            None,
            None,
            Some(OsString::from("/home/example")),
        )
        .expect_err("a relative root is refused");
        assert!(error.contains("FERROAN_JOLT_NATIVE_CACHE"), "{error}");
        // Without it, the cargo target directory's parent carries the cache.
        assert_eq!(
            resolve_cache_root(
                None,
                Some(OsString::from("/mnt/example/target")),
                Some(OsString::from("/home/example/.cache")),
                None,
            )
            .expect("the target parent"),
            PathBuf::from("/mnt/example/jolt-native")
        );
        // Then the XDG cache home, then HOME.
        assert_eq!(
            resolve_cache_root(
                None,
                None,
                Some(OsString::from("/home/example/.cache")),
                None
            )
            .expect("xdg"),
            PathBuf::from("/home/example/.cache/ferroan/jolt-native")
        );
        assert_eq!(
            resolve_cache_root(None, None, None, Some(OsString::from("/home/example")))
                .expect("home"),
            PathBuf::from("/home/example/ferroan/jolt-native")
        );
        // And nothing absolute at all is refused through its own id.
        let error = resolve_cache_root(None, None, None, None).expect_err("no root");
        assert!(error.contains("FERROAN_JOLT_NATIVE_CACHE"), "{error}");
    }

    /// A record whose two numbers are computed from bytes the test holds, so a
    /// changed-byte case changes a real library's shape and not a toy's.
    fn record_for(bytes: &[u8]) -> Record {
        Record {
            sha256: hex(&Sha256::digest(bytes)),
            size: bytes.len() as u64,
        }
    }
}
