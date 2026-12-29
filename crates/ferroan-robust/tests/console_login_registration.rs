// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Q36g1: the login console registration, driven through the library
//! function the binary's login branch delegates to — the three words and
//! help fragments against the pin's registrations, and two commands
//! through the console's own router end to end: a session's help tree,
//! `login level 500` reaching the stored level the admission's 450 rule
//! reads with the pin's own line in the scroll, and `login reset`
//! returning it. The stub stores answer the pin's exception on every
//! future; the commands touch the service's two fields and no store, so
//! no store answer can reach this test — a registration wired to the
//! wrong service reddens the level assertions below.

use std::net::Ipv4Addr;
use std::sync::Arc;

use axum::serve;
use ferroan_config::Config;
use ferroan_services::avatar::AvatarAppearance;
use ferroan_services::friends::FriendInfo;
use ferroan_services::inventory::{FolderBase, ItemBase};
use ferroan_services::login::{
    AccountRow, AuthToken, COMMANDS, Failure, GridUserInfoRow, LLLoginService, LoginFuture,
    LoginStores, RegionRow, Session,
};
use uuid::Uuid;

/// The seam the console commands never read: every future answers the
/// pin's exception, which nothing on this path can reach.
fn refused<T: Send + 'static>() -> LoginFuture<'static, Result<T, Failure>> {
    Box::pin(std::future::ready(Err(Failure)))
}

struct StubStores;

impl LoginStores for StubStores {
    fn user_account(
        &self,
        _: Uuid,
        _: &str,
        _: &str,
    ) -> LoginFuture<'_, Result<Option<AccountRow>, Failure>> {
        refused()
    }

    fn authenticate(
        &self,
        _: Uuid,
        _: &str,
        _: i32,
    ) -> LoginFuture<'_, Result<AuthToken, Failure>> {
        refused()
    }

    fn grid_user_info(&self, _: &str) -> LoginFuture<'_, Result<Option<GridUserInfoRow>, Failure>> {
        refused()
    }

    fn logged_out(
        &self,
        _: &str,
        _: Uuid,
        _: Uuid,
        _: &str,
        _: &str,
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        refused()
    }

    fn region_by_uuid(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> LoginFuture<'_, Result<Option<RegionRow>, Failure>> {
        refused()
    }

    /// The endpoint read the admission makes over a destination row, which the
    /// stub never reaches because `region_by_uuid` refuses first.
    fn region_endpoint(&self, _: &RegionRow) -> LoginFuture<'_, Option<std::net::SocketAddr>> {
        Box::pin(std::future::ready(None))
    }

    fn presence_agents(
        &self,
        _: &[String],
    ) -> LoginFuture<'_, Result<Option<Vec<Session>>, Failure>> {
        refused()
    }

    fn presence_logout(&self, _: Uuid) -> LoginFuture<'_, Result<bool, Failure>> {
        refused()
    }

    fn inventory_configured(&self) -> bool {
        false
    }

    fn inventory_skeleton(
        &self,
        _: Uuid,
    ) -> LoginFuture<'_, Result<Option<Vec<FolderBase>>, Failure>> {
        refused()
    }

    fn presence_login_agent(
        &self,
        _: &str,
        _: Uuid,
        _: Uuid,
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        refused()
    }

    fn region_by_name(
        &self,
        _: Uuid,
        _: &str,
    ) -> LoginFuture<'_, Result<Option<RegionRow>, Failure>> {
        refused()
    }

    fn default_regions(&self, _: Uuid) -> LoginFuture<'_, Result<Option<Vec<RegionRow>>, Failure>> {
        refused()
    }

    fn fallback_regions(
        &self,
        _: Uuid,
        _: i32,
        _: i32,
    ) -> LoginFuture<'_, Result<Option<Vec<RegionRow>>, Failure>> {
        refused()
    }

    fn online_regions(
        &self,
        _: Uuid,
        _: i32,
        _: i32,
        _: i32,
    ) -> LoginFuture<'_, Result<Option<Vec<RegionRow>>, Failure>> {
        refused()
    }

    fn avatar_appearance(
        &self,
        _: Uuid,
    ) -> LoginFuture<'_, Result<Option<AvatarAppearance>, Failure>> {
        refused()
    }

    fn store_user_account(
        &self,
        _: &AccountRow,
        _: &[(String, String)],
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        refused()
    }

    fn grid_user_logged_in(&self, _: &str) -> LoginFuture<'_, Result<GridUserInfoRow, Failure>> {
        refused()
    }

    fn friends(&self, _: Uuid) -> LoginFuture<'_, Result<Option<Vec<FriendInfo>>, Failure>> {
        refused()
    }

    fn active_gestures(&self, _: Uuid) -> LoginFuture<'_, Result<Option<Vec<ItemBase>>, Failure>> {
        refused()
    }
}

#[tokio::test]
async fn the_registration_puts_the_three_specs_on_the_console_and_the_commands_move_the_level() {
    // install() takes the process's tracing subscriber once, so this file is
    // the test's own binary and one Guard serves its one test; the console's
    // own router then answers the session and the two commands below.
    let settings =
        ferroan_log::Settings::remote_console("ferroan-robust", "test-console", "test-pass");
    let guard = ferroan_log::install(&settings).expect("the log installs");

    // The two required keys and nothing else: `startup::open` reads the
    // constructor's service keys with the pin's defaults, and the commands
    // touch no service.
    let mut config = Config::default();
    config.set(
        "LoginService",
        "UserAccountService",
        "OpenSim.Services.UserAccountService.dll:UserAccountService",
    );
    config.set(
        "LoginService",
        "AuthenticationService",
        "OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService",
    );
    let client = reqwest::Client::new();
    let startup = ferroan_services::login::startup::open(&config, &client)
        .await
        .expect("the startup opens over the two required keys");
    let service = Arc::new(LLLoginService::new(
        startup,
        Arc::new(StubStores),
        Arc::new(client.clone()),
        Arc::new(client.clone()),
        None,
    ));

    ferroan_robust::console_wiring::register_login_console_commands(&guard, service.clone());
    let registered: Vec<(&[&str], &str)> = guard.console_service_commands();
    let expected: Vec<(&[&str], &str)> = COMMANDS.iter().map(|e| (e.words, e.help_xml)).collect();
    assert_eq!(
        registered, expected,
        "the registration carries the table's three words and help fragments, in the pin's order"
    );

    let router = guard.console_router().expect("the console serves");
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = serve(listener, router).await;
    });

    let base = format!("http://{address}");
    let opened = client
        .post(format!("{base}/StartSession/"))
        .body("USER=test-console&PASS=test-pass")
        .send()
        .await
        .unwrap();
    assert!(
        opened.status().is_success(),
        "the session opens for the console's own user"
    );
    let opened = opened.text().await.unwrap();
    for fragment in [
        "<Module>Users</Module><Shared>False</Shared>",
        "login level &lt;level&gt;",
        "login reset",
        "login text &lt;text&gt;",
        "Set the minimum user level to log in",
        "Reset the login level to allow all users",
        "Set the text users will see on login",
    ] {
        assert!(
            opened.contains(fragment),
            "the session's help tree carries {fragment:?}"
        );
    }
    let id = opened
        .split("<SessionID>")
        .nth(1)
        .unwrap()
        .split("</SessionID>")
        .next()
        .unwrap()
        .to_string();

    let driven = client
        .post(format!("{base}/SessionCommand/"))
        .body(format!("ID={id}&COMMAND=login+level+500"))
        .send()
        .await
        .unwrap();
    assert!(driven.status().is_success(), "the command dispatches");
    assert_eq!(
        service.min_login_level(),
        500,
        "the command reached the stored level the admission's 450 rule reads"
    );
    let scroll = client
        .post(format!("{base}/ReadResponses/{id}/"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        scroll.contains("Set minimum login level to 500"),
        "the scroll carries the pin's own line (1206)"
    );

    let reset = client
        .post(format!("{base}/SessionCommand/"))
        .body(format!("ID={id}&COMMAND=login+reset"))
        .send()
        .await
        .unwrap();
    assert!(reset.status().is_success(), "the reset dispatches");
    assert_eq!(
        service.min_login_level(),
        0,
        "reset returns the configured level, the section carrying no MinLoginLevel"
    );
    let scroll = client
        .post(format!("{base}/ReadResponses/{id}/"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        scroll.contains("Reset min login level to 0"),
        "the scroll carries the reset line (1214)"
    );
}
