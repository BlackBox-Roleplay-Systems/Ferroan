// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `ILoginService` slot the handlers call.
//!
//! `Source/OpenSim.Services.Interfaces/ILoginService.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: `Login` has two overloads,
//! the second adding the address a viewer is classified by (`viewerSource`),
//! and the interface default answers the second with the first. The XML-RPC
//! handler calls the classified overload; the LLSD handler calls the
//! ten-argument one, exactly as the pin does.
//!
//! The native login service — the admission port of `LLLoginService.cs` —
//! is the next part of the row (P1.13b, Q36b). This trait is the seam: the
//! wire layer, the handlers and the failed replies are complete without it,
//! and the tests drive the handlers through a recording service the way
//! `tools/login-oracle` does.

use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;

use ferroan_http::XmlValue;
use ferroan_llsd::Llsd;
use uuid::Uuid;

use super::failed::FailedLoginResponse;

/// What the handler passes to `Login`, from the request struct (or the LLSD
/// map) and the two addresses: `clientIP` is the address recorded for the
/// login — the forwarded-for address whenever a parsable header is present —
/// and `viewer_source` the address a viewer is classified by
/// (`LLLoginHandlers.cs` 55–71, 133).
#[derive(Debug, Clone)]
pub struct LoginRequest {
    pub first: String,
    pub last: String,
    pub passwd: String,
    pub start_location: String,
    pub scope_id: Uuid,
    pub client_version: String,
    pub channel: String,
    pub mac: String,
    pub id0: String,
    pub client_ip: SocketAddr,
    pub viewer_source: IpAddr,
}

/// The reply `Login` answers with: the failed replies, and the full login
/// response (P1.13f, Q36f). The admission that produces the second is
/// P1.13b (Q36b); both serializers below answer both variants, so a service
/// that returns one reaches the wire through the real handlers.
#[derive(Debug, Clone)]
pub enum LoginReply {
    /// `LLFailedLoginResponse` and its eight statics (LLLoginResponse.cs
    /// 51–58).
    Failed(FailedLoginResponse),
    /// `LLLoginResponse`, the class [`super::response::build`] assembles and
    /// [`super::keys`] serializes. `ToHashtable` (492–610) and `ToOSDMap`
    /// (612–732) are two key sets over the same object, and the LLSD one
    /// answers `InternalError` for a reply with no library root.
    ///
    /// Boxed, because the reply carries a section per field and runs to some
    /// nine hundred bytes against the failed reply's seventy: unboxed, every
    /// move and clone of the enum copied the whole reply, and the login it
    /// answers is not a hot path. The crate's other large enums box the same
    /// way (`ferroan-client`'s `entity_feed` packets, `ferroan-region`'s
    /// `source_hop::SimulationState`).
    Success(Box<super::response::Reply>),
}

impl LoginReply {
    /// `LoginResponse.ToHashtable`.
    pub fn to_hashtable(&self) -> XmlValue {
        match self {
            Self::Failed(reply) => reply.to_hashtable(),
            Self::Success(reply) => super::keys::to_hashtable(reply),
        }
    }

    /// `LoginResponse.ToOSDMap`.
    pub fn to_osd_map(&self) -> Llsd {
        match self {
            Self::Failed(reply) => reply.to_osd_map(),
            Self::Success(reply) => super::keys::to_osd_map(reply),
        }
    }
}

/// What the three methods answer, boxed.
///
/// The pin's `ILoginService` methods are synchronous: `LLLoginService.Login`
/// blocks on its database and grid reads inside the handler
/// (`LLLoginService.cs` 376–522). Ferroan's account, authentication,
/// grid-user, grid and presence services are `async`, and the trait is used
/// as `dyn LoginService` (`login/http.rs` 119), where an `async fn` in a trait
/// is not dyn-compatible. So the methods return a boxed future, the way
/// `presence::PresenceFuture` boxes the seven store operations
/// (`crates/ferroan-services/src/presence/mod.rs` 127–128). Nothing is
/// spawned and no thread is left running: the handler awaits the future it
/// is handed.
pub type LoginFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// `ILoginService`. `SetLevel` answers the pin's `Hashtable` — the reply
/// mixes the string `"false"` with the bool `true` (LLLoginService.cs 303–352,
/// the pin's own spelling, kept).
pub trait LoginService: Send + Sync {
    /// The ten-argument `Login` (the interface's first overload).
    fn login<'a>(&'a self, request: &'a LoginRequest) -> LoginFuture<'a, LoginReply>;

    /// The classified overload (the interface's second, 11 arguments). The
    /// default answers the first, as the interface default does; a service
    /// that chooses addresses per viewer overrides it.
    fn login_classified<'a>(&'a self, request: &'a LoginRequest) -> LoginFuture<'a, LoginReply> {
        Box::pin(self.login(request))
    }

    /// `SetLevel` (303–352): the reply is the ordered struct the pin's
    /// `Hashtable` carries.
    fn set_level<'a>(
        &'a self,
        first: &'a str,
        last: &'a str,
        passwd: &'a str,
        level: i32,
        client_ip: SocketAddr,
    ) -> LoginFuture<'a, XmlValue>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_default_classified_overload_answers_the_first() {
        struct Recorder;
        impl LoginService for Recorder {
            fn login<'a>(&'a self, _request: &'a LoginRequest) -> LoginFuture<'a, LoginReply> {
                Box::pin(std::future::ready(LoginReply::Failed(
                    FailedLoginResponse::user_problem(),
                )))
            }
            fn set_level<'a>(
                &'a self,
                _first: &'a str,
                _last: &'a str,
                _passwd: &'a str,
                _level: i32,
                _client_ip: SocketAddr,
            ) -> LoginFuture<'a, XmlValue> {
                Box::pin(std::future::ready(XmlValue::struct_of(vec![(
                    "success".to_string(),
                    XmlValue::Text("false".to_string()),
                )])))
            }
        }
        let service = Recorder;
        let request = LoginRequest {
            first: "F".into(),
            last: "L".into(),
            passwd: "p".into(),
            start_location: String::new(),
            scope_id: Uuid::nil(),
            client_version: "Unknown".into(),
            channel: "Unknown".into(),
            mac: "Unknown".into(),
            id0: "Unknown".into(),
            client_ip: "192.0.2.10:50000".parse().expect("address"),
            viewer_source: "192.0.2.10".parse().expect("address"),
        };
        assert_eq!(
            service.login_classified(&request).await.to_hashtable(),
            service.login(&request).await.to_hashtable()
        );
    }
}
