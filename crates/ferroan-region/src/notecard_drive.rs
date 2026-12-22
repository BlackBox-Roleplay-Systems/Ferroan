// Copyright (c) 2015, InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite LSLSystemAPI.cs 1–7 and 9–37.
// The full Halcyon terms are also in licenses/Halcyon.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (AnswerNotecardRead 406-442: the fetch half this worker runs, and the
//     fetch failure's one answer at 420-428 and 433-438)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's notecard fetch worker (Q375, P4.F3.11): one task drains the
//! frame's fetch queue and runs the asset GET the pin's thread pool runs
//! (`AnswerNotecardRead`, `LSLSystemAPI.cs` 415-439 at Pin10), because the
//! frame thread does no I/O (D39). Each job's card is parsed with the frame's
//! own [`Card::from_asset`] — the pin's embedded-items and header rules — and
//! the job plus what came back goes to [`TerrainFrame::notecard_fetched`],
//! which caches the card, fans the answer out to the asker's prim's scripts
//! through the dataserver the pin's `PostDataserverToPrim` would post
//! (`PhloxEngine.cs` 2137-2163), and shouts the fetch's failure.
//!
//! The pin's fetch failure is one observable — `ShoutError`, no event, no
//! pause (420-428, 433-438) — and every failure this worker can meet takes
//! it: the asset service's no-asset answer, a transport or decode failure
//! (which the client already collapses into the same `Ok(None)`/`Err` the
//! pin's catch reads), and the type check the pin makes at 421
//! (`asset.Type != (sbyte)AssetType.Notecard`), which is this worker's
//! because the client carries the type code but no verdict. One divergence
//! the client's shape forces: a notecard asset whose data is empty reads as
//! the failure here where the pin would answer the empty card — the client
//! collapses "no data" and "empty data" into one answer; in-world notecards
//! always carry their header, and docs/found/Q375.md records the difference.
//!
//! Shutdown aborts the task, as it aborts the buy worker: a fetch in flight
//! is abandoned the way the pin's pool thread dies with the process, and the
//! reads it owed are left without their events as the pin leaves them.

use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::notecard::{ASSET_TYPE_NOTECARD, Card, NotecardFetch, NotecardInbox};
use uuid::Uuid;

use crate::remote_asset::AssetClient;

/// Spawn the one notecard worker. The inbox comes from
/// [`TerrainFrame::notecard_inbox`], and every job it takes back the frame's
/// `region.notecard-fetch-jobs` slot; `assets` is the region's asset service
/// client. The drain ends when the frame drops its sender, as every drive's
/// does.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: NotecardInbox,
    assets: AssetClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, assets).await;
    })
}

async fn run(frame: Arc<TerrainFrame>, mut inbox: NotecardInbox, assets: AssetClient) {
    while let Some(job) = inbox.recv().await {
        let asset = job.asset;
        let fetch = fetch_card(&assets, asset).await;
        if let Err(error) = frame.notecard_fetched(job, fetch) {
            tracing::warn!("ferroan-region: the notecard fetch answer was not posted: {error}");
        }
    }
}

/// The pin's fetch half (415-439): the asset GET, the type check at 420, and
/// the card's parse with the frame's own rules. Split out from the drain loop
/// so a test can drive it against a service without a frame, as
/// `give_drive`'s is. Every failure is the pin's one fetch failure: the
/// frame shouts the miss and sends no event.
async fn fetch_card(assets: &AssetClient, asset: Uuid) -> NotecardFetch {
    match assets.get(asset).await {
        Ok(Some(fetched)) if (fetched.type_code as i32) == ASSET_TYPE_NOTECARD => {
            NotecardFetch::Card(Arc::new(Card::from_asset(&fetched.data)))
        }
        _ => NotecardFetch::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use ferroan_scene::notecard::ASSET_TYPE_LSL_TEXT;
    use ferroan_scene::{
        EngineLayout, INV_TYPE_LSL, ObjectGroup, RegionNote, RegionScriptItem, RegionScriptOutcome,
        RegionSink, blank_item, blank_part,
    };
    use std::time::Duration;

    /// The card asset the mock serves and the reads name.
    fn card_asset() -> Uuid {
        Uuid::from_u128(0x375_0031)
    }

    /// The mock asset service (the `region_scripts` tests' shape): one GET
    /// route answering the card asset — the only id it knows — with `kind`'s
    /// bytes and type, and 404 for every other id. `None` serves nothing at
    /// all.
    async fn mock_asset_server(kind: Option<(i8, Vec<u8>)>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let card = card_asset();
        let app = axum::Router::new().route(
            "/assets/{id}",
            axum::routing::get(
                move |axum::extract::Path(id): axum::extract::Path<String>| {
                    let kind = kind.clone();
                    async move {
                        let Ok(asset_id) = Uuid::parse_str(&id) else {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        };
                        if asset_id != card {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        }
                        let Some((type_code, data)) = kind else {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        };
                        let asset = ferroan_services::Asset {
                            id: asset_id,
                            name: "card".to_owned(),
                            description: String::new(),
                            type_code,
                            local: false,
                            temporary: false,
                            creator_id: Uuid::nil().to_string(),
                            flags: 0,
                            data,
                            upload_attempts: 0,
                        };
                        (
                            axum::http::StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "text/xml")],
                            ferroan_services::encode_asset(&asset),
                        )
                            .into_response()
                    }
                },
            ),
        );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        base
    }

    fn asset_client(base: &str) -> AssetClient {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        AssetClient::new(base, http).unwrap()
    }

    /// The card the mock serves: the two lines the reads answer from.
    fn card_bytes() -> Vec<u8> {
        b"line one\nline two".to_vec()
    }

    /// The fetch parses the notecard asset with the frame's rules: the two
    /// lines, the count the count read answers and the first line the line
    /// read answers.
    #[tokio::test]
    async fn the_fetch_parses_the_notecard_asset() {
        let base = mock_asset_server(Some((ASSET_TYPE_NOTECARD as i8, card_bytes()))).await;
        let assets = asset_client(&base);
        let fetch = fetch_card(&assets, card_asset()).await;
        let NotecardFetch::Card(card) = fetch else {
            panic!("the notecard asset read as the fetch failure");
        };
        assert_eq!(card.line_count(), 2);
        assert_eq!(card.line(0).unwrap(), "line one");
        assert_eq!(
            card.line(1).unwrap(),
            "line two",
            "the parsed card is not the asset's text"
        );
    }

    /// The pin's type check (420): an asset of another type is the fetch
    /// failure — the same observable as no asset at all.
    #[tokio::test]
    async fn a_wrong_type_asset_is_the_fetch_failure() {
        // 11 is the texture type: an inventory of the wrong kind names a
        // notecard and is not one.
        let base = mock_asset_server(Some((11, card_bytes()))).await;
        let assets = asset_client(&base);
        let fetch = fetch_card(&assets, card_asset()).await;
        assert!(
            matches!(fetch, NotecardFetch::Failed),
            "the wrong-type asset was parsed as a card"
        );
    }

    /// The service's null answer (420-421): no asset at all is the fetch
    /// failure. The mock serves only the card asset; this id is nothing.
    #[tokio::test]
    async fn a_missing_asset_is_the_fetch_failure() {
        let base = mock_asset_server(Some((ASSET_TYPE_NOTECARD as i8, card_bytes()))).await;
        let assets = asset_client(&base);
        let fetch = fetch_card(&assets, Uuid::from_u128(0x375_0099)).await;
        assert!(
            matches!(fetch, NotecardFetch::Failed),
            "the missing asset was not the fetch failure"
        );
    }

    /// An undecodable body is the pin's catch (433-438): the fetch failure,
    /// with the transport failure the client already collapses into it.
    #[tokio::test]
    async fn an_undecodable_asset_is_the_fetch_failure() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = axum::Router::new().route(
            "/assets/{id}",
            axum::routing::get(|| async {
                (
                    axum::http::StatusCode::OK,
                    b"not an asset document".to_vec(),
                )
            }),
        );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let assets = asset_client(&base);
        let fetch = fetch_card(&assets, card_asset()).await;
        assert!(
            matches!(fetch, NotecardFetch::Failed),
            "the undecodable body was not the fetch failure"
        );
    }

    /// The end-to-end flow over the real HTTP path: the frame's read queues
    /// the job, this worker fetches the card from the mock service, and the
    /// frame's answer reaches the script as the dataserver event — the whole
    /// row on the production wiring, the one test that runs every piece at
    /// once. The frame replay in `ferroan-scene` proves the same flow with
    /// the fetch's answer handed in; this proves the worker's half of it. The
    /// script thread runs on its own real clock here, as in production: the
    /// call's fetch pause parks the handler, the wake says the key, and the
    /// worker's answer — real HTTP, the frame's request loop, the fan-out and
    /// the event — follows within the wait bound.
    #[tokio::test]
    async fn the_worker_answers_the_frame_end_to_end() {
        const ROOT: Uuid = Uuid::from_u128(0x375_0101);
        const SCRIPT_ITEM: Uuid = Uuid::from_u128(0x375_0111);
        const CARD_ITEM: Uuid = Uuid::from_u128(0x375_0141);

        let base = mock_asset_server(Some((ASSET_TYPE_NOTECARD as i8, card_bytes()))).await;
        let assets = asset_client(&base);

        let mut part = blank_part();
        part.uuid = ROOT;
        let mut script_row = blank_item(1);
        script_row.item_id = SCRIPT_ITEM;
        script_row.inv_type = INV_TYPE_LSL;
        script_row.asset_type = ASSET_TYPE_LSL_TEXT;
        script_row.name = "main".to_owned();
        script_row.running = true;
        part.items.push(script_row);
        let mut card_row = blank_item(1);
        card_row.item_id = CARD_ITEM;
        card_row.asset_type = ASSET_TYPE_NOTECARD;
        card_row.asset_id = card_asset();
        card_row.name = "card".to_owned();
        card_row.running = true;
        part.items.push(card_row);

        let frame = Arc::new(
            TerrainFrame::with_objects(
                None,
                Arc::new(vec![ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part],
                }]),
                None,
            )
            .unwrap(),
        );

        let inbox = frame.notecard_inbox().expect("the inbox is there");
        let worker = spawn(Arc::clone(&frame), inbox, assets);

        // The sink's notes arrive on a channel the test awaits: the runtime
        // stays live for the mock service and the worker while it waits.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let started = frame
            .start_region_script(
                RegionScriptItem {
                    item_id: SCRIPT_ITEM,
                    part_id: ROOT,
                    asset_id: Uuid::nil(),
                },
                SCRIPT,
                true,
                sink,
                EngineLayout::new("InWorldz.Phlox"),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert!(
            matches!(started, RegionScriptOutcome::Started { .. }),
            "the reader did not start: {started:?}"
        );

        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        let mut says: Vec<String> = Vec::new();
        loop {
            let note = tokio::time::timeout_at(deadline, rx.recv())
                .await
                .expect("the worker's answer never reached the script");
            match note {
                Some(RegionNote::Says(s)) => {
                    for say in s {
                        says.push(String::from_utf8_lossy(&say.message).into_owned());
                    }
                }
                Some(_) => {}
                None => panic!("the sink closed before the answer: {says:?}"),
            }
            if says.iter().any(|s| s == "line: line one") {
                break;
            }
        }
        assert!(
            says.iter().any(|s| s == "asked"),
            "the call did not answer its key: {says:?}"
        );
        assert!(
            !says.iter().any(|s| s.starts_with("Script error")),
            "the fetch failed where the mock serves the card: {says:?}"
        );
        worker.abort();
    }

    /// The reader: one line of the prim's notecard, the key reported as the
    /// call answers it and the event's text said when it lands.
    const SCRIPT: &[u8] = br#"default {
    state_entry() {
        key q = llGetNotecardLine("card", 0);
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
    dataserver(key query_id, string data) { llSay(0, "line: " + data); }
}"#;
}
