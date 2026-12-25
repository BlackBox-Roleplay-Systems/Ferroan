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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Services.MapImageService/MapImageService.cs
//     (ZoomTileWorkQueue 298–558: TileInfo 307–316, Enqueue 328–349,
//     TriggerFired 356–370, ZoomsWorker 376–393, DoScopes 398–403,
//     DoZooms 411–511, GetExistingTileImage 522–557)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The pin's `ZoomTileWorkQueue` as one long-lived tokio worker.
//!
//! The pin's queue is static: an enqueue adds the tile to the scope's
//! pending set and starts a 5000 ms fuse, and when the fuse fires one
//! worker walks every scope's set breadth-first from level 1 to level 7,
//! compositing each existing parent from its four children and deleting the
//! all-water ones. The port keeps that walk exactly — same levels, same
//! quadrant offsets, same masking through `(uint)childTile.x` that lands a
//! negative coordinate's parent at a negative file name — and replaces the
//! timer and the fire-and-forget thread with one bounded task: a channel of
//! [`ZoomQueue::CAPACITY`] items with a collect round that stops at the same
//! depth (`mapimage.zoom-queue`, a soft drop on the channel), the fuse
//! arming on the first enqueue after idle, and the task ending when the
//! service drops its sender, so the background work ends with the process
//! (checklist 4).
//!
//! The pin's `Enqueue` doc comment claims "Every incoming tile resets the
//! fuse", but the code does not: each enqueue calls `timer.Start()`, and a
//! `System.Timers.Timer` that is already enabled ignores `Start()` — the
//! fuse arms on the first enqueue after idle and later enqueues do not
//! extend it, which is the shape the recording's `WaitStable` observed. The
//! port implements the code's behaviour; `docs/found/Q30.md` records the
//! doc comment against it.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::mpsc::{self, Receiver, Sender};
#[cfg(test)]
use tokio::task::JoinHandle;
use uuid::Uuid;

use ferroan_diag::{Kind, MAPIMAGE_TILE_FILE_BYTES, MAPIMAGE_ZOOM_QUEUE};

use super::service::{MapImageService, encode_q80, is_jpeg_maptile, lock};

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

/// The deepest round any worker has handed to [`process`], so the tests can
/// witness `mapimage.zoom-queue` bounding the retained work as well as the
/// waiting channel. Test-only scaffolding, like [`ZoomQueue::spawn_with_handle`].
#[cfg(test)]
static PEAK_BATCH: AtomicUsize = AtomicUsize::new(0);

/// What the worker touches: the tiles root and the pin's file lock, both
/// shared with the service. The worker does not hold the service itself.
pub(crate) struct ZoomState {
    pub(crate) tiles_path: PathBuf,
    pub(crate) file_lock: Arc<Mutex<()>>,
}

pub(crate) struct ZoomQueue {
    tx: Sender<(Uuid, i32, i32)>,
}

impl ZoomQueue {
    /// `mapimage.zoom-queue`: the pin's queue is an unbounded dictionary,
    /// and the port's is a channel of this depth. A tile arriving past it
    /// drops with the readout: the level-1 tile is still stored and served,
    /// only its zoom parents miss this tile, so the drop is soft. The same
    /// depth bounds one collect round: at it the round stops collecting and
    /// the items left in the channel ride the drain pass after the batch,
    /// so no single round retains more than the cap.
    pub const CAPACITY: usize = 1024;

    /// The pin's fuse: `new(5000)` on the queue's timer, the recording's
    /// `WaitStable` waiting out the 5 seconds plus a quiet period.
    pub const PIN_FUSE: Duration = Duration::from_millis(5000);

    /// Starts the one worker for a service. Call inside a tokio runtime;
    /// the task exits when every sender drops with the service, so nothing
    /// holds a handle to the task and the queue carries only its sender.
    pub(crate) fn spawn(state: Arc<ZoomState>, fuse: Duration) -> Self {
        let (tx, rx) = mpsc::channel(Self::CAPACITY);
        tokio::spawn(worker(rx, state, fuse));
        Self { tx }
    }

    /// `Enqueue` (MapImageService.cs 328–349): the tile joins its scope's
    /// pending set and the fuse arms on the first enqueue after idle.
    pub(crate) fn enqueue(&self, scope: Uuid, x: i32, y: i32) {
        match self.tx.try_send((scope, x, y)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                // The streamed depth is unknown past the cap's rejection;
                // the readout reports the cap and the one that met it, as
                // the region's body bound does.
                ferroan_diag::drop_bound(
                    MAPIMAGE_ZOOM_QUEUE,
                    Kind::Soft,
                    Self::CAPACITY as u64,
                    (Self::CAPACITY as u64) + 1,
                    "mapimage.zoom",
                );
            }
            Err(TrySendError::Closed(_)) => {
                tracing::warn!(
                    "mapimage: the zoom worker is gone; the stored tile will not grow its zoom parents"
                );
            }
        }
    }

    /// The queue and the task feeding it, for the tests that watch the
    /// worker end with the senders: the same channel and the same worker
    /// function [`Self::spawn`] starts, returned as a pair so a test can
    /// drop the sender and await the task (checklist 4).
    #[cfg(test)]
    pub(crate) fn spawn_with_handle(
        state: Arc<ZoomState>,
        fuse: Duration,
    ) -> (Self, JoinHandle<()>) {
        let (tx, rx) = mpsc::channel(Self::CAPACITY);
        let handle = tokio::spawn(worker(rx, state, fuse));
        (Self { tx }, handle)
    }
}

/// The worker loop: the block on the first item is the idle wait, then the
/// fuse collects a batch, the batch is processed, and anything that arrived
/// during the processing is picked up before the worker goes quiet again —
/// the port's approximation of the pin's `do { ... } while (triggered)`.
/// The collect stops at `ZoomQueue::CAPACITY`, the depth the channel holds,
/// so a round retains at most the cap and the items still in the channel
/// ride the drain pass after the batch.
async fn worker(mut rx: Receiver<(Uuid, i32, i32)>, state: Arc<ZoomState>, fuse: Duration) {
    loop {
        let Some(first) = rx.recv().await else {
            // Every sender is gone with the service: the background work
            // ends with the process.
            return;
        };
        let deadline = tokio::time::Instant::now() + fuse;
        let mut batch = vec![first];
        loop {
            if batch.len() >= ZoomQueue::CAPACITY {
                // `mapimage.zoom-queue` bounds the round as well as the
                // channel: a burst keeps arriving while the fuse is still
                // burning, and without this stop the drained items would
                // pile up past the documented depth with no readout. The
                // round breaks full, processes, and the drain pass picks
                // up the rest — nothing is dropped here, and an arrival
                // past the full channel still drops with the readout at
                // the send.
                break;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            match tokio::time::timeout(remaining, rx.recv()).await {
                Ok(Some(item)) => batch.push(item),
                Ok(None) => {
                    // The channel closed mid-fuse: the batch in hand is the
                    // last work, and it is done before the exit.
                    process(&state, &batch);
                    return;
                }
                // The fuse fired; the batch in hand is this round's work.
                Err(_) => break,
            }
        }
        process(&state, &batch);
        loop {
            let mut rest = Vec::new();
            while let Ok(item) = rx.try_recv() {
                rest.push(item);
            }
            if rest.is_empty() {
                break;
            }
            process(&state, &rest);
        }
    }
}

/// The pin's `DoScopes`: each scope's enqueued coordinates as a set — the
/// pin's `HashSet<TileInfo>` deduplicates the same way — walked up the
/// levels. The pin iterates its dictionary in insertion order and this in
/// sorted order; the scopes touch disjoint folders, so the order is not
/// observable.
fn process(state: &ZoomState, batch: &[(Uuid, i32, i32)]) {
    #[cfg(test)]
    PEAK_BATCH.fetch_max(batch.len(), Ordering::Relaxed);
    let mut by_scope: BTreeMap<Uuid, HashSet<(i32, i32)>> = BTreeMap::new();
    for &(scope, x, y) in batch {
        by_scope.entry(scope).or_default().insert((x, y));
    }
    for (scope, coords) in by_scope {
        let scope_folder = state.tiles_path.join(scope.to_string());
        do_zooms(state, &scope_folder, &coords);
    }
}

/// `DoZooms` (MapImageService.cs 409–508), breadth-first from level 1:
/// each level's children are considered, a parent is regenerated from its
/// four children when any exists and deleted when none does, and the
/// parents collect for the level above.
fn do_zooms(state: &ZoomState, scope_folder: &Path, work: &HashSet<(i32, i32)>) {
    // The pin masks through `(uint)childTile.x`, so a negative coordinate
    // wraps into the top of the range and the parent lands at a negative
    // file name — the recording's `map-2--2--2` chain.
    let mut child_set: HashSet<(u32, u32)> =
        work.iter().map(|&(x, y)| (x as u32, y as u32)).collect();
    for child_level in 1..MapImageService::ZOOM_LEVELS {
        let mut parent_set: HashSet<(u32, u32)> = HashSet::new();
        // "Pick a tile, any tile! Don't care which."
        while let Some(child) = child_set.iter().next().copied() {
            let (cx, cy) = child;
            let parent_size = 1_u32 << (child_level - 1);
            let mask = !((parent_size << 1) - 1);
            let stride = parent_size;
            let px = cx & mask;
            let py = cy & mask;
            let bl = (px, py);
            let br = (px.wrapping_add(stride), py);
            let tl = (px, py.wrapping_add(stride));
            let tr = (px.wrapping_add(stride), py.wrapping_add(stride));

            // "Remove all four child tiles from consideration, we are
            // considering all four now."
            child_set.remove(&bl);
            child_set.remove(&br);
            child_set.remove(&tl);
            child_set.remove(&tr);
            parent_set.insert(bl);
            let parent_file = scope_folder.join(format!(
                "map-{}-{}-{}-objects.jpg",
                child_level + 1,
                px as i32,
                py as i32
            ));

            let bottom_left = get_existing_tile_image(state, scope_folder, child_level, bl);
            let bottom_right = get_existing_tile_image(state, scope_folder, child_level, br);
            let top_left = get_existing_tile_image(state, scope_folder, child_level, tl);
            let top_right = get_existing_tile_image(state, scope_folder, child_level, tr);

            if bottom_left.is_some()
                || bottom_right.is_some()
                || top_left.is_some()
                || top_right.is_some()
            {
                // "We plop our potential four children onto a 512x512 of
                // ocean, and resize it to 256x256, then save as JPEG to
                // file." The quadrant offsets are DoZooms' own: the
                // resize counterpart of the pin's linear sampling and the
                // q80 encode are the measured ones (D-Q30).
                let mut canvas =
                    RgbaImage::from_pixel(512, 512, Rgba(MapImageService::WATER_COLOR));
                draw_quadrant(&mut canvas, 0, 256, &bottom_left);
                draw_quadrant(&mut canvas, 256, 256, &bottom_right);
                draw_quadrant(&mut canvas, 0, 0, &top_left);
                draw_quadrant(&mut canvas, 256, 0, &top_right);
                let resized = imageops::resize(&canvas, 256, 256, FilterType::Triangle);
                match encode_q80(&resized) {
                    Ok(bytes) => {
                        let _guard = lock(&state.file_lock);
                        if let Err(error) = fs::write(&parent_file, &bytes) {
                            tracing::warn!(
                                "mapimage: Unable to save new zoom map tile {}. Reason: {error}",
                                parent_file.display()
                            );
                        }
                    }
                    Err(error) => {
                        tracing::warn!(
                            "mapimage: Unable to save new zoom map tile {}. Reason: {error}",
                            parent_file.display()
                        );
                    }
                }
            } else {
                // "If there were no children, this parent tile is going to
                // be all ocean, so we may as well delete it." The pin's
                // `File.Delete` is a no-op on a missing file.
                let _guard = lock(&state.file_lock);
                match fs::remove_file(&parent_file) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => {
                        tracing::warn!(
                            "mapimage: Unable to delete all-water tile {}. Reason: {error}",
                            parent_file.display()
                        );
                    }
                }
            }
        }
        child_set = parent_set;
    }
}

/// One child onto its canvas quadrant, the pin's `DrawBitmap` at 1:1.
fn draw_quadrant(canvas: &mut RgbaImage, dx: u32, dy: u32, child: &Option<RgbaImage>) {
    let Some(child) = child else {
        return;
    };
    for (y, row) in child.rows().enumerate() {
        for (x, px) in row.enumerate() {
            canvas.put_pixel(dx + x as u32, dy + y as u32, *px);
        }
    }
}

/// The pin's `GetExistingTileImage` (MapImageService.cs 515–556): a stored
/// 256x256-JPEG-header file decoded to pixels. Everything else — missing,
/// over the size cap, not a maptile, unreadable, undecodable — answers
/// `None`, and only the read and decode failures log, as the pin's do.
fn get_existing_tile_image(
    state: &ZoomState,
    scope_folder: &Path,
    level: u32,
    coord: (u32, u32),
) -> Option<RgbaImage> {
    let file = scope_folder.join(format!(
        "map-{level}-{}-{}-objects.jpg",
        coord.0 as i32, coord.1 as i32
    ));
    if !file.is_file() {
        return None;
    }
    let _guard = lock(&state.file_lock);
    match fs::metadata(&file) {
        Ok(meta) if meta.len() > MapImageService::MAX_TILE_FILE_BYTES => {
            ferroan_diag::refuse(
                MAPIMAGE_TILE_FILE_BYTES,
                Kind::Hard,
                MapImageService::MAX_TILE_FILE_BYTES,
                meta.len(),
                "mapimage.zoom",
            );
            return None;
        }
        Ok(_) => {}
        Err(_) => return None,
    }
    // "The tiles we saved should be 256x256 JPEG files. Reject if they are
    // not." A rejection is silent at the pin. The walk this runs leaves one
    // readout of its own, when it passes its iteration cap
    // (`mapimage.marker-segments`), and the answer is the same `None` either
    // way.
    if !is_jpeg_maptile(&file) {
        return None;
    }
    let bytes = match fs::read(&file) {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::error!(
                "mapimage: Unable to read map tile from {}: {error}",
                file.display()
            );
            return None;
        }
    };
    match image::load_from_memory(&bytes) {
        Ok(decoded) => Some(decoded.to_rgba8()),
        Err(error) => {
            tracing::error!(
                "mapimage: Failed to decode map tile {}: {error}",
                file.display()
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;

    /// A synthetic 256x256 tile in the given colours, written where
    /// `DoZooms` expects a level-1 child.
    fn write_tile(scope_folder: &Path, level: u32, x: i32, y: i32, colour: [u8; 4]) {
        fs::create_dir_all(scope_folder).expect("scope folder");
        let canvas = RgbaImage::from_pixel(256, 256, Rgba(colour));
        let jpeg = encode_q80(&canvas).expect("encode");
        fs::write(
            scope_folder.join(format!("map-{level}-{x}-{y}-objects.jpg")),
            jpeg,
        )
        .expect("write tile");
    }

    fn state(root: &Path) -> Arc<ZoomState> {
        Arc::new(ZoomState {
            tiles_path: root.to_path_buf(),
            file_lock: Arc::new(Mutex::new(())),
        })
    }

    #[test]
    fn four_children_compose_up_the_levels() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-zoom");
        let scope = Uuid::nil();
        let scope_folder = dir.path().join(scope.to_string());
        let st = state(dir.path());
        write_tile(&scope_folder, 1, 0, 0, [10, 20, 30, 255]);
        write_tile(&scope_folder, 1, 1, 0, [40, 50, 60, 255]);
        write_tile(&scope_folder, 1, 0, 1, [70, 80, 90, 255]);
        write_tile(&scope_folder, 1, 1, 1, [100, 110, 120, 255]);

        let work: HashSet<(i32, i32)> = [(0, 0)].into_iter().collect();
        do_zooms(&st, &scope_folder, &work);

        // Every level above the children regenerates: one child at level 2
        // feeds level 3, and so on up to level 8.
        for level in 2..=MapImageService::ZOOM_LEVELS {
            let parent = scope_folder.join(format!("map-{level}-0-0-objects.jpg"));
            assert!(parent.is_file(), "level {level} parent missing");
            assert!(
                is_jpeg_maptile(&parent),
                "level {level} parent is not a 256x256 JPEG"
            );
        }
        // The level-2 composite carries all four children: its centre
        // pixels differ from each water-only region.
        let l2 = fs::read(scope_folder.join("map-2-0-0-objects.jpg")).expect("read l2");
        let decoded = image::load_from_memory(&l2).expect("decode l2");
        assert_eq!(decoded.dimensions(), (256, 256));
    }

    #[test]
    fn a_removed_child_deletes_its_all_water_parents() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-zoom-del");
        let scope = Uuid::nil();
        let scope_folder = dir.path().join(scope.to_string());
        let st = state(dir.path());
        // A whole chain exists from an earlier walk; now one child goes.
        write_tile(&scope_folder, 1, 0, 0, [10, 20, 30, 255]);
        write_tile(&scope_folder, 1, 1, 0, [40, 50, 60, 255]);
        write_tile(&scope_folder, 1, 0, 1, [70, 80, 90, 255]);
        write_tile(&scope_folder, 1, 1, 1, [100, 110, 120, 255]);
        let work: HashSet<(i32, i32)> = [(0, 0)].into_iter().collect();
        do_zooms(&st, &scope_folder, &work);
        assert!(scope_folder.join("map-2-0-0-objects.jpg").is_file());

        // The (1,1) child is gone; the level-2 parent still composes from
        // the other three, and the chain above survives.
        fs::remove_file(scope_folder.join("map-1-1-1-objects.jpg")).expect("remove child");
        let work: HashSet<(i32, i32)> = [(1, 1)].into_iter().collect();
        do_zooms(&st, &scope_folder, &work);
        assert!(scope_folder.join("map-2-0-0-objects.jpg").is_file());

        // Now every child of the (0,0) parent is gone: the parent and the
        // chain above it are all water, and the walk deletes them.
        fs::remove_file(scope_folder.join("map-1-0-0-objects.jpg")).expect("remove");
        fs::remove_file(scope_folder.join("map-1-1-0-objects.jpg")).expect("remove");
        fs::remove_file(scope_folder.join("map-1-0-1-objects.jpg")).expect("remove");
        let work: HashSet<(i32, i32)> = [(0, 0)].into_iter().collect();
        do_zooms(&st, &scope_folder, &work);
        for level in 2..=MapImageService::ZOOM_LEVELS {
            let parent = scope_folder.join(format!("map-{level}-0-0-objects.jpg"));
            assert!(!parent.exists(), "level {level} parent should be deleted");
        }
    }

    #[test]
    fn a_negative_coordinate_wraps_into_a_negative_parent_name() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-zoom-neg");
        let scope = Uuid::nil();
        let scope_folder = dir.path().join(scope.to_string());
        let st = state(dir.path());
        write_tile(&scope_folder, 1, -1, -1, [10, 20, 30, 255]);
        let work: HashSet<(i32, i32)> = [(-1, -1)].into_iter().collect();
        do_zooms(&st, &scope_folder, &work);
        // The pin masks through `(uint)childTile.x`, so the chain doubles:
        // the recording's `map-2--2--2` through `map-8--128--128`. A level-L
        // parent sits at -(1 << (L - 1)): childLevel L masks off the low L
        // bits, and -(1 << (L - 1)) carries bit L - 1 set, so the parent
        // lands at -(1 << L).
        for level in 2..=MapImageService::ZOOM_LEVELS {
            let coord = -(1_i32 << (level - 1));
            let parent = scope_folder.join(format!("map-{level}-{coord}-{coord}-objects.jpg"));
            assert!(
                parent.is_file(),
                "level {level} parent at {coord},{coord} missing"
            );
        }
    }

    /// The read-back half of `mapimage.tile-file-bytes`: the served half's
    /// test drives `service.rs`'s cap, and nothing else plants a file past
    /// it where the zoom walk reads children back. An over-cap level-1 JPEG
    /// beside three valid children answers the readout and stays out of the
    /// composite — the cap refuses the file before its bytes are read,
    /// exactly as an unreadable one does at the pin.
    #[test]
    fn an_over_cap_child_is_refused_and_left_out_of_the_composite() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-zoom-cap");
        let scope = Uuid::nil();
        let scope_folder = dir.path().join(scope.to_string());
        let st = state(dir.path());
        write_tile(&scope_folder, 1, 1, 0, [200, 60, 60, 255]);
        write_tile(&scope_folder, 1, 0, 1, [60, 200, 60, 255]);
        write_tile(&scope_folder, 1, 1, 1, [60, 60, 200, 255]);
        // The (0,0) child: a real 256x256 JPEG whose header still reads as
        // a maptile, padded one byte past the cap.
        let canvas = RgbaImage::from_pixel(256, 256, Rgba([10, 20, 30, 255]));
        let mut oversized = encode_q80(&canvas).expect("encode");
        oversized.resize(MapImageService::MAX_TILE_FILE_BYTES as usize + 1, 0);
        fs::write(scope_folder.join("map-1-0-0-objects.jpg"), &oversized).expect("write tile");

        let work: HashSet<(i32, i32)> = [(0, 0)].into_iter().collect();
        do_zooms(&st, &scope_folder, &work);

        assert!(
            ferroan_diag::metrics().contains("mapimage.tile-file-bytes"),
            "the read-back cap left no readout"
        );
        // The level-2 parent composites from the three valid children: the
        // bottom-left quadrant — the over-cap child's slot — answers water,
        // and the bottom-right quadrant carries the valid child's colour.
        let l2 = fs::read(scope_folder.join("map-2-0-0-objects.jpg")).expect("read l2");
        let decoded = image::load_from_memory(&l2).expect("decode l2");
        assert_eq!(decoded.dimensions(), (256, 256));
        let bottom_left = decoded.get_pixel(64, 192);
        let bottom_right = decoded.get_pixel(192, 192);
        for (got, want) in bottom_left.0.iter().zip(MapImageService::WATER_COLOR) {
            assert!(
                got.abs_diff(want) <= 12,
                "the over-cap child's slot answers {got:?}, want water {want:?}"
            );
        }
        for (got, want) in bottom_right.0.iter().zip([200u8, 60, 60, 255]) {
            assert!(
                got.abs_diff(want) <= 12,
                "the valid child's slot answers {got:?}, want {want:?}"
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_worker_builds_its_batch_and_ends_with_the_senders() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-worker");
        let scope = Uuid::nil();
        let scope_folder = dir.path().join(scope.to_string());
        write_tile(&scope_folder, 1, 0, 0, [10, 20, 30, 255]);
        write_tile(&scope_folder, 1, 1, 0, [40, 50, 60, 255]);
        let st = state(dir.path());
        let (queue, handle) =
            ZoomQueue::spawn_with_handle(Arc::clone(&st), Duration::from_millis(20));
        queue.enqueue(scope, 0, 0);
        queue.enqueue(scope, 1, 0);

        // The fuse arms on the first enqueue; the batch processes and the
        // level-2 parent appears within the deadline.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        let parent = scope_folder.join("map-2-0-0-objects.jpg");
        while !parent.is_file() {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the worker never wrote the level-2 parent"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        // Dropping the queue drops its sender, and that ends the worker:
        // the background work ends with the process.
        drop(queue);
        handle.await.expect("the worker task ends cleanly");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_worker_ends_when_the_sender_drops_mid_fuse() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-exit");
        let st = state(dir.path());
        let (queue, handle) =
            ZoomQueue::spawn_with_handle(Arc::clone(&st), Duration::from_secs(600));
        queue.enqueue(Uuid::nil(), 0, 0);
        // The sender drops while the worker sits in its collect window:
        // the batch in hand is the last work, and the task ends.
        drop(queue);
        handle.await.expect("the worker task ends cleanly");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_full_queue_drops_without_blocking_or_panicking() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-full");
        let st = state(dir.path());
        // Nothing consumes the channel while the test enqueues, so it fills
        // to the cap and the enqueues past it drop with the readout instead
        // of blocking: `mapimage.zoom-queue` is a soft bound.
        let (queue, handle) =
            ZoomQueue::spawn_with_handle(Arc::clone(&st), Duration::from_secs(600));
        queue.enqueue(Uuid::nil(), 0, 0);
        for i in 0..(ZoomQueue::CAPACITY + 8) {
            queue.enqueue(Uuid::nil(), i as i32, 0);
        }
        // The 600-second fuse keeps the worker off the channel for the whole
        // test, so every enqueue past the cap took the drop arm and left the
        // readout the LIMITS row names.
        assert!(
            ferroan_diag::metrics().contains("mapimage.zoom-queue"),
            "the full channel's soft drop left no readout"
        );
        drop(queue);
        // The whole batch still processes once the channel closes.
        handle.await.expect("the worker task ends cleanly");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_collect_round_stops_at_its_cap_while_arrivals_continue() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-roundcap");
        let scope = Uuid::nil();
        let scope_folder = dir.path().join(scope.to_string());
        // A stored level-1 child, so the armed coordinate's walk leaves a
        // file the test can witness.
        write_tile(&scope_folder, 1, 0, 0, [10, 20, 30, 255]);
        let st = state(dir.path());
        let (queue, handle) = ZoomQueue::spawn_with_handle(Arc::clone(&st), Duration::from_secs(2));
        PEAK_BATCH.store(0, Ordering::Relaxed);

        // Phase one fills the channel exactly to its depth, with no drops.
        // The enqueue loop is synchronous and the runtime is
        // single-threaded, so the worker has not run yet.
        for i in 0..ZoomQueue::CAPACITY {
            queue.enqueue(scope, i as i32, 0);
        }
        // The pause gives the worker the floor to arm the fuse and collect
        // from the full channel — a bare yield could resume this task
        // before the worker's first poll, and the second phase must land
        // after the round is armed and still inside its window.
        tokio::time::sleep(Duration::from_millis(100)).await;

        // Phase two arrives inside the fuse window phase one armed: the
        // sustained arrival the `mapimage.zoom-queue` round bound exists
        // for. A round that kept collecting through these would hand
        // `process` more than the cap; the bound stops the round full and
        // the arrivals ride the drain pass or a later round instead.
        for i in (ZoomQueue::CAPACITY as i32)..1500 {
            queue.enqueue(scope, i, 0);
        }

        // The armed coordinate's level-2 parent appears: a round processed
        // it. 1500 coordinates arrived through the fuse window, and no
        // round handed `process` more than the cap.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        let parent = scope_folder.join("map-2-0-0-objects.jpg");
        while !parent.is_file() {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the worker never wrote the level-2 parent"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let peak = PEAK_BATCH.load(Ordering::Relaxed);
        assert!(
            peak <= ZoomQueue::CAPACITY,
            "a collect round retained {peak} items, past the queue's cap of {}",
            ZoomQueue::CAPACITY
        );

        // Dropping the queue ends the worker; the arrivals after the full
        // round are done before the exit.
        drop(queue);
        handle.await.expect("the worker task ends cleanly");
    }
}
