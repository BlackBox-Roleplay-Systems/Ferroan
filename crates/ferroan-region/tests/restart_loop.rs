// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q819: the region's restart loop, counted over twenty-one starts.
//!
//! The row asks for one test that counts what a stop leaves before and after
//! over at least twenty restarts, with memory and handles level. This is that
//! test, at the frame level: a real [`TerrainFrame`] on its own threads, the two
//! listeners the region binds, and one login session's secrets in the
//! process-wide redaction list, started and stopped twenty-one times through
//! [`run_starts`](ferroan_region::region_restart::run_starts), the loop the
//! region binary runs.
//!
//! # What is counted, and what is not
//!
//! Counted, from the process's own `/proc/self` and from the crates that hold
//! the state:
//!
//! - **Threads** — `/proc/self/task`, which is where every thread a start
//!   of this frame puts in the process shows up, and leaves again:
//!   `ferroan-scene`, the frame thread
//!   (`crates/ferroan-scene/src/frame/scene_open.rs` 493-509);
//!   `ferroan-physics`, the Jolt worker
//!   (`crates/ferroan-scene/src/frame/run.rs` 307); `ferroan-script`
//!   (`crates/ferroan-scripting/src/thread.rs` 180); `ferroan-sim-sta`, the
//!   stats reporter, whose `comm` entry the kernel truncates at fifteen
//!   characters (`crates/ferroan-scene/src/sim_stats.rs` 489); and Jolt's
//!   job-system pool, `Worker 1` upwards, whose worker count follows the
//!   machine and not this row. A start that added no thread would leave the
//!   count level and the assertion below would pass on a count that never
//!   moved, so `one_start` requires the count to rise over the baseline while
//!   the frame answers.
//! - **Open descriptors** — `/proc/self/fd`, which covers the sockets, the log
//!   file, the store's connections and any temporary file a start left open.
//! - **Open temporary files** — the descriptors above whose target is under
//!   `std::env::temp_dir()`. This counts *this process's* descriptors, so it
//!   does not race another lane's files in the same directory; a census of the
//!   directory itself would, and this machine carries other lanes.
//! - **Stranded session secrets** — `ferroan_log::secret_count()`. The list is
//!   process-wide and bounded, and a start that leaves its sessions' secrets in
//!   it stops redacting new ones once the bound is reached, so a level count is
//!   the witness that the credentials leak the module doc names did not happen.
//! - **Resident set** — `VmRSS` from `/proc/self/status`, bounded rather than
//!   equated, for the reason below.
//!
//! Not counted, and why:
//!
//! - **Native Jolt and SLua object counts.** Neither crate exposes a readout of
//!   its live native objects, and adding one would mean a new public surface in
//!   the two crates the row names as the only ones allowed native code. What
//!   witnesses them here is indirect and stated as such: the SLua environment is
//!   owned by the script thread and freed by `ferroan_executor_close` when that
//!   thread's locals drop, and the Jolt engine is owned by the physics worker,
//!   which leaves on its own once the frame's last handle drops — so the thread
//!   count above is the countable proxy for both, and an engine that leaked
//!   would show as a thread that never leaves.
//! - **The region's own heap.** RSS is the allocator's and not the region's: a
//!   freed frame's pages stay in the arena. The resident-set assertion is
//!   therefore a bound on the whole process and not an equality, and the bound
//!   is printed in the failure message rather than hidden in a constant.
//! - **A whole region.** `serve` binds the region's listeners and the live
//!   harness drives it as a subprocess, so twenty-one whole regions are not a
//!   test this file can run. The frame is the largest piece of a region that
//!   starts and stops in-process today; the rest of the stop is enumerated in
//!   `ferroan_region::region_restart`'s module doc, and the parts that do not
//!   hold are proposed as the split in `docs/found/Q819.md`.
//!
//! The whole file is Linux-only, and the reason is the census and not the
//! frame: all three `/proc` reads above degrade to an empty or a zero answer
//! rather than to an error — `read_dir` failing gives `unwrap_or(0)` for the
//! threads and an empty vector for the descriptors, and `resident_kib` returns
//! 0 — so on the other runners the four counted items would all read zero
//! before and after and the level assertion would pass on a count that
//! witnessed nothing. The shape is the one
//! `crates/ferroan-scripting/tests/archive_space.rs` documents: it gates the
//! same way and says why. The loop itself is not Linux-only —
//! `ferroan_region::region_restart`'s four unit tests carry it on every
//! runner, and neither `crates/ferroan-log`'s nor `crates/ferroan-diag`'s test
//! reads `/proc`.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ferroan_region::region_restart::{self, RegionEnd};
use ferroan_scene::TerrainFrame;

/// The row asks for at least twenty restarts in one test. Twenty-one starts is
/// twenty restarts and the first one.
const GENERATIONS: usize = 21;

/// How long the one wait at the end of the test gives the process's own counts
/// to come back to the level they held before the first start. The physics worker
/// is detached when the frame's last handle drops — `ferroan-physics`'s
/// `thread.rs` says so at `impl Drop for Physics`, and `frame/run.rs` at the one
/// place that starts it — so it leaves on its own a few scheduler turns later and
/// the count is not level at the instant the frame is dropped. This bound is what
/// the claim rests on: a worker that has not finished inside it fails the test on
/// the count, and the count says which one.
const SETTLE: Duration = Duration::from_secs(10);

/// How often the settle poll reads the counts.
const POLL: Duration = Duration::from_millis(20);

/// The resident-set bound the last generation is held to, in kibibytes. The
/// region's own heap is not readable from here, so this is the whole process's
/// resident set against the first generation's.
const RSS_SLACK_KIB: usize = 64 * 1024;

/// The four counts that must come back to the level they started at. The
/// resident set is not one of them: it is bounded on its own, below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Handles {
    threads: usize,
    descriptors: usize,
    temporary_descriptors: usize,
    secrets: usize,
}

impl Handles {
    /// The count that is out of level, for the failure message.
    fn out_of_level(&self, want: &Self) -> Option<(&'static str, usize, usize)> {
        [
            ("threads", self.threads, want.threads),
            ("descriptors", self.descriptors, want.descriptors),
            (
                "temporary descriptors",
                self.temporary_descriptors,
                want.temporary_descriptors,
            ),
            ("session secrets", self.secrets, want.secrets),
        ]
        .into_iter()
        .find(|(_, got, expected)| got != expected)
    }
}

/// One reading of the process's own state. Every reading opens one descriptor
/// for the directory it reads, so the descriptor count always includes it and
/// the comparison is between like.
fn take() -> (Handles, usize) {
    let descriptors = read_links("/proc/self/fd");
    let temporary = std::env::temp_dir().to_string_lossy().into_owned();
    (
        Handles {
            threads: std::fs::read_dir("/proc/self/task")
                .map(|dir| dir.count())
                .unwrap_or(0),
            descriptors: descriptors.len(),
            temporary_descriptors: descriptors
                .iter()
                .filter(|target| target.starts_with(&temporary))
                .count(),
            secrets: ferroan_log::secret_count(),
        },
        resident_kib(),
    )
}

fn read_links(path: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let Ok(dir) = std::fs::read_dir(path) else {
        return targets;
    };
    for entry in dir.flatten() {
        if let Ok(target) = std::fs::read_link(entry.path()) {
            targets.push(target.to_string_lossy().into_owned());
        }
    }
    targets
}

fn resident_kib() -> usize {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in status.lines() {
        let Some(rest) = line.strip_prefix("VmRSS:") else {
            continue;
        };
        return rest
            .split_whitespace()
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
    }
    0
}

/// Wait, bounded, for the handles to come back to `want`, and return the last
/// reading with the resident set beside it. The resident set is not part of the
/// wait: the allocator's pages do not come back on a schedule this test can
/// name, so polling for an equality would burn the whole bound every time.
async fn settle(want: &Handles) -> (Handles, usize) {
    let deadline = tokio::time::Instant::now() + SETTLE;
    let mut last = take();
    while last.0.out_of_level(want).is_some() {
        if tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(POLL).await;
        last = take();
    }
    last
}

/// What the generations share: the count of starts run, and the two ports the
/// first one bound so every generation after it binds the same two.
#[derive(Default)]
struct Shared {
    state: Mutex<(usize, Option<u16>, Option<u16>)>,
}

impl Shared {
    /// This generation's number, and the ports to bind: the first generation's,
    /// or two the kernel hands out and this records for the next twenty.
    fn next(&self) -> (usize, Option<u16>, Option<u16>) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let (generation, udp, http) = *state;
        *state = (generation + 1, udp, http);
        (generation + 1, udp, http)
    }

    fn remember_ports(&self, udp: u16, http: u16) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.1 = Some(udp);
        state.2 = Some(http);
    }
}

/// One start of the region: a real frame on its own threads, the two listeners
/// the region binds, and one login session's secrets in the process-wide
/// redaction list. Everything it makes is dropped before it answers, which is
/// the whole of what the stop owes the next start.
///
/// The start also drives the real restart door: it arms this generation's
/// channel the way `serve` does, and asks for the next start the way P5.75c's
/// remote-admin method and P4.G15.2's `osRegionRestart` will. The last
/// generation does not ask, and the loop leaves on the shut down that answers.
///
/// `baseline_threads` is the process's thread count with no region running. It
/// is a parameter and not a field of `Shared` because it is read once, before
/// the first start, and never written.
async fn one_start(shared: &Shared, baseline_threads: usize) -> Result<RegionEnd, String> {
    let (number, udp_port, http_port) = shared.next();
    let last = number >= GENERATIONS;

    // The frame, and a round trip through it so the frame thread is provably
    // live and answering rather than merely spawned.
    let frame = TerrainFrame::start_without_map().expect("the frame starts");
    frame
        .environment_region_day_length()
        .expect("the post")
        .wait()
        .await
        .expect("the frame answers");

    // The census's own guard, and the reason the round trip above comes first:
    // a start that put no thread in the process would leave the count level and
    // the level assertion would pass on a count that never moved. With the
    // frame answering, the rise is certain, so requiring it costs nothing and
    // names the generation that stopped adding threads.
    let live = take().0;
    assert!(
        live.threads > baseline_threads,
        "generation {number}'s frame added no thread: {} against a baseline \
         of {baseline_threads}, so the census would witness nothing",
        live.threads
    );

    // The two listeners. The first generation takes an ephemeral port from the
    // kernel and hands it to the next twenty; every generation after binds
    // exactly those two, which is the row's "the HTTP and the UDP port are the
    // same after the restart" witnessed in-process twenty times rather than
    // asserted once. A bind that fails here means another process on this
    // machine took the port between the generations that released it, and the
    // message says so rather than moving on to a different port.
    let udp = match udp_port {
        Some(port) => tokio::net::UdpSocket::bind(("127.0.0.1", port))
            .await
            .unwrap_or_else(|error| {
                panic!("the UDP port {port} did not come back after the restart: {error}")
            }),
        None => tokio::net::UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("the UDP bind"),
    };
    let http = match http_port {
        Some(port) => tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .unwrap_or_else(|error| {
                panic!("the HTTP port {port} did not come back after the restart: {error}")
            }),
        None => tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the HTTP bind"),
    };
    if udp_port.is_none() {
        shared.remember_ports(
            udp.local_addr().expect("the local address").port(),
            http.local_addr().expect("the local address").port(),
        );
    }

    // One login session's secrets, which the process-wide redaction list holds
    // for the session's life and releases when it ends.
    let tag = format!("{number:08x}");
    let secrets = ferroan_log::SessionSecrets::login(
        &format!("00ff00ff{tag}"),
        &format!("11ee22dd{tag}"),
        4000 + number as u32,
        &format!("/CAPS/00ff00ff{tag}/"),
    );

    if last {
        // Nothing asks, so nothing is armed to answer: the loop leaves on the
        // shut down this start returns.
        drop(secrets);
        drop(http);
        drop(udp);
        drop(frame);
        return Ok(RegionEnd::ShutDown);
    }

    // The restart door, armed the way `serve` arms it and asked the way the two
    // rows that will call it ask. The answer the caller gets is the answer the
    // send gives, not the stop: the pin's restart is a timer that fires later
    // (`RestartModule.cs` 222–258), and the region's listeners are what would
    // carry the reply.
    let mut restart = region_restart::arm();
    region_restart::request();
    let asked = restart.changed().await;

    // Everything this start made, dropped before it answers: the frame's last
    // handle joins its thread, the sockets' descriptors close, the session's
    // secrets are released.
    drop(secrets);
    drop(http);
    drop(udp);
    drop(frame);

    match asked {
        Ok(()) => Ok(RegionEnd::Restart),
        Err(error) => panic!("generation {number}'s restart channel closed: {error}"),
    }
}

/// Twenty-one starts through the region's own loop, counted before and after.
#[tokio::test]
async fn twenty_restarts_leave_no_thread_no_descriptor_no_secret_and_the_same_ports() {
    let shared = Arc::new(Shared::default());
    let driven = Arc::clone(&shared);
    // The baseline is the level the process is at with no region running, and
    // every generation is held to it.
    let (baseline, baseline_rss) = take();
    // Against zero and not against a second reading of the same count. `take()`
    // filled `baseline.secrets` from `ferroan_log::secret_count()`, so comparing
    // it with another call to that function compares one reading with itself
    // and cannot fail however full the list already was. The zero is what makes
    // the level comparison below a comparison against nothing, and so what makes
    // the per-generation release witnessed rather than assumed.
    assert_eq!(
        baseline.secrets, 0,
        "the redaction list holds {} secrets before the first start",
        baseline.secrets
    );

    let baseline_threads = baseline.threads;
    let end = region_restart::run_starts(|| {
        let shared = Arc::clone(&driven);
        async move { one_start(&shared, baseline_threads).await }
    })
    .await
    .expect("the loop leaves on a shut down");
    assert_eq!(end, RegionEnd::ShutDown);
    assert_eq!(
        shared.state.lock().unwrap_or_else(|p| p.into_inner()).0,
        GENERATIONS,
        "the loop did not run every generation"
    );

    let (last, last_rss) = settle(&baseline).await;
    if let Some((name, got, expected)) = last.out_of_level(&baseline) {
        panic!(
            "{name} did not come back to the level of the first start over \
             {GENERATIONS} starts: {got} against {expected} ({last:?})"
        );
    }
    assert!(
        last_rss <= baseline_rss + RSS_SLACK_KIB,
        "the resident set grew over {GENERATIONS} starts: {last_rss} KiB against \
         a baseline of {baseline_rss} KiB, a bound of {RSS_SLACK_KIB} KiB"
    );
}
