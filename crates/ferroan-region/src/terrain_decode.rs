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
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//     (LoadFromStream 450-478: the decode at 461 and the merge at 462, both
//      under lock(m_scene) on the thread that received the bytes)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleTerrainApplication 1733-1787: the LoadFromStream call at
//      1750-1751 and the four catches that answer it at 1756-1781, of which
//      two are reachable from a load whose bytes are already in memory)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's terrain decode worker (Q738, P5.18g).
//!
//! One task drains the channel the frame fills when an upload's last packet
//! arrives, the way [`crate::terrain_save`] drains the store channel. A job is
//! one assembled upload file — the whole of it, at most
//! [`xfer-upload.max-bytes`](../../../docs/limits/xfer-upload.max-bytes.md) —
//! and the worker runs `ferroan_scene::terrain_formats::decode_from_stream` on it, the
//! load half of `TerrainModule.LoadFromStream` (461), then posts the channel
//! back through [`TerrainFrame::terrain_decoded`], which the frame thread
//! merges (462) and answers.
//!
//! **Why the decode is here and not on the frame.** The pin decodes inside the
//! call that received the last packet, on the thread that received it, and
//! never queues: an uploaded `.raw` of the largest region the pin admits is
//! 218,169,344 bytes (`MaxTerrainFileSize`,
//! `EstateManagementModule.cs` 1799-1803), and decoding one there would hold
//! that thread for the length of the decode. Ferroan's frame thread runs every
//! viewer's frame ([D6](../../../docs/DECISIONS.md)), so the load is this
//! task's and the hand-off is bounded at one job
//! ([`region.terrain-decode-jobs`](../../../docs/limits/region.terrain-decode-jobs.md)).
//! The region takes one upload at a time
//! (`EstateManagementModule.cs` 1838-1855), so the only way that queue fills
//! is a second completion inside one decode; the frame refuses it and reports
//! it rather than growing the queue.
//!
//! The pin's own ordering makes the split free, and it is what keeps a broken
//! file from touching the ground: 461 assigns the channel from the loader and
//! 462 merges it, so a loader that throws at 461 never reaches the merge and
//! `m_channel` is untouched. Here the two halves are in two threads and the
//! merge is the only writer, run by the frame thread under the exclusive borrow
//! of the live map that is the same guarantee the pin's lock is
//! (`scene_terrain_upload.rs`'s `apply_terrain_decoded`). A refusal is posted
//! back as a `Result` and the frame sends the pin's alert for it; this worker
//! logs nothing about one, because the pin's own `LogError` (1758) sits in the
//! catch and the catch is the frame's now.
//!
//! The decode runs inline on this task rather than on a `spawn_blocking` task
//! because a `spawn_blocking` handle ignores `abort()`, and every other worker
//! in this region's shutdown cascade is aborted — the sequence `stage_shutdown`
//! runs, `crates/ferroan-region/src/startup.rs` 2736-2869, and the reason
//! [`crate::map_upload`] gives for its own inline draw. What it costs is
//! bounded: one job at a time, one task, and the bytes are already in memory
//! when the job is taken.
//!
//! The worker stops when the frame drops its sender; a job already queued is
//! still decoded and posted, the channel delivering it before the close. A
//! post that fails is logged: by then the frame is gone and the answer has
//! nowhere to go, which the pin cannot express because its load is synchronous.

use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::AtomicU32;

use ferroan_scene::{TerrainDecodeJob, TerrainFrame};

/// Spawn the decode worker. It drains `inbox` until the frame drops its
/// sender, then stops.
pub fn spawn(
    inbox: tokio::sync::mpsc::Receiver<TerrainDecodeJob>,
    frame: Arc<TerrainFrame>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(inbox, frame).await })
}

async fn run(mut inbox: tokio::sync::mpsc::Receiver<TerrainDecodeJob>, frame: Arc<TerrainFrame>) {
    while let Some(job) = inbox.recv().await {
        let TerrainDecodeJob { agent, name, bytes } = job;
        let decoded = ferroan_scene::terrain_formats::decode_from_stream(&name, &bytes);
        if let Err(error) = frame.terrain_decoded(agent, name, decoded) {
            tracing::error!(
                "ferroan-region: the terrain upload's decoded file could not be posted back to \
                 the frame: {error}"
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Duration;

    use ferroan_scene::xfer_upload::LAST_PACKET;
    use ferroan_scene::{AvatarLook, AvatarPacket, DeleteRights, Heightmap, ViewerLink};
    use uuid::Uuid;

    /// The pin's two loader alerts, byte-exact, which is what each refusal
    /// below answers with: `EstateManagementModule.cs` 1759's IO text and 1780's
    /// general one. Spelled out here rather than read from the scene's own
    /// constants, so a drift in either fails one of the two.
    const GENERAL_ALERT: &str = "There was a general error loading your terrain.  Please fix the terrain file and try again";
    const IO_ALERT: &str =
        "There was an IO Exception loading your terrain.  Please check free space.";

    /// The region's whole upload chain, with the decode where the region puts
    /// it: the viewer's `upload filename` begins a transfer on the frame thread,
    /// its packets go in, the last one completes the file and the frame hands it
    /// over and frees the place, **this worker** takes it off the channel, runs
    /// the loader on it and posts the result back, and the frame thread answers
    /// the viewer.
    ///
    /// What the test adds over `frame/tests/terrain_upload.rs`, which plays the
    /// worker's half by hand, is that the half between the two is real: the
    /// channel `startup.rs` takes, the task that drains it, `decode_from_stream` run on
    /// the bytes it was given, and the post through `TerrainFrame::terrain_decoded`
    /// back into the region's own frame. Nothing here asserts a wire byte — the
    /// ask, the confirms and the abort are `frame/tests/terrain_upload.rs`'s and
    /// `ferroan-client`'s — and nothing here decodes an input to learn what it
    /// should become: the five bodies are the loader's own refusals and the
    /// alert each reaches is decided by which catch of `HandleTerrainApplication`
    /// (1756-1781) the pin's loader would have thrown into.
    ///
    /// A name no loader row matches is the pin's `TerrainException`
    /// (`TerrainModule.cs` 476-477) and reaches 1777's general catch. The other
    /// four bodies throw an `IOException` and reach 1756's: a `.raw` that
    /// runs out of stream at LLRAW's `ReadByte` (`LLRAW.cs` 164-176), a `.r32`
    /// that runs out at RAW32's `ReadSingle` (`RAW32.cs` 122-141), a `.ter`
    /// whose chunk walk runs out at `ReadInt32` (`Terragen.cs` 178-205) — all
    /// three `EndOfStreamException`, whose base is `IOException` — and an image
    /// family whose decode answers null (`GenericSystemDrawing.cs` 106-107),
    /// which is the pin's own `IOException`. Each is untrusted input, and the
    /// region answers it and keeps running: five refusals in a row on one frame,
    /// and a sixth upload still begins.
    #[tokio::test]
    async fn the_worker_takes_a_handed_off_file_and_the_frame_answers_it() {
        let frame = Arc::new(
            TerrainFrame::start(Heightmap::from_cells(256, 256, vec![0.0; 256 * 256])).unwrap(),
        );
        let agent = Uuid::from_u128(0x7338_0000_0000_0000_0000_0000_0000_0003);
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(true.into()),
            circuit_open: Arc::new(true.into()),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Test".into(),
                last_name: "User".into(),
                title: String::new(),
                visual_params: vec![],
                texture: vec![],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();

        // The worker `startup.rs` spawns, on the channel `startup.rs` takes.
        let inbox = frame
            .terrain_decode_inbox()
            .expect("a started frame holds the decode queue");
        assert!(
            frame.terrain_decode_inbox().is_none(),
            "the queue is handed out once, as the save queue's is"
        );
        let worker = super::spawn(inbox, Arc::clone(&frame));

        for (name, bytes, want, why) in [
            (
                "terrain.xyz",
                vec![1_u8, 2, 3, 4],
                GENERAL_ALERT,
                "a name no loader row matches: the pin's TerrainException (476-477)",
            ),
            (
                "terrain.raw",
                vec![0_u8; 8],
                IO_ALERT,
                "a .raw that runs out of stream: LLRAW's ReadByte (164-176)",
            ),
            (
                "terrain.r32",
                vec![0_u8; 8],
                IO_ALERT,
                "a .r32 that runs out of stream: RAW32's ReadSingle (122-141)",
            ),
            (
                // The pin's own sixteen-byte magic (`Terragen.cs` 168), and all
                // of it: the walk's first tag is empty, falls to the default arm
                // and its `ReadInt32` is past the end. A body with no magic
                // never enters the walk and answers the dummy channel instead.
                "terrain.ter",
                b"TERRAGENTERRAIN ".to_vec(),
                IO_ALERT,
                "a .ter whose chunk walk runs out of stream: Terragen's ReadInt32 (178-205)",
            ),
            (
                "terrain.bmp",
                b"not an image".to_vec(),
                IO_ALERT,
                "an image family whose decode answers null: the pin's own IOException (106-107)",
            ),
        ] {
            frame.upload_terrain(agent, name.to_owned()).unwrap();
            // The id the frame's own ask carried, read off the feed rather than
            // assumed: the region's counter is its own and the packet below has
            // to be matched against the place.
            let id = wait_for_ask(&feed).await;
            let mut body = i32::try_from(bytes.len())
                .expect("a handful of bytes fits an int")
                .to_le_bytes()
                .to_vec();
            body.extend_from_slice(&bytes);
            frame
                .xfer_upload_packet(agent, id, LAST_PACKET, body)
                .unwrap();
            assert_eq!(
                wait_for_alert(&feed, want).await,
                want,
                "{name}: {why} — and the alert the viewer reads"
            );
        }

        // The sixth upload begins on the same frame: a refused file neither
        // stopped the region nor left a place held.
        frame
            .upload_terrain(agent, "terrain.xyz".to_owned())
            .unwrap();
        assert_eq!(
            wait_for_ask(&feed).await,
            ferroan_scene::xfer_upload::FIRST_XFER_ID + 5,
            "the five refusals above took the first five ids and the sixth \
             upload is the next, so no refusal spent one"
        );
        worker.abort();
        let _ = worker.await;
    }

    /// The id of the `RequestXfer` the feed carries for the upload that began.
    async fn wait_for_ask(feed: &Arc<ferroan_scene::terse::ViewerFeed>) -> u64 {
        let started = std::time::Instant::now();
        let deadline = Duration::from_secs(20);
        loop {
            for packet in feed.take_avatar_packets(usize::MAX) {
                if let AvatarPacket::RequestXfer(ask) = packet {
                    return ask.xfer_id.id;
                }
            }
            assert!(
                started.elapsed() < deadline,
                "the frame never opened a transfer for the upload that began"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// The text of the `Alert` the feed carries that reads `want`, draining
    /// what the chain sent before it. The pin sends two on this path — 1742's
    /// loading alert at the completion and the loader's own answer after it —
    /// and only the second is the witness, so the first is drained and dropped.
    async fn wait_for_alert(feed: &Arc<ferroan_scene::terse::ViewerFeed>, want: &str) -> String {
        drain_until(feed, want).await
    }

    /// Drain the feed until an `Alert` reads `want`, and fail rather than hang
    /// when the bound passes. The bound is the test's own and not a region
    /// bound: it exists so a chain that never answers fails here instead of
    /// taking the suite with it.
    async fn drain_until(feed: &Arc<ferroan_scene::terse::ViewerFeed>, want: &str) -> String {
        let started = std::time::Instant::now();
        let deadline = Duration::from_secs(20);
        loop {
            for packet in feed.take_avatar_packets(usize::MAX) {
                if let AvatarPacket::Alert(text) = packet
                    && text == want
                {
                    return text;
                }
            }
            assert!(
                started.elapsed() < deadline,
                "the frame never answered with {want:?}"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}
