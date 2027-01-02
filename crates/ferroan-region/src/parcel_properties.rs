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
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (EventManagerOnRegisterCaps 2083-2092, ProcessPropertiesUpdate
//       2094-2192: the method gate 2096-2100, the client lookup 2102-2107,
//       the parse 2109-2121, the land-list lookup 2125-2136, the update and
//       the trigger 2182-2183, the catch 2185-2189 and the 200 2191)
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleStreamHandler.cs
//     (Handle 76-104: the registration carries no auth, and the catch at
//       98-101 answers 500 to anything the process throws)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `ParcelPropertiesUpdate` cap: the viewer's About Land panel writing
//! the parcel.
//!
//! `LandManagementModule.EventManagerOnRegisterCaps` (2083-2092) registers
//! the cap on every agent's cap set as a `SimpleStreamHandler` on a random
//! path, beside `RemoteParcelRequest` (Q701a), and `caps_policy` grants it
//! in the same unconditional group. The handler is
//! [`ProcessPropertiesUpdate` 2094-2192], which answers a method other than
//! POST with 404 (2096-2100), an agent the scene does not hold with 410 and
//! the warning at 2104 (2102-2107), a body that is not LLSD XML, not a map,
//! or one whose `user_location` or `user_look_at` string
//! `Vector3.Parse` refuses with 400 (2109-2121), and a local id the land
//! list does not hold with 404 and the warning at 2133 (2125-2136). The
//! body maps onto the `LandUpdateArgs` in
//! [`cap_args_from_body`](ferroan_scene::parcels::cap_body::cap_args_from_body)
//! — the message's `Deserialize`, the module's `obscure_moap` key and the
//! `see_avs` triad — and the update queues onto the frame, which stores the
//! parcel and runs the wrapper's walk (Q647) with the setter re-check the
//! cap's `see_avs` edit arms (Q660, TB328 in docs/found/Q647.md). A success
//! answers 200 (2191), and any exception the pin's own process throws inside
//! the second try answers 500 (2185-2189 under `SimpleStreamHandler`'s catch
//! 98-101).
//!
//! The trigger at 2183, `EventManager.TriggerOnParcelPropertiesUpdateRequest`
//! (`EventManager.cs` 3318), has no subscribers in the pin's tree, so firing
//! it is a no-op and this handler does not fire it either.
//!
//! # Divergences
//!
//! [docs/found/Q660.md](../../../docs/found/Q660.md) records every departure
//! this module makes from the pin: a frame that is not up or a presence read
//! it cannot answer, the agent's absence answering 410 like the pin's failed
//! `TryGetClient` and the read's failure the 500 the pin's HTTP layer would
//! give an escaping exception; the edit queue refusing a post (`region.scene-
//! inbound`), which the pin's synchronous update cannot do, answering the 500
//! the second try's catch would give rather than a 200 for an edit that did
//! not store; and [`CAP_TEXT_LIMIT`], Ferroan's bound on the six text strings
//! the cap writes, which the pin does not have and whose refusal answers the
//! pin's bad request with [`PARCEL_CAP_TEXT`] reported ([docs/LIMITS.md]
//! (../../../docs/LIMITS.md)).

use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::AtomicU32;

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapExchange, CapService};
use ferroan_diag::{Kind, PARCEL_CAP_TEXT};
use ferroan_llsd::{Llsd, from_xml};
use ferroan_scene::TerrainFrame;
use ferroan_scene::parcels::cap_body::{cap_args_from_body, cap_local_id_from_body};

/// The cap name `EventManagerOnRegisterCaps` (2087) registers.
const CAP_NAME: &str = "ParcelPropertiesUpdate";
/// `HttpResponse.DefaultContentType` (`OSHttpServer/HttpResponse.cs` 10).
/// The cap sets no content type on any path, so every answer carries it, as
/// the pin's HTTP layer writes it.
const DEFAULT_MIME: &str = "text/html;charset=UTF-8";
/// Ferroan's bound, not the pin's, on each of the six text strings the body
/// writes into the parcel — `name`, `description`, `media_desc`, `media_type`,
/// `media_url` and `music_url` — so one edit stores at most 6144 bytes of
/// parcel text inside the 8 MiB body cap
/// ([docs/LIMITS.md](../../../docs/LIMITS.md)'s `parcel.cap-text`). The
/// refusal reports the id, answers the pin's bad request and leaves the
/// stored parcel untouched, as `region.object-media-update-bytes` does for
/// the media write.
const CAP_TEXT_LIMIT: usize = 1024;

/// Answers the `ParcelPropertiesUpdate` cap for one region.
pub struct ParcelPropertiesCaps {
    /// The region frame: the presence lookup stands in for the pin's
    /// `TryGetClient` (2102), the land-list lookup for its `m_landList`
    /// (2125-2136), and the edit queues onto the frame thread, which stores
    /// the parcel and runs the wrapper's walk (Q647). `None` before the
    /// frame is up: the handler answers 410, the pin's absent-client answer,
    /// because there is no scene to look the agent up in (docs/found/Q660.md).
    frame: Option<Arc<TerrainFrame>>,
}

impl ParcelPropertiesCaps {
    pub fn new(frame: Option<Arc<TerrainFrame>>) -> Self {
        Self { frame }
    }

    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    /// The handler, in the pin's order (LandManagementModule.cs 2094-2192).
    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if exchange.name != CAP_NAME {
            return CapAnswer::miss();
        }
        // 2096-2100: a method other than POST is 404, compared ordinally as
        // the pin compares `request.HttpMethod`.
        if exchange.method != "POST" {
            return status(StatusCode::NOT_FOUND, Vec::new());
        }
        // 2102-2107: `!m_scene.TryGetClient(agentID, out client)` warns and
        // answers 410. The frame's presence read is the lookup this crate
        // has for it; the frame's absence is the agent's absence, and a read
        // the frame cannot answer is a server fault, so it is the 500 the
        // pin's HTTP layer would give an escaping exception
        // (docs/found/Q660.md).
        let Some(frame) = &self.frame else {
            tracing::warn!(
                "ferroan-region: ParcelPropertiesUpdate for {} with no frame up",
                exchange.agent_id
            );
            return status(StatusCode::GONE, Vec::new());
        };
        let present = match frame.presence(exchange.agent_id) {
            Ok(pending) => match pending.wait().await {
                Ok(present) => present,
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the ParcelPropertiesUpdate presence read failed: {error}"
                    );
                    return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
                }
            },
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the ParcelPropertiesUpdate presence read failed: {error}"
                );
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            }
        };
        if present.is_none() {
            // 2104's warning, for the lookup this crate's presence stands in.
            tracing::warn!(
                "ferroan-region: ParcelPropertiesUpdate: unable to retrieve the client for {}",
                exchange.agent_id
            );
            return status(StatusCode::GONE, Vec::new());
        }
        // 2109-2121: the body is LLSD XML that deserializes to a map, and
        // the message's `Deserialize` runs — a string `Vector3.Parse`
        // refuses throws inside the first catch, which answers 400. The body
        // is already inside `region.cap-body-bytes` (8 MiB).
        let Ok(parsed) = from_xml(&exchange.body) else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        if !matches!(parsed, Llsd::Map(_)) {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        }
        let Ok(args) = cap_args_from_body(&parsed) else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        // 2123, then 2125-2136: the local id, and the land list's answer to
        // it. The pin reads `m_landList` on the HTTP thread under its lock;
        // the frame answers from the map every edit drained before it, and
        // the warning at 2133 is this crate's for the miss.
        let local_id = cap_local_id_from_body(&parsed);
        let known = match frame.parcel_known(local_id) {
            Ok(pending) => match pending.wait().await {
                Ok(known) => known,
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the ParcelPropertiesUpdate parcel read failed: {error}"
                    );
                    return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
                }
            },
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the ParcelPropertiesUpdate parcel read failed: {error}"
                );
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            }
        };
        if !known {
            tracing::warn!(
                "ferroan-region: ParcelPropertiesUpdate: unable to find parcel {local_id}"
            );
            return status(StatusCode::NOT_FOUND, Vec::new());
        }
        // Ferroan's bound, after the pin's lookups, so every status the pin
        // answers for a body it accepts stays the pin's. The six strings in
        // the message's read order, so one body over two bounds reports the
        // first.
        for (field, text) in [
            ("description", args.desc.as_str()),
            ("media_desc", args.media_description.as_str()),
            ("media_type", args.media_type.as_str()),
            ("media_url", args.media_url.as_str()),
            ("music_url", args.music_url.as_str()),
            ("name", args.name.as_str()),
        ] {
            if text.len() > CAP_TEXT_LIMIT {
                tracing::warn!(
                    "ferroan-region: the ParcelPropertiesUpdate {field} is {} bytes, past {CAP_TEXT_LIMIT}",
                    text.len()
                );
                return refuse_bound(text.len(), &exchange.name);
            }
        }
        // 2182: the update queues onto the frame, which stores the parcel
        // and runs the wrapper's walk — the overlay, the per-presence sends
        // and the setter re-check the cap's see-av edit arms (Q647, Q660).
        // The pin runs it synchronously and so cannot fail to store; a queue
        // that refuses the post answers the 500 the second try's catch
        // (2185-2189) would give an escaping exception, not the 200 for an
        // edit that did not store (docs/found/Q660.md). The trigger at 2183
        // has no subscribers in the pin's tree and is not fired.
        if let Err(error) = frame.parcel_properties_update(exchange.agent_id, local_id, args) {
            tracing::warn!(
                "ferroan-region: the ParcelPropertiesUpdate queue refused the edit: {error}"
            );
            return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
        }
        // 2191.
        status(StatusCode::OK, Vec::new())
    }
}

/// A bound hit: the refusal reports its id, limit and observed length under
/// the door's own route, and the request answers the pin's bad request, as
/// `object_media`'s `refuse_bound` does for the media write.
fn refuse_bound(observed: usize, route: &str) -> CapAnswer {
    ferroan_diag::refuse(
        PARCEL_CAP_TEXT,
        Kind::Hard,
        CAP_TEXT_LIMIT as u64,
        observed as u64,
        route,
    );
    status(StatusCode::BAD_REQUEST, Vec::new())
}

fn status(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: DEFAULT_MIME.to_owned(),
        body,
        content_range: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_llsd::to_xml;
    use ferroan_scene::parcels::test_parcel_cover;
    use ferroan_scene::{AvatarLook, DeleteRights, Presence, ViewerLink};
    use std::sync::Mutex;
    use uuid::Uuid;

    /// The acting agent, the parcel cover's owner and the logged-in presence:
    /// one agent edits its own parcel, as the pin's owner does.
    const AGENT: uuid::Uuid = uuid::Uuid::from_u128(9);
    /// The cover parcel's local id (`test_parcel_cover` builds one parcel over
    /// the whole region with local id 1).
    const COVER: i32 = 1;

    fn presence() -> Presence {
        Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 16.0,
        }
    }

    /// A frame over the one-parcel cover with a recording parcel sender, and
    /// `AGENT` logged in when asked. The sender is how the test reads the
    /// stored parcel: the element a `ParcelPropertiesRequest` answers carries
    /// the live map's row, while `TerrainFrame::parcels` is the load-time
    /// copy an edit never touches (docs/found/Q647.md's arrival-overlay
    /// lesson).
    async fn frame(logged_in: bool) -> (Arc<TerrainFrame>, Arc<Mutex<Vec<Vec<u8>>>>) {
        if logged_in {
            frame_for(AGENT, AGENT).await
        } else {
            region(AGENT).await
        }
    }

    /// A frame over the one-parcel cover owned by `owner`, with `acting`
    /// logged in over it, the viewer circuit attached and the arrival
    /// complete: the walk's receiver is a root with a presence, so
    /// `send_land_update` sends the snap element, which lands in the
    /// recording sender. The replay's stranger acts over a cover the owner
    /// holds, and every other row acts its own.
    async fn frame_for(owner: Uuid, acting: Uuid) -> (Arc<TerrainFrame>, Arc<Mutex<Vec<Vec<u8>>>>) {
        let (frame, sent) = region(owner).await;
        frame
            .post_login(acting, presence(), acting)
            .unwrap()
            .wait()
            .await
            .unwrap();
        attach(&frame, acting).await;
        // The arrival `CompleteMovement` runs: the record turns root, the
        // parcel stamps under it and the walk's child skip (1654-1655) lets
        // it hear the edit. A logged-in pose alone is a child here, and the
        // walk would answer it at -10000.
        frame
            .arrive(acting, presence(), [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        (frame, sent)
    }

    /// The viewer circuit `UseCircuitCode` opens: the walk's receiver, and
    /// the feed the visibility sends go to.
    async fn attach(frame: &TerrainFrame, agent: Uuid) {
        let link = ViewerLink {
            feed: frame.new_feed(),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: agent.to_string(),
                last_name: "Resident".to_owned(),
                title: String::new(),
                visual_params: vec![1, 2, 3],
                texture: vec![4, 5],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
    }

    /// The frame and the recording sender, nobody logged in.
    async fn region(owner: Uuid) -> (Arc<TerrainFrame>, Arc<Mutex<Vec<Vec<u8>>>>) {
        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(test_parcel_cover(owner, 0)))
                .expect("a region with no heightmap still starts a frame"),
        );
        let sent: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
        {
            let sent = Arc::clone(&sent);
            frame
                .set_parcel_sender(Arc::new(move |_agent: Uuid, element: &[u8]| {
                    sent.lock().unwrap().push(element.to_vec())
                }))
                .unwrap()
                .wait()
                .await
                .unwrap();
        }
        (frame, sent)
    }

    fn exchange(method: &str, body: Vec<u8>) -> CapExchange {
        exchange_for(method, body, AGENT)
    }

    /// The exchange for a row's acting agent.
    fn exchange_for(method: &str, body: Vec<u8>, agent: Uuid) -> CapExchange {
        CapExchange {
            name: CAP_NAME.to_owned(),
            path: "/CAPS/x0000/".to_owned(),
            method: method.to_owned(),
            query: String::new(),
            range: None,
            body,
            agent_id: agent,
            peer: None,
        }
    }

    /// The body as LLSD XML over the pin's message keys.
    fn body(pairs: &[(&str, Llsd)]) -> Vec<u8> {
        let mut map = Llsd::new_map();
        for (key, value) in pairs {
            map.insert((*key).to_owned(), value.clone());
        }
        to_xml(&map)
    }

    fn int(value: i32) -> Llsd {
        Llsd::Integer(value)
    }

    fn text(value: &str) -> Llsd {
        Llsd::String(value.to_owned())
    }

    /// The element a `ParcelPropertiesRequest` over the cover answers, which
    /// is the live map's row.
    async fn parcel_element(frame: &TerrainFrame, sent: &Mutex<Vec<Vec<u8>>>) -> String {
        element_for(frame, sent, AGENT).await
    }

    /// The element a `ParcelPropertiesRequest` from `agent` answers. The
    /// frame loop drains the inbound channel before it answers a request, so
    /// the element comes after every edit posted before it.
    async fn element_for(frame: &TerrainFrame, sent: &Mutex<Vec<Vec<u8>>>, agent: Uuid) -> String {
        frame
            .parcel_request(
                agent,
                ferroan_scene::parcels::PropertiesRequest {
                    west: 0.0,
                    south: 0.0,
                    east: 256.0,
                    north: 256.0,
                    sequence_id: 0,
                    snap_selection: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let bytes = sent
            .lock()
            .unwrap()
            .last()
            .cloned()
            .expect("the request answers an element");
        String::from_utf8(bytes).expect("the element is UTF-8 XML")
    }

    /// The element's `Name` string, as the pin's writer spells it.
    fn name_of(element: &str) -> &str {
        let (_, rest) = element
            .split_once("<key>Name</key><string>")
            .expect("the element carries a name");
        rest.split_once("</string>").expect("the name closes").0
    }

    /// The element's `SeeAVs` boolean, as the pin's writer spells it.
    fn see_avs_of(element: &str) -> bool {
        let (_, rest) = element
            .split_once("<key>SeeAVs</key><boolean>")
            .expect("the element carries SeeAVs");
        match rest.split_once("</").expect("the boolean closes").0 {
            "1" => true,
            "0" => false,
            other => panic!("SeeAVs is neither boolean: {other}"),
        }
    }

    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The doors before any body: a foreign name is a miss left to the next
    /// service, and a method other than POST is the pin's 404 (2096-2100),
    /// read before the client lookup.
    #[tokio::test]
    async fn a_foreign_name_misses_and_a_get_is_the_not_found() {
        let caps = ParcelPropertiesCaps::new(None);
        let mut foreign = exchange("POST", body(&[("local_id", int(COVER))]));
        foreign.name = "EstateAccess".to_owned();
        assert!(!caps.handle(foreign).await.handled);
        let answer = caps
            .handle(exchange("GET", body(&[("local_id", int(COVER))])))
            .await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
        assert!(answer.body.is_empty());
        assert_eq!(answer.content_type, DEFAULT_MIME);
    }

    /// The frameless cap and the agent the frame does not hold are the pin's
    /// failed `TryGetClient` (2102-2107): 410, with the warning the pin
    /// writes.
    #[tokio::test]
    async fn an_absent_frame_and_an_absent_agent_are_the_gone() {
        let posted = body(&[("local_id", int(COVER)), ("name", text("Edited"))]);

        // No frame up: there is no scene to look the agent up in.
        let caps = ParcelPropertiesCaps::new(None);
        let answer = caps.handle(exchange("POST", posted.clone())).await;
        assert_eq!(answer.status, StatusCode::GONE);
        assert!(answer.handled);

        // The frame is up but the agent never logged in.
        let (frame, _sent) = frame(false).await;
        let caps = ParcelPropertiesCaps::new(Some(frame));
        let answer = caps.handle(exchange("POST", posted)).await;
        assert_eq!(answer.status, StatusCode::GONE);
    }

    /// The first catch (2109-2121): a body that is not LLSD XML, not a map,
    /// or one whose `user_location` string `Vector3.Parse` refuses, is the
    /// 400. The parse precedes the land-list lookup, so these answer 400 for
    /// a parcel that would not be found anyway and for one that would.
    #[tokio::test]
    async fn a_body_the_pin_refuses_is_the_bad_request() {
        let (frame, _sent) = frame(true).await;
        let caps = ParcelPropertiesCaps::new(Some(frame));

        // Not LLSD at all.
        let answer = caps
            .handle(exchange("POST", b"not llsd at all".to_vec()))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        // LLSD, but not a map: the `(OSDMap)` cast throws.
        let answer = caps
            .handle(exchange(
                "POST",
                b"<llsd><array><integer>1</integer></array></llsd>".to_vec(),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        // A map whose `user_location` is a string the pin's `Vector3.Parse`
        // refuses: the throw escapes `Deserialize` into the first catch. The
        // form is the fixture's four-component one, whose third component
        // slice is `"3,4"` and fails `float.TryParse`.
        let answer = caps
            .handle(exchange(
                "POST",
                body(&[("local_id", int(COVER)), ("user_location", text("1,2,3,4"))]),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    }

    /// The trailing-comma vector body: the decompiled `Vector3.Parse`'s third
    /// `Slice` bounds-violates there — `ArgumentOutOfRangeException` rather
    /// than the `FormatException` the other refusals throw — and the first
    /// catch is bare (2117), so every escaping throw answers the same 400,
    /// before any lookup or store. The port refuses the shape instead of
    /// panicking on the slice.
    #[tokio::test]
    async fn a_trailing_comma_vector_body_is_the_bad_request() {
        let (frame, _sent) = frame(true).await;
        let caps = ParcelPropertiesCaps::new(Some(frame));
        let answer = caps
            .handle(exchange(
                "POST",
                body(&[("local_id", int(COVER)), ("user_location", text("1,22,"))]),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    }

    /// The land-list miss (2125-2136): a local id the map does not hold is
    /// the 404 with the pin's warning, and the miss reads the live map —
    /// after the parse, so a body over an unknown parcel still answers 400
    /// for the vector above.
    #[tokio::test]
    async fn an_unknown_parcel_is_the_not_found() {
        let (frame, _sent) = frame(true).await;
        let caps = ParcelPropertiesCaps::new(Some(frame));
        let answer = caps
            .handle(exchange(
                "POST",
                body(&[("local_id", int(999)), ("name", text("Edited"))]),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
        assert!(answer.body.is_empty());
    }

    /// The success path (2182, 2191): the edit queues, the frame stores it,
    /// and the answer is the 200 with the default content type. The triad
    /// rule shows through the stored parcel: absent `see_avs` sets all three
    /// true (2176-2180), present `see_avs` writes the three keys (2169-2175).
    #[tokio::test]
    async fn a_known_parcel_stores_the_edit_and_answers_ok() {
        let (frame, sent) = frame(true).await;
        let caps = ParcelPropertiesCaps::new(Some(Arc::clone(&frame)));

        // The triad absent: see-avs, any-av-sounds and group-av-sounds all
        // true whatever the parcel stored. The element proves the stored row
        // through the read the viewer's own request makes.
        let answer = caps
            .handle(exchange(
                "POST",
                body(&[
                    ("local_id", int(COVER)),
                    ("name", text("Edited by cap")),
                    ("description", text("hello")),
                ]),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert!(answer.body.is_empty());
        assert_eq!(answer.content_type, DEFAULT_MIME);
        let element = parcel_element(&frame, &sent).await;
        assert_eq!(name_of(&element), "Edited by cap");
        assert!(see_avs_of(&element), "absent see_avs sets the triad true");
        assert!(
            element.contains("<key>Desc</key><string>hello</string>"),
            "the description stores"
        );

        // The triad present: the stored bit follows the key.
        let answer = caps
            .handle(exchange(
                "POST",
                body(&[
                    ("local_id", int(COVER)),
                    ("name", text("Edited by cap")),
                    ("see_avs", Llsd::Boolean(false)),
                    ("any_av_sounds", Llsd::Boolean(false)),
                    ("group_av_sounds", Llsd::Boolean(false)),
                ]),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let element = parcel_element(&frame, &sent).await;
        assert_eq!(name_of(&element), "Edited by cap");
        assert!(!see_avs_of(&element), "present see_avs writes the keys");
    }

    /// Ferroan's bound on the six text strings (`parcel.cap-text`): one
    /// string past 1024 bytes is the pin's bad request with the refusal
    /// reported, and the stored parcel keeps its previous text. The bound is
    /// per string, so six strings at the bound store.
    #[tokio::test]
    async fn the_text_bound_refuses_and_reports() {
        let (frame, sent) = frame(true).await;
        let caps = ParcelPropertiesCaps::new(Some(Arc::clone(&frame)));
        let before = ferroan_diag::metrics();

        let long = "x".repeat(CAP_TEXT_LIMIT + 1);
        let answer = caps
            .handle(exchange(
                "POST",
                body(&[("local_id", int(COVER)), ("name", text(&long))]),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert!(answer.body.is_empty());
        let after = ferroan_diag::metrics();
        assert_eq!(
            refuse_count(&after, PARCEL_CAP_TEXT),
            refuse_count(&before, PARCEL_CAP_TEXT) + 1,
            "the refusal crossed the bound and was not reported"
        );
        // The refusal left the stored parcel alone: its element still carries
        // the cover's own name.
        let element = parcel_element(&frame, &sent).await;
        assert_eq!(name_of(&element), "Your Parcel");

        // Every string at the bound stores: the bound is per string.
        let at_bound = "x".repeat(CAP_TEXT_LIMIT);
        let answer = caps
            .handle(exchange(
                "POST",
                body(&[
                    ("local_id", int(COVER)),
                    ("name", text(&at_bound)),
                    ("description", text(&at_bound)),
                    ("media_desc", text(&at_bound)),
                    ("media_type", text(&at_bound)),
                    ("media_url", text(&at_bound)),
                    ("music_url", text(&at_bound)),
                ]),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let element = parcel_element(&frame, &sent).await;
        assert_eq!(
            name_of(&element),
            at_bound,
            "six strings at the bound store"
        );
    }

    /// The Pin10 recording's request rows: the body each row posted through
    /// the pin's own encoder, the status and content type the pin's handler
    /// answered, and the stored `LandData` before and after. Every row runs
    /// through the handler here, so a regenerated fixture moves these
    /// assertions with it.
    const FIXTURE: &str = include_str!("../../../fixtures/parcel-props-cap/cases.json");

    #[derive(serde::Deserialize)]
    struct Fixture {
        requests: Vec<RequestRow>,
    }

    #[derive(serde::Deserialize)]
    struct RequestRow {
        label: String,
        body: String,
        method: String,
        acting: String,
        in_client_manager: bool,
        /// The oracle seated the acting presence over this row's world, and
        /// the recording client took the seat: the only rows whose walk
        /// sends a recording can reach.
        presence: bool,
        status: u16,
        content_type: String,
        body_length: usize,
        before: serde_json::Value,
        after: serde_json::Value,
        /// The walk's sends the recording client captured, and null for
        /// every row whose world seated no recording client.
        sends: Option<Vec<serde_json::Value>>,
    }

    /// The pin's stranger: the oracle's `Id("b1")` literal, the acting id of
    /// the one row the cover's owner does not act. The ids live in different
    /// spaces and only the row's shape travels between them; Ferroan seats
    /// the stranger as his own presence.
    const STRANGER_ID: &str = "00000000-0000-4000-8000-0000000000b1";
    /// The stranger's Ferroan presence.
    const USTRANGER: Uuid = Uuid::from_u128(10);

    /// The element's string for `key`, the empty element's `<string />` form
    /// as the empty string and the writer's escapes read back.
    fn string_of(element: &str, key: &str) -> String {
        let open = format!("<key>{key}</key>");
        let (_, rest) = element
            .split_once(&open)
            .unwrap_or_else(|| panic!("the element carries {key}"));
        if rest.starts_with("<string />") {
            return String::new();
        }
        let (_, value) = rest
            .split_once("<string>")
            .unwrap_or_else(|| panic!("{key} is a string"));
        unescape(
            value
                .split_once("</string>")
                .unwrap_or_else(|| panic!("{key} closes"))
                .0,
        )
    }

    /// The writer's escapes back: the four entities before the ampersand, so
    /// an escaped `&amp;lt;` reads back as the text `&lt;`.
    fn unescape(text: &str) -> String {
        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&")
    }

    /// The element's boolean for `key`.
    fn bool_of(element: &str, key: &str) -> bool {
        let open = format!("<key>{key}</key><boolean>");
        let (_, rest) = element
            .split_once(&open)
            .unwrap_or_else(|| panic!("the element carries {key}"));
        match rest.split_once("</").expect("the boolean closes").0 {
            "1" => true,
            "0" => false,
            other => panic!("{key} is neither boolean: {other}"),
        }
    }

    /// The element's integer for `key`, the zero element's `<integer />` form
    /// as zero.
    fn int_of(element: &str, key: &str) -> i32 {
        let open = format!("<key>{key}</key>");
        let (_, rest) = element
            .split_once(&open)
            .unwrap_or_else(|| panic!("the element carries {key}"));
        if rest.starts_with("<integer />") {
            return 0;
        }
        let (_, value) = rest
            .split_once("<integer>")
            .unwrap_or_else(|| panic!("{key} is an integer"));
        value
            .split_once("</integer>")
            .unwrap_or_else(|| panic!("{key} closes"))
            .0
            .parse()
            .expect("the integer is a number")
    }

    /// The element's real for `key`, the zero form the writer spells
    /// `<real>0</real>`.
    fn real_of(element: &str, key: &str) -> f32 {
        let open = format!("<key>{key}</key><real>");
        let (_, rest) = element
            .split_once(&open)
            .unwrap_or_else(|| panic!("the element carries {key}"));
        rest.split_once("</real>")
            .unwrap_or_else(|| panic!("{key} closes"))
            .0
            .parse()
            .expect("the real is a number")
    }

    /// The element's 32-bit unsigned big-endian field for `key`, as the
    /// writer's `uint_binary` carries it.
    fn uint_of(element: &str, key: &str) -> u32 {
        use base64::Engine as _;
        let open = format!("<key>{key}</key><binary>");
        let (_, rest) = element
            .split_once(&open)
            .unwrap_or_else(|| panic!("the element carries {key}"));
        let encoded = rest
            .split_once("</binary>")
            .unwrap_or_else(|| panic!("{key} closes"))
            .0;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .expect("the binary is base64");
        u32::from_be_bytes(bytes.try_into().expect("four bytes"))
    }

    /// The element's uuid for `key`, the nil element's `<uuid />` form as the
    /// nil uuid.
    fn uuid_of(element: &str, key: &str) -> Uuid {
        let open = format!("<key>{key}</key>");
        let (_, rest) = element
            .split_once(&open)
            .unwrap_or_else(|| panic!("the element carries {key}"));
        if rest.starts_with("<uuid />") {
            return Uuid::nil();
        }
        let (_, value) = rest
            .split_once("<uuid>")
            .unwrap_or_else(|| panic!("{key} is a uuid"));
        Uuid::parse_str(
            value
                .split_once("</uuid>")
                .unwrap_or_else(|| panic!("{key} closes"))
                .0,
        )
        .expect("the uuid parses")
    }

    /// Every request row of the recording: the body the pin's own encoder
    /// wrote through Ferroan's handler, the pin's status, content type and
    /// body length against Ferroan's, and — where the row stores — the
    /// stored fields the recording's `after` carries, read back through the
    /// element a viewer's request gets. The pin's cap does not echo, so the
    /// compared fields are the args' values and not the stored row's before:
    /// an absent key stores the `LandUpdateArgs` default over it.
    #[tokio::test]
    async fn every_request_row_answers_what_the_pin_answered() {
        let fixture: Fixture = serde_json::from_str(FIXTURE).expect("the fixture parses");
        assert!(
            fixture.requests.len() >= 19,
            "the fixture carries the request rows"
        );
        for row in &fixture.requests {
            // The pin's stranger acts the one row the cover's owner does
            // not; every other row acts the owner.
            let stranger = row.acting == STRANGER_ID;
            let acting = if stranger { USTRANGER } else { AGENT };
            // The absent-agent rows hold no client, so no presence answers;
            // every other row's agent is logged in, the stranger over a
            // cover he does not own.
            let (frame, sent) = if row.in_client_manager {
                frame_for(AGENT, acting).await
            } else {
                region(AGENT).await
            };
            let caps = ParcelPropertiesCaps::new(Some(Arc::clone(&frame)));
            // The stranger's row proves nothing stored, so it reads the
            // element before the edit as well as after.
            let before_element = if stranger && row.status == 200 {
                Some(element_for(&frame, &sent, acting).await)
            } else {
                None
            };
            let answer = caps
                .handle(exchange_for(
                    &row.method,
                    row.body.as_bytes().to_vec(),
                    acting,
                ))
                .await;
            assert_eq!(
                answer.status.as_u16(),
                row.status,
                "{}: the status",
                row.label
            );
            assert_eq!(
                answer.content_type, row.content_type,
                "{}: the content type",
                row.label
            );
            assert_eq!(
                answer.body.len(),
                row.body_length,
                "{}: the body length",
                row.label
            );
            // The recording couples its walk sends to the seated presence:
            // the oracle seats the recording client only on a row that adds
            // the presence, so a row records sends exactly when it seated
            // one, and only that row's walk shape is recording authority —
            // the rest read the wrapper's source below.
            assert_eq!(
                row.sends.is_some(),
                row.presence,
                "{}: the recording's sends and presence",
                row.label
            );
            if answer.status != StatusCode::OK {
                continue;
            }
            if stranger {
                // The pin stored nothing for the stranger — its `before`
                // equals its `after` — and Ferroan's permission gate stores
                // nothing either: the element the request answers is the one
                // from before the edit.
                assert_eq!(
                    row.before, row.after,
                    "{}: the pin stored nothing",
                    row.label
                );
                let after_element = element_for(&frame, &sent, acting).await;
                assert_eq!(
                    before_element.as_deref(),
                    Some(after_element.as_str()),
                    "{}: the stranger's edit stored nothing",
                    row.label
                );
                // No walk fired: `UpdateLandProperties` answered false, so
                // the gate at 1650 skips the wrapper's walk and only the
                // request's own element carries a selection.
                let walked = sent
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|bytes| {
                        String::from_utf8_lossy(bytes)
                            .contains("<key>SnapSelection</key><boolean>1</boolean>")
                    })
                    .count();
                assert_eq!(
                    walked, 0,
                    "{}: the stranger's edit sends no walk element",
                    row.label
                );
                continue;
            }
            let after = &row.after;
            let label = &row.label;
            let element = element_for(&frame, &sent, acting).await;
            assert_eq!(
                string_of(&element, "Name"),
                after["name"].as_str().expect("name"),
                "{label}: name"
            );
            assert_eq!(
                string_of(&element, "Desc"),
                after["description"].as_str().expect("description"),
                "{label}: description"
            );
            assert_eq!(
                string_of(&element, "MediaURL"),
                after["mediaUrl"].as_str().expect("mediaUrl"),
                "{label}: media_url"
            );
            assert_eq!(
                string_of(&element, "MusicURL"),
                after["musicUrl"].as_str().expect("musicUrl"),
                "{label}: music_url"
            );
            assert_eq!(
                string_of(&element, "MediaType"),
                after["mediaType"].as_str().expect("mediaType"),
                "{label}: media_type"
            );
            assert_eq!(
                string_of(&element, "MediaDesc"),
                after["mediaDescription"]
                    .as_str()
                    .expect("mediaDescription"),
                "{label}: media_description"
            );
            assert_eq!(
                bool_of(&element, "SeeAVs"),
                after["seeAvs"].as_bool().expect("seeAvs"),
                "{label}: see_avs"
            );
            assert_eq!(
                bool_of(&element, "AnyAVSounds"),
                after["anyAvSounds"].as_bool().expect("anyAvSounds"),
                "{label}: any_av_sounds"
            );
            assert_eq!(
                bool_of(&element, "GroupAVSounds"),
                after["groupAvSounds"].as_bool().expect("groupAvSounds"),
                "{label}: group_av_sounds"
            );
            assert_eq!(
                bool_of(&element, "IsGroupOwned"),
                after["isGroupOwned"].as_bool().expect("isGroupOwned"),
                "{label}: is_group_owned"
            );
            assert_eq!(
                bool_of(&element, "MediaAutoScale"),
                after["mediaAutoScale"].as_i64().expect("mediaAutoScale") != 0,
                "{label}: media_auto_scale"
            );
            assert_eq!(
                bool_of(&element, "MediaLoop"),
                after["mediaLoop"].as_bool().expect("mediaLoop"),
                "{label}: media_loop"
            );
            assert_eq!(
                int_of(&element, "LocalID"),
                after["localId"].as_i64().expect("localId") as i32,
                "{label}: local_id"
            );
            assert_eq!(
                int_of(&element, "Category"),
                after["category"].as_i64().expect("category") as i32,
                "{label}: category"
            );
            assert_eq!(
                int_of(&element, "SalePrice"),
                after["salePrice"].as_i64().expect("salePrice") as i32,
                "{label}: sale_price"
            );
            assert_eq!(
                int_of(&element, "PassPrice"),
                after["passPrice"].as_i64().expect("passPrice") as i32,
                "{label}: pass_price"
            );
            assert_eq!(
                int_of(&element, "LandingType"),
                after["landingType"].as_i64().expect("landingType") as i32,
                "{label}: landing_type"
            );
            assert_eq!(
                int_of(&element, "MediaWidth"),
                after["mediaWidth"].as_i64().expect("mediaWidth") as i32,
                "{label}: media_width"
            );
            assert_eq!(
                int_of(&element, "MediaHeight"),
                after["mediaHeight"].as_i64().expect("mediaHeight") as i32,
                "{label}: media_height"
            );
            assert_eq!(
                real_of(&element, "PassHours") as f64,
                after["passHours"].as_f64().expect("passHours"),
                "{label}: pass_hours"
            );
            assert_eq!(
                uint_of(&element, "ParcelFlags"),
                after["flags"].as_u64().expect("flags") as u32,
                "{label}: parcel_flags"
            );
            assert_eq!(
                uint_of(&element, "Flags") != 0,
                after["obscureMedia"].as_bool().expect("obscureMedia"),
                "{label}: obscure_media"
            );
            assert_eq!(
                uuid_of(&element, "GroupID"),
                Uuid::parse_str(after["groupId"].as_str().expect("groupId"))
                    .expect("groupId parses"),
                "{label}: group"
            );
            assert_eq!(
                uuid_of(&element, "AuthBuyerID"),
                Uuid::parse_str(after["authBuyerId"].as_str().expect("authBuyerId"))
                    .expect("authBuyerId parses"),
                "{label}: auth_buyer"
            );
            assert_eq!(
                uuid_of(&element, "MediaID"),
                Uuid::parse_str(after["mediaId"].as_str().expect("mediaId"))
                    .expect("mediaId parses"),
                "{label}: media_id"
            );
            assert_eq!(
                uuid_of(&element, "SnapshotID"),
                Uuid::parse_str(after["snapshotId"].as_str().expect("snapshotId"))
                    .expect("snapshotId parses"),
                "{label}: snapshot"
            );
            // The wrapper's walk fired for the stored edit: one
            // land-properties element per seated viewer beyond the request's
            // own, carrying the three keys the pin's client encodes on every
            // one (LLClientView.cs 6756+: SequenceID, RequestResult,
            // SnapSelection). Counted here, after the read-back: the frame
            // processes the queued edit and its walk send before the
            // request's response, so the capture holds both, and the
            // response is excluded by its identity with the element just
            // read. The row whose world seated a presence records its send,
            // and the element is compared against the recording field by
            // field; the rows that seated none recorded no send, and their
            // shape comes from the wrapper's source — LandManagementModule.cs
            // 1674 sends (0, true, LAND_RESULT_SINGLE) and LandChannel.cs 46
            // makes LAND_RESULT_SINGLE 0.
            let stored_name = after["name"].as_str().expect("name");
            let marker = if stored_name.is_empty() {
                "<key>Name</key><string />".to_owned()
            } else {
                format!("<key>Name</key><string>{stored_name}</string>")
            };
            let walked: Vec<String> = sent
                .lock()
                .unwrap()
                .iter()
                .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                .filter(|text| {
                    text.contains(&marker)
                        && text.contains("<key>SequenceID</key>")
                        && text.contains("<key>SnapSelection</key>")
                        && text.contains("<key>RequestResult</key>")
                        && text.as_str() != element.as_str()
                })
                .collect();
            match &row.sends {
                Some(entries) => {
                    assert_eq!(
                        walked.len(),
                        entries.len(),
                        "{label}: one walk element per recorded send (found {} of {})",
                        walked.len(),
                        entries.len()
                    );
                    for entry in entries {
                        assert_eq!(
                            entry["kind"].as_str().expect("kind"),
                            "land-properties",
                            "{label}: the parcel_out capture drives no other send kind"
                        );
                        let matches = walked
                            .iter()
                            .filter(|text| {
                                i64::from(int_of(text, "SequenceID"))
                                    == entry["sequence"].as_i64().expect("sequence")
                                    && bool_of(text, "SnapSelection")
                                        == entry["snap"].as_bool().expect("snap")
                                    && i64::from(int_of(text, "RequestResult"))
                                        == entry["request_result"].as_i64().expect("request_result")
                            })
                            .count();
                        assert_eq!(
                            matches, 1,
                            "{label}: the recorded send matches exactly one walk element (found {matches})"
                        );
                    }
                }
                None => {
                    assert_eq!(
                        walked.len(),
                        1,
                        "{label}: the walk's snap send (found {})",
                        walked.len()
                    );
                    let text = &walked[0];
                    assert!(
                        text.contains("<key>SequenceID</key><integer />"),
                        "{label}: the walk's send is at sequence 0"
                    );
                    assert!(
                        text.contains("<key>SnapSelection</key><boolean>1</boolean>"),
                        "{label}: the walk's send snaps"
                    );
                    assert!(
                        text.contains("<key>RequestResult</key><integer />"),
                        "{label}: the walk's send carries LAND_RESULT_SINGLE"
                    );
                }
            }
        }
    }
}
