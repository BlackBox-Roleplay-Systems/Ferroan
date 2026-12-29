// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q36a's startup gate, extended by Q36g1 and narrowed by Q816: an ini that
//! selects `[LoginService]` makes the process refuse startup for a module
//! other than the pin's, for any of the seven service sections the seam
//! requires that the grid carries no section for, for a `FriendsService` or
//! `LibraryService` key the grid cannot serve, and an ini with no service
//! section at all answers the no-sections error, which names LoginService
//! beside the others - the `&& !login` clause that keeps a login-only ini
//! from answering that instead. The served path - the section with all
//! seven, the wire answering through the mounted native service - is
//! `login_mount.rs`'s. The spawns run the gate before any bind or database
//! open, so they need no ports, accounts or fixtures - only the ini the
//! working directory names, which the arguments' defaults pick up
//! (`OpenSim.Server.GridServer.ini`, and the absent `config` directory the
//! loader skips).
//!
//! Q816 removed the gate's two root-path refusals. The login one's test is
//! turned round below: it asserts the root-path text is **gone** and that the
//! next rule the gate carries speaks instead, which a build that reinstated
//! the refusal reddens because that refusal sits between the module check and
//! the seam's own rules. The profiles/grid-info pair has no test here; the
//! comment where its test used to be says why, and names
//! `root_dispatch.rs` as its witness.

use std::fs;
use std::io::Read as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ferroan_services::login::PIN_MODULE;

static DIRS: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        // A name unique to this run - pid, nanoseconds and a per-process
        // counter - so the Drop below only ever removes a directory this run
        // created; a reused pid over a leftover directory from a killed run
        // cannot make this name an existing one. ferroan-testkit's TempDir
        // names its folder the same way.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "ferroan-robust-startup-{tag}-{}-{nanos}-{}",
            std::process::id(),
            DIRS.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The process's answer to an ini: its exit code and its stderr, the one
/// stream `main` writes the refusal to. A gate that misfires and serves
/// instead of refusing would block here forever, so the wait runs against
/// a deadline and kills the child rather than hanging the test binary.
fn refuse_with(ini: &str) -> (Option<i32>, String) {
    let dir = TempDir::new("gate");
    fs::write(dir.path("OpenSim.Server.GridServer.ini"), ini).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_ferroan-robust"))
        .current_dir(&dir.0)
        .env_remove("LOGDIR")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the process outlived the gate: it served instead of refusing");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        pipe.read_to_string(&mut stderr).unwrap();
    }
    (status.code(), stderr)
}

/// An ini that selects `[LoginService]` with the module this build serves
/// and none of the seven sections the seam requires: the process refuses
/// the startup naming every missing section (Q36g1's gate — the served
/// path is `login_mount.rs`'s).
#[test]
fn the_login_section_refuses_the_startup() {
    let (code, stderr) = refuse_with(&format!(
        "[Network]\nport = 9002\n\n[LoginService]\nLocalServiceModule = {PIN_MODULE}\n\
         UserAccountService = OpenSim.Services.UserAccountService.dll:UserAccountService\n\
         AuthenticationService = OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\n"
    ));
    assert_eq!(code, Some(1), "the refusal's exit code; stderr: {stderr}");
    let refusal = "the login section requires the account, auth, grid user, grid, presence, avatar, inventory service sections; missing: UserAccountService, AuthenticationService, GridUserService, GridService, PresenceService, AvatarService, InventoryService";
    assert!(
        stderr.contains(&format!("ferroan-robust: {refusal}")),
        "the refusal main wrote: {stderr}"
    );
}

/// `[LoginService]` naming a module other than the pin's: the process
/// serves only the pin's module, and refuses the other by name.
#[test]
fn a_login_section_naming_another_module_is_refused() {
    let (code, stderr) = refuse_with(
        "[Network]\nport = 9002\n\n[LoginService]\nLocalServiceModule = Some.Other.dll:OtherService\n",
    );
    assert_eq!(code, Some(1), "the refusal's exit code; stderr: {stderr}");
    let refusal = format!(
        "the login section names Some.Other.dll:OtherService; this build serves only {PIN_MODULE}"
    );
    assert!(
        stderr.contains(&format!("ferroan-robust: {refusal}")),
        "the refusal main wrote: {stderr}"
    );
}

/// Q816: `[LoginService]` beside a service that serves the root path is no
/// longer refused. The pin's one `BaseHttpServer` answers both on `POST /`
/// by content type (`BaseHttpServer.cs` 659-693 at Pin10 `7dbaf74dd6`), and
/// the merged root dispatch (`ferroan_services::root`, D-Q34f) gives `/`
/// one owner, so the refusal this test used to name - which sat between the
/// module check and the seam's own rules in `run()`'s `if login` - is gone.
/// What the gate says about this ini now is the login seam's, one rule
/// further on: the section names no service. A build that reinstated the
/// root-path refusal would answer that text here instead, before the seam's
/// rules run, and this test reddens. The served path is `root_dispatch.rs`'s.
#[test]
fn the_login_root_neighbour_is_no_longer_refused() {
    let (code, stderr) = refuse_with(&format!(
        "[Network]\nport = 9002\n\n[LoginService]\nLocalServiceModule = {PIN_MODULE}\n\n[UserProfilesService]\nEnabled = true\n"
    ));
    assert_eq!(code, Some(1), "the refusal's exit code; stderr: {stderr}");
    assert!(
        !stderr.contains("both serve the root path"),
        "the root-path refusal came back: {stderr}"
    );
    assert!(
        stderr.contains("ferroan-robust: LoginService is missing service specifications"),
        "the refusal the login seam wrote instead: {stderr}"
    );
}

/// The seven sections present but empty, and a `FriendsService` key the
/// grid carries no section for: the login service would answer the empty
/// buddy list for a grid that configured friends, so the startup refuses.
#[test]
fn a_login_friends_key_without_the_section_is_refused() {
    let (code, stderr) = refuse_with(&format!(
        "[Network]\nport = 9002\n\n\
         [UserAccountService]\n\n[AuthenticationService]\n\n[GridUserService]\n\n\
         [GridService]\n\n[PresenceService]\n\n[AvatarService]\n\n[InventoryService]\n\n\
         [LoginService]\nLocalServiceModule = {PIN_MODULE}\n\
         UserAccountService = OpenSim.Services.UserAccountService.dll:UserAccountService\n\
         AuthenticationService = OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\n\
         FriendsService = OpenSim.Services.FriendsService.dll:FriendsServiceConnector\n"
    ));
    assert_eq!(code, Some(1), "the refusal's exit code; stderr: {stderr}");
    assert!(
        stderr.contains(
            "ferroan-robust: the login section names a friends service and the grid carries no [FriendsService] section"
        ),
        "the refusal main wrote: {stderr}"
    );
}

/// Q821: the friends precondition above reads the section and not the route.
/// A `[ServiceList]` that does not name the friends connector mounts no
/// friends route, and an ini whose list leaves it out still carries the
/// section the seam opens the store from - the rule every other connector
/// follows, and the reason the login branch opens the store itself rather
/// than through the router. This ini carries `[FriendsService]`, so the gate
/// must let it on; a build that asks whether a connector is mounted instead
/// refuses it here, and says so in words naming a section the ini has. What
/// the gate says once it lets this ini on is the seam's own opens, which the
/// ini's empty sections refuse; that message is one several services share,
/// and what this test pins is that the friends gate is not the one speaking.
#[test]
fn a_login_friends_key_with_an_unlisted_section_is_not_refused() {
    let (code, stderr) = refuse_with(&format!(
        "[Network]\nport = 9003\n\n\
         [UserAccountService]\n\n[AuthenticationService]\n\n[GridUserService]\n\n\
         [GridService]\n\n[PresenceService]\n\n[AvatarService]\n\n[InventoryService]\n\n\
         [FriendsService]\n\n\
         [LoginService]\nLocalServiceModule = {PIN_MODULE}\n\
         UserAccountService = OpenSim.Services.UserAccountService.dll:UserAccountService\n\
         AuthenticationService = OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\n\
         FriendsService = OpenSim.Services.FriendsService.dll:FriendsServiceConnector\n\n\
         [ServiceList]\n\
         LoginConnector = 9003/OpenSim.Server.Handlers.dll:LLLoginServiceInConnector\n"
    ));
    assert_eq!(code, Some(1), "the ini still refuses; stderr: {stderr}");
    assert!(
        !stderr.contains("the login section names a friends service"),
        "the friends precondition read the mount instead of the section: {stderr}"
    );
    assert!(
        stderr.contains("ferroan-robust: No LocalServiceModule in config file"),
        "the refusal the seam's own opens wrote instead: {stderr}"
    );
}

/// The seven sections present but empty, and a `LibraryService` key with no
/// library behind it: the pin's null library answers the LLSD login with
/// `Internal Error` on every account (TB350), and this build refuses rather
/// than serving half a login.
#[test]
fn a_login_library_key_without_a_library_is_refused() {
    let (code, stderr) = refuse_with(&format!(
        "[Network]\nport = 9002\n\n\
         [UserAccountService]\n\n[AuthenticationService]\n\n[GridUserService]\n\n\
         [GridService]\n\n[PresenceService]\n\n[AvatarService]\n\n[InventoryService]\n\n\
         [LoginService]\nLocalServiceModule = {PIN_MODULE}\n\
         UserAccountService = OpenSim.Services.UserAccountService.dll:UserAccountService\n\
         AuthenticationService = OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\n\
         LibraryService = OpenSim.Services.LibraryService.dll:LibraryService\n"
    ));
    assert_eq!(code, Some(1), "the refusal's exit code; stderr: {stderr}");
    assert!(
        stderr.contains(
            "ferroan-robust: the login section names a library service and the library at"
        ),
        "the refusal main wrote: {stderr}"
    );
}

/// An ini with `[Network]` and no service section at all: the no-sections
/// error, which names LoginService beside the other sections.
#[test]
fn the_no_sections_error_names_the_login_service() {
    let (code, stderr) = refuse_with("[Network]\nport = 9002\n");
    assert_eq!(code, Some(1), "the refusal's exit code; stderr: {stderr}");
    assert!(
        stderr.contains("no AssetService,") && stderr.contains("or LoginService section"),
        "the no-sections error main wrote: {stderr}"
    );
}

/// `[LoginService]` without a module: the validation `LoginSetup::open`
/// makes before the refusal, answered by the process rather than served.
#[test]
fn the_login_section_without_a_module_is_refused() {
    let (code, stderr) =
        refuse_with("[Network]\nport = 9002\n\n[LoginService]\nHasProxy = false\n");
    assert_eq!(code, Some(1), "the refusal's exit code; stderr: {stderr}");
    assert!(
        stderr.contains("ferroan-robust: No LocalServiceModule for LoginService in config file"),
        "the validation error main wrote: {stderr}"
    );
}

// The other half of D-Q34f's divergence - `[UserProfilesService]` beside
// `[GridInfoService]` - has no test here, and the reason is the shape of
// this file. Its ini for the pair refuses one rule earlier, at the profiles
// section's own `LocalServiceModule`, so the root-path refusal the test
// would name never gets a turn to speak: reinstating it leaves this file
// green. A gate test that a mutation cannot redden is worse than no test, so
// the pair's witness is `root_dispatch.rs`, which selects all three sections
// over one listener and one process and reddens the moment either refusal
// comes back, because the child then exits before its listener opens.
