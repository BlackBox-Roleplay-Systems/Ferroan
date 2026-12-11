// Copyright (c) 2026 Ferroan contributors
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

use ferroan_scene::remote_data::{DoorError, RemoteDataDoor, ReplyOutcome};
use ferroan_scripting::RemoteDataPost;
use uuid::Uuid;

use crate::script_http::Dns;
use crate::xmlrpc::{
    OutboundCall, OutboundResult, ReplyError, ReplyMatch, XmlRpcModule, construct_uuid,
};

/// The region's door over one [`XmlRpcModule`]: the module the pin's world
/// answers from `RequestModuleInterface<IXMLRPC>`, plus the DNS the module's
/// filter lookups ride and the transport its outbound sends run through.
pub struct XmlRpcDoor {
    module: Arc<XmlRpcModule>,
    dns: Dns,
    transport: Mutex<Box<dyn FnMut(OutboundCall) -> OutboundResult + Send>>,
}

impl XmlRpcDoor {
    /// Wrap one module. `transport` puts an [`OutboundCall`] on the wire and
    /// answers what came back: the reply's members, or the failure the pin's
    /// `SendRequest` catch turns into `Sdata` (`XMLRPCModule.cs` 783-788).
    pub fn new(
        module: Arc<XmlRpcModule>,
        dns: Dns,
        transport: impl FnMut(OutboundCall) -> OutboundResult + Send + 'static,
    ) -> Self {
        Self {
            module,
            dns,
            transport: Mutex::new(Box::new(transport)),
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
                    // when it is not a UUID (`XmlRequest.cs` 92,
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
