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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs,
//   Source/Phlox.ScriptEngine/AsyncCommand/Plugins/XmlRequest.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/Scripting/XMLRPC/XMLRPCModule.cs
//   Source/OpenSim.Region.CoreModules/Scripting/HttpRequest/HttpRequestModule.cs
//   Source/Phlox.ScriptEngine/AsyncCommand/Plugins/XmlRequest.cs
//   Source/OpenSim.Framework/OutboundUrlFilter.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The remote-data door over the region's XML-RPC module (Q443): the
//! [`RemoteDataDoor`] implementation the transport row installs on the scene
//! frame, and the replay tests install over a local module.
//!
//! The crate direction puts the module out of the scene's reach — the region
//! depends on the scene, not the other way round — so the scene owns the
//! trait ([`ferroan_scene::remote_data`]) and this wrapper carries the module
//! calls the pin's bodies make, cited per method against
//! `LSLSystemAPI.cs` and `XMLRPCModule.cs` at Pin10 7dbaf74dd6.
//!
//! The transport is the closure the wrapper holds: the module's
//! `send_remote_data` runs the send inline through the `FnMut` its contract
//! names (`docs/found/Q568.md` — "the row that mounts a transport has to
//! block in `send` or widen it"), and the production transport is the
//! listener row's. A transport must not re-enter the door: the wrapper holds
//! it under its lock while the module runs it, and a re-entrant send would
//! deadlock the frame thread.

use std::sync::{Arc, Mutex};

use ferroan_scene::RemoteDataPost;
use ferroan_scene::remote_data::{DoorError, RemoteDataDoor, ReplyOutcome};
use uuid::Uuid;

use crate::script_http::{Dns, ScriptHttp};
use crate::xmlrpc::{
    OutboundCall, OutboundResult, ReplyError, ReplyMatch, XmlRpcModule, construct_uuid,
};

/// The region's door over one [`XmlRpcModule`]: the module the pin's world
/// answers from `RequestModuleInterface<IXMLRPC>`, plus the DNS the module's
/// filter lookups ride, the transport its outbound sends run through, and
/// the world's HTTP module the send's outbound pre-check asks
/// (`LSLSystemAPI.cs` 15521-15522).
pub struct XmlRpcDoor {
    module: Arc<XmlRpcModule>,
    dns: Dns,
    transport: Mutex<Box<dyn FnMut(OutboundCall) -> OutboundResult + Send>>,
    /// The pin's `IHttpRequestModule` (`HttpRequestModule.cs` 224-226
    /// registers it on every region): the pre-check's filter source. `None`
    /// is the pin's no-HTTP-module world, where the pre-check answers yes
    /// (15195) — every Ferroan region today, and the state the recording's
    /// harness is in; the row that mounts an HTTP module fills this.
    http: Option<Arc<Mutex<ScriptHttp>>>,
}

impl XmlRpcDoor {
    /// Wrap one module. `transport` puts an [`OutboundCall`] on the wire and
    /// answers what came back: the reply's members, or the failure the pin's
    /// `SendRequest` catch turns into `Sdata` (`XMLRPCModule.cs` 783-788).
    /// `http` is the world's HTTP module for the send's outbound pre-check,
    /// or `None` where no HTTP module is registered (15195).
    pub fn new(
        module: Arc<XmlRpcModule>,
        dns: Dns,
        transport: impl FnMut(OutboundCall) -> OutboundResult + Send + 'static,
        http: Option<Arc<Mutex<ScriptHttp>>>,
    ) -> Self {
        Self {
            module,
            dns,
            transport: Mutex::new(Box::new(transport)),
            http,
        }
    }
}

impl RemoteDataDoor for XmlRpcDoor {
    /// `IsEnabled` (189-192), which the pin's open body checks after the null
    /// check (`LSLSystemAPI.cs` 15490).
    fn enabled(&self) -> bool {
        self.module.enabled()
    }

    /// `OpenXMLRPCChannel(m_localID, m_itemID, UUID.Zero)` (212-245).
    fn open(&self, local: u32, item: Uuid, proposed: Uuid) -> Result<Uuid, DoorError> {
        self.module
            .open_channel(local, item, proposed)
            .map_err(|_| DoorError::Bound)
    }

    /// `OutboundAllowed` (`LSLSystemAPI.cs` 15521-15522, 15193-15202) over
    /// the world's HTTP module: no module answers yes (15195), and the
    /// filter's own gate — an absolute http or https URI only, the body's
    /// gates at 15196-15197 — runs [`ScriptHttp::check_outbound_allowed`],
    /// whose `CheckAllowed` is the HTTP module's (`HttpRequestModule.cs`
    /// 452-455).
    fn outbound_allowed(&self, dest: &str) -> bool {
        let Some(http) = self.http.as_ref() else {
            return true;
        };
        let mut guard = http.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.check_outbound_allowed(dest, &self.dns)
    }

    /// `SendRemoteData(m_localID, m_itemID, channel, dest, idata, sdata)`
    /// (383-399): the module's own filter refusal flows through as the
    /// all-zeros key, and the bound refusals — which the module reported
    /// under their own limit ids — answer [`DoorError::Bound`].
    fn send(
        &self,
        local: u32,
        item: Uuid,
        channel: &str,
        dest: &str,
        idata: i32,
        sdata: &str,
    ) -> Result<Uuid, DoorError> {
        let mut transport = self
            .transport
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        self.module
            .send_remote_data(
                local,
                item,
                channel,
                dest,
                idata,
                sdata,
                &self.dns,
                &mut *transport,
            )
            .map_err(|_| DoorError::Bound)
    }

    /// `RemoteDataReply(channel, message_id, sdata, idata)` (279-308). The
    /// not-found warning is the module's, logged where it is raised (306);
    /// the key-constructor throw is [`DoorError::BadKey`], which the pin's
    /// body catch turns into its own warning (`LSLSystemAPI.cs` 15544-15547).
    fn reply(
        &self,
        channel: &str,
        message_id: &str,
        sdata: &str,
        idata: i32,
    ) -> Result<ReplyOutcome, DoorError> {
        match self
            .module
            .remote_data_reply(channel, message_id, sdata, idata)
        {
            Ok(ReplyMatch::Matched) => Ok(ReplyOutcome::Matched),
            Ok(ReplyMatch::NotFound) => Ok(ReplyOutcome::NotFound),
            Err(ReplyError::BadKey) => Err(DoorError::BadKey),
            Err(ReplyError::Bound(_)) => Err(DoorError::Bound),
        }
    }

    /// `CloseXMLRPCChannel(UUID.Parse(channel))` (317-321) with the parse the
    /// body runs inside its try (`LSLSystemAPI.cs` 15557): the constructor's
    /// rule is the module's own ([`construct_uuid`]), and text it does not
    /// accept answers [`DoorError::BadKey`], as the pin's throw reaches the
    /// body's catch (15559-15562).
    fn close(&self, channel: &str) -> Result<(), DoorError> {
        match construct_uuid(channel) {
            Ok(key) => {
                self.module.close_channel(key);
                Ok(())
            }
            Err(_) => Err(DoorError::BadKey),
        }
    }

    /// The pump's drain (`XmlRequest.CheckXMLRPCRequests`,
    /// `Source/Phlox.ScriptEngine/AsyncCommand/Plugins/XmlRequest.cs` 55-112
    /// at Pin10): the completed inbound requests first — the get at 71, the
    /// removal the pump runs after it at 74, the six-argument event at
    /// 76-84 — then the completed outbound answers (the get at 92, the
    /// removal at 96, the event at 98-106). The module's get already moves
    /// the entry, so the removal answers `AlreadyAwaiting` on a single pump,
    /// exactly as the pin's does (338: "RemoveCompletedRequest afterwards
    /// has nothing left to do").
    fn drain(&self) -> Vec<(Uuid, RemoteDataPost)> {
        let mut posts = Vec::new();
        while let Some(request) = self.module.next_completed_request() {
            let _ = self.module.remove_completed_request(request.message);
            posts.push((
                request.item,
                RemoteDataPost {
                    kind: 2,
                    channel: request.channel.to_string().into_bytes(),
                    message_id: request.message.to_string().into_bytes(),
                    idata: request.int_value,
                    sdata: request.string_value.into_bytes(),
                },
            ));
        }
        while let Some(srd) = self.module.next_completed_send() {
            self.module.remove_completed_send(srd.id);
            posts.push((
                srd.item,
                RemoteDataPost {
                    kind: 3,
                    // The raw channel text the send carried: the method name
                    // when it is not a UUID (`XmlRequest.cs` 101,
                    // `XMLRPCModule.cs` 706-711).
                    channel: srd.channel.into_bytes(),
                    message_id: srd.id.to_string().into_bytes(),
                    idata: srd.idata,
                    sdata: srd.sdata.into_bytes(),
                },
            ));
        }
        posts
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use uuid::Uuid;

    use crate::script_http::HttpConfig;
    use crate::xmlrpc::{XmlRpcConfig, XmlRpcOutcome, XmlRpcReply, XmlValue, parse_call};

    use super::*;

    /// The pin's pump answers a pass's inbound requests before its send
    /// answers (`XmlRequest.cs` 71-89, then 91-111), and the frame posts what
    /// the drain returns in that order, so the script's queue runs the inbound
    /// event ahead of the send answer. One drain over a module holding both
    /// kinds returns the kind-2 post first: swapping the drain's two loops
    /// fails this — the request pending on a helper thread, the send completed
    /// by the inline transport, and the request's own fields carried through
    /// to the post.
    #[test]
    fn the_drain_answers_requests_before_send_answers() {
        let module =
            Arc::new(XmlRpcModule::new(XmlRpcConfig::new(9100, 0), &Dns::default()).unwrap());
        let door = XmlRpcDoor::new(
            Arc::clone(&module),
            Dns::default(),
            |_| {
                OutboundResult::Members(vec![(
                    "StringValue".to_owned(),
                    XmlValue::Text("ok".to_owned()),
                )])
            },
            None,
        );
        let item = Uuid::from_u128(0x4430_0031);

        // The completed send: the inline transport answers it where it stands,
        // and the `.invalid` host passes the module's filter, its lookup
        // failing which the allow's catch allows — the replay type-3 test's
        // route. The reply carries a StringValue only, so the answer's idata
        // stays the send's and its sdata is overwritten.
        let send_id = door
            .send(
                1,
                item,
                "meth",
                "http://q443-drain.invalid:9100/x",
                9,
                "queued",
            )
            .unwrap();
        assert_ne!(send_id, Uuid::nil(), "the send did not queue");

        // The pending inbound: the channel is the module's own open, and
        // `handle_request` adds its request before it blocks in the wait loop,
        // so the request runs off this thread while the drain reads it.
        let channel = module.open_channel(1, item, Uuid::nil()).unwrap();
        assert_ne!(channel, Uuid::nil(), "the open did not generate a channel");
        let body = format!(
            "<?xml version=\"1.0\"?><methodCall><methodName>llRemoteData</methodName>\
             <params><param><value><struct>\
             <member><name>Channel</name><value><string>{channel}</string></value></member>\
             <member><name>IntValue</name><value><i4>7</i4></value></member>\
             <member><name>StringValue</name><value><string>ping</string></value></member>\
             </struct></value></param></params></methodCall>"
        );
        let call = parse_call(body.as_bytes()).unwrap();
        let (tx, rx) = mpsc::channel();
        // The helper takes the module by move, so the wait below polls a second
        // handle to the same module.
        let queued = Arc::clone(&module);
        let helper = thread::spawn(move || {
            let outcome = module.handle_request(&call, &mut |milliseconds: i64| {
                thread::sleep(Duration::from_millis(milliseconds.max(0) as u64));
            });
            let answered = outcome
                .map(|outcome| {
                    matches!(outcome, XmlRpcOutcome::Reply(XmlRpcReply::Answered { .. }))
                })
                .unwrap_or(false);
            let _ = tx.send(answered);
        });

        // Wait for the helper to have queued its request instead of settling a
        // fixed window it has to outrun. `handle_request` pushes the request
        // onto the module's pending queue before it enters the wait loop, and
        // `has_requests` is the module's own accessor for that queue
        // (`hasRequests`, the pin's 324-333), so it reads the state the drain
        // below reads. A constant settle is a race a loaded host can lose: the
        // drain would answer one kind and fail the exact count below, with the
        // helper left blocked in the wait loop for its full nine seconds. The
        // bound is generous against what the registration is — a channel
        // lookup and a push — because what it waits for is a thread being
        // scheduled, and it is the same ten seconds the reply below allows.
        let registered = Instant::now();
        while !queued.has_requests() {
            assert!(
                registered.elapsed() < Duration::from_secs(10),
                "the helper did not register the inbound request within ten seconds"
            );
            thread::sleep(Duration::from_millis(1));
        }

        let posts = door.drain();
        assert_eq!(
            posts.len(),
            2,
            "the drain did not answer both kinds at once: {posts:?}"
        );
        let (request_item, request) = &posts[0];
        assert_eq!(
            *request_item, item,
            "the request's post names the wrong item"
        );
        assert_eq!(
            request.kind, 2,
            "the inbound request must be answered first"
        );
        assert_eq!(
            request.channel,
            channel.to_string().into_bytes(),
            "the request's post carries the wrong channel"
        );
        assert_eq!(
            request.idata, 7,
            "the request's post carries the wrong idata"
        );
        assert_eq!(
            request.sdata,
            b"ping".to_vec(),
            "the request's post carries the wrong sdata"
        );
        let message_id = String::from_utf8(request.message_id.clone()).unwrap();
        assert!(
            Uuid::parse_str(&message_id).is_ok(),
            "the request's message id is not a UUID: {message_id}"
        );

        let (answer_item, answer) = &posts[1];
        assert_eq!(*answer_item, item, "the answer's post names the wrong item");
        assert_eq!(answer.kind, 3, "the send answer must follow the requests");
        assert_eq!(
            answer.channel,
            b"meth".to_vec(),
            "the answer carries the wrong channel text"
        );
        assert_eq!(
            answer.message_id,
            send_id.to_string().into_bytes(),
            "the answer carries the wrong request id"
        );
        assert_eq!(
            answer.idata, 9,
            "the reply without an IntValue leaves the send's idata"
        );
        assert_eq!(
            answer.sdata,
            b"ok".to_vec(),
            "the reply's StringValue overwrote the sdata"
        );

        // Answering the taken request releases the helper thread with the
        // reply it carries: the drain's post named the message id, and the
        // module's reply scans the awaiting list the drain moved it into.
        assert!(
            matches!(
                door.reply(&channel.to_string(), &message_id, "ack", 1),
                Ok(ReplyOutcome::Matched)
            ),
            "the reply did not match the taken request"
        );
        assert!(
            rx.recv_timeout(Duration::from_secs(10)).unwrap(),
            "the answered inbound did not return as answered"
        );
        helper.join().unwrap();
    }

    /// The send's outbound pre-check (`OutboundAllowed`, `LSLSystemAPI.cs`
    /// 15193-15202) over the world's HTTP module, and the module's own
    /// destination filter (`XMLRPCModule.cs` 385-389) behind it: the two
    /// gates answer the same destination differently, and only the pair is
    /// the pin's observable. The pre-check admits a text `Uri.TryCreate`
    /// does not read as absolute (15196) and an absolute scheme but http or
    /// https (15197 — the body opens nothing else), then runs the filter;
    /// the module's filter judges every absolute URI whatever its scheme, so
    /// `ftp://127.0.0.1/x` passes the pre-check and is refused there,
    /// answering the all-zeros key the body then carries with its three
    /// seconds, while a relative text is filtered by neither gate and the
    /// request goes out. The loopback blacklist is the pin's default
    /// (`OutboundUrlFilter.cs` 136), so http and https to 127.0.0.1 are
    /// refused at the pre-check itself and the module never runs. Dropping
    /// the pre-check's scheme gate flips the ftp answer to a refusal — the
    /// empty text and the one second instead of the zero key — and this is
    /// the only test that catches it.
    #[test]
    fn the_send_precheck_admits_ftp_which_the_module_filter_refuses() {
        let dns = Dns::default();
        let module = Arc::new(XmlRpcModule::new(XmlRpcConfig::new(9100, 0), &dns).unwrap());
        // The world's HTTP module the pre-check asks, over the same pin
        // defaults the module's own filter carries (the pin builds both from
        // one `[Network]` section: `HttpRequestModule.cs` 119,
        // `XMLRPCModule.cs` 124).
        let http = Arc::new(Mutex::new(
            ScriptHttp::new(HttpConfig::pin_defaults(0), &dns).unwrap(),
        ));
        let door = XmlRpcDoor::new(
            Arc::clone(&module),
            Dns::default(),
            |_| {
                OutboundResult::Members(vec![(
                    "StringValue".to_owned(),
                    XmlValue::Text("ok".to_owned()),
                )])
            },
            Some(http),
        );
        let item = Uuid::from_u128(0x4430_0042);

        // 15196: a text `Uri.TryCreate(url, UriKind.Absolute)` does not read
        // is admitted, and the module's filter does not judge it either —
        // the pin's `&&` short-circuits and the request is sent.
        assert!(
            door.outbound_allowed("/relative/path"),
            "the pre-check refused a relative text the body admits (15196)"
        );
        assert!(
            door.outbound_allowed("q443:relative"),
            "the pre-check refused a scheme-relative text the body admits (15196)"
        );
        let sent = door
            .send(1, item, "meth", "/relative/path", 0, "x")
            .unwrap();
        assert_ne!(
            sent,
            Uuid::nil(),
            "the module filtered a relative text the pin sends"
        );

        // 15197: an absolute scheme but http or https is admitted by the
        // pre-check, and the module's filter — which judges every absolute
        // URI — refuses it, so the final answer is the all-zeros key.
        assert!(
            door.outbound_allowed("ftp://127.0.0.1/x"),
            "the pre-check refused a non-http scheme the body admits (15197)"
        );
        assert_eq!(
            door.send(1, item, "meth", "ftp://127.0.0.1/x", 0, "x")
                .unwrap(),
            Uuid::nil(),
            "the module's filter did not answer the ftp destination its zero key"
        );

        // The http and https path runs the filter at the pre-check: the
        // pin's default blacklist covers 127.0.0.0/8, so loopback is refused
        // there and the module never runs.
        assert!(
            !door.outbound_allowed("http://127.0.0.1/x"),
            "the pre-check admitted loopback http the filter refuses"
        );
        assert!(
            !door.outbound_allowed("https://127.0.0.1/x"),
            "the pre-check admitted loopback https the filter refuses"
        );
    }
}
