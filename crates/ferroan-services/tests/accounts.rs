// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! User-account and user-alias routes against a copy of the UserAccount fixture,
//! and the two plugin keys `[UserAccountService]` reads against copies of all
//! three schemas the account service provisions over.

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool, open_sqlite_file};
use ferroan_services::account::{
    AccountHttp, AccountPlugins, AccountService, AccountStore, FixedClock, NewAccount,
};
use ferroan_services::alias::{AliasHttp, AliasService, AliasStore};
use ferroan_services::avatar::AvatarHttp;
use ferroan_services::inventory::InventoryHttp;
use sqlx::Row;
use tower::ServiceExt;
use uuid::Uuid;

const PRINCIPAL: &str = "11111111-1111-4111-8111-111111111111";
const FAILURE: &str =
    "<?xml version =\"1.0\"?><ServerResponse><result>Failure</result></ServerResponse>";

#[tokio::test]
async fn god_account_and_create_round_trip() {
    let (dir, app, closer) = account_router(true, true).await;
    let outcome = ferroan_testkit::caught(async move {
        let god = call(&app, "METHOD=getaccount&FirstName=GRID&LastName=SERVICES").await;
        assert_eq!(god.status, StatusCode::OK);
        assert_eq!(god.content_type, "application/xml");
        assert_eq!(
            god.body,
            "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\"><FirstName>GRID</FirstName><LastName>SERVICES</LastName><Email></Email><PrincipalID>6571e388-6218-4574-87db-f9379718315e</PrincipalID><ScopeID>00000000-0000-0000-0000-000000000000</ScopeID><Created>1700000000</Created><UserLevel>240</UserLevel><UserFlags>0</UserFlags><UserTitle></UserTitle><UserCountry></UserCountry><LocalToGrid>True</LocalToGrid><DisplayName></DisplayName><NameChanged>0</NameChanged><ServiceURLs></ServiceURLs></result></ServerResponse>"
        );

        let created = call(
            &app,
            &format!(
                "METHOD=createuser&FirstName=Test&LastName=User&Password=harness-password&Email=test@example.com&PrincipalID={PRINCIPAL}"
            ),
        )
        .await;
        assert_eq!(created.status, StatusCode::OK);
        assert!(!created.body.contains("harness-password"));
        assert_eq!(
            created.body,
            format!(
                "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\"><FirstName>Test</FirstName><LastName>User</LastName><Email>test@example.com</Email><PrincipalID>{PRINCIPAL}</PrincipalID><ScopeID>00000000-0000-0000-0000-000000000000</ScopeID><Created>1700000000</Created><UserLevel>0</UserLevel><UserFlags>0</UserFlags><LocalToGrid>True</LocalToGrid><NameChanged>0</NameChanged><ServiceURLs>HomeURI*;InventoryServerURI*;AssetServerURI*;</ServiceURLs></result></ServerResponse>"
            )
        );

        let loaded = call(&app, &format!("METHOD=getaccount&UserID={PRINCIPAL}")).await;
        assert!(loaded.body.contains("<UserTitle></UserTitle>"));
        assert!(loaded.body.contains("<DisplayName></DisplayName>"));
        assert!(
            loaded
                .body
                .contains("HomeURI*;InventoryServerURI*;AssetServerURI*;")
        );

        let duplicate = call(
            &app,
            "METHOD=createuser&FirstName=Test&LastName=User&Password=harness-password&Email=other@example.com",
        )
        .await;
        assert_eq!(duplicate.body, FAILURE);

        let missing = call(&app, "METHOD=getaccount&FirstName=Missing&LastName=Person").await;
        assert_eq!(
            missing.body,
            "<?xml version=\"1.0\"?><ServerResponse><result>null</result></ServerResponse>"
        );
        let bad_scope = call(
            &app,
            "METHOD=getaccount&ScopeID=not-a-uuid&FirstName=Test&LastName=User",
        )
        .await;
        assert_eq!(bad_scope.body, missing.body);
        assert_eq!(call(&app, "METHOD=nope").await.body, FAILURE);
    })
    .await;
    ferroan_db::close_sqlx_pool(&closer).await;
    dir.finish(outcome);
}

#[tokio::test]
async fn flags_search_and_sqlite_multi_get() {
    let (dir, app, closer) = account_router(true, true).await;
    let outcome = ferroan_testkit::caught(async move {
        assert_eq!(
            call(&app, "METHOD=createuser&FirstName=Only").await.body,
            FAILURE
        );
        call(
            &app,
            &format!(
                "METHOD=createuser&FirstName=Ada&LastName=Lovelace&Password=harness-password&Email=ada@example.com&PrincipalID={PRINCIPAL}"
            ),
        )
        .await;
        let one = call(&app, "METHOD=getaccounts&query=ada").await;
        assert!(one.body.contains("account0"));
        assert!(one.body.contains("<FirstName>Ada</FirstName>"));
        let either = call(&app, "METHOD=getaccounts&query=Ada%20Zzz").await;
        assert!(either.body.contains("<LastName>Lovelace</LastName>"));
        let skipped = call(&app, "METHOD=getaccounts&query=ab%20cd%20Lovelace").await;
        assert!(skipped.body.contains("account0"));
        let too_many = call(&app, "METHOD=getaccounts&query=Aaa%20Bbb%20Ccc").await;
        assert!(too_many.body.contains("<result>null</result>"));
        let exact = call(&app, "METHOD=getaccount&FirstName=ada&LastName=Lovelace").await;
        assert!(exact.body.contains("<result>null</result>"));
        let multi = call(&app, &format!("METHOD=getmultiaccounts&IDS[]={PRINCIPAL}")).await;
        assert!(multi.body.contains("account0"));
        assert!(multi.body.contains("<FirstName>Ada</FirstName>"));
        assert!(!multi.body.contains("<result>null</result>"));
        assert_eq!(
            call(&app, &format!("METHOD=getmultiaccounts&IDS={PRINCIPAL}"))
                .await
                .body,
            FAILURE
        );

        let renamed = call(
            &app,
            &format!("METHOD=setdisplayname&PrincipalID={PRINCIPAL}&DisplayName=Shown"),
        )
        .await;
        assert_eq!(
            renamed.body,
            "<?xml version=\"1.0\"?><ServerResponse><result>success</result></ServerResponse>"
        );
        let after = call(&app, &format!("METHOD=getaccount&PrincipalID={PRINCIPAL}")).await;
        assert!(after.body.contains("<DisplayName>Shown</DisplayName>"));
        assert!(after.body.contains("<NameChanged>1700000000</NameChanged>"));

        let updated = call(
            &app,
            &format!("METHOD=setaccount&PrincipalID={PRINCIPAL}&Email=next@example.com&UserLevel=3"),
        )
        .await;
        assert!(updated.body.contains("<Email>next@example.com</Email>"));
        assert!(updated.body.contains("<UserLevel>3</UserLevel>"));
    })
    .await;
    ferroan_db::close_sqlx_pool(&closer).await;
    dir.finish(outcome);
}

#[tokio::test]
async fn create_and_set_are_off_until_the_ini_says_so() {
    let (dir, app, closer) = account_router(false, false).await;
    let outcome = ferroan_testkit::caught(async move {
        assert_eq!(
            call(
                &app,
                "METHOD=createuser&FirstName=Test&LastName=User&Password=harness-password"
            )
            .await
            .body,
            FAILURE
        );
        assert_eq!(
            call(
                &app,
                "METHOD=setaccount&PrincipalID=6571e388-6218-4574-87db-f9379718315e&UserLevel=1"
            )
            .await
            .body,
            FAILURE
        );
    })
    .await;
    ferroan_db::close_sqlx_pool(&closer).await;
    dir.finish(outcome);
}

#[tokio::test]
async fn shard_header_is_forbidden() {
    let (dir, app, closer) = account_router(true, true).await;
    let outcome = ferroan_testkit::caught(async move {
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/accounts")
                    .header("X-SecondLife-Shard", "OpenSim")
                    .body(Body::from(
                        "METHOD=getaccount&FirstName=GRID&LastName=SERVICES",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "text/plain"
        );
    })
    .await;
    ferroan_db::close_sqlx_pool(&closer).await;
    dir.finish(outcome);
}

#[tokio::test]
async fn commands_change_the_row_and_do_not_keep_a_password() {
    let (dir, service, _path, closer) = open_accounts().await;
    // The body owns the scratch path: the temp-dir guard stays in the test
    // for the removal check after the body.
    let scratch = dir.path().to_path_buf();
    let outcome = ferroan_testkit::caught(async move {
        let created = service
            .command(
                &[
                    "create",
                    "user",
                    "Pat",
                    "Example",
                    "harness-password",
                    "pat@example.com",
                    PRINCIPAL,
                    "",
                ],
                &scratch,
            )
            .await;
        assert!(created.error.is_none(), "{:?}", created.error);
        let shown = service
            .command(&["show", "account", "Pat", "Example"], &scratch)
            .await;
        assert!(shown.lines[0].contains("Pat Example"));
        assert_eq!(shown.lines[4], "Created: 11/14/2023 22:13:20");
        let reset = service
            .command(
                &[
                    "reset",
                    "user",
                    "password",
                    "Pat",
                    "Example",
                    "harness-password",
                ],
                &scratch,
            )
            .await;
        assert_eq!(
            reset.lines,
            vec!["Unable to reset password for account Pat Example.".to_string()]
        );
        let level = service
            .command(&["set", "user", "level", "Pat", "Example", "7"], &scratch)
            .await;
        assert_eq!(
            level.lines,
            vec!["User level set for user Pat Example to 7".to_string()]
        );

        let root = scratch_dir();
        std::fs::create_dir_all(root.path().join("Imports")).unwrap();
        std::fs::write(
            root.path().join("Imports/users.csv"),
            format!(
                "short\n{PRINCIPAL},Imp,User,harness-password,imp@example.com\n{PRINCIPAL},Imp,User,harness-password,imp@example.com,1600000000\n"
            ),
        )
        .unwrap();
        let imported = service.command(&["import", "users"], root.path()).await;
        assert_eq!(
            imported.error.as_deref(),
            Some("import stopped: rezday is missing")
        );
        assert!(imported.lines[0].contains("System.String[]"));
        std::fs::write(
            root.path().join("Imports/users.csv"),
            "22222222-2222-4222-8222-222222222222,Imp,User,harness-password,imp@example.com,1600000000\n",
        )
        .unwrap();
        let imported = service
            .command(&["import", "users", "ignored.csv"], root.path())
            .await;
        assert!(imported.error.is_none(), "{:?}", imported.error);
        let account = service
            .get_by_name(Uuid::nil(), "Imp", "User")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(account.created, 1_600_000_000);
        assert!(!format!("{account:?}").contains("harness-password"));
    })
    .await;
    ferroan_db::close_sqlx_pool(&closer).await;
    dir.finish(outcome);
}

#[tokio::test]
async fn replace_resets_active_and_stores_country() {
    let (dir, service, path, closer) = open_accounts().await;
    // The second pool for the direct updates opens before the body so the
    // test closes it after the body — under `ferroan_testkit::caught` — on
    // every exit path, including a failed assertion (docs/TESTING.md).
    let pool = open_sqlite_file(&path, &["UserAccount"]).await.unwrap();
    let second = pool.sqlite().unwrap().clone();
    let outcome = ferroan_testkit::caught(async move {
        let sqlite = pool.sqlite().unwrap();
        service
            .create_user(
                Uuid::nil(),
                NewAccount {
                    principal_id: Uuid::parse_str(PRINCIPAL).unwrap(),
                    first_name: "Ada".to_string(),
                    last_name: "Lovelace".to_string(),
                    password: "harness-password".to_string(),
                    email: "ada@example.com".to_string(),
                    model: String::new(),
                },
            )
            .await
            .unwrap();
        sqlx::query("UPDATE UserAccounts SET active = 0 WHERE PrincipalID = ?")
            .bind(PRINCIPAL)
            .execute(sqlite)
            .await
            .unwrap();
        let mut account = service
            .get_by_principal(Uuid::nil(), Uuid::parse_str(PRINCIPAL).unwrap())
            .await
            .unwrap()
            .unwrap();
        account.email = "next@example.com".to_string();
        assert!(service.store_user(&account).await.unwrap());
        let active: i64 =
            sqlx::query_scalar("SELECT active FROM UserAccounts WHERE PrincipalID = ?")
                .bind(PRINCIPAL)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(active, 1);
        sqlx::query("UPDATE UserAccounts SET active = 0 WHERE PrincipalID = ?")
            .bind(PRINCIPAL)
            .execute(sqlite)
            .await
            .unwrap();
        account.user_country = Some("XX".to_string());
        assert!(service.store_user(&account).await.unwrap());
        let active: i64 =
            sqlx::query_scalar("SELECT active FROM UserAccounts WHERE PrincipalID = ?")
                .bind(PRINCIPAL)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(active, 1);
        let stored = service
            .get_by_principal(Uuid::nil(), Uuid::parse_str(PRINCIPAL).unwrap())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.user_country.as_deref(), Some("XX"));
    })
    .await;
    ferroan_db::close_sqlx_pool(&second).await;
    ferroan_db::close_sqlx_pool(&closer).await;
    dir.finish(outcome);
}

#[tokio::test]
async fn alias_routes_round_trip() {
    let (dir, app, closer) = alias_router().await;
    let outcome = ferroan_testkit::caught(async move {
        let alias = "44444444-4444-4444-8444-444444444444";
        let missing = call_at(
            &app,
            "/useralias",
            &format!("METHOD=getuserforalias&AliasID={alias}"),
        )
        .await;
        assert!(missing.body.contains("<result>null</result>"));
        assert_eq!(
            call_at(&app, "/useralias", "METHOD=nope").await.body,
            FAILURE
        );
    })
    .await;
    ferroan_db::close_sqlx_pool(&closer).await;
    dir.finish(outcome);
}

#[tokio::test]
async fn alias_command_stores_and_deletes() {
    let (dir, service, _path, closer) = open_alias().await;
    let outcome = ferroan_testkit::caught(async move {
        let user = "33333333-3333-4333-8333-333333333333";
        let alias = "44444444-4444-4444-8444-444444444444";
        let created = service
            .command(&["create", "alias", user, alias, "home"])
            .await;
        assert!(created.error.is_none(), "{:?}", created.error);
        assert!(created.lines[0].contains(alias));
        let shown = service.command(&["show", "alias", user]).await;
        assert!(shown.lines[0].contains("home"));
        let deleted = service.command(&["delete", "alias", alias]).await;
        assert_eq!(deleted.lines, vec![format!("Alias for ID {alias} deleted")]);
        let gone = service.command(&["show", "alias", user]).await;
        assert!(gone.lines[0].contains("No aliases"));
    })
    .await;
    ferroan_db::close_sqlx_pool(&closer).await;
    dir.finish(outcome);
}

/// The two plugin keys `[UserAccountService]` may name, read by
/// `AccountHttp::open_with` (Q813b). A key the ini sets needs the handle this
/// process already holds for that service, and a value the pin would load as a
/// connector DLL is refused by name because this build serves both classes in
/// process. Both refusals answer before the account pool is opened, so neither
/// case needs a database. The two shapes that do answer after it — a named key
/// whose handle provisions, and a supplied handle the ini does not name being
/// dropped — are the acceptance test below, which needs the three stores and so
/// lives here rather than in the refusal loop; `ferroan-robust`'s
/// `login_mount.rs` starts the process in the second state and the Q813b live
/// run in the first, and neither of those is a committed check.
#[tokio::test]
async fn a_plugin_key_the_ini_sets_is_refused_by_name() {
    for (key, class) in [
        ("InventoryService", "XInventoryService"),
        ("AvatarService", "AvatarService"),
    ] {
        let module = format!("OpenSim.Services.{key}.dll:{class}");

        let mut config = account_ini();
        config.set("UserAccountService", key, &module);
        let error = refusal(&config).await;
        assert_eq!(
            error,
            format!(
                "[UserAccountService] {key} is set and this process was handed no handle for it"
            )
        );

        // The connector is refused by the `ends_with` test at 61, before the
        // handle test, because it carries neither served spelling as a suffix.
        // The two the test does accept — the bare class and `assembly.dll:Class`,
        // which `LoadPlugin` (76-82) also takes — get past it and reach the
        // refusal above, so this case pins the refusal and not the acceptance.
        let mut config = account_ini();
        config.set("UserAccountService", key, &format!("{module}Connector"));
        let error = refusal(&config).await;
        assert_eq!(
            error,
            format!(
                "{key} is set to {module}Connector; this build serves {class} in process and no connector"
            )
        );
    }
}

/// `AssetType.Link`, the type the six default appearance items that are links
/// carry. The recording counts them by this one column.
const LINK_ASSET_TYPE: &str = "24";

/// The three acceptance paths of `open_with`, beside the refusals above. A key
/// the ini names loads the plugin over the handle the caller supplied, and a
/// handle the caller supplied for a key the ini leaves unset is dropped: the
/// pin's two plugin fields are null unless 76-82 named the DLL, and `CreateUser`
/// tests each for null at 827 and 962 before it provisions.
///
/// The four counts are the recording's, read off the same three committed
/// schemas `useraccount_service.rs` replays, and all three cases name
/// `CreateDefaultAvatarEntries` and supply both handles anyway, so they differ
/// in the plugin keys alone and what suppresses the tree and the appearance rows
/// is the drop and not the flag. The third is the recording's
/// `no-avatar-service`: 841 sits inside the 827 inventory test, an empty `model`
/// takes `CreateDefaultAppearanceEntries` at 843-844, and that method guards its
/// own appearance block with `if (m_AvatarService != null)` at 962 instead of
/// reaching `EstablishAppearance`, whose read at 1010 is unconditional. So the
/// folders, the items and the links land and the `Avatars` rows do not, which is
/// the one configuration `xtask/src/assets.rs` writes the flag for on an
/// inventory service alone.
#[tokio::test]
async fn a_named_plugin_key_loads_the_supplied_handle_and_an_unnamed_one_drops_it() {
    let named = open_with_creation(true, true).await;
    let unnamed = open_with_creation(false, false).await;
    let no_avatar = open_with_creation(true, false).await;

    // `default-entries-on`, the recording's first case.
    assert_eq!(
        named,
        (22, 12, 6, 10),
        "a key the ini names with its handle behind it left {}, {} folders and \
         items, {} of them links and {} appearance rows, where the recording \
         counts 22, 12, 6 and 10",
        named.0,
        named.1,
        named.2,
        named.3
    );
    // `no-inventory-service`, which is what a null plugin field leaves.
    assert_eq!(
        unnamed,
        (0, 0, 0, 0),
        "a handle supplied for a key the ini leaves unset left {}, {} folders \
         and items, {} of them links and {} appearance rows, though the same \
         run named CreateDefaultAvatarEntries",
        unnamed.0,
        unnamed.1,
        unnamed.2,
        unnamed.3
    );
    // `no-avatar-service`: the inventory key named, the avatar key not, so the
    // handle is dropped at 962's null and the twelve entries still land.
    assert_eq!(
        no_avatar,
        (22, 12, 6, 0),
        "an inventory key with no avatar key behind it left {}, {} folders and \
         items, {} of them links and {} appearance rows, where the recording's \
         `no-avatar-service` case counts 22, 12, 6 and 0",
        no_avatar.0,
        no_avatar.1,
        no_avatar.2,
        no_avatar.3
    );
}

/// One `createuser` over a router `open_with` built, answered as the four counts
/// the recording carries for the principal it made: folders, items, the items
/// that are links, and appearance rows. The two flags are the two
/// `[UserAccountService]` plugin keys the ini carries; both handles are supplied
/// either way, so a key left unset is what drops its handle.
///
/// The body runs under `caught` as the file's other database tests do, and every
/// pool closes with a real await before `dir.finish` removes the folder: the
/// account pool `open_with` opened through the `closer` taken before `into_router`
/// consumed the service, the two plugin pools through the closers `InventoryHttp`
/// and `AvatarHttp` give, and the two read pools the body owns and closes before
/// its first assertion. `docs/TESTING.md` records that dropping a pool instead of
/// closing it is not enough, because the file can stay open after the drop.
async fn open_with_creation(inventory_key: bool, avatar_key: bool) -> (usize, usize, usize, usize) {
    // The guard is the first element of the tuple, so it drops last.
    let (dir, account_path, inventory_path, avatar_path) = scratch_triple();
    let account_connection = sqlite_connection(&account_path);
    let inventory_connection = sqlite_connection(&inventory_path);
    let avatar_connection = sqlite_connection(&avatar_path);

    let mut inventory_config = plugin_ini(
        "InventoryService",
        "OpenSim.Services.InventoryService.dll:XInventoryService",
        &inventory_connection,
    );
    inventory_config.set("InventoryService", "AllowDelete", "true");
    let inventory_http = InventoryHttp::open(&inventory_config).await.unwrap();
    let avatar_http = AvatarHttp::open(&plugin_ini(
        "AvatarService",
        "OpenSim.Services.AvatarService.dll:AvatarService",
        &avatar_connection,
    ))
    .await
    .unwrap();
    // The two handles are taken as `Arc`s and their pools as closers, so neither
    // service has to outlive the router built over them.
    let inventory_closer = inventory_http.closer();
    let avatar_closer = avatar_http.closer();

    let mut config = account_ini();
    config.set(
        "UserAccountService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set(
        "UserAccountService",
        "ConnectionString",
        &account_connection,
    );
    config.set("UserAccountService", "AllowCreateUser", "true");
    config.set("UserAccountService", "CreateDefaultAvatarEntries", "true");
    if inventory_key {
        config.set(
            "UserAccountService",
            "InventoryService",
            "OpenSim.Services.InventoryService.dll:XInventoryService",
        );
    }
    if avatar_key {
        config.set(
            "UserAccountService",
            "AvatarService",
            "OpenSim.Services.AvatarService.dll:AvatarService",
        );
    }

    let principal = Uuid::new_v4();
    let http = AccountHttp::open_with(
        &config,
        Some(inventory_http.service()),
        Some(avatar_http.service()),
    )
    .await
    .unwrap();
    let account_closer = http.closer();
    let app = http.into_router();

    let outcome = ferroan_testkit::caught(async move {
        let answer = call(
            &app,
            &format!(
                "METHOD=createuser&FirstName=Ini&LastName=Keys&Password=harness-password&Email={principal}@example.test&PrincipalID={principal}"
            ),
        )
        .await;

        // The two read pools are the body's own, and both close before the first
        // assertion, so no assertion can leave one open over the folder.
        let inventory_pool =
            Pool::connect(Backend::Sqlite, &inventory_connection).await.unwrap();
        let avatar_pool = Pool::connect(Backend::Sqlite, &avatar_connection)
            .await
            .unwrap();
        let counts = (
            count_rows(
                &inventory_pool,
                &format!(
                    "select count(*) as n from inventoryfolders where agentID = '{principal}'"
                ),
            )
            .await,
            count_rows(
                &inventory_pool,
                &format!(
                    "select count(*) as n from inventoryitems where avatarID = '{principal}'"
                ),
            )
            .await,
            count_rows(
                &inventory_pool,
                &format!(
                    "select count(*) as n from inventoryitems where avatarID = '{principal}' and assetType = '{LINK_ASSET_TYPE}'"
                ),
            )
            .await,
            count_rows(
                &avatar_pool,
                &format!(
                    "select count(*) as n from Avatars where PrincipalID = '{principal}'"
                ),
            )
            .await,
        );
        ferroan_db::close_sqlx_pool(inventory_pool.sqlite().unwrap()).await;
        ferroan_db::close_sqlx_pool(avatar_pool.sqlite().unwrap()).await;

        assert_ne!(answer.body, FAILURE, "the router refused createuser");
        counts
    })
    .await;

    account_closer.close().await;
    inventory_closer.close().await;
    avatar_closer.close().await;
    dir.finish(outcome)
}

/// One statement's single `count(*)` cell, over the SQLite pool `ferroan-db`
/// holds. Every pool in this file is SQLite: the account store answers
/// `StoreError::NotSqlite` for the other two engines.
async fn count_rows(pool: &Pool, sql: &str) -> usize {
    sqlx::query(sql)
        .fetch_one(pool.sqlite().unwrap())
        .await
        .unwrap()
        .try_get::<i64, _>("n")
        .unwrap() as usize
}

/// A `[<section>]` ini for one of the two plugin services, carrying the three
/// keys its open reads.
fn plugin_ini(section: &str, module: &str, connection: &str) -> Config {
    let mut config = Config::default();
    config.set(section, "LocalServiceModule", module);
    config.set(section, "StorageProvider", "OpenSim.Data.SQLite.dll");
    config.set(section, "ConnectionString", connection);
    config
}

/// The connection spelling the SQLite driver reads.
fn sqlite_connection(path: &Path) -> String {
    format!("Data Source={};Version=3;", path.display())
}

/// One scratch directory holding a copy of each of the three schemas, so a
/// single guard removes all three files once every pool on them has closed. The
/// guard is the first element of the tuple, which is the order `account_router`
/// and `open_accounts` below state: locals drop in reverse declaration order.
fn scratch_triple() -> (ferroan_testkit::TempDir, PathBuf, PathBuf, PathBuf) {
    let dir = scratch_dir();
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite");
    let copied = ["UserAccount.db", "XInventoryStore.db", "Avatar.db"].map(|name| {
        let path = dir.path().join(name);
        std::fs::copy(source.join(name), &path).unwrap();
        path
    });
    (dir, copied[0].clone(), copied[1].clone(), copied[2].clone())
}

fn account_ini() -> Config {
    let mut config = Config::default();
    config.set(
        "UserAccountService",
        "LocalServiceModule",
        "OpenSim.Services.UserAccountService.dll:UserAccountService",
    );
    config
}

/// The refusal `open_with` answers with no handle for either service, or a
/// panic naming what it served instead.
async fn refusal(config: &Config) -> String {
    match AccountHttp::open_with(config, None, None).await {
        Ok(_) => panic!("the loader served a plugin key it should have refused"),
        Err(error) => error.to_string(),
    }
}

// ── Error-line capture ────────────────────────────────────────────────────────
//
// The same shape `inventory_service.rs`'s warning capture uses, kept at ERROR
// level and reading the four fields the store-failure line carries rather than
// its message alone: what a *call site* puts in the line is this test's subject,
// and the line's arity is the helper's own.

/// One captured error line, as this file reads it.
#[derive(Clone, Debug, Default)]
struct ErrorLine {
    message: String,
    service: String,
    method: String,
    principal: String,
    error: String,
}

#[derive(Clone)]
struct ErrorStore(Arc<Mutex<Vec<ErrorLine>>>);

impl tracing::Subscriber for ErrorStore {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::ERROR
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = ErrorLine::default();
        event.record(&mut ErrorFields(&mut line));
        if let Ok(mut guard) = self.0.lock() {
            guard.push(line);
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

struct ErrorFields<'a>(&'a mut ErrorLine);

impl tracing::field::Visit for ErrorFields<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        match field.name() {
            "message" => self.0.message.push_str(value),
            "service" => self.0.service.push_str(value),
            "method" => self.0.method.push_str(value),
            _ => {}
        }
    }

    // `principal` and `error` are recorded with `%`, so they arrive here as the
    // values their own `Display` answers. The message arrives here too: tracing
    // records a format-args message as a value whose `record` calls
    // `record_debug`, which is why this crate's two other capture visitors read
    // "message" from both methods.
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        match field.name() {
            "message" => self.0.message.push_str(&format!("{value:?}")),
            "principal" => self.0.principal.push_str(&format!("{value:?}")),
            "error" => self.0.error.push_str(&format!("{value:?}")),
            _ => {}
        }
    }
}

/// A store failure leaves one error line where the handler answers it, and the
/// answer on the wire is the same `Failure` document it always was. The pool is
/// closed before the first request, and `close_sqlx_pool` does not return until
/// the pool holds no connection, so every read fails the way an unreachable
/// database fails. Three requests fail at three conversions, and each answer is
/// the `Failure` document its handler always answered. The lookup that has named
/// no principal yet logs the empty one, the lookup keyed on an id logs that id,
/// and the alias lookup logs the empty one too: an `AliasID` is a key of its own
/// and not a person's, which is what `NO_PRINCIPAL` is for. No line carries a
/// field the request gave the handler and the line does not log.
#[tokio::test]
async fn a_closed_store_logs_one_line_per_failure_and_answers_the_failure() {
    let (_dir, app, pool) = account_router(true, true).await;
    let (_alias_dir, alias_app, alias_pool) = alias_router().await;
    let lines = Arc::new(Mutex::new(Vec::new()));
    let capture = ferroan_testkit::log_capture::set_default(ErrorStore(Arc::clone(&lines)));
    ferroan_db::close_sqlx_pool(&pool).await;
    ferroan_db::close_sqlx_pool(&alias_pool).await;

    let principal = "11111111-1111-4111-8111-111111111111";
    let alias_id = "44444444-4444-4444-8444-444444444444";
    let by_name = call(
        &app,
        "METHOD=getaccount&FirstName=GRID&LastName=SERVICES&Password=harness-password",
    )
    .await;
    let by_id = call(&app, &format!("METHOD=getaccount&PrincipalID={principal}")).await;
    let by_alias = call_at(
        &alias_app,
        "/useralias",
        &format!("METHOD=getuserforalias&AliasID={alias_id}"),
    )
    .await;
    drop(capture);
    // Cloned out so the guard does not outlive this line, as the inventory
    // service's capture test does.
    let logged: Vec<ErrorLine> = lines.lock().unwrap().clone();
    assert_eq!(
        logged.len(),
        3,
        "one line per conversion, and none duplicated by the layer below: {logged:?}"
    );
    for answer in [&by_name, &by_id, &by_alias] {
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(answer.body, FAILURE, "the wire answer is unchanged");
    }
    let account: Vec<&ErrorLine> = logged
        .iter()
        .filter(|line| line.service == "account")
        .collect();
    assert_eq!(account.len(), 2, "the two account lookups: {logged:?}");
    for line in &account {
        assert_eq!(line.message, "store request failed");
        assert_eq!(
            line.method, "getaccount",
            "the operation the handler matched"
        );
        assert!(
            !line.error.is_empty(),
            "the driver's own error is on the line"
        );
        assert!(
            !line.error.contains("harness-password"),
            "no request field reaches the line: {line:?}"
        );
        assert!(
            !line.error.contains("GRID") && !line.error.contains("SERVICES"),
            "no text the request carried reaches the line: {line:?}"
        );
    }
    let unnamed: Vec<&&ErrorLine> = account
        .iter()
        .filter(|line| line.principal.is_empty())
        .collect();
    assert_eq!(
        unnamed.len(),
        1,
        "the lookup by name had named no principal: {logged:?}"
    );
    let keyed: Vec<&&ErrorLine> = account
        .iter()
        .filter(|line| line.principal == principal)
        .collect();
    assert_eq!(
        keyed.len(),
        1,
        "the lookup keyed on an id logged that id: {logged:?}"
    );
    // An AliasID is a key of its own and not a person's, so its line names no
    // principal, and the key the request carried is not on the line either.
    let alias: Vec<&ErrorLine> = logged
        .iter()
        .filter(|line| line.service == "alias")
        .collect();
    assert_eq!(alias.len(), 1, "the alias lookup left one line: {logged:?}");
    let alias_line = alias[0];
    assert_eq!(alias_line.message, "store request failed");
    assert_eq!(
        alias_line.method, "getuserforalias",
        "the operation the handler matched"
    );
    assert!(
        alias_line.principal.is_empty(),
        "an alias id is not a principal, so the line names none: {alias_line:?}"
    );
    assert!(
        !alias_line.error.is_empty(),
        "the driver's own error is on the line"
    );
    assert!(
        !alias_line.error.contains(alias_id),
        "the key the request named does not reach the line: {alias_line:?}"
    );
    // Nothing left to close: neither pool above holds a connection, so both
    // temp-dir guards can remove their folders as the other tests' handles do.
}

struct Answer {
    status: StatusCode,
    content_type: String,
    body: String,
}

async fn call(app: &Router, body: &str) -> Answer {
    call_at(app, "/accounts", body).await
}

async fn call_at(app: &Router, path: &str, body: &str) -> Answer {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(path)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = axum::body::to_bytes(response.into_body(), 2_000_000)
        .await
        .unwrap();
    Answer {
        status,
        content_type,
        body: String::from_utf8(bytes.to_vec()).unwrap(),
    }
}

// The guard is the first element of every tuple these helpers return: the
// tests destructure it first, and locals drop in reverse declaration order,
// so the guard outlives the service and its connection pool. The last
// element is a second handle to the same pool: the tests run their body
// under `ferroan_testkit::caught` and then close this handle with a real
// await, so the close runs on the failing path too and no database handle
// is open when the temp-dir guard removes the folder (docs/TESTING.md).
async fn account_router(
    allow_create: bool,
    allow_set: bool,
) -> (ferroan_testkit::TempDir, Router, sqlx::sqlite::SqlitePool) {
    let (dir, service, _path, closer) = open_accounts().await;
    (
        dir,
        AccountHttp::new(service, allow_create, allow_set, true).into_router(),
        closer,
    )
}

async fn open_accounts() -> (
    ferroan_testkit::TempDir,
    AccountService,
    PathBuf,
    sqlx::sqlite::SqlitePool,
) {
    let (path, dir) = scratch_db("UserAccount.db");
    let pool = open_sqlite_file(&path, &["UserAccount"]).await.unwrap();
    let closer = pool.sqlite().unwrap().clone();
    let store = AccountStore::new(pool, "UserAccounts").unwrap();
    let service = AccountService::open(
        store,
        Arc::new(FixedClock {
            unix_time: 1_700_000_000,
        }),
        AccountPlugins::none(),
    )
    .await
    .unwrap();
    (dir, service, path, closer)
}

async fn alias_router() -> (ferroan_testkit::TempDir, Router, sqlx::sqlite::SqlitePool) {
    let (dir, service, _path, closer) = open_alias().await;
    (dir, AliasHttp::new(service, true).into_router(), closer)
}

async fn open_alias() -> (
    ferroan_testkit::TempDir,
    AliasService,
    PathBuf,
    sqlx::sqlite::SqlitePool,
) {
    let (path, dir) = scratch_db("UserAccount.db");
    let pool = ferroan_db::Pool::connect(
        ferroan_db::Backend::Sqlite,
        &format!("Data Source={};Version=3", path.display()),
    )
    .await
    .unwrap();
    let closer = pool.sqlite().unwrap().clone();
    AliasStore::create_table(&pool, "UserAlias").await.unwrap();
    let store = AliasStore::new(pool, "UserAlias").await.unwrap();
    (dir, AliasService::new(store), path, closer)
}

fn scratch_db(name: &str) -> (PathBuf, ferroan_testkit::TempDir) {
    let dir = scratch_dir();
    let path = dir.path().join(name);
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/UserAccount.db");
    std::fs::copy(&source, &path).unwrap();
    (path, dir)
}

fn scratch_dir() -> ferroan_testkit::TempDir {
    ferroan_testkit::TempDir::new("ferroan-account")
}
