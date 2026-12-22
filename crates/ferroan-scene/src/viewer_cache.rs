// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// Ported from SceneObjectGroup.IsViewerCachable and HasGroupChanged at
// Tranquillity c401bceecd1684832ae8ba86a31b5ee01a4ded7b.

//! Whether a group may be sent as a compressed, cacheable update.
//!
//! Compressed blocks are P2.5b1. The predicate is here so a rez, a selection
//! or a name edit is already not cachable when that row reads it.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Five minutes, in `DateTime` ticks. The comparison is strict `>`.
pub(crate) const CACHE_CLEAR_TICKS: i64 = 3_000_000_000;

/// The ticks from the `DateTime` epoch (year 0001) to the Unix epoch (1970).
/// Every ticks value in the crate carries it: the clock [`utc_ticks`] reads,
/// and an instant from a seconds-domain source enters it through
/// [`unix_secs_ticks`].
const EPOCH_TICKS: i64 = 621_355_968_000_000_000;

/// One second in `DateTime` ticks.
const TICKS_PER_SECOND: i64 = 10_000_000;

/// `DateTime.UtcNow.Ticks` for the cache clock.
pub(crate) fn utc_ticks() -> i64 {
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    EPOCH_TICKS.saturating_add(i64::try_from(unix.as_nanos() / 100).unwrap_or(i64::MAX))
}

/// A Unix-seconds instant in the ticks [`utc_ticks`] reads — `Scene.m_unixStartTime`'s
/// seconds domain (`wall_now().secs`) moved onto the clock the `Rezzed` stamps
/// and the cache read. The autoreturn sweep measures a startup-admitted box's
/// age against the region start (Q707), and the two sides of that difference
/// must share an epoch: the raw product of seconds and ticks-per-second sits
/// some five and a half thousand years before any `DateTime.UtcNow`, which
/// would age every restored box out of the region on the first sweep.
pub(crate) fn unix_secs_ticks(secs: i64) -> i64 {
    EPOCH_TICKS.saturating_add(secs.saturating_mul(TICKS_PER_SECOND))
}

/// One region's cache clock: the ticks `HasGroupChanged` stamps and the ticks
/// `IsViewerCachable` compares against, so both sides of the five-minute
/// eligibility read the same value (Q387).
///
/// Production reads [`utc_ticks`]. A test pins ticks instead, which drives the
/// age across the boundary without waiting five minutes.
#[derive(Default)]
pub(crate) struct Clock(AtomicI64);

impl Clock {
    /// The pinned ticks, or the real clock while nothing is pinned. Zero is
    /// not a tick `DateTime.UtcNow` produces, so it is the sentinel.
    pub(crate) fn now(&self) -> i64 {
        let pinned = self.0.load(Ordering::Relaxed);
        if pinned != 0 { pinned } else { utc_ticks() }
    }

    /// Pin the clock for a test. `0` restores the real one.
    #[cfg(test)]
    pub(crate) fn pin(&self, ticks: i64) {
        self.0.store(ticks, Ordering::Relaxed);
    }
}

/// The group facts `IsViewerCachable` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CacheView {
    pub backup: bool,
    pub temporary: bool,
    pub in_transit: bool,
    pub physical: bool,
    pub selected: bool,
    pub attachment: bool,
    pub mesh: bool,
    pub keyframe: bool,
    /// `timeLastChanged`. Zero means the group has not been edited.
    pub changed: i64,
}

impl CacheView {
    /// `IsViewerCachable` at `now`. Exactly five minutes is still not cachable.
    pub(crate) fn cachable_at(self, now: i64) -> bool {
        self.backup
            && !self.temporary
            && !self.in_transit
            && !self.physical
            && !self.selected
            && !self.attachment
            && !self.mesh
            && !self.keyframe
            && now.saturating_sub(self.changed) > CACHE_CLEAR_TICKS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> CacheView {
        CacheView {
            backup: true,
            temporary: false,
            in_transit: false,
            physical: false,
            selected: false,
            attachment: false,
            mesh: false,
            keyframe: false,
            changed: 0,
        }
    }

    #[test]
    fn a_selected_or_just_changed_group_is_not_cachable() {
        let now = 10_000_000_000;
        assert!(quiet().cachable_at(now));
        let mut selected = quiet();
        selected.selected = true;
        assert!(!selected.cachable_at(now));
        let mut fresh = quiet();
        fresh.changed = now;
        assert!(!fresh.cachable_at(now));
        fresh.changed = now - CACHE_CLEAR_TICKS;
        assert!(!fresh.cachable_at(now));
        fresh.changed = now - CACHE_CLEAR_TICKS - 1;
        assert!(fresh.cachable_at(now));
    }

    #[test]
    fn physics_temporary_attachment_mesh_and_motion_stay_full() {
        let now = CACHE_CLEAR_TICKS + 1;
        for view in [
            CacheView {
                physical: true,
                ..quiet()
            },
            CacheView {
                temporary: true,
                ..quiet()
            },
            CacheView {
                attachment: true,
                backup: false,
                ..quiet()
            },
            CacheView {
                mesh: true,
                ..quiet()
            },
            CacheView {
                keyframe: true,
                ..quiet()
            },
            CacheView {
                in_transit: true,
                ..quiet()
            },
            CacheView {
                backup: false,
                ..quiet()
            },
        ] {
            assert!(!view.cachable_at(now));
        }
    }

    /// The seconds-to-ticks conversion the autoreturn sweep reads the region
    /// start through (Q707). The sweep's age is `utc_ticks()` minus the
    /// converted start, so the property that matters is the difference: a
    /// start `seconds` back reads `seconds × 10_000_000` ticks back on the
    /// clock `utc_ticks` reads. The raw product without the epoch offset sits
    /// some five and a half thousand years before now — the mistake the frame
    /// tests caught — and every restored box reads as eons old.
    #[test]
    fn a_region_start_reads_back_on_the_utc_ticks_clock() {
        // The two constants anchored to the reference, not to themselves: the
        // ticks from `DateTime(1,1,1)` to the Unix epoch (719162 days of
        // 10_000_000 ticks) and the ticks in one second. The assertions below
        // take their expected values from the module's own constants, so a
        // wrong constant would move every ticks value in the crate and leave
        // them green — these two literals are what reddens it.
        assert_eq!(EPOCH_TICKS, 621_355_968_000_000_000);
        assert_eq!(TICKS_PER_SECOND, 10_000_000);

        let secs = 1_700_000_000;
        assert_eq!(
            unix_secs_ticks(secs) - EPOCH_TICKS,
            secs * TICKS_PER_SECOND,
            "the conversion is the epoch offset plus the scaled seconds"
        );
        assert_eq!(
            unix_secs_ticks(secs + 60) - unix_secs_ticks(secs),
            60 * TICKS_PER_SECOND,
            "the difference of two instants is the elapsed seconds"
        );

        let now_secs = i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        )
        .unwrap();
        let age = utc_ticks() - unix_secs_ticks(now_secs - 30);
        assert!(
            (30 * TICKS_PER_SECOND..=35 * TICKS_PER_SECOND).contains(&age),
            "a start 30 seconds ago reads {age} ticks back, not eons"
        );
    }
}
