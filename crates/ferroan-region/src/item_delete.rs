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
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's inventory item delete worker (Q571d, P2.13d).
//!
//! One task drains the delete channel a ground detach fills, the shape
//! [`crate::appearance_save`] (Q52) and [`crate::take_drive`] (Q212) carry.
//! Each job is one agent's item list, and the ground detach posts one: the
//! worn object's `FromItemID`, which
//! `AttachmentsModule.DetachSingleAttachmentToGround` deletes through
//! `InventoryService.DeleteItems` (`Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! 891 at Pin10 `7dbaf74dd6`) once the object is rezzed on the ground.
//!
//! The pin's call is synchronous into the service connector on the module's
//! own thread; Ferroan's frame thread does not block on HTTP (D6), so the
//! frame hands the job over and this worker runs it through the region's
//! inventory client, whose `delete_items` is the connector's
//! `XInventoryServicesConnector.DeleteItems` form (516).
//!
//! The pin's caller discards the answer (891), so a refusal or a transport
//! failure is logged and the worker keeps draining, the shape the give
//! worker's own source removal takes (`give_drive.rs` 287–295). Shutdown
//! abandons a job in flight, as it abandons a take copy and a save.

use ferroan_scene::item_delete::ItemDelete;

use crate::inventory::InventoryClient;

/// Spawn the delete worker. It drains `inbox` until the frame drops its
/// sender, then stops.
pub fn spawn(
    inbox: tokio::sync::mpsc::Receiver<ItemDelete>,
    inventory: InventoryClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(inbox, inventory).await })
}

async fn run(mut inbox: tokio::sync::mpsc::Receiver<ItemDelete>, inventory: InventoryClient) {
    while let Some(job) = inbox.recv().await {
        delete(&inventory, &job).await;
    }
}

/// One job's `DeleteItems`. The answer is the service's `RESULT`, which the
/// pin's caller ignores; a `false` and a transport failure each log and the
/// worker keeps draining.
async fn delete(inventory: &InventoryClient, job: &ItemDelete) {
    match inventory.delete_items(job.agent, &job.items).await {
        Ok(true) => {}
        Ok(false) => tracing::warn!(
            "ferroan-region: the inventory service refused the delete of {} item(s) for {}",
            job.items.len(),
            job.agent
        ),
        Err(error) => tracing::warn!(
            "ferroan-region: the inventory delete for {} failed: {error}",
            job.agent
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    /// The capture `terrain_save.rs`, `rez_drive.rs` and the four other
    /// modules' warn-leg tests install. Each carries its own copy and none is
    /// exported, so this one is too.
    struct CapturedLines(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            CapturedLines(Arc::clone(&self.0))
        }
    }

    /// What the mock inventory service answers one `DeleteItems` with.
    /// `Down` is a 500, which `post_raw` maps to `InventoryError::Transport`
    /// (`inventory.rs` 423-425) — the transport leg, not a refusal.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Answer {
        Admitted,
        Refused,
        Down,
    }

    fn result_reply(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    /// Every job is dispatched, the two failure legs each name their agent and
    /// the admitted one names nobody, and the worker keeps draining across both
    /// failures until the frame drops its sender.
    ///
    /// The three legs are told apart by what reaches the service and by what
    /// reaches the log, so each of the four mutations this test is for reads
    /// red: dropping either `warn!` loses an agent id, making `Ok(true)` log
    /// puts a third in, and replacing the loop's `continue` with a stop after
    /// a refusal leaves one body instead of three.
    #[tokio::test]
    async fn the_worker_drains_past_a_refusal_and_a_failure_and_names_each_agent() {
        let admitted = Uuid::from_u128(0x571d_0000_0000_0000_0000_0000_0000_0001);
        let refused = Uuid::from_u128(0x571d_0000_0000_0000_0000_0000_0000_0002);
        let failed = Uuid::from_u128(0x571d_0000_0000_0000_0000_0000_0000_0003);
        let worn = Uuid::from_u128(0x571d_0000_0000_0000_0000_0000_0000_00aa);

        let bodies: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let client = recording_service(
            vec![Answer::Admitted, Answer::Refused, Answer::Down],
            Arc::clone(&bodies),
        )
        .await;

        // This thread's default subscriber, as `rez_drive.rs`'s asset test
        // installs it: the current-thread runtime polls the worker here, so
        // its warn lines reach the capture. A global install would be
        // process-wide state shared with every other test in the binary.
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let (tx, rx) = tokio::sync::mpsc::channel(4);
        for agent in [admitted, refused, failed] {
            tx.send(ItemDelete {
                agent,
                items: vec![worn],
            })
            .await
            .unwrap();
        }
        // The frame's sender going away is what ends the drain, so the worker
        // is only released by having answered all three.
        drop(tx);
        run(rx, client).await;

        let text = String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .unwrap();

        // Each failure leg named the agent whose delete it could not carry,
        // and named it in its own words: a refusal and a transport failure are
        // different causes and the pin's caller discards both (891). The two
        // are paired per line rather than tested as two substrings of one
        // capture, so swapping the legs' messages does not satisfy either
        // assertion by way of the other's line.
        let reported: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("ferroan-region: the "))
            .collect();
        assert_eq!(
            reported.len(),
            2,
            "exactly the two failure legs report, got: {text}"
        );
        let refusal = reported
            .iter()
            .find(|line| line.contains("refused the delete"))
            .copied();
        let transport = reported
            .iter()
            .find(|line| line.contains("failed"))
            .copied();
        assert!(
            refusal.is_some_and(|line| line.contains(&refused.to_string())),
            "the refusal leg must name the agent whose delete the service refused ({refused}), got {reported:?}"
        );
        assert!(
            transport.is_some_and(|line| line.contains(&failed.to_string())),
            "the transport leg must name the agent whose delete failed ({failed}), got {reported:?}"
        );
        assert!(
            !reported
                .iter()
                .any(|line| line.contains(&admitted.to_string())),
            "the admitted leg logs nothing, so no reported line may name {admitted}, got {reported:?}"
        );

        // Every job reached the service, one call each, in the order posted,
        // carrying the agent as the principal and the worn item's id.
        let seen = bodies
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(seen.len(), 3, "one DeleteItems per job, got {seen:?}");
        for (body, agent) in seen.iter().zip([admitted, refused, failed]) {
            assert!(
                body.contains("METHOD=DELETEITEMS"),
                "the call must be the connector's DeleteItems form, got {body}"
            );
            assert!(
                body.contains(&agent.to_string()),
                "the principal must be the job's agent {agent}, got {body}"
            );
            assert!(
                body.contains(&worn.to_string()),
                "the item list must carry the worn object's id {worn}, got {body}"
            );
        }
    }

    /// The mock with the recorded bodies handed back to the test.
    async fn recording_service(
        answers: Vec<Answer>,
        bodies: Arc<Mutex<Vec<String>>>,
    ) -> InventoryClient {
        let pending: Arc<Mutex<Vec<Answer>>> = Arc::new(Mutex::new(answers));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let router = axum::Router::new().route(
            "/xinventory",
            axum::routing::post(move |request: axum::extract::Request| {
                let bodies = Arc::clone(&bodies);
                let pending = Arc::clone(&pending);
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    bodies
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .push(String::from_utf8_lossy(&bytes).into_owned());
                    let answer = {
                        let mut queue = pending.lock().unwrap_or_else(|poison| poison.into_inner());
                        if queue.len() > 1 {
                            queue.remove(0)
                        } else {
                            *queue.first().unwrap_or(&Answer::Refused)
                        }
                    };
                    match answer {
                        Answer::Admitted => (axum::http::StatusCode::OK, result_reply(true)),
                        Answer::Refused => (axum::http::StatusCode::OK, result_reply(false)),
                        Answer::Down => (
                            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                            result_reply(false),
                        ),
                    }
                }
            }),
        );
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        InventoryClient::new(&base, http).unwrap()
    }
}
