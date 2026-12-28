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
// Ported to Rust for Ferroan from:
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/PresenceModule.cs (OnRequestOnlineNotification, 116-146; the two walks 126-140)
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Presence/BasePresenceServiceConnector.cs (GetAgents, 121-128)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The presence bridge: the one `GenericMessage` (261) method Q862's row
//! answers, `requestonlinenotification`, which
//! `PresenceModule.OnNewClient` (`PresenceModule.cs` 113 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) registers and
//! `PresenceModule.OnRequestOnlineNotification` (116-146) runs, answered from
//! the presence connector and not from the frame.
//!
//! Q862 follows the rule Q758 set for the groups bridge and Q795d for the
//! dispatch: one area per file, so a feature that adds one of these lands here
//! and not in the region binary's `main.rs`, and a merge that changes one of
//! them lands here too — the same reason
//! [docs/found/Q795.md](../../../docs/found/Q795.md) gives for splitting the
//! region's hot files. [`super::group_bridge`] is the shape this copies, and the
//! call sites are the `if let` arm in `dispatch_circuits`'s login-scene closure
//! and the match arm in `scene_call_with_address`.
//!
//! Every item is `pub(super)`, which is the visibility a private item of the
//! crate root had before the move: the whole binary, and no one outside it.
//!
//! The pin loads `PresenceModule` only when a region's module configuration
//! leaves it loaded: `RegionModulesControllerPlugin.cs` 104 asks
//! `CheckModuleEnabled` (256-284) about every shared module it discovered,
//! which reads `[Modules] Setup_PresenceModule` (259-260) and skips the module
//! on the one word `disabled` (267) or on a class that is not the module's own
//! full type name (271-280), and
//! `Source/OpenSim.Region.CoreModules/PluginRegistration.cs` 60 registers the
//! module under that id and names that type. Ferroan reads the same key and
//! answers it the same way, as `RegionConfig::presence_module` does through
//! `setup_module_enabled`, and the circuit's guard in
//! `request_generic` sends the packet to its `_` arm when the module is not
//! loaded — `HandleGenericMessage` returning at `LLClientView.cs` 8985-8986 with
//! nothing registered, so the service is asked nothing and nothing is sent.
//!
//! What that gate does not stand in for is the pin's other way to send nothing:
//! its `PresenceService` is a module interface the scene may not have, and the
//! throw lands in `HandleGenericMessage`'s try and catch
//! (`LLClientView.cs` 9003-9012). Ferroan builds its connector from the required
//! `[PresenceService] PresenceServerURI` (`ferroan-region`'s config), so there
//! is no unregistered service to meet, and the two shapes
//! `PresenceClient::get_agents` answers stand in its place: a reply that arrived
//! and was empty is the pin's null and refuses the post below, and every other
//! failure answers no row, which sends the (323) naming every requested id — the
//! pin's own answer and not a refusal. `docs/found/Q862.md` records both.

use super::*;
use ferroan_client::ScenePresenceNotifications;

/// `PresenceModule.OnRequestOnlineNotification` (116-146) for one
/// `requestonlinenotification`: one `getagents` call for the whole parameter
/// list, then the two lists the handler builds and hands to `SendAgentOnline`
/// (3446-3462) and `SendAgentOffline` (3464-3478).
///
/// `online` is the connector's own echo — one entry per distinct `UserID` the
/// service answered, in the order it answered them (129-134) — and `offline` is
/// every requested parameter the service did not report, in packet order and
/// de-duplicated (135-140). Both are the pin's `List.Contains` walks and the
/// port keeps them quadratic, because the order they produce is what the viewer
/// reads. Only the offline walk is cheap: at the parameter count one datagram
/// can carry it is a few thousand comparisons. The online walk is quadratic in
/// the rows the service answered, a count the reply body's bound and not the
/// datagram's fixes — `PresenceClient::get_agents` works out under 17,500 of
/// them for one MiB, so one message can cost on the order of a hundred million
/// comparisons.
///
/// The service is asked about the parameters as text and not as uuids, which is
/// why this takes `Vec<String>` and why the circuit does not parse them: 124
/// hands `args.ToArray()` to `GetAgents`, whose connector puts each string
/// straight into the query (`PresenceServicesConnector.cs` 302-311), and the
/// parse happens afterwards. A parameter that is not a uuid therefore reaches
/// the service and the message still goes unanswered, and a port that parsed
/// first would answer the second and lose the first.
///
/// An empty parameter list is the one request that never reaches the service.
/// The `PresenceService` the handler calls at 124 is the scene's
/// `IPresenceService`, which `BasePresenceServiceConnector.AddRegion` registers
/// (`BasePresenceServiceConnector.cs` 64) and whose `GetAgents` (121-128)
/// returns `new PresenceInfo[0]` at 124-125 before it touches the inner service,
/// on the comment "Don't bother potentially making a useless network call if we
/// not going to ask for any users anyway". Both connectors the pin ships extend
/// it — `RemotePresenceServicesConnector` at `:38` — so this holds whatever the
/// grid's presence server is. The inner `PresenceServicesConnector.GetAgents`
/// (302-363) has no such guard and does build its query, which is why the
/// short-circuit belongs here and not in [`PresenceClient::get_agents`]: that
/// method stays the mirror of 302-363 and this is the mirror of 121-128.
///
/// The observable result is the two empty lists and nothing sent: `status` is
/// empty so the online walk (129-134) iterates nothing, `args` is empty so the
/// offline walk (135-140) iterates nothing, and both `Count > 0` guards (142-145)
/// hold the (322) and the (323) back.
pub(super) fn presence_notifications(presence: PresenceClient, args: Vec<String>) -> SceneAnswer {
    SceneAnswer::wait(async move {
        if args.is_empty() {
            return Ok(SceneReply::PresenceNotifications(
                ScenePresenceNotifications {
                    online: Vec::new(),
                    offline: Vec::new(),
                },
            ));
        }
        let rows = match presence.get_agents(&args).await {
            // The connector's null (322-326): a reply that arrived and was
            // empty, which the pin's caller throws on. This refuses the post
            // rather than answering nobody present, because the pin sends
            // nothing there and a (323) naming every id is a different answer.
            None => {
                tracing::warn!("ferroan-region: presence service answered an empty body");
                return Err(SceneRefused);
            }
            Some(rows) => rows,
        };
        let user_ids: Vec<&str> = rows.iter().map(|row| row.user_id.as_str()).collect();
        let Some((online, offline)) = split(&user_ids, &args) else {
            tracing::warn!("ferroan-region: presence row has no agent id");
            return Err(SceneRefused);
        };
        Ok(SceneReply::PresenceNotifications(
            ScenePresenceNotifications { online, offline },
        ))
    })
}

/// The handler's two walks (`PresenceModule.cs` 126-140 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), which are the whole of the
/// answer and are kept apart from the connector so the recording
/// `tools/presence-module-oracle` writes can be replayed against them without
/// an HTTP service.
///
/// `online` is the service's own echo, one entry per distinct `UserID`, in the
/// order it answered them (129-134) and not filtered by what was asked for.
/// `offline` is every requested id the service did not report, in request order
/// and de-duplicated (135-140). Both walks are the pin's `List.Contains` and
/// this keeps them quadratic, because the order they produce is what the viewer
/// reads. The cost is not the same on either side. `offline` scans what one
/// datagram asked for, so at the parameter count it carries it is a few thousand
/// comparisons. `online` scans what the service answered, which the reply body's
/// bound fixes and the datagram's does not: `PresenceClient::get_agents` works
/// out under 17,500 rows for one MiB, so one message can cost on the order of a
/// hundred million comparisons. A row cap is not the answer to that, because the
/// pin has none and one here would drop notifications silently instead of
/// reporting them.
///
/// `None` is a text the constructor will not read, in either walk. The pin's
/// `new UUID(pi.UserID)` (131) and `new UUID(s)` (137) throw there, the caller's
/// exception is caught and logged at `LLClientView.cs` 9008-9012, and no packet
/// goes out — not a partial answer, which is the shape a viewer can mistake for
/// a complete one. The rule is [`ferroan_protocol::uuid_from_text`], measured on
/// the assembly rather than guessed: `Uuid::parse_str` refuses the space-padded
/// and tail-carrying forms the constructor reads and accepts the urn and brace
/// forms it throws on, so the two disagree on texts a viewer can send and
/// `fixtures/presence-module/observations.json`'s `uuid-ctor` and `uuid-ladder`
/// cases carry the rows that tell them apart.
///
/// With no row answered and parameters requested, `offline` holds every one of
/// them and the (323) goes out naming them all. That is the pin's answer when
/// the service reports nobody present, whether it answered no row or a body it
/// could not read. Both lists stay empty only when the parameter list was empty,
/// and then the circuit's two `Count > 0` guards (142-145) hold both packets
/// back.
pub(super) fn split(rows: &[&str], requested: &[String]) -> Option<(Vec<Uuid>, Vec<Uuid>)> {
    let mut online: Vec<Uuid> = Vec::new();
    for row in rows {
        let id = ferroan_protocol::uuid_from_text(row)?;
        if !online.contains(&id) {
            online.push(id);
        }
    }
    let mut offline: Vec<Uuid> = Vec::new();
    for arg in requested {
        let id = ferroan_protocol::uuid_from_text(arg)?;
        if !online.contains(&id) && !offline.contains(&id) {
            offline.push(id);
        }
    }
    Some((online, offline))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One record of the replay through the two walks: [`split`] over the
    /// arguments the circuit posted and the `UserID` texts the stub service
    /// answered must produce exactly the two lists the pin's handler produced,
    /// or refuse exactly where the pin's handler threw and send nothing.
    ///
    /// A record is a case or one of the ladder's rows; both carry the four
    /// fields this reads. `refused` collects the names the constructor would not
    /// read, in the order the recording lists them.
    fn replay_walks(record: &serde_json::Value, name: &str, refused: &mut Vec<String>) {
        let Some(call) = record["calls"].as_array().expect("calls").first() else {
            panic!("{name}: the record carries a service call");
        };
        let requested: Vec<String> = call
            .as_array()
            .expect("one call per record")
            .iter()
            .map(|term| term.as_str().expect("a parameter is text").to_string())
            .collect();
        let answers: Vec<&str> = record["answer"]
            .as_array()
            .expect("the rows the service answered")
            .iter()
            .map(|row| row.as_str().expect("a UserID is text"))
            .collect();
        match split(&answers, &requested) {
            // The pin's `new UUID(pi.UserID)` (131) or `new UUID(s)` (137) threw
            // here, its caller caught it at `LLClientView.cs` 9008-9012 and
            // nothing went out, so the recording's two lists are both empty.
            None => {
                refused.push(name.to_string());
                let sent = record["sent"].as_array().expect("sent");
                assert!(
                    sent.is_empty(),
                    "{name}: the port refused and the pin sent {} packet(s)",
                    sent.len()
                );
                for key in ["online", "offline"] {
                    let list = record[key]
                        .as_array()
                        .unwrap_or_else(|| panic!("{name}: the recording carries no {key}"));
                    assert!(
                        list.is_empty(),
                        "{name}: the port refused and the recording carries a {key}"
                    );
                }
            }
            Some((online, offline)) => {
                for (key, want) in [("online", online), ("offline", offline)] {
                    let recorded: Vec<Uuid> = record[key]
                        .as_array()
                        .unwrap_or_else(|| panic!("{name}: the recording carries no {key}"))
                        .iter()
                        .map(|id| {
                            Uuid::parse_str(id.as_str().expect("an id is text")).expect("it parses")
                        })
                        .collect();
                    assert_eq!(want, recorded, "{name}: the {key} walk");
                }
            }
        }
    }

    /// The two walks against the recording `tools/presence-module-oracle`
    /// writes from the pinned `PresenceModule`
    /// (`fixtures/presence-module/observations.json`): every record that
    /// reached the handler goes through [`replay_walks`], which is the fourteen
    /// cases that did and then the ladder's fourteen rows.
    ///
    /// This is the half of the door the circuit's replay cannot reach. It reads
    /// the service's answer and the parameter list, which is all [`split`]
    /// sees, and it needs no HTTP service. The two cases whose service answered
    /// no body or threw are the two this leaves to `presence_notifications`
    /// and its `None` arm: there the connector gives the bridge no rows at all,
    /// so the walks never run. The ladder's rows are the parameter texts no case
    /// carries, and the stub service answered no row for any of them, so what
    /// those fourteen settle is the offline walk and the constructor behind it.
    #[test]
    fn the_two_walks_are_the_recorded_ones() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/presence-module/observations.json");
        let fixture: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("the recording"))
                .expect("it is JSON");
        assert_eq!(
            fixture["env"]["openmetaverse"].as_str(),
            Some("1.2.0.0"),
            "the recording's libopenmetaverse, whose uuid constructor the rows \
             measure and which `Uuid::parse_str` only agrees with on canonical text"
        );

        let cases = fixture["cases"].as_array().expect("cases");
        let mut replayed = 0;
        let mut ladder = 0;
        let mut refused = Vec::new();
        for case in cases {
            let name = case["case"].as_str().expect("the case name");
            // A case that never reached the walks: the two whose service
            // answered no body or threw, and the two probe cases, which carry no
            // rows of their own. The case the pin's module configuration gated
            // and the method no module registered both carry rows and no call,
            // because the handler never ran to post one.
            if case["answer"].as_array().is_none() {
                continue;
            }
            if case["calls"]
                .as_array()
                .and_then(|calls| calls.first())
                .is_none()
            {
                continue;
            }
            replayed += 1;
            replay_walks(case, name, &mut refused);
        }
        assert_eq!(replayed, 14, "cases reached the walks with rows to read");

        let rows = cases
            .iter()
            .find(|case| case["case"].as_str() == Some("uuid-ladder"))
            .expect("the recording carries the ladder")["rows"]
            .as_array()
            .expect("the ladder's rows");
        for row in rows {
            let name = format!("uuid-ladder/{}", row["row"].as_str().expect("the row name"));
            ladder += 1;
            replay_walks(row, &name, &mut refused);
        }
        assert_eq!(
            ladder,
            rows.len(),
            "every ladder row went through the offline walk"
        );
        assert_eq!(rows.len(), 14, "the recording carries fourteen ladder rows");

        assert_eq!(
            refused,
            [
                "echo-user-id-unparseable".to_string(),
                "uuid-ladder/braces".to_string(),
                "uuid-ladder/urn".to_string(),
                "uuid-ladder/hex31".to_string(),
                "uuid-ladder/dash-extra".to_string(),
                "uuid-ladder/tab-padded".to_string(),
                "uuid-ladder/nonhex".to_string(),
                "uuid-ladder/empty-field".to_string(),
                "uuid-ladder/raw16".to_string(),
            ],
            "every refusal this recording carries, in the order it lists them: \
             the one case whose answered row the constructor will not read, and \
             the eight ladder rows whose parameter it will not read either"
        );
    }

    /// The one user `tools/http-oracle`'s `presence-getagents` caller records
    /// (`fixtures/http-status/presence-getagents-200.json`), served to a region
    /// that asked nobody.
    const SERVED_ROW: &str = concat!(
        "<?xml version=\"1.0\"?><ServerResponse><presence0 type=\"List\">",
        "<UserID>00000000-0000-4000-8000-000000000001</UserID>",
        "<RegionID>00000000-0000-4000-8000-000000000002</RegionID>",
        "</presence0></ServerResponse>",
    );

    /// An empty parameter list reaches no presence service at all
    /// (`BasePresenceServiceConnector.cs` 121-128 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and the two lists come back
    /// empty so the circuit's two `Count > 0` guards (`PresenceModule.cs`
    /// 142-145) send nothing.
    ///
    /// The recording cannot show this, which is why the test drives the region's
    /// own call and counts the requests that arrive.
    /// `tools/presence-module-oracle` seeds the module's `PresenceService` field
    /// directly (`Program.cs` 949-952) — the seam the base connector sits behind
    /// — so its `no-parameters-service-echo` case records a module answering a
    /// row it asked for nothing and sending a 27-byte (322). That is what the
    /// module does when a service is injected past the connector, and not what a
    /// region does: the region's `PresenceService` is the connector, and the
    /// connector returns before the grid.
    ///
    /// The control half is what keeps the test from passing on a connector that
    /// calls nothing: the same client, one requested id, must reach the service
    /// once and bring the answered row back as `online`.
    #[tokio::test]
    async fn an_empty_request_makes_no_service_call() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let seen = Arc::new(AtomicUsize::new(0));
        let app = axum::Router::new().fallback({
            let record = seen.clone();
            move || {
                let record = record.clone();
                async move {
                    record.fetch_add(1, Ordering::SeqCst);
                    (
                        [(axum::http::header::CONTENT_TYPE, "application/xml")],
                        SERVED_ROW,
                    )
                }
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });

        let presence = PresenceClient::new(&base);
        let id =
            |tail: u128| Uuid::parse_str(&format!("00000000-0000-4000-8000-{tail:012}")).unwrap();
        let asked = vec![id(9).to_string(), id(1).to_string()];
        let Ok(SceneReply::PresenceNotifications(notices)) =
            presence_notifications(presence.clone(), asked)
                .reply()
                .await
        else {
            panic!("two requested ids were refused by the bridge");
        };
        assert_eq!(
            seen.load(Ordering::SeqCst),
            1,
            "two requested ids in one message made {} service call(s), and the \
             handler asks once for the whole list (124)",
            seen.load(Ordering::SeqCst)
        );
        assert_eq!(
            notices.online,
            [id(1)].to_vec(),
            "the row the service answered is the online list, in the order it answered"
        );
        assert_eq!(
            notices.offline,
            [id(9)].to_vec(),
            "the requested id the service did not report is the offline list, \
             in request order"
        );

        let Ok(SceneReply::PresenceNotifications(notices)) =
            presence_notifications(presence, Vec::new()).reply().await
        else {
            panic!("an empty request was refused by the bridge");
        };
        assert_eq!(
            notices,
            ScenePresenceNotifications::default(),
            "an empty request answered two empty lists, which send nothing"
        );
        assert_eq!(
            seen.load(Ordering::SeqCst),
            1,
            "an empty request reached the presence service, which the pin's \
             connector never lets past 124-125"
        );
        serving.abort();
    }
}
