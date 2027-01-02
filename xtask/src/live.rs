// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask live` builds and starts the pinned Tranquillity region.
//!
//! The clone, the build and the run files stay under `.scratch/live/`. The
//! reference checkout is only read. The password is generated per run, written
//! into the ignored ini, and never printed.

#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

use std::env;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};
use std::thread;
use std::time::{Duration, Instant};

use crate::live_args::Physics;
use crate::repo_root;

const READY: &str = "INITIALIZATION COMPLETE FOR Ferroan Test - LOGINS ENABLED";
pub(crate) const ESTATE_OWNER: &str = "4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55";
pub(crate) const REGION_UUID: &str = "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01";
pub(crate) const CHAT_USER: &str = "8c4e1a70-2b59-4d6f-9e13-5a7c0d8b2f44";
pub(crate) const START_TIMEOUT: Duration = Duration::from_secs(180);
const STOP_TIMEOUT: Duration = Duration::from_secs(30);
const PASSWORD_BYTES: usize = 18;

pub fn build() -> ExitCode {
    finish(build_inner())
}

pub fn up(ferroan_assets: bool) -> ExitCode {
    finish(up_inner(ferroan_assets))
}

pub fn run_running_assets() -> ExitCode {
    #[cfg(target_os = "linux")]
    {
        finish(run_running_assets_linux())
    }
    #[cfg(not(target_os = "linux"))]
    {
        finish(Err("cargo xtask live runs on Linux".to_string()))
    }
}

pub fn down() -> ExitCode {
    finish(down_inner())
}

pub fn run(scenario: &str, physics: Physics) -> ExitCode {
    finish(run_inner(scenario, physics))
}

pub fn record_twice() -> ExitCode {
    finish(record_twice_inner())
}

pub(crate) fn finish(result: Result<String, String>) -> ExitCode {
    match result {
        Ok(message) => {
            if !message.is_empty() {
                println!("{message}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("live: {error}");
            ExitCode::from(1)
        }
    }
}

fn build_inner() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        build_linux()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("cargo xtask live runs on Linux".to_string())
    }
}

fn up_inner(ferroan_assets: bool) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        up_linux(ferroan_assets)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = ferroan_assets;
        Err("cargo xtask live runs on Linux".to_string())
    }
}

fn down_inner() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        down_linux()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("cargo xtask live runs on Linux".to_string())
    }
}

fn run_inner(scenario: &str, physics: Physics) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        run_linux(scenario, physics)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (scenario, physics);
        Err("cargo xtask live runs on Linux".to_string())
    }
}

fn record_twice_inner() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        record_twice_linux()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("cargo xtask live runs on Linux".to_string())
    }
}

pub(crate) fn live_root() -> PathBuf {
    repo_root().join(".scratch").join("live")
}

pub(crate) fn source_dir() -> PathBuf {
    live_root().join("src")
}

fn run_dir() -> PathBuf {
    if crate::ports::isolated() {
        crate::ports::run_root().join("standalone")
    } else {
        live_root().join("run")
    }
}

pub(crate) fn diag_dir() -> PathBuf {
    if crate::ports::isolated() {
        crate::ports::run_root().join("diag")
    } else {
        live_root().join("diag")
    }
}

pub(crate) fn publish_dir() -> PathBuf {
    tree_region_publish(&source_dir())
}

fn region_binary() -> PathBuf {
    publish_dir().join("OpenSim.Server.RegionServer")
}

fn grid_publish_dir() -> PathBuf {
    tree_grid_publish(&source_dir())
}

fn grid_binary() -> PathBuf {
    grid_publish_dir().join("OpenSim.Server.GridServer")
}

/// The cross leg's tree (Q37a1c): the NGC 1.2 revision in its own clone
/// under `.scratch/live`, beside the pin's `src`. It is a separate directory
/// because the two trees are published independently and because the cross
/// leg's clone carries one file the revision does not — the `sdk` override
/// [D-Q37a1c](../../docs/decisions/D-Q37a1c-ngc12-sdk-override.md) records.
pub(crate) fn ngc12_source_dir() -> PathBuf {
    live_root().join("src-ngc12")
}

/// One tree's RegionServer publish directory. Every tree the harness builds
/// lays its output out the same way, so the path is a function of the tree
/// root and not of which tree is the default.
pub(crate) fn tree_region_publish(source: &Path) -> PathBuf {
    source.join("Source/OpenSim.Server.RegionServer/bin/Release/net10.0/linux-x64/publish")
}

/// One tree's GridServer publish directory.
pub(crate) fn tree_grid_publish(source: &Path) -> PathBuf {
    source.join("Source/OpenSim.Server.GridServer/bin/Release/net10.0/linux-x64/publish")
}

/// One tree's GridServer executable.
pub(crate) fn tree_grid_server_binary(source: &Path) -> PathBuf {
    tree_grid_publish(source).join("OpenSim.Server.GridServer")
}

/// One tree's RegionServer executable.
pub(crate) fn tree_region_binary(source: &Path) -> PathBuf {
    tree_region_publish(source).join("OpenSim.Server.RegionServer")
}

/// One tree's inventory library list, which the Robust ini names.
pub(crate) fn tree_inventory_library(source: &Path) -> PathBuf {
    source.join("Source/OpenSim.Services.InventoryService/AppData/inventory/Libraries.xml")
}

/// One tree's asset set list, which the Robust ini names.
pub(crate) fn tree_asset_set(source: &Path) -> PathBuf {
    source.join("Source/OpenSim.Services.InventoryService/AppData/assets/AssetSets.xml")
}

fn state_path() -> PathBuf {
    run_dir().join("state")
}

struct RunState {
    pid: u32,
    public_port: u16,
    private_port: u16,
    assets: Option<AssetState>,
}

struct AssetState {
    pid: u32,
    start_time: u64,
    port: u16,
}

fn write_state(path: &Path, state: &RunState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    let mut text = format!(
        "pid={}\npublic_port={}\nprivate_port={}\n",
        state.pid, state.public_port, state.private_port
    );
    if let Some(asset) = &state.assets {
        text.push_str(&format!(
            "asset_pid={}\nasset_start_time={}\nasset_port={}\n",
            asset.pid, asset.start_time, asset.port
        ));
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, text)
        .map_err(|error| format!("could not write {}: {error}", temporary.display()))?;
    fs::rename(&temporary, path)
        .map_err(|error| format!("could not write {}: {error}", path.display()))
}

fn read_state(path: &Path) -> Result<Option<RunState>, String> {
    let text = match read_bounded_text(path, 4096) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    let mut pid = None;
    let mut public_port = None;
    let mut private_port = None;
    let mut asset_pid = None;
    let mut asset_start_time = None;
    let mut asset_port = None;
    let mut has_assets = false;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "pid" => pid = value.parse().ok(),
            "public_port" => public_port = value.parse().ok(),
            "private_port" => private_port = value.parse().ok(),
            "asset_pid" => {
                has_assets = true;
                asset_pid = value.parse().ok();
            }
            "asset_start_time" => {
                has_assets = true;
                asset_start_time = value.parse().ok();
            }
            "asset_port" => {
                has_assets = true;
                asset_port = value.parse().ok();
            }
            _ => {}
        }
    }
    let assets = match (has_assets, asset_pid, asset_start_time, asset_port) {
        (false, _, _, _) => None,
        (true, Some(pid), Some(start_time), Some(port))
            if pid > 1 && start_time > 0 && port > 0 =>
        {
            Some(AssetState {
                pid,
                start_time,
                port,
            })
        }
        _ => {
            return Err(format!(
                "{} has invalid asset process state",
                path.display()
            ));
        }
    };
    match (pid, public_port, private_port) {
        (Some(pid), Some(public_port), Some(private_port))
            if pid > 1 && public_port > 0 && private_port > 0 =>
        {
            Ok(Some(RunState {
                pid,
                public_port,
                private_port,
                assets,
            }))
        }
        _ => Err(format!("{} is missing pid or ports", path.display())),
    }
}

fn read_bounded_text(path: &Path, limit: usize) -> std::io::Result<String> {
    use std::io::Read;
    let mut text = String::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_string(&mut text)?;
    if text.len() > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file exceeds its size limit",
        ));
    }
    Ok(text)
}

struct StandaloneIni<'a> {
    regions_dir: &'a Path,
    capture_file: Option<&'a Path>,
    public_port: u16,
    private_port: u16,
    password: &'a str,
    asset_include: Option<&'a Path>,
    http_bind: Ipv4Addr,
    physics: Physics,
}

fn region_server_ini(region: &StandaloneIni<'_>) -> Result<String, String> {
    let regions_dir = region.regions_dir;
    let capture_file = region.capture_file;
    let public_port = region.public_port;
    let private_port = region.private_port;
    let password = region.password;
    let asset_include = region.asset_include;
    let http_bind = region.http_bind;
    let physics = region.physics;
    let dir = regions_dir
        .to_str()
        .ok_or("regions directory is not utf-8")?;
    let capture = match capture_file {
        Some(path) => Some(path.to_str().ok_or("capture path is not utf-8")?),
        None => None,
    };
    if dir.contains(['"', '\n', '\r'])
        || capture.is_some_and(|value| value.contains(['"', '\n', '\r']))
        || password.contains(['"', '\n', '\r'])
    {
        return Err("a configuration value contains a quote or a line break".to_string());
    }
    if password.is_empty() || public_port == 0 || private_port == 0 || public_port == private_port {
        return Err("the region needs two different ports and a password".to_string());
    }
    // Standalone.ini is included after this file, and it sets
    // LocalGridAssetService. A later include is the setting that wins.
    let asset_include = match asset_include {
        Some(path) => {
            let path = path.to_str().ok_or("asset override path is not utf-8")?;
            if path.contains(['"', '\n', '\r']) {
                return Err("the asset override path contains a quote or a line break".to_string());
            }
            format!("\n    Include-Asset = \"{path}\"")
        }
        None => String::new(),
    };
    // Q153a: the selection's own `[Startup]` lines, empty for the shipped
    // default so no key appears where none appeared before.
    let physics_line = physics.csharp_startup_lines();
    let mut ini = format!(
        r#"[Const]
    BaseHostname = "127.0.0.1"
    BaseURL = http://${{Const|BaseHostname}}
    PublicPort = "{public_port}"
    PrivURL = ${{Const|BaseURL}}
    PrivatePort = "{private_port}"

[Startup]
    regionload_regionsdir = "{dir}"{physics_line}

[Network]
    http_listener_port = {public_port}
    bind_ip_address = "{http_bind}"

[Estates]
    DefaultEstateName = "Ferroan Test Estate"
    DefaultEstateOwnerName = "Test User"
    DefaultEstateOwnerEMail = "test@example.invalid"
    DefaultEstateOwnerUUID = "{ESTATE_OWNER}"
    DefaultEstateOwnerPassword = "{password}"

[Architecture]
    Include-Architecture = "config-include/Standalone.ini"{asset_include}
"#
    );
    // Q153b: the key Pin10's loader names for a build you made yourself, and
    // only for Jolt, where the overlaid library is not one it has a record of.
    ini.push_str(physics.csharp_jolt_section());
    // Standalone logins probe this process. Grid inis leave the key unset.
    ini.push_str("\n[ClientStack.LindenUDP]\n    ServiceProbe = true\n");
    if let Some(capture) = capture {
        ini.push_str(&format!("    CaptureFile = \"{capture}\"\n"));
    }
    Ok(ini)
}

fn regions_ini(public_port: u16) -> String {
    format!(
        r#"[Ferroan Test]
RegionUUID = {REGION_UUID}
Location = 1000,1000
InternalAddress = 127.0.0.1
InternalPort = {public_port}
AllowAlternatePorts = False
ExternalHostName = 127.0.0.1
"#
    )
}

fn up_report(port: u16, log: &Path) -> String {
    format!(
        "live: up\nlogin: http://127.0.0.1:{port}/\nhttp_listen: 127.0.0.1:{port}\nlog: {}",
        log.display()
    )
}

pub(crate) fn redact_secrets(text: &str, passwords: &[&str]) -> String {
    let mut passwords = passwords.to_vec();
    passwords.sort_by_key(|password| std::cmp::Reverse(password.len()));
    let mut out = text.to_owned();
    for password in passwords {
        if !password.is_empty() {
            out = out.replace(password, "<redacted>");
        }
    }
    out
}

fn redacted_tail(text: &str, passwords: &[&str]) -> String {
    let text = redact_secrets(text, passwords);
    let mut start = text.len().saturating_sub(4000);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

pub(crate) fn pinned_tranquillity(markdown: &str) -> Result<String, String> {
    let marker = "| `OpenSim-Tranquillity`";
    for line in markdown.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with(marker) {
            continue;
        }
        let bytes = trimmed.as_bytes();
        let mut index = 0;
        while index + 42 <= bytes.len() {
            if bytes[index] == b'`' && bytes[index + 41] == b'`' {
                let hash = &trimmed[index + 1..index + 41];
                if hash.bytes().all(|byte| byte.is_ascii_hexdigit()) && hash.len() == 40 {
                    return Ok(hash.to_ascii_lowercase());
                }
            }
            index += 1;
        }
        return Err("OpenSim-Tranquillity row has no 40-character revision".to_string());
    }
    Err("docs/REFERENCES.md has no OpenSim-Tranquillity row".to_string())
}

struct ProcSock {
    local: IpAddr,
    port: u16,
    listening: bool,
    udp: bool,
    inode: u64,
}

fn parse_proc_addr(field: &str) -> Option<(IpAddr, u16)> {
    let (ip_hex, port_hex) = field.split_once(':')?;
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    let ip = if ip_hex.len() == 8 {
        let value = u32::from_str_radix(ip_hex, 16).ok()?;
        IpAddr::V4(Ipv4Addr::from(value.to_le_bytes()))
    } else if ip_hex.len() == 32 {
        let mut octets = [0u8; 16];
        for (index, chunk) in ip_hex.as_bytes().chunks(8).enumerate() {
            let text = std::str::from_utf8(chunk).ok()?;
            let word = u32::from_str_radix(text, 16).ok()?;
            octets[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        IpAddr::V6(Ipv6Addr::from(octets))
    } else {
        return None;
    };
    Some((ip, port))
}

fn parse_proc_net(text: &str, udp: bool) -> Vec<ProcSock> {
    let mut sockets = Vec::new();
    for line in text.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 {
            continue;
        }
        let Some((local, port)) = parse_proc_addr(fields[1]) else {
            continue;
        };
        let Ok(state) = u8::from_str_radix(fields[3], 16) else {
            continue;
        };
        let Ok(inode) = fields[9].parse::<u64>() else {
            continue;
        };
        sockets.push(ProcSock {
            local,
            port,
            listening: !udp && state == 0x0a,
            udp,
            inode,
        });
    }
    sockets
}

fn loopback_report(sockets: &[ProcSock], port: u16) -> Result<(), String> {
    bound_report(sockets, port, true, Ipv4Addr::LOCALHOST)
}

fn http_loopback_report(sockets: &[ProcSock], port: u16) -> Result<(), String> {
    bound_report(sockets, port, false, Ipv4Addr::LOCALHOST)
}

fn bound_report(
    sockets: &[ProcSock],
    port: u16,
    require_udp: bool,
    http_bind: Ipv4Addr,
) -> Result<(), String> {
    let mut lines = Vec::new();
    let mut http = false;
    let mut udp = false;
    for socket in sockets {
        let kind = if socket.listening {
            "listen"
        } else if socket.udp {
            "udp"
        } else {
            "socket"
        };
        lines.push(format!("{kind} {}:{}", socket.local, socket.port));
        if socket.local.is_unspecified() {
            return Err(format!(
                "a harness socket is not on 127.0.0.1: {}",
                lines.join(", ")
            ));
        }
        if socket.listening && socket.local == IpAddr::V4(http_bind) && socket.port == port {
            http = true;
        }
        if socket.udp && socket.local == IpAddr::V4(Ipv4Addr::LOCALHOST) && socket.port == port {
            udp = true;
        }
    }
    if !http || (require_udp && !udp) {
        let expected = if require_udp { "TCP and UDP" } else { "TCP" };
        return Err(format!(
            "expected {expected} on 127.0.0.1:{port}, saw {}",
            if lines.is_empty() {
                "no sockets".to_string()
            } else {
                lines.join(", ")
            }
        ));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn build_linux() -> Result<String, String> {
    let dir = live_root();
    fs::create_dir_all(&dir)
        .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    let lock = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join("build.lock"))
        .map_err(|error| format!("could not open the live build lock: {error}"))?;
    lock.lock()
        .map_err(|error| format!("could not lock the live build: {error}"))?;
    build_linux_locked()
}

#[cfg(target_os = "linux")]
fn build_linux_locked() -> Result<String, String> {
    let ferrobot = crate::ferrobot_build::build()?;
    let pin = read_pin()?;
    let reference = tranquillity_reference()?;
    require_clean_source(&reference, &pin)?;
    let src = source_dir();
    prepare_source(&reference, &src, "OpenSim-Tranquillity", &pin)?;
    let capture = repo_root().join("tools/capture/tranquillity-capture.patch");
    let stamp_text = format!(
        "pin={pin}\ncapture={}\ngrid=self-contained\n",
        file_hash(&capture)?
    );
    let binary = region_binary();
    let grid = grid_binary();
    let stamp = live_root().join("stamp");
    if binary.is_file()
        && grid.is_file()
        && fs::read_to_string(&stamp).ok().as_deref() == Some(stamp_text.as_str())
        && git(&src, &["rev-parse", "HEAD"]).ok().as_deref() == Some(pin.as_str())
    {
        return Ok(format!(
            "live: build is current\nbinary: {}\ngrid: {}\nferrobot: {}",
            binary.display(),
            grid.display(),
            ferrobot.display()
        ));
    }
    println!("live: building Tranquillity {pin}");
    reset_source(&src, &reference, "OpenSim-Tranquillity", &pin)?;
    git_apply(&src, &capture)?;
    publish(
        &src,
        "Source/OpenSim.Server.RegionServer/OpenSim.Server.RegionServer.csproj",
        &binary,
        false,
    )?;
    // GridServer references Microsoft.AspNetCore.App. The installed runtime is
    // Microsoft.NETCore.App only, so the publish bundles the ASP.NET runtime.
    publish(
        &src,
        "Source/OpenSim.Server.GridServer/OpenSim.Server.GridServer.csproj",
        &grid,
        true,
    )?;
    copy_examples(&publish_dir())?;
    fs::write(&stamp, &stamp_text)
        .map_err(|error| format!("could not write {}: {error}", stamp.display()))?;
    Ok(format!(
        "live: built {pin}\nbinary: {}\ngrid: {}\nferrobot: {}",
        binary.display(),
        grid.display(),
        ferrobot.display()
    ))
}

/// The bound on the `global.json` blob the cross leg's `sdk` override reads
/// out of the pin, reported as `live.sdk-bytes` in `docs/limits/`. A tracked
/// configuration file of a few lines; the refusal is the guard, so nothing
/// past it is written into the clone.
#[cfg(target_os = "linux")]
const SDK_BYTES: u64 = 4096;

/// Refuse an oversized `global.json` blob, reported as `live.sdk-bytes` the
/// way every bound this harness carries reports: the readout names the id,
/// the configured bound and what was observed, and the returned error names
/// the file so the operator can see which read refused.
#[cfg(target_os = "linux")]
fn refuse_sdk_bytes(route: &str, observed: u64) -> String {
    ferroan_diag::refuse(
        ferroan_diag::LIVE_SDK_BYTES,
        ferroan_diag::Kind::Hard,
        SDK_BYTES,
        observed,
        route,
    );
    format!(
        "{route} is {observed} bytes, past the {} bound",
        ferroan_diag::LIVE_SDK_BYTES
    )
}

/// Read a file the `live.sdk-bytes` bound covers, refusing **before** it
/// allocates: the reader stops one byte past the bound, so an oversized file
/// costs that one byte and nothing more. The harness's other bounded reads are
/// shaped the same way, and the bound's own file says so — every read in the
/// hypergrid baselines is bounded before it allocates.
///
/// The readout carries the file's own length rather than the truncated read's,
/// taken from the open handle so it describes the same file the bytes came
/// from, and never reported smaller than what was read.
#[cfg(target_os = "linux")]
fn read_bounded_sdk(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;

    let mut file =
        File::open(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let mut observed = file
        .metadata()
        .map(|meta| meta.len())
        .unwrap_or(SDK_BYTES + 1);
    let mut bytes: Vec<u8> = Vec::new();
    // `File` implements both `Read` and `Write` and this module imports the
    // latter, so the borrow is named by trait rather than left to resolve.
    Read::by_ref(&mut file)
        .take(SDK_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > SDK_BYTES {
        observed = observed.max(bytes.len() as u64);
        return Err(refuse_sdk_bytes(&path.display().to_string(), observed));
    }
    Ok(bytes)
}

/// The pin's `global.json`, read out of the read-only reference checkout at
/// the pin's own revision.
///
/// The cross leg's tree (Q37a1c) gets this file in place of its own, byte for
/// byte. The NGC 1.2 revision's `global.json` names an SDK feature band the
/// host does not hold: `rollForward` `latestFeature` at `10.0.400`, and
/// `latestFeature` resolves to the newest installed SDK *inside* the same
/// major.minor without rolling backwards, so a host holding 10.0.114 alone
/// answers exit 128 with "A compatible .NET SDK was not found" before a
/// single project compiles. The pin's stanza rolls forward across bands and
/// resolves to what the host has.
///
/// The stanza says which compiler may build the tree. It is not compiled
/// into anything and reaches no packet, schema or file format, which is why
/// overriding it cannot change what the recorded surfaces answer.
#[cfg(target_os = "linux")]
fn pin_sdk_stanza(reference: &Path, pin: &str) -> Result<Vec<u8>, String> {
    // The bound is enforced before the blob is fetched, not after it: the size
    // is asked for first, so an oversized file costs a refusal and one number
    // rather than an allocation of the whole file. An object's size is a
    // property of the content-addressed object, so the same
    // `<pin>:global.json` spec cannot answer two sizes and there is no window
    // between the two commands in which the fetched blob could be a different
    // object than the one sized.
    //
    // A spec that does not resolve — the path is absent at that revision, or
    // the reference does not carry the object — falls through to `git show`,
    // which carries the precise "has no global.json" error and its tail; the
    // length check below stays as the assertion that what arrived is the object
    // the size promised.
    let route = format!("{}:global.json", reference.display());
    let sized = git(
        reference,
        &["cat-file", "-s", &format!("{pin}:global.json")],
    )
    .ok()
    .and_then(|text| text.parse::<u64>().ok());
    if let Some(bytes) = sized
        && bytes > SDK_BYTES
    {
        return Err(refuse_sdk_bytes(&route, bytes));
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(reference)
        .args(["show", &format!("{pin}:global.json")])
        .output()
        .map_err(|error| format!("could not run git show: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{} has no global.json at {pin}\n{}",
            reference.display(),
            output_tail(&output)
        ));
    }
    if output.stdout.len() as u64 > SDK_BYTES {
        return Err(refuse_sdk_bytes(&route, output.stdout.len() as u64));
    }
    Ok(output.stdout)
}

/// The override's shape: a JSON object whose only member is `sdk`, carrying a
/// non-empty `rollForward` and `version`.
///
/// The values are the pin's and are deliberately not pinned here — a pin move
/// may change either, and what makes this the one stanza is that the file is
/// still the stanza and nothing grew around it.
#[cfg(target_os = "linux")]
fn require_sdk_shape(bytes: &[u8]) -> Result<(), String> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| format!("the pin's global.json is not JSON: {error}"))?;
    let object = value
        .as_object()
        .ok_or("the pin's global.json is not a JSON object")?;
    if object.len() != 1 {
        return Err(format!(
            "the pin's global.json has {} top-level members, expected the one `sdk` stanza",
            object.len()
        ));
    }
    let sdk = object
        .get("sdk")
        .and_then(serde_json::Value::as_object)
        .ok_or("the pin's global.json has no `sdk` object")?;
    for key in ["rollForward", "version"] {
        let member = sdk
            .get(key)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("the pin's global.json `sdk` has no string `{key}`"))?;
        if member.is_empty() {
            return Err(format!("the pin's global.json `sdk` `{key}` is empty"));
        }
    }
    Ok(())
}

/// The cross leg's clone differs from `revision` by the `sdk` override and by
/// nothing else.
///
/// The check asks git which paths differ rather than comparing the tree
/// against a second copy, so a clone that drifted in any other file fails
/// here even when its `global.json` is right; and the file it now holds must
/// equal the pin's blob byte for byte, so the override cannot quietly become
/// something else. `revision` is checked too, because a clone left at another
/// revision would otherwise answer the same single-path diff.
#[cfg(target_os = "linux")]
fn assert_single_stanza_diff(src: &Path, revision: &str, stanza: &[u8]) -> Result<(), String> {
    let head = git(src, &["rev-parse", "HEAD"])?;
    if head != revision {
        return Err(format!(
            "{}: {}",
            src.display(),
            crate::oracle_reference::mismatch(
                crate::oracle_reference::NGC12_CLONE,
                &head,
                revision
            )
        ));
    }
    // The paths that differ from the revision, asked for as plain path lists
    // and not as `status --porcelain` lines. That format prefixes every line
    // with a two-column index and worktree status, so an unstaged change — the
    // one shape the override produces — starts with a space, and the
    // shared `git` helper trims the whole output, so the space goes with it and
    // the path lands a column early. The three lists cover the same ground
    // without a prefix to misread: tracked files whose worktree differs from
    // the revision, tracked files whose index does, and untracked ones.
    // Ignored paths stay excluded, so a published tree's `bin`, `obj` and
    // `publish` directories are not counted as drift.
    let mut paths: Vec<String> = Vec::new();
    let lists: [&[&str]; 3] = [
        &["diff", "--name-only", "HEAD"],
        &["diff", "--name-only", "--cached", "HEAD"],
        &["ls-files", "--others", "--exclude-standard"],
    ];
    for args in lists {
        for line in git(src, args)?.lines() {
            if !paths.iter().any(|seen| seen == line) {
                paths.push(line.to_string());
            }
        }
    }
    paths.sort();
    if paths.len() != 1 {
        return Err(format!(
            "the cross-leg clone differs from {revision} in {} paths, expected exactly one (global.json):\n{}",
            paths.len(),
            paths.join("\n")
        ));
    }
    if paths[0] != "global.json" {
        return Err(format!(
            "the cross-leg clone's only change is {}, expected global.json",
            paths[0]
        ));
    }
    let held = src.join("global.json");
    let on_disk = read_bounded_sdk(&held)?;
    if on_disk != stanza {
        return Err(format!(
            "{} is not the pin's global.json: the clone holds {} bytes and the pin's blob is {} bytes",
            held.display(),
            on_disk.len(),
            stanza.len()
        ));
    }
    require_sdk_shape(&on_disk)
}

/// Build the cross leg's tree (Q37a1c): the NGC 1.2 revision checked out
/// into `.scratch/live/src-ngc12`, given the pin's `sdk` stanza and nothing
/// else, and published. Returns the tree's source root.
///
/// The reference checkout is only read, and the two trees are published into
/// their own directories under `.scratch/live`, so a run of either never
/// touches the other's binaries.
///
/// The capture patch is **not** applied here. It instruments the region's UDP
/// listener and script probe, none of which a recorded hypergrid surface
/// reads, and applying it would put more than the one stanza between this
/// tree and the revision — which is the difference [`assert_single_stanza_diff`]
/// exists to keep at one file.
#[cfg(target_os = "linux")]
pub(crate) fn ensure_ngc12_built() -> Result<PathBuf, String> {
    let dir = live_root();
    fs::create_dir_all(&dir)
        .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    // The pin's build holds `build.lock`; this is a separate tree with a
    // separate lock, so the two builds cannot nest one on the other.
    let lock = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join("build-ngc12.lock"))
        .map_err(|error| format!("could not open the cross-leg build lock: {error}"))?;
    lock.lock()
        .map_err(|error| format!("could not lock the cross-leg build: {error}"))?;
    let pins = crate::oracle_reference::read_pins()?;
    let revision = pins.tranquillity_ngc12;
    let reference = tranquillity_reference()?;
    require_clean_source(&reference, &pins.tranquillity)?;
    let stanza = pin_sdk_stanza(&reference, &pins.tranquillity)?;
    require_sdk_shape(&stanza)?;
    let src = ngc12_source_dir();
    let binary = tree_region_binary(&src);
    let grid = tree_grid_server_binary(&src);
    let stamp = live_root().join("stamp-ngc12");
    let stamp_text = format!(
        "revision={revision}\npin={}\ngrid=self-contained\n",
        pins.tranquillity
    );
    let current = binary.is_file()
        && grid.is_file()
        && fs::read_to_string(&stamp).ok().as_deref() == Some(stamp_text.as_str())
        && git(&src, &["rev-parse", "HEAD"]).ok().as_deref() == Some(revision.as_str());
    if current {
        // The stamp says this tree was built at this revision with this
        // stanza. The witness is re-read rather than trusted, so a clone
        // hand-edited underneath a green stamp fails here instead of
        // recording from it.
        assert_single_stanza_diff(&src, &revision, &stanza)?;
        return Ok(src);
    }
    println!("live: building the cross leg, Tranquillity {revision}");
    let name = crate::oracle_reference::NGC12_CLONE;
    prepare_source(&reference, &src, name, &revision)?;
    reset_source(&src, &reference, name, &revision)?;
    let held = src.join("global.json");
    fs::write(&held, &stanza)
        .map_err(|error| format!("could not write {}: {error}", held.display()))?;
    assert_single_stanza_diff(&src, &revision, &stanza)?;
    publish(
        &src,
        "Source/OpenSim.Server.RegionServer/OpenSim.Server.RegionServer.csproj",
        &binary,
        false,
    )?;
    publish(
        &src,
        "Source/OpenSim.Server.GridServer/OpenSim.Server.GridServer.csproj",
        &grid,
        true,
    )?;
    copy_examples(&tree_region_publish(&src))?;
    fs::write(&stamp, &stamp_text)
        .map_err(|error| format!("could not write {}: {error}", stamp.display()))?;
    Ok(src)
}

#[cfg(target_os = "linux")]
struct Started {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    public_port: u16,
    password: String,
    log: PathBuf,
    tracked: crate::grid_state::Tracked,
    proxy: Option<crate::live_proxy::Proxies>,
}

#[cfg(target_os = "linux")]
fn up_linux(ferroan_assets: bool) -> Result<String, String> {
    if let Some(pid) = standalone_is_up()? {
        return Err(format!(
            "the harness is already up (pid {pid}); cargo xtask live down stops it"
        ));
    }
    let _state = crate::grid_state::claim()?;
    let assets = if ferroan_assets {
        ensure_region_built()?;
        Some(crate::assets::start_persistent()?)
    } else {
        None
    };
    let uri = assets
        .as_ref()
        .map(|(_, port)| format!("http://127.0.0.1:{port}"));
    let mut started = start_region(false, uri.as_deref(), false, Physics::Shipped)?;
    let saved = (|| {
        let mut report = up_report(started.public_port, &started.log);
        if let Some((server, port)) = &assets {
            let start_time = process_start_time(server.pid())
                .ok_or("the asset service exited during region startup")?;
            if !crate::assets::persistent_pid_live(server.pid(), start_time) {
                return Err("the asset service does not belong to this run".to_string());
            }
            let mut state =
                read_state(&state_path())?.ok_or("the region did not save run state")?;
            state.assets = Some(AssetState {
                pid: server.pid(),
                start_time,
                port: *port,
            });
            write_secret(&run_dir().join("password"), &started.password)?;
            write_state(&state_path(), &state)?;
            report.push_str(&format!(
                "\nassets: ferroan\nasset_http_listen: 127.0.0.1:{port}"
            ));
        }
        Ok(report)
    })();
    let report = match saved {
        Ok(report) => report,
        Err(error) => {
            let _ = stop_started(&mut started);
            let _ = fs::remove_file(run_dir().join("password"));
            return Err(error);
        }
    };
    if let Some((server, _)) = assets {
        server.detach();
    }
    // Dropping Child does not kill the process. `live up` exits and init inherits it.
    drop(started.child);
    drop(started.stdin);
    Ok(report)
}

#[cfg(target_os = "linux")]
fn run_linux(scenario: &str, physics: Physics) -> Result<String, String> {
    if ferroan_bot::register::get(scenario)
        .is_some_and(|row| row.runner == ferroan_bot::register::Runner::Ferrobot)
    {
        return run_ferrobot(physics);
    }
    if !ferroan_bot::register::runs_standalone(scenario) {
        return Err(ferroan_bot::register::standalone_unknown(scenario));
    }
    if let Some(pid) = standalone_is_up()? {
        return Err(format!(
            "the region is already up (pid {}); cargo xtask live down stops it",
            pid
        ));
    }
    let _state = crate::grid_state::claim()?;
    let mut started = start_region(true, None, true, physics)?;
    let outcome = run_scenarios(&mut started, scenario);
    let _ = stop_started(&mut started);
    let outcome = outcome?;
    let capture = finish_capture(
        &capture_path(),
        &outcome.http,
        &[&started.password, &outcome.chat_password],
    )?;
    Ok(format!("{}\n{capture}", outcome.report))
}

#[cfg(target_os = "linux")]
fn record_twice_linux() -> Result<String, String> {
    if ferroan_bot::scenario::selection("login").is_none() {
        return Err("unknown scenario login".to_string());
    }
    if let Some(pid) = standalone_is_up()? {
        return Err(format!(
            "the region is already up (pid {pid}); cargo xtask live down stops it"
        ));
    }
    ensure_region_built()?;
    let started_at = Instant::now();
    let _state = crate::grid_state::claim()?;
    let mut started = start_region(true, None, true, Physics::Shipped)?;
    let mut secrets = vec![started.password.clone()];
    let outcome: Result<(String, String, Vec<u8>), String> = (|| {
        let chat_password = generate_password()?;
        secrets.push(chat_password.clone());
        create_chat_user(&mut started, &chat_password)?;
        let first = run_scenarios_with_accounts(
            started.public_port,
            &started.password,
            &chat_password,
            &started.log,
            "login",
        )?;
        let second = run_scenarios_with_accounts(
            started.public_port,
            &started.password,
            &chat_password,
            &started.log,
            "login",
        )?;
        let bytes = fs::read(capture_path())
            .map_err(|error| format!("could not read the region UDP capture: {error}"))?;
        Ok((first.report, second.report, bytes))
    })();
    let cleanup = stop_started(&mut started);
    let secret_refs: Vec<&str> = secrets.iter().map(|secret| secret.as_str()).collect();
    let (first, second, bytes) = match outcome {
        Ok(value) => {
            cleanup.map_err(|error| redact_secrets(&error, &secret_refs))?;
            value
        }
        Err(error) => {
            let mut text = redact_secrets(&error, &secret_refs);
            if let Err(cleanup) = cleanup {
                text.push('\n');
                text.push_str(&redact_secrets(&cleanup, &secret_refs));
            }
            return Err(text);
        }
    };
    let seconds = started_at.elapsed().as_secs();
    match crate::twice::compare_capture(&bytes) {
        Ok(report) => Ok(format!(
            "{first}\n{second}\n{report}\nrecord-twice: {seconds}s"
        )),
        Err(error) => Err(format!(
            "{first}\n{second}\n{error}\nrecord-twice: {seconds}s"
        )),
    }
}

#[cfg(target_os = "linux")]
fn run_ferrobot(physics: Physics) -> Result<String, String> {
    let executable = crate::ferrobot_build::build()?;
    if let Some(pid) = standalone_is_up()? {
        return Err(format!(
            "the region is already up (pid {pid}); cargo xtask live down stops it"
        ));
    }
    let _state = crate::grid_state::claim()?;
    let mut started = start_region_with_proxy(true, None, true, true, physics)?;
    let outcome = (|| {
        // Region and Ferrobot share the claim taken before either child starts.
        let chat_password = generate_password()?;
        create_chat_user(&mut started, &chat_password)?;
        let probe = format!("http://127.0.0.1:{}", started.public_port);
        let harness = harness(
            &format!("http://127.0.0.1:{}/", started.public_port),
            &probe,
            &probe,
            &started.password,
            &chat_password,
            &started.log,
        )?;
        let config = crate::ferrobot::Config {
            executable,
            root: run_dir().join("ferrobot"),
            region_name: "Ferroan Test".to_string(),
            ferroan: false,
            udp_capture: capture_path(),
            http_captures: vec![run_dir().join("ferrobot-http.cap")],
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        let report = runtime.block_on(crate::ferrobot::run(&harness, &config))?;
        Ok::<_, String>((report, config.http_captures, chat_password))
    })();
    let cleanup = stop_started(&mut started);
    if let Err(error) = &outcome
        && let Err(cleanup) = &cleanup
    {
        return Err(format!("{error}\n{cleanup}"));
    }
    cleanup?;
    let (report, http_captures, chat_password) = outcome?;
    let http = crate::grid::ferrobot_capture::http_records(&http_captures)?;
    let capture = finish_capture(&capture_path(), &http, &[&started.password, &chat_password])?;
    Ok(format!("{report}\n{capture}"))
}

/// Start the region with its asset service pointed at `asset_uri`.
#[cfg(target_os = "linux")]
pub(crate) fn run_against_assets(asset_uri: &str, scenario: &str) -> Result<String, String> {
    if ferroan_bot::scenario::selection(scenario).is_none() {
        return Err(format!("unknown scenario {scenario}"));
    }
    // The asset comparison owns the shared process-state claim already.
    let mut started = start_region(true, Some(asset_uri), true, Physics::Shipped)?;
    let outcome = run_scenarios(&mut started, scenario);
    let _ = stop_started(&mut started);
    let outcome = outcome?;
    let capture = finish_capture(
        &capture_path(),
        &outcome.http,
        &[&started.password, &outcome.chat_password],
    )?;
    Ok(format!("{}\n{capture}", outcome.report))
}

#[cfg(target_os = "linux")]
pub(crate) fn ensure_region_built() -> Result<(), String> {
    build_linux().map(|_| ())
}

/// Use Cargo's artifact path, including configured target directories/profiles.
#[cfg(target_os = "linux")]
pub(crate) fn build_binary(name: &str) -> Result<PathBuf, String> {
    build_binary_with_profile(name, "dev")
}

/// The variables `cargo run` sets in the environment of the program it runs.
///
/// `cargo xtask <task>` is `cargo run -p xtask`, so a nested `cargo build` the
/// task spawns inherits them. Cargo's build-script fingerprint records the value
/// of each `cargo:rerun-if-env-changed` name from the environment of the cargo
/// process that ran the script and compares it against the environment of the
/// cargo process checking it -- not against the environment it hands the script
/// -- and it stops at the first name that differs. `ring`'s build script declares
/// `CARGO_MANIFEST_DIR`, so the nested build saw that one name as changed, re-ran
/// the script, and rebuilt ring with the sixteen crates downstream of it. The
/// cargo the shell started does not inherit the name and wrote the record back,
/// so the two invocations of one live step each paid the cascade.
///
/// `CARGO_HOME` is not in the list. rustup's shim sets it for every cargo on the
/// machine, so both invocations see the same value, and `ferroan-physics`'s build
/// script declares it: dropping it here would put the two records out of step
/// instead of in step. (Q993)
const CARGO_RUN_ENVIRONMENT: &[&str] = &[
    "CARGO",
    "CARGO_MANIFEST_DIR",
    "CARGO_MANIFEST_PATH",
    "CARGO_PKG_AUTHORS",
    "CARGO_PKG_DESCRIPTION",
    "CARGO_PKG_HOMEPAGE",
    "CARGO_PKG_LICENSE",
    "CARGO_PKG_LICENSE_FILE",
    "CARGO_PKG_NAME",
    "CARGO_PKG_README",
    "CARGO_PKG_REPOSITORY",
    "CARGO_PKG_RUST_VERSION",
    "CARGO_PKG_VERSION",
    "CARGO_PKG_VERSION_MAJOR",
    "CARGO_PKG_VERSION_MINOR",
    "CARGO_PKG_VERSION_PATCH",
    "CARGO_PKG_VERSION_PRE",
];

/// Drop the variables `cargo run` injected, so a nested build records the same
/// fingerprint as the cargo that started this task did.
pub(crate) fn drop_cargo_run_environment(command: &mut Command) {
    for name in CARGO_RUN_ENVIRONMENT {
        command.env_remove(name);
    }
}

/// A `cargo` command for a build this task spawns inside another one, with the
/// 17 variables already removed.
///
/// Every nested cargo command this crate starts is built here or in
/// [`nested_cargo_build_from_cargo`], so a call site cannot forget the drop and
/// put the two records out of step: the region binary, the pinned Ferrobot client
/// and the `cargo test -p <crate>` an oracle verify task runs are all children of
/// the `cargo run -p xtask` that started the task.
/// `every_cargo_command_in_the_crate_comes_from_the_constructor` in the tests
/// below reads every source file under `xtask/src` and requires the program to
/// be named nowhere else in the crate. (Q993)
pub(crate) fn nested_cargo_build() -> Command {
    let mut command = Command::new("cargo");
    drop_cargo_run_environment(&mut command);
    command
}

/// The program a nested build runs: the one `CARGO` names when the task has one,
/// and `cargo` otherwise. The resolution is the one this crate made at those
/// commands before Q993 and is not what the item is about -- only the drop is
/// new -- but it sits here so that the one function naming the program is also
/// the one reading `CARGO`, and so that a caller cannot name the program without
/// passing through it. (Q993)
///
/// Private to this module and not `pub(crate)`: a module that could call it
/// would hold the program in a binding of its own and hand that to a
/// `Command::new(`, inheriting all 17 variables with the census green, because
/// `namings` reads an argument's text and a binding's name need not carry the
/// word. The census follows a bare identifier to the binding the file writes
/// and catches that shape, but the door is shut here as well: outside this file
/// the only way to a nested cargo command is the two constructors. (Q993)
fn cargo_program() -> OsString {
    env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"))
}

/// [`nested_cargo_build`] for the builds that run the program [`cargo_program`]
/// names rather than the one `PATH` resolves. (Q993)
pub(crate) fn nested_cargo_build_from_cargo() -> Command {
    let mut command = Command::new(cargo_program());
    drop_cargo_run_environment(&mut command);
    command
}

#[cfg(target_os = "linux")]
pub(crate) fn build_binary_with_profile(name: &str, profile: &str) -> Result<PathBuf, String> {
    use std::io::Read;
    use std::process::Stdio;
    let log = repo_root()
        .join(".scratch")
        .join(format!("cargo-build-{name}.log"));
    fs::create_dir_all(repo_root().join(".scratch"))
        .map_err(|error| format!("could not create Cargo log directory: {error}"))?;
    let stderr =
        File::create(&log).map_err(|error| format!("could not create Cargo log: {error}"))?;
    let mut command = nested_cargo_build();
    command
        .args([
            "build",
            "--profile",
            profile,
            "-p",
            name,
            "--bin",
            name,
            "--locked",
            "--message-format=json",
        ])
        .current_dir(repo_root())
        .stdout(Stdio::piped())
        .stderr(stderr);
    let mut child = command
        .spawn()
        .map_err(|error| format!("could not build {name}: {error}"))?;
    let mut messages = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or("Cargo stdout was not piped")?
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut messages);
    if read.is_err() || messages.len() > 16 * 1024 * 1024 {
        let _ = child.kill();
        let _ = child.wait();
        return Err("could not read Cargo artifacts within the 16 MiB bound".to_owned());
    }
    let status = child
        .wait()
        .map_err(|error| format!("could not wait for Cargo: {error}"))?;
    if !status.success() {
        return Err(format!("cargo build {name} failed; see {}", log.display()));
    }
    artifact_executable(&messages, name)
}

#[cfg(any(target_os = "linux", test))]
fn artifact_executable(messages: &[u8], name: &str) -> Result<PathBuf, String> {
    if messages.len() > 16 * 1024 * 1024 {
        return Err("Cargo artifact output exceeds 16 MiB".to_owned());
    }
    let mut executable = None;
    for line in messages
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        let value: serde_json::Value = serde_json::from_slice(line)
            .map_err(|error| format!("invalid Cargo artifact message: {error}"))?;
        if value["reason"] == "compiler-artifact"
            && value["target"]["name"] == name
            && value["target"]["kind"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|kind| kind == "bin"))
            && let Some(path) = value["executable"].as_str()
        {
            executable = Some(PathBuf::from(path));
        }
    }
    executable.ok_or_else(|| format!("Cargo did not report an executable for {name}"))
}

#[cfg(target_os = "linux")]
pub(crate) fn spawn_tracked(
    command: &mut Command,
    binary: &Path,
    args: &[&str],
    cwd: &Path,
) -> Result<(std::process::Child, crate::grid_state::Tracked), String> {
    let launch = crate::grid_state::prepare_spawn(binary, args, cwd)?;
    launch.configure(command);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            launch.cancel()?;
            return Err(format!("could not start {}: {error}", binary.display()));
        }
    };
    match launch.record(&child) {
        Ok(tracked) => Ok((child, tracked)),
        Err(error) => {
            stop_child(&mut child);
            if child.try_wait().is_ok_and(|status| status.is_some()) {
                launch.cancel()?;
            }
            Err(error)
        }
    }
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn is_sqlite_file(name: &str) -> bool {
    [
        ".db",
        ".db-shm",
        ".db-wal",
        ".db-journal",
        ".sqlite",
        ".sqlite3",
    ]
    .iter()
    .any(|suffix| name.ends_with(suffix))
}

#[cfg(target_os = "linux")]
pub(crate) fn grid_server_binary() -> PathBuf {
    grid_binary()
}

#[cfg(target_os = "linux")]
pub(crate) fn asset_set_path() -> PathBuf {
    tree_asset_set(&source_dir())
}

/// The pin's `inventory/Libraries.xml`, the library tree a login reply's
/// library sections are read from.
///
/// One file serves three readers, which is why the path lives here rather
/// than beside each: C# Robust's `[LibraryService] DefaultLibrary`
/// (`grid.rs::start_robust`), the published region's own copy under
/// `inventory/`, and — since Q36g2 — `ferroan-robust`'s `[LibraryService]`
/// for a `--rust login` run, so both sides of a login compare read one tree
/// and the reply's library sections carry the same folders.
#[cfg(target_os = "linux")]
pub(crate) fn library_path() -> PathBuf {
    source_dir().join("Source/OpenSim.Services.InventoryService/AppData/inventory/Libraries.xml")
}

#[cfg(target_os = "linux")]
pub(crate) fn scratch_run() -> PathBuf {
    run_dir()
}

#[cfg(target_os = "linux")]
pub(crate) fn allocate_port() -> Result<u16, String> {
    crate::ports::alloc_dynamic()
}

#[cfg(target_os = "linux")]
pub(crate) fn require_http_loopback(pid: u32, port: u16) -> Result<(), String> {
    let sockets = process_sockets(pid)?;
    http_loopback_report(&sockets, port)
}

#[cfg(target_os = "linux")]
struct ScenarioOutcome {
    report: String,
    http: Vec<ferroan_capture::Record>,
    chat_password: String,
}

#[cfg(target_os = "linux")]
fn capture_path() -> PathBuf {
    run_dir().join("capture-udp.cap")
}

#[cfg(target_os = "linux")]
pub(crate) fn finish_capture(
    udp_path: &Path,
    http: &[ferroan_capture::Record],
    passwords: &[&str],
) -> Result<String, String> {
    use ferroan_capture::{Kind, check_udp, read_complete_prefix, write_capture};
    let bytes = fs::read(udp_path)
        .map_err(|error| format!("could not read {}: {error}", udp_path.display()))?;
    let mut records = read_complete_prefix(&bytes).map_err(|error| error.to_string())?;
    let udp = records
        .iter()
        .filter(|record| matches!(record.kind, Kind::UdpIn | Kind::UdpOut))
        .count();
    if udp == 0 {
        return Err("the region wrote no UDP records".to_string());
    }
    let http_count = http.len();
    if http_count == 0 {
        return Err("the bot recorded no HTTP exchanges".to_string());
    }
    records.extend(http.iter().cloned());
    records.sort_by_key(|record| record.time_ms);
    if let Err(error) = check_udp(&records) {
        let mut failure = format!("capture check failed: {error}");
        if let Some(mismatch) = ferroan_capture::udp_mismatch(&records) {
            match ferroan_capture::write_udp_mismatch(&diag_dir(), &mismatch) {
                Ok(path) => failure.push_str(&format!("; wrote {}", path.display())),
                Err(write_error) => {
                    failure.push_str(&format!("; could not save the record: {write_error}"))
                }
            }
        }
        return Err(failure);
    }
    let redacted = ferroan_capture::redact_records(&records)
        .map_err(|error| format!("redact failed: {error}"))?;
    let bytes = write_capture(&redacted).map_err(|error| error.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    for password in passwords {
        if !password.is_empty() && text.contains(password) {
            return Err("the redacted capture still contains a password".to_string());
        }
    }
    let redacted_path = udp_path
        .parent()
        .unwrap_or(udp_path)
        .join("capture.redacted.cap");
    fs::write(&redacted_path, &bytes)
        .map_err(|error| format!("could not write {}: {error}", redacted_path.display()))?;
    check_udp(&redacted).map_err(|error| format!("capture replay failed: {error}"))?;
    Ok(format!(
        "capture: {udp} udp, {http_count} http, check passed, redact passed, replay passed\nredacted: {}",
        redacted_path.display()
    ))
}

#[cfg(target_os = "linux")]
fn run_scenarios(started: &mut Started, scenario: &str) -> Result<ScenarioOutcome, String> {
    let chat_password = generate_password()?;
    create_chat_user(started, &chat_password)?;
    run_scenarios_with_accounts(
        started.public_port,
        &started.password,
        &chat_password,
        &started.log,
        scenario,
    )
}

#[cfg(target_os = "linux")]
fn run_running_assets_linux() -> Result<String, String> {
    let state =
        read_state(&state_path())?.ok_or("run cargo xtask live up --assets ferroan first")?;
    let assets = state
        .assets
        .as_ref()
        .ok_or("this region was not started with --assets ferroan")?;
    if !region_pid_live(state.pid)
        || !crate::assets::persistent_pid_live(assets.pid, assets.start_time)
    {
        return Err("the saved region or asset service is no longer running; run cargo xtask live down first".to_string());
    }
    require_http_loopback(state.pid, state.public_port)?;
    require_http_loopback(assets.pid, assets.port)?;
    let path = run_dir().join("password");
    let text = read_bounded_text(&path, PASSWORD_BYTES * 2)
        .map_err(|error| format!("could not read the saved harness password: {error}"))?;
    let password = saved_password(text.into_bytes())?;
    // The assets selection only uses the owner account. It neither needs nor
    // creates the second account used by the chat scenario.
    let outcome = run_scenarios_with_accounts(
        state.public_port,
        &password,
        "",
        &run_dir().join("region.log"),
        "assets",
    )?;
    Ok(format!(
        "{}\nassets: running services kept up",
        outcome.report
    ))
}

#[cfg(target_os = "linux")]
fn run_scenarios_with_accounts(
    public_port: u16,
    password: &str,
    chat_password: &str,
    log: &Path,
    scenario: &str,
) -> Result<ScenarioOutcome, String> {
    let probe = format!("http://127.0.0.1:{public_port}");
    let harness = harness(
        &format!("http://127.0.0.1:{public_port}/"),
        &probe,
        &probe,
        password,
        chat_password,
        log,
    )?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start tokio: {error}"))?;
    let report = runtime.block_on(ferroan_bot::scenario::run(scenario, &harness))?;
    Ok(ScenarioOutcome {
        report,
        http: harness.http_trace.records(),
        chat_password: chat_password.to_owned(),
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn harness(
    login_uri: &str,
    service_probe: &str,
    griduser_probe: &str,
    password: &str,
    chat_password: &str,
    log: &Path,
) -> Result<ferroan_bot::scenario::Harness, String> {
    let texture = texture_bytes()?;
    let region_id = uuid::Uuid::parse_str(REGION_UUID)
        .map_err(|_| "the region uuid is not a uuid".to_string())?;
    let library = uuid::Uuid::parse_str("2a4880b6-b7a3-690a-2049-bfbe38eafb9f")
        .map_err(|_| "the library texture uuid is not a uuid".to_string())?;
    let owner_id = uuid::Uuid::parse_str(ESTATE_OWNER)
        .map_err(|_| "the estate owner uuid is not a uuid".to_string())?;
    let chat_id = uuid::Uuid::parse_str(CHAT_USER)
        .map_err(|_| "the chat user uuid is not a uuid".to_string())?;
    let presence = service_probe.to_owned();
    let griduser = griduser_probe.to_owned();
    Ok(ferroan_bot::scenario::Harness {
        login_uri: login_uri.to_owned(),
        region_id,
        owner: ferroan_bot::scenario::Account {
            first_name: "Test".to_string(),
            last_name: "User".to_string(),
            password: password.to_owned(),
            principal_id: owner_id,
        },
        chat: ferroan_bot::scenario::Account {
            first_name: "Chat".to_string(),
            last_name: "Bot".to_string(),
            password: chat_password.to_owned(),
            principal_id: chat_id,
        },
        texture,
        library_texture: library,
        http_trace: ferroan_bot::trace::HttpTrace::new(),
        region_log: log.to_owned(),
        require_logout_reply: false,
        neighbour: None,
        home_console: None,
        service_probe: presence.clone(),
        metrics: None,
        after_login: None,
        before_login: std::sync::Arc::new(move |principal| {
            let presence = presence.clone();
            let griduser = griduser.clone();
            Box::pin(async move {
                crate::grid::login_probe::settle_services(
                    &presence,
                    &griduser,
                    &principal.to_string(),
                )
                .await
            })
        }),
        stored_visual_params: None,
        home_ferroan: false,
        // Q808: a fresh ledger. The grid harness replaces it with the run's
        // shared ledger before any bot login; standalone keeps this one,
        // and only the grid harness's post-run settle reads it.
        login_sessions: std::sync::Arc::default(),
        // Q895: no set was asked for here. `grid.rs`'s `run_bot` replaces this
        // with the witness lines of the set the run installed before the
        // servers started, and every standalone run keeps the empty list
        // because `--scripted` is refused outside grid mode.
        scripted_witnesses: Vec::new(),
        // Q937 FIX 3: no second shirt was seeded here. `grid.rs`'s `run_bot`
        // replaces this with the two ids the run's own seed chose before any
        // region started, and a standalone run keeps `None` because the seed is
        // part of the grid harness and of no other mode.
        shirt: None,
    })
}

/// The bound on one read of the pin's `rainbow.j2c`, reported as
/// `live.texture-file-bytes` in `docs/limits/`. The number is the 2 MiB
/// [`texture_bytes`] already refused past and Q937 moves its position and not
/// its value: the read is charged as it goes, so an oversized file costs the
/// bound plus one chunk and a refusal rather than an allocation of its own
/// size. 1127 bytes at Pin10.
#[cfg(target_os = "linux")]
const TEXTURE_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// The pin's `rainbow.j2c`, the JPEG 2000 codestream the walk uploads, read
/// with its bound enforced **before** it allocates and its marker checked
/// before the bytes are handed out.
///
/// `fs::read` loaded the whole file and only then compared its length, so a
/// clone carrying a gigabyte put a gigabyte in memory before the check that
/// refuses it ran, and the refusal carried no readout under a limit id. This is
/// the shape [`read_capped_bytes`] already takes for the evidence logs, and the
/// read goes through the same `hg_pair::read_capped` the seed's four replies
/// and the pin's `newshirt.dat` go through (Q937).
///
/// The path, the cap and the id are [`read_texture`]''s parameters and not
/// [`texture_bytes`]''s, so the oversize refusal and both marker refusals run
/// in the tests on small files and on no reference checkout.
#[cfg(target_os = "linux")]
fn read_texture(path: &Path, cap: u64, id: &'static str) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let bytes = crate::grid::hg_pair::read_capped(file, cap, id, &path.display().to_string())?;
    if bytes.len() < 2 || bytes[0] != 0xff || bytes[1] != 0x4f {
        return Err(format!("{} is not a JPEG 2000 codestream", path.display()));
    }
    Ok(bytes)
}

/// [`read_texture`] over the pin's own file, at the bound [`TEXTURE_FILE_BYTES`]
/// carries and under the id its entry names.
#[cfg(target_os = "linux")]
pub(crate) fn texture_bytes() -> Result<Vec<u8>, String> {
    read_texture(
        &source_dir().join(
            "Source/OpenSim.Services.InventoryService/AppData/assets/TexturesAssetSet/rainbow.j2c",
        ),
        TEXTURE_FILE_BYTES,
        ferroan_diag::LIVE_TEXTURE_FILE_BYTES,
    )
}

#[cfg(target_os = "linux")]
fn create_chat_user(started: &mut Started, password: &str) -> Result<(), String> {
    let stdin = started
        .stdin
        .as_mut()
        .ok_or("the region was started without a console")?;
    let prompt_deadline = Instant::now() + Duration::from_secs(60);
    while !log_contains(&started.log, "# ")? {
        if log_contains(&started.log, "Cannot see if a key has been pressed")? {
            return Err(
                "the region console cannot read a pipe; --console basic was not applied"
                    .to_string(),
            );
        }
        if Instant::now() >= prompt_deadline {
            return Err(format!(
                "the region console did not prompt\n{}",
                log_tail(&started.log, &started.password)
            ));
        }
        thread::sleep(Duration::from_millis(200));
    }
    // The handler prompts for a model name when that argument is absent.
    // An empty answer keeps the default appearance.
    let command = format!("create user Chat Bot {password} chat@example.invalid {CHAT_USER}\n\n");
    use std::io::Write;
    stdin
        .write_all(command.as_bytes())
        .map_err(|error| format!("could not write the create user command: {error}"))?;
    stdin
        .flush()
        .map_err(|error| format!("could not write the create user command: {error}"))?;
    let needle = format!("Account Chat Bot {CHAT_USER} created successfully");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !log_contains(&started.log, &needle)? {
        if Instant::now() >= deadline {
            return Err(format!(
                "create user did not finish\n{}",
                log_tail_secrets(&started.log, &[password, &started.password])
            ));
        }
        thread::sleep(Duration::from_millis(200));
    }
    if log_contains(&started.log, password)? {
        return Err("the region log contains the chat password".to_string());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn stop_started(started: &mut Started) -> Result<(), String> {
    let pid = started.child.id();
    drop(started.stdin.take());
    if region_pid_live(pid) {
        stop_child(&mut started.child);
    } else {
        let _ = started.child.wait();
    }
    let _ = fs::remove_file(state_path());
    let tracked = started.tracked.forget();
    let proxy = started.proxy.take().map_or(Ok(()), |proxy| proxy.finish());
    match (tracked, proxy) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Err(error), Err(proxy)) => Err(format!("{error}\n{proxy}")),
    }
}

#[cfg(target_os = "linux")]
fn start_region(
    console: bool,
    asset_uri: Option<&str>,
    record: bool,
    physics: Physics,
) -> Result<Started, String> {
    start_region_with_proxy(console, asset_uri, record, false, physics)
}

#[cfg(target_os = "linux")]
fn start_region_with_proxy(
    console: bool,
    asset_uri: Option<&str>,
    record: bool,
    proxy_http: bool,
    physics: Physics,
) -> Result<Started, String> {
    let binary = region_binary();
    if !binary.is_file() {
        return Err("run cargo xtask live build first".to_string());
    }
    // Top-level callers claim process state before starting any child.
    let publish = publish_dir();
    require_under_scratch(&publish)?;
    copy_examples(&publish)?;
    delete_databases(&publish)?;
    // Q153b: build or reuse the deterministic library and overlay it over the
    // published region output, checking the record on both sides of the copy,
    // before any region starts. Only a `--physics jolt` run reaches this.
    if physics.is_jolt() {
        crate::jolt_library::overlay_for_run(&repo_root(), &publish)?;
    }
    let public_port = crate::ports::alloc(crate::ports::Slot::StandalonePublic)?;
    let private_port = crate::ports::alloc(crate::ports::Slot::StandalonePrivate)?;
    let password = generate_password()?;
    let run = run_dir();
    let regions = run.join("Regions");
    let config = run.join("config");
    fs::create_dir_all(&regions)
        .map_err(|error| format!("could not create {}: {error}", regions.display()))?;
    fs::create_dir_all(&config)
        .map_err(|error| format!("could not create {}: {error}", config.display()))?;
    crate::ports::write_fixture_ports(&run)?;
    let capture = capture_path();
    // The override must sit outside the ini directory. Files in that directory
    // are loaded before Standalone.ini is pulled in by Include-Architecture,
    // and Standalone.ini sets LocalGridAssetService back to the local service.
    let _ = fs::remove_file(config.join("AssetOverride.ini"));
    let asset_override = run.join("AssetOverride.ini");
    let asset_include = if let Some(uri) = asset_uri {
        if uri.contains(['"', '\n', '\r']) {
            return Err("the asset service URL contains a quote or a line break".to_string());
        }
        // Included after Standalone.ini, which would otherwise keep the
        // in-process asset service. Nini replaces keys from a later file.
        let body = format!(
            "[AssetService]\n    \
             LocalGridAssetService = \"OpenSim.Services.Connectors.dll:AssetServicesConnector\"\n    \
             AssetServerURI = \"{uri}\"\n"
        );
        write_secret(&asset_override, &body)?;
        Some(asset_override.as_path())
    } else {
        let _ = fs::remove_file(&asset_override);
        None
    };
    let server_ini = region_server_ini(&StandaloneIni {
        regions_dir: &regions,
        capture_file: record.then_some(capture.as_path()),
        public_port,
        private_port,
        password: &password,
        asset_include,
        http_bind: if proxy_http {
            Ipv4Addr::new(127, 0, 0, 2)
        } else {
            Ipv4Addr::LOCALHOST
        },
        physics,
    })?;
    write_secret(&config.join("RegionServer.ini"), &server_ini)?;
    fs::write(regions.join("Regions.ini"), regions_ini(public_port))
        .map_err(|error| format!("could not write Regions.ini: {error}"))?;
    let log = run.join("region.log");
    let proxy = if proxy_http {
        Some(crate::grid::start_proxies(&[(
            std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, public_port)),
            std::net::SocketAddr::from((Ipv4Addr::new(127, 0, 0, 2), public_port)),
            run.join("ferrobot-http.cap"),
        )])?)
    } else {
        None
    };
    println!("live: starting the region on 127.0.0.1:{public_port}");
    // Q153a: the published output folder is the region's working directory and
    // outlives the run, so the region's own Serilog file carries the previous
    // runs' lines beside this one's. Measure it before the spawn and let the
    // evidence check read only what this start appended. No extra folder here:
    // this is the native standalone start, `spawn_region` runs the binary on the
    // host and sets no `LOGDIR`, so `Program.cs` 126-128 takes `"."` and the
    // dated file lands in `publish`, which [`physics_log_dirs`] already reaches
    // as the region's working directory (Q954).
    let window = snapshot_region_logs(&log, &publish, &[])?;
    let (mut child, tracked) = spawn_region(&binary, &publish, &config, &log, console)?;
    let waited = match wait_region(&mut child, &log, START_TIMEOUT) {
        Ok(waited) => waited,
        Err(error) => {
            stop_child(&mut child);
            tracked.forget()?;
            return Err(error);
        }
    };
    match waited {
        Waited::Ready => {
            if physics.is_basic()
                && let Err(error) = require_basic_physics(&log, &publish, "Ferroan Test", &window)
            {
                stop_child(&mut child);
                tracked.forget()?;
                return Err(error);
            }
            // Q954's FIX 2: the shipped selection's C# half on the host path too.
            // `start_region_with` in `grid.rs` has had this arm since the round's
            // first half, and this one asked BasicPhysics and Jolt and then accepted
            // a shipped start on no evidence at all - so `docs/LIVE.md`'s "every
            // non-Ferroan start with no flag" was true of the grid and not of the
            // host path, which is `live up`, `live record-twice` and `live assets`
            // (each passing `Physics::Shipped` outright) and a standalone `live run`
            // with no flag. No `!spec.ferroan` guard and none needed: `region_binary`
            // is the published C# region and this path spawns nothing else, which is
            // why the two arms above carry none either. `ODEModule.cs` 70 is what the
            // gate refuses - the module logs `[ubODE] Native ode library version not
            // supported` and returns without reaching `m_Enabled = true` at 90 - so
            // a region can reach "logins enabled" on the shipped setting with no
            // physics module loaded at all. It sits between the Basic arm whose
            // shape it copies and the Jolt one, the order `grid.rs` reads in.
            if physics.is_shipped()
                && let Err(error) = require_shipped_physics(&log, &publish, "Ferroan Test", &window)
            {
                stop_child(&mut child);
                tracked.forget()?;
                return Err(error);
            }
            if physics.is_jolt()
                && let Err(error) = require_jolt_physics(&log, &publish, "Ferroan Test", &window)
            {
                stop_child(&mut child);
                tracked.forget()?;
                return Err(error);
            }
            let mut started = finish_start(
                child,
                tracked,
                &log,
                public_port,
                private_port,
                &password,
                proxy_http,
            )?;
            started.proxy = proxy;
            Ok(started)
        }
        Waited::Timeout => {
            stop_child(&mut child);
            tracked.forget()?;
            Err(format!(
                "the region did not enable logins\n{}",
                log_tail(&log, &password)
            ))
        }
        Waited::Exited(code) => Err(format!(
            "the region exited ({code}) before logins were enabled\n{}",
            log_tail(&log, &password)
        )),
    }
}

#[cfg(target_os = "linux")]
fn finish_start(
    mut child: std::process::Child,
    tracked: crate::grid_state::Tracked,
    log: &Path,
    public_port: u16,
    private_port: u16,
    password: &str,
    proxy_http: bool,
) -> Result<Started, String> {
    let pid = child.id();
    let checked = process_sockets(pid).and_then(|sockets| {
        if proxy_http {
            bound_report(&sockets, public_port, true, Ipv4Addr::new(127, 0, 0, 2))
        } else {
            loopback_report(&sockets, public_port)
        }
    });
    if let Err(error) = checked {
        stop_child(&mut child);
        tracked.forget()?;
        return Err(format!("{error}\n{}", log_tail(log, password)));
    }
    if let Err(error) = write_state(
        &state_path(),
        &RunState {
            pid,
            public_port,
            private_port,
            assets: None,
        },
    ) {
        stop_child(&mut child);
        tracked.forget()?;
        return Err(error);
    }
    let stdin = child.stdin.take();
    Ok(Started {
        child,
        stdin,
        public_port,
        password: password.to_owned(),
        log: log.to_owned(),
        tracked,
        proxy: None,
    })
}

#[cfg(target_os = "linux")]
fn down_linux() -> Result<String, String> {
    // An active controller owns standalone and asset children too. Do not
    // bypass its refusal through the older standalone state below. A grid-state
    // error must still run standalone cleanup, and both errors are reported.
    // A port-base run keeps its state under `.scratch/live/runs/<base>-<pid>/`.
    report_shutdown(down_every_grid(), down_every_standalone())
}

#[cfg(target_os = "linux")]
fn down_every_grid() -> Result<(), String> {
    let mut errors = Vec::new();
    if let Err(error) = crate::grid_state::down() {
        errors.push(error);
    }
    let runs = live_root().join("runs");
    if let Ok(entries) = fs::read_dir(&runs) {
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let path = entry.path().join("grid-state");
            if path.is_file()
                && let Err(error) = crate::grid_state::down_file(&path)
            {
                errors.push(error);
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

#[cfg(target_os = "linux")]
fn down_every_standalone() -> Result<(), String> {
    let mut errors = Vec::new();
    if let Err(error) = down_standalone() {
        errors.push(error);
    }
    let runs = live_root().join("runs");
    if let Ok(entries) = fs::read_dir(&runs) {
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let run = entry.path().join("standalone");
            let state = run.join("state");
            if state.is_file()
                && let Err(error) = down_standalone_at(&state, &run)
            {
                errors.push(error);
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

#[cfg(target_os = "linux")]
fn report_shutdown(
    grid: Result<(), String>,
    standalone: Result<(), String>,
) -> Result<String, String> {
    match (grid, standalone) {
        (Ok(()), Ok(())) => Ok("live: down".to_string()),
        (Err(grid), Err(standalone)) => Err(format!("{grid}\n{standalone}")),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
    }
}

#[cfg(target_os = "linux")]
fn down_standalone() -> Result<(), String> {
    down_standalone_at(&state_path(), &run_dir())
}

#[cfg(target_os = "linux")]
fn down_standalone_at(state_file: &Path, run: &Path) -> Result<(), String> {
    let Some(state) = read_state(state_file)? else {
        return Ok(());
    };
    let region_result = stop_pid(state.pid);
    let asset_result = state.assets.as_ref().map_or(Ok(()), |asset| {
        crate::assets::stop_persistent(asset.pid, asset.start_time)
    });
    let cleanup = match (region_result, asset_result) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(region), Err(asset)) => Err(format!("{region}\n{asset}")),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
    };
    if cleanup.is_ok() {
        let _ = fs::remove_file(state_file);
        let _ = fs::remove_file(run.join("password"));
    }
    cleanup
}

#[cfg(all(test, target_os = "linux"))]
fn shutdown_at(grid: &Path, standalone: &Path, run: &Path) -> Result<String, String> {
    report_shutdown(
        crate::grid_state::down_file(grid),
        down_standalone_at(standalone, run),
    )
}

pub(crate) fn read_pin() -> Result<String, String> {
    let path = repo_root().join("docs/REFERENCES.md");
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    pinned_tranquillity(&text)
}

#[cfg(target_os = "linux")]
fn tranquillity_reference() -> Result<PathBuf, String> {
    let root = match env::var("FERROAN_REF") {
        Ok(value) if !value.is_empty() => expand_user(&value),
        _ => home_dir()?.join("Git/reference"),
    };
    let checkout = root.join("OpenSim-Tranquillity");
    if !checkout.join(".git").exists() && !checkout.join("Source").is_dir() {
        return Err(format!(
            "missing {} (FERROAN_REF={})",
            checkout.display(),
            root.display()
        ));
    }
    Ok(checkout)
}

#[cfg(target_os = "linux")]
fn home_dir() -> Result<PathBuf, String> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| "set FERROAN_REF, or HOME, to find ~/Git/reference".to_string())
}

#[cfg(target_os = "linux")]
fn expand_user(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Ok(home) = home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(path)
}

#[cfg(target_os = "linux")]
fn require_clean_source(reference: &Path, pin: &str) -> Result<(), String> {
    let head = git(reference, &["rev-parse", "HEAD"])?;
    let status = git(reference, &["status", "--porcelain"])?;
    if status.is_empty() {
        return Ok(());
    }
    let dirty =
        format!("The reference checkout is not clean; the harness only reads it:\n{status}");
    let detail = if head == pin {
        dirty
    } else {
        format!(
            "{}\n{dirty}",
            crate::oracle_reference::mismatch("OpenSim-Tranquillity", &head, pin)
        )
    };
    Err(format!("{}: {detail}", reference.display()))
}

#[cfg(target_os = "linux")]
fn prepare_source(reference: &Path, src: &Path, name: &str, pin: &str) -> Result<(), String> {
    require_under_scratch(src)?;
    if src.join(".git").is_dir() {
        let canonical = src.canonicalize().map_err(|error| error.to_string())?;
        let reference = reference
            .canonicalize()
            .map_err(|error| error.to_string())?;
        if canonical == reference {
            return Err("refusing to modify the reference checkout".to_string());
        }
        if git(src, &["cat-file", "-e", &format!("{pin}^{{commit}}")]).is_err() {
            fs::remove_dir_all(src)
                .map_err(|error| format!("could not replace {}: {error}", src.display()))?;
        } else {
            return Ok(());
        }
    } else if src.exists() {
        fs::remove_dir_all(src)
            .map_err(|error| format!("could not replace {}: {error}", src.display()))?;
    }
    println!("live: cloning {name} {pin}");
    let parent = src.parent().ok_or("scratch source has no parent")?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    let status = Command::new("git")
        .args(["clone", "--no-checkout"])
        .arg(reference)
        .arg(src)
        .status()
        .map_err(|error| format!("could not run git clone: {error}"))?;
    if !status.success() {
        return Err(format!("git clone of {name} failed"));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn reset_source(src: &Path, reference: &Path, name: &str, pin: &str) -> Result<(), String> {
    require_under_scratch(src)?;
    let canonical = src.canonicalize().map_err(|error| error.to_string())?;
    if canonical
        == reference
            .canonicalize()
            .map_err(|error| error.to_string())?
    {
        return Err("refusing to modify the reference checkout".to_string());
    }
    let head = git(reference, &["rev-parse", "HEAD"])?;
    crate::oracle_reference::fetch_pin(src, reference, name, pin, &head)?;
    if let Err(error) = git(src, &["checkout", "--force", "--detach", pin]) {
        return Err(format!(
            "{}: {} ({error})",
            reference.display(),
            crate::oracle_reference::mismatch(name, &head, pin)
        ));
    }
    git(src, &["reset", "--hard", pin])?;
    git(src, &["clean", "-fdx"])?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn git_apply(src: &Path, patch: &Path) -> Result<(), String> {
    require_under_scratch(src)?;
    let output = Command::new("git")
        .arg("-C")
        .arg(src)
        .args(["apply", "--whitespace=nowarn"])
        .arg(patch)
        .output()
        .map_err(|error| format!("could not run git apply: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "could not apply {}\n{}",
            patch.display(),
            output_tail(&output)
        ))
    }
}

/// MSBuild properties for the host Tranquillity publish.
///
/// `NBGV_SetCloudBuildVersionVars=false` skips the target that appends to
/// `GITHUB_ENV`. Nerdbank.GitVersioning 3.10.94 still runs that target when
/// `GITHUB_ACTIONS` is true, and `File.AppendAllLines` throws if the path is
/// empty, so removing the variable is not enough on its own.
#[cfg(any(target_os = "linux", test))]
fn tranquillity_publish_properties() -> &'static [&'static str] {
    &[
        "-p:AllowMissingPrunePackageData=true",
        "-p:UseSharedCompilation=false",
        crate::dotnet_ci::CLOUD_BUILD_VERSION_VARS_OFF,
    ]
}

/// Environment of the host Tranquillity `dotnet publish`.
///
/// Nerdbank.GitVersioning appends version variables to `GITHUB_ENV` from
/// several MSBuild nodes at once. A torn line fails the Actions step after
/// the publish has already succeeded (dotnet/Nerdbank.GitVersioning#683).
/// Removing the variable leaves the runner's file untouched. The cloud-build
/// version target is also off, so the publish does not require the file.
/// `MSBUILDDISABLENODEREUSE` keeps a worker node from holding file locks
/// after this process exits.
#[cfg(any(target_os = "linux", test))]
fn configure_dotnet_publish(command: &mut Command) {
    crate::dotnet_ci::shield(command);
}

#[cfg(target_os = "linux")]
fn publish(src: &Path, project: &str, binary: &Path, self_contained: bool) -> Result<(), String> {
    require_under_scratch(src)?;
    // SDK 10.0.114 ships no PrunePackageData directory. GridServer's
    // FrameworkReference to Microsoft.AspNetCore.App then fails restore with
    // NETSDK1226. This is the SDK's own bypass. The project files stay untouched.
    let mut args = vec![
        "publish",
        project,
        "-c",
        "Release",
        "-r",
        "linux-x64",
        "--nologo",
    ];
    args.extend(tranquillity_publish_properties().iter().copied());
    if self_contained {
        args.push("--self-contained");
        args.push("true");
    }
    let mut command = crate::dotnet_ci::command("dotnet");
    configure_dotnet_publish(&mut command);
    let output = command
        .args(&args)
        .current_dir(src)
        .output()
        .map_err(|error| format!("could not run dotnet: {error}"))?;
    if output.status.success() && binary.is_file() {
        Ok(())
    } else {
        Err(format!(
            "dotnet publish {project} failed\n{}",
            output_tail(&output)
        ))
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn standalone_is_up() -> Result<Option<u32>, String> {
    if let Some(pid) = crate::grid_state::survivor()? {
        return Ok(Some(pid));
    }
    if let Some(state) = read_state(&state_path())? {
        if region_pid_live(state.pid) {
            return Ok(Some(state.pid));
        }
        if let Some(asset) = state.assets
            && crate::assets::persistent_pid_live(asset.pid, asset.start_time)
        {
            return Ok(Some(asset.pid));
        }
    }
    Ok(None)
}

fn copy_examples(publish: &Path) -> Result<(), String> {
    for name in ["StandaloneCommon.ini", "FlotsamCache.ini", "GridCommon.ini"] {
        let source = publish
            .join("config-include")
            .join(format!("{name}.example"));
        if name == "GridCommon.ini" && !source.is_file() {
            continue;
        }
        copy_example(publish, name)?;
    }
    Ok(())
}

pub(crate) fn copy_example(publish: &Path, name: &str) -> Result<(), String> {
    let dest = publish.join("config-include").join(name);
    if dest.is_file() {
        return Ok(());
    }
    let source = dest.with_file_name(format!("{name}.example"));
    fs::copy(&source, &dest).map(|_| ()).map_err(|error| {
        format!(
            "could not copy {} to {}: {error}",
            source.display(),
            dest.display()
        )
    })
}

#[cfg(target_os = "linux")]
fn delete_databases(publish: &Path) -> Result<(), String> {
    let entries = fs::read_dir(publish)
        .map_err(|error| format!("could not read {}: {error}", publish.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("could not read {}: {error}", publish.display()))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if is_sqlite_file(&name) {
            fs::remove_file(entry.path())
                .map_err(|error| format!("could not remove {}: {error}", entry.path().display()))?;
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn spawn_region(
    binary: &Path,
    publish: &Path,
    config: &Path,
    log: &Path,
    console: bool,
) -> Result<(std::process::Child, crate::grid_state::Tracked), String> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;

    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    let log_file = File::create(log)
        .map_err(|error| format!("could not create {}: {error}", log.display()))?;
    let err_file = log_file
        .try_clone()
        .map_err(|error| format!("could not open {}: {error}", log.display()))?;
    let config_arg = config.to_str().ok_or("region config path is not UTF-8")?;
    let mut args = vec!["--inidirectory", config_arg];
    let mut command = Command::new(binary);
    command.current_dir(publish);
    if console {
        // Foreground keeps the console prompt, so `live run` can create the
        // second account. `--console` defaults to local, which reads keys and
        // throws when stdin is a pipe, and that default is applied after the
        // ini. `basic` uses ReadLine. `--background` is what `live up` uses.
        args.extend(["--console", "basic"]);
        command.stdin(Stdio::piped());
    } else {
        args.push("--background");
        command.stdin(Stdio::null());
    }
    command
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(err_file));
    command.args(&args).process_group(0);
    spawn_tracked(&mut command, binary, &args, publish)
}

enum Waited {
    Ready,
    Exited(String),
    Timeout,
}

#[cfg(target_os = "linux")]
fn wait_region(
    child: &mut std::process::Child,
    log: &Path,
    timeout: Duration,
) -> Result<Waited, String> {
    let started = Instant::now();
    loop {
        if log_contains(log, READY)? {
            return Ok(Waited::Ready);
        }
        match child
            .try_wait()
            .map_err(|error| format!("could not wait for the region: {error}"))?
        {
            Some(status) => {
                let code = status
                    .code()
                    .map(|code| code.to_string())
                    .unwrap_or_else(|| "signal".to_string());
                return Ok(Waited::Exited(code));
            }
            None if started.elapsed() >= timeout => return Ok(Waited::Timeout),
            None => thread::sleep(Duration::from_millis(500)),
        }
    }
}

/// The region's own Serilog files, as they stood before a start, so the
/// evidence check judges only the bytes that start appended (Q153a).
///
/// Pin10 writes `OpenSim.Server.RegionServerYYYYMMDD.log` into the working
/// directory and keeps it. `Program.cs` 126-128 takes the log directory from
/// `LOGDIR` or `"."`, and the harness sets no `LOGDIR` on a native region, so
/// the file lands in the region's working directory: `root/home` for a grid
/// region, the published output folder for a standalone one.
/// `OpenSimLoggingBuilderExtensions.cs` 55-57 names it `{serviceName}.log` and
/// 81-86 appends it with `RollingInterval.Day` and `shared: true`, and
/// `prepare_region_cwd` leaves runtime files - `*.log` included - in place
/// (`grid.rs`'s `published_region_entry` comment and `is_region_runtime_file`).
/// A standalone run's published output folder is that directory and is never
/// cleared, `delete_databases` taking the SQLite files from it and nothing
/// else, so its dated file does carry the previous runs' lines beside this
/// one's, and a whole-file read cannot tell them apart: an earlier default
/// run's `[ubODE] ode library configuration` (`ODEModule.cs` 89) refuses a
/// later Jolt start that did load the module and did log `JoltScene.cs` 481,
/// and a retained Jolt success satisfies a later start that reached "logins
/// enabled" without loading the module at all. A grid run clears its root once
/// before any region starts (`grid.rs` 1226-1230), so the home and neighbour
/// starts find an empty directory there; a store-handoff or prim-load run
/// starts a second C# region in the same `home` after the first has exited,
/// and there the dated file is the first start's, so the window is what makes
/// that gate correct rather than the clear. The window is each matching file's
/// length at the snapshot; [`physics_log_text`] reads from there.
///
/// The harness's own capture is not windowed, because the spawn truncates it:
/// `grid.rs`'s `spawn_proc_with_input`, `live.rs`'s `spawn_region` and
/// `docker.rs`'s `launch` each `fs::File::create` the file they point the
/// region's stdout and stderr at, so every byte in it is this start's.
///
/// A Docker region adds a third folder and the window carries it too (Q954).
/// `docker.rs`'s `launch` sets `LOGDIR=/app/logdata` on every container (870)
/// and `docker_mounts` (`grid.rs` 4897-4916) mounts `docker::host_log_dir(name)`
/// (1267-1274) there, so `Program.cs` 126-128 -- the log directory from `LOGDIR`
/// or `"."` -- writes the container's dated file into that host directory and
/// not into the region's working directory. Nothing removes it between runs,
/// exactly as the published output folder is never cleared for a standalone one,
/// so a second start in the same container finds the first one's lines in the
/// same file, and here again the window is what makes the gate correct rather
/// than the folder happening to be empty.
#[derive(Default)]
pub(crate) struct RegionLogWindow {
    lengths: Vec<(PathBuf, u64)>,
    /// The directories [`snapshot_region_logs`] walked beside
    /// [`physics_log_dirs`]'s two, in the order it walked them.
    extra: Vec<PathBuf>,
}

impl RegionLogWindow {
    /// The length `path` had at the snapshot, and zero when the snapshot did not
    /// record it - a file that appeared after the start, whose whole content is
    /// therefore new.
    fn length_of(&self, path: &Path) -> usize {
        self.lengths
            .iter()
            .find(|(recorded, _)| recorded == path)
            .map_or(0, |(_, length)| {
                usize::try_from(*length).unwrap_or(usize::MAX)
            })
    }

    /// The directories the snapshot walked beside [`physics_log_dirs`]'s two.
    ///
    /// [`physics_log_text_within`] chains them onto those same two instead of
    /// calling [`physics_log_dirs`] a second time, because the reader has to walk
    /// the set the snapshot measured and no other. A directory the snapshot
    /// walked and the reader did not is one no offset was taken for; a directory
    /// the reader walked and the snapshot did not measures as zero and so reads
    /// whole, which is the false green a whole-folder read gets -- arrived at by
    /// the two lists drifting apart rather than by dropping the window.
    pub(crate) fn extra(&self) -> &[PathBuf] {
        &self.extra
    }
}

/// The directory names [`physics_log_text`] joins: the capture's own folder and,
/// when it differs, the region's working directory. A Docker region's mount is
/// neither of them, so [`snapshot_region_logs`] chains [`RegionLogWindow::extra`]
/// onto this list and [`physics_log_text_within`] chains that same list onto it
/// again: the two walk one set, and not two that happen to agree.
fn physics_log_dirs(log: &Path, cwd: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(parent) = log.parent() {
        dirs.push(parent.to_path_buf());
    }
    if cwd != log.parent().unwrap_or(Path::new("")) {
        dirs.push(cwd.to_path_buf());
    }
    dirs
}

/// The region's Serilog files in one of [`physics_log_dirs`]. The pin names the
/// service's file `{serviceName}.log` and Serilog's day roll appends the date,
/// so the name on disk is `OpenSim.Server.RegionServerYYYYMMDD.log`.
fn is_region_server_log(name: &str) -> bool {
    name.starts_with("OpenSim.Server.RegionServer") && name.ends_with(".log")
}

/// Record the length of every region Serilog file before a start. Call it after
/// the working directory is prepared and before the region is spawned; the
/// evidence checks read only what is appended from here.
///
/// `extra` names the folders to walk beside [`physics_log_dirs`]'s two -- a
/// Docker region's `host_log_dir`, which neither of those reaches -- and they are
/// kept on the window so that [`physics_log_text_within`] reads the same set from
/// the same offsets rather than measuring one list and reading another.
pub(crate) fn snapshot_region_logs(
    log: &Path,
    cwd: &Path,
    extra: &[PathBuf],
) -> Result<RegionLogWindow, String> {
    let mut lengths = Vec::new();
    for dir in physics_log_dirs(log, cwd)
        .into_iter()
        .chain(extra.iter().cloned())
    {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!("could not read {}: {error}", dir.display()));
            }
        };
        for entry in entries {
            let entry =
                entry.map_err(|error| format!("could not read {}: {error}", dir.display()))?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !is_region_server_log(&name) {
                continue;
            }
            let path = entry.path();
            match fs::metadata(&path) {
                Ok(metadata) => lengths.push((path, metadata.len())),
                // Gone between the listing and the stat: it has no bytes to
                // window, and the read at the check finds it or does not.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(format!("could not read {}: {error}", path.display()));
                }
            }
        }
    }
    Ok(RegionLogWindow {
        lengths,
        extra: extra.to_vec(),
    })
}

/// A `--physics basicphysics` region has started that engine. The scene name
/// `basicphysics/<region>` is enough. Otherwise the log must name basicphysics
/// and must not show the ubODE library line. The default harness does not call this.
pub(crate) fn basic_physics_log_ok(text: &str, region: &str) -> bool {
    if text.contains(&format!("basicphysics/{region}")) {
        return true;
    }
    text.contains("basicphysics") && !text.contains("ode library configuration")
}

pub(crate) fn require_basic_physics(
    log: &Path,
    cwd: &Path,
    region: &str,
    window: &RegionLogWindow,
) -> Result<(), String> {
    let text = physics_log_text(log, cwd, window)?;
    if basic_physics_log_ok(&text, region) {
        Ok(())
    } else {
        Err(format!(
            "--physics basicphysics did not select basicphysics for {region}"
        ))
    }
}

/// The two lines a `--physics jolt` region must have logged, and the two it
/// must not have (Q153a, Q153b).
const JOLT_ENABLED: &str = "[JOLT SCENE] enabled (physics = Jolt).";
const JOLT_UNRECORDED: &str = "(NOT a build this module has a record of; allowed by [Jolt] AllowUnrecordedNative; one job pool)";
const JOLT_MESHING_REFUSAL: &str = "[JOLT SCENE] [Startup] meshing must be set to";
const ODE_LIBRARY_LINE: &str = "ode library configuration";

/// A `--physics jolt` region has started the Jolt module on the library the
/// harness overlaid, and on the bytes the record names.
///
/// Three facts at Pin10 `7dbaf74dd6` carry the evidence, and each is read
/// rather than assumed:
///
/// - `[JOLT SCENE] joltc for linux-x64: <path> sha256 <HASH> (NOT a build this
///   module has a record of; allowed by [Jolt] AllowUnrecordedNative; one job
///   pool)` is `JoltNativeInfo.Describe` (`JoltNative.cs` 102-106), logged at
///   Warning by `JoltScene.cs` 465 because `Recorded` is false for a build the
///   module has no record of. It names the file `Locate` found and the hash
///   computed from it, so requiring the record's hash inside it ties the C#
///   side's own observation to the bytes this harness checked, and the phrase
///   in brackets names the key that let it load. The hash is compared ignoring
///   case because `JoltNative.cs` 248 prints `Convert.ToHexString`, upper-case,
///   and the record is lower-case.
/// - `[JOLT SCENE] enabled (physics = Jolt).` is `JoltScene.cs` 481, the last
///   statement of the branch that selected the module. **Meshing has no success
///   line at this pin** - it is mentioned only on failure, at `JoltScene.cs`
///   430 - and the statement after the throw at 431 is unreachable unless
///   `meshing` is exactly `Meshmerizer`, so this line is the meshing witness:
///   the ini bytes carry the key and the module's own log says it got past the
///   test that reads it.
/// - The ubODE library line and the meshing refusal must both be absent, the
///   first the same substring `basic_physics_log_ok` refuses and the second
///   because a region that threw at `JoltScene.cs` 431 did not start. Nothing
///   about the order in which the predicate reads them makes an absence
///   decisive; what makes it decisive is that [`RegionLogWindow`] scopes the
///   text to this start's bytes. One start selects one module, so a ubODE line
///   found inside that text belongs to this start, while the same line left by
///   an earlier default run in the retained file says nothing about it, and a
///   whole-folder read cannot tell the two apart.
pub(crate) fn jolt_log_ok(text: &str, record_sha: &str) -> bool {
    if !text.contains(JOLT_ENABLED)
        || text.contains(JOLT_MESHING_REFUSAL)
        || text.contains(ODE_LIBRARY_LINE)
    {
        return false;
    }
    text.lines().any(|line| {
        line.contains("joltc for ")
            && line.contains(JOLT_UNRECORDED)
            && line
                .split_once("sha256 ")
                .and_then(|(_, rest)| rest.split_whitespace().next())
                .is_some_and(|hash| {
                    hash.len() == 64
                        && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
                        && hash.eq_ignore_ascii_case(record_sha)
                })
    })
}

pub(crate) fn require_jolt_physics(
    log: &Path,
    cwd: &Path,
    region: &str,
    window: &RegionLogWindow,
) -> Result<(), String> {
    let text = physics_log_text(log, cwd, window)?;
    let record = crate::jolt_library::record(&repo_root())?;
    if jolt_log_ok(&text, &record.sha256) {
        Ok(())
    } else {
        Err(format!(
            "--physics jolt did not select Jolt for {region} on the recorded library: this start's log carries neither `{JOLT_ENABLED}` nor a `joltc for` line whose sha256 is {} and whose build the module has no record of, or it carries the meshing refusal or the ubODE library line",
            record.sha256
        ))
    }
}

/// The two lines that decide whether a start ran the pin's own engine (Q954).
///
/// `ODE_MODULE_LINE` is `ODEModule.cs` 89's `m_log.LogInformation("[ubODE] ode
/// library configuration: {0}", ode_config)`, the last statement before
/// `m_Enabled = true` at 90. It contains [`ODE_LIBRARY_LINE`], which the Jolt
/// predicate above refuses and `basic_physics_log_ok` refuses; the module's own
/// prefix is what ties the line to the module rather than to the substring.
const ODE_MODULE_LINE: &str = "[ubODE] ode library configuration";
/// The one refusal `ODEModule.Initialise` logs, at 63, 70, 76 and 82, under the
/// empty-configuration, missing-`ODE_OPENSIM`, past-the-end and
/// empty-`m_libVersion` tests at 61, 68, 74 and 80. Each of the four `return`s
/// without setting `m_Enabled`, so a region that logged it did not start ubODE
/// even if the service went on to report `INITIALIZATION COMPLETE`. The meshing
/// test at 50 is not a fifth: it logs at 52, carries past the commented-out
/// `throw` at 53 and still reaches 90.
const ODE_LIBRARY_REFUSAL: &str = "[ubODE] Native ode library version not supported";

/// A region with no `--physics` flag has started the engine the pin ships with,
/// ubODE, and has not started Jolt (Q954).
///
/// The shipped selection writes no key on either side -
/// [`Physics::csharp_startup_lines`] and [`Physics::ferroan_startup_lines`] both
/// answer `""` for `Shipped`, and the harness spawns the region with
/// `--inidirectory` and no `--inimaster` - so the C# region reads
/// `physics = ubODE` from the pin's `RegionServerDefaults.ini` 313 and
/// `ODEModule.Initialise` answers it. The Ferroan side of that sentence has had
/// a witness since Q924: `expected_pose_owner` maps `Shipped` to the characters
/// and `require_pose_owner` asks for the line. The C# side had none, so a run
/// whose claim was "both servers ran the shipped setting" was witnessed on one
/// of the two, and the other half was an inference from a file neither side read
/// back.
///
/// There is no second witness for the module's own start. `ODEScene` does log
/// under the same prefix - `[ubODE] {0} prim actors loaded` at `ODEScene.cs`
/// 1602, at the end of `ProcessPreSimulation` (1556), and a retained capture
/// carries it exactly once per run, 1.5 s after 89's line - so a predicate that
/// asked only for `[ubODE]` would have two candidates and no reason to prefer
/// either, while 89 sits inside `Initialise`, where the four refusals return,
/// and names the library the region loaded. What makes the library line
/// decisive is the same scoping [`jolt_log_ok`] names: [`RegionLogWindow`]
/// scopes the text to this start's appended bytes, so the ubODE library line
/// left by an earlier
/// default run in the retained file cannot answer for this one, while a whole
/// folder read could not tell the two apart.
pub(crate) fn shipped_physics_log_ok(text: &str) -> bool {
    text.contains(ODE_MODULE_LINE)
        && !text.contains(ODE_LIBRARY_REFUSAL)
        && !text.contains(JOLT_ENABLED)
}

pub(crate) fn require_shipped_physics(
    log: &Path,
    cwd: &Path,
    region: &str,
    window: &RegionLogWindow,
) -> Result<(), String> {
    let text = physics_log_text(log, cwd, window)?;
    if shipped_physics_log_ok(&text) {
        Ok(())
    } else {
        Err(format!(
            "the shipped setting did not start ubODE for {region}: this start's log carries no `{ODE_MODULE_LINE}`, or it carries `{ODE_LIBRARY_REFUSAL}` or `{JOLT_ENABLED}`"
        ))
    }
}

/// The two lines a Ferroan region can log at start, naming which owner of the
/// pose it resolved (Q830). `ferroan-scene`'s `PoseOwner::log_resolved` writes
/// one of them and nothing else, and only for a frame opened from the region's
/// own ini, so a run whose log carries neither never made the decision.
pub(crate) const POSE_OWNER_CHARACTERS: &str = "[POSE OWNER] characters";
const POSE_OWNER_STAND_IN: &str = "[POSE OWNER] stand-in";

/// Which owner a Ferroan region has to have named (Q830, Q924).
///
/// The harness writes `[Startup] physics = Jolt` for a Jolt run and
/// `physics = basicphysics` for a `basicphysics` one
/// (`Physics::ferroan_startup_lines`), and `physics_selection::select` reads
/// that key, so the two runs resolve to two different owners and each answer is
/// checkable against the log. The Basic arm writes its own name because an
/// absent key is not an empty one: a run with no key of its own inherits the pin
/// master's `physics = ubODE` and, since Q924, resolves to the characters this
/// mapping does not ask a Basic run for, which refused the start.
///
/// The shipped run names characters too, and its key is not one the harness
/// wrote. The harness spawns the region with `--inidirectory` and no
/// `--inimaster`, so `inimaster` falls back to its default
/// `RegionServerDefaults.ini` and the pin's copy of that file carries a live
/// `physics = ubODE` at 313, which the harness's own ini is merged after and not
/// over. Q924 put `ubODE` in `COLLISION_ENGINES`, so the value resolves to the
/// characters and this mapping follows it. Before Q924 the same run resolved to
/// the stand-in, and the start's gate asked no shipped non-course region for a
/// witness at all, so nothing read either answer off the log.
///
/// Q924 also added `[Ferroan] AvatarPhysics`, a key that forces the stand-in
/// whatever the engine key says. The harness never writes it, so no selection
/// here resolves through it; a run that wrote it would need a fourth arm, and
/// this is a `match` and not a predicate precisely so that such a run reddens
/// instead of resolving by falling into an arm written for three. The Q830
/// physics course is spelled out at its own gate and not mapped here, because the
/// course needs the character and not the selection.
pub(crate) fn expected_pose_owner(physics: Physics) -> &'static str {
    // A match and not `Physics::is_jolt`: that predicate is compiled only for
    // the Linux harness and the tests, and this mapping is read by the Windows
    // leg's cross check, where the predicate does not exist. Exhaustive, so a
    // fourth selection reddens here rather than resolving to the stand-in by
    // falling into an arm written for three.
    match physics {
        Physics::Jolt | Physics::Shipped => POSE_OWNER_CHARACTERS,
        Physics::Basic => POSE_OWNER_STAND_IN,
    }
}

/// A Ferroan region's log names the owner of the pose it resolved, and names the
/// one this run's ini resolves to.
///
/// Exactly one of the two phrases, and it is the expected one. Two would mean a
/// start reported two answers to one question, which is the fault
/// `physics_selection::select`'s "one reading of the config" comment exists to
/// prevent; none would mean the decision was never logged, which is the fault
/// this check is for.
///
/// Q924 reworded the tail of both and left the two phrases alone, so this check
/// and the source-side grep in
/// `the_pose_owner_witness_is_the_line_the_region_writes` still bind. The stand-in
/// tail now has two forms - the engine key naming no collision engine, and
/// `[Ferroan] AvatarPhysics = standin` forcing it - and both begin with the same
/// phrase, so neither changes what this reads.
pub(crate) fn pose_owner_log_ok(text: &str, owner: &str) -> bool {
    let mut named = None;
    for line in [POSE_OWNER_CHARACTERS, POSE_OWNER_STAND_IN] {
        if text.contains(line) {
            if named.is_some() {
                return false;
            }
            named = Some(line);
        }
    }
    named == Some(owner)
}

/// The pose-owner witness for one start, read from **this process's capture
/// alone**.
///
/// The sibling Serilog search [`physics_log_text`] does is right for a C# region,
/// whose module lines go to its own file and not to stdout. It is wrong here. The
/// line this witness looks for is written by `ferroan-scene` through `tracing`, so
/// it lands in the capture the spawn truncates with `fs::File::create` and nowhere
/// else, and that truncation is what makes the capture this start's. A search that
/// also admitted a file beside it let an empty capture plus a sibling log holding
/// the characters line pass a gate that had witnessed nothing at all.
///
/// `required_by` names where the demanded owner comes from, because two callers ask
/// and only one of them asks for what its own ini resolved to. A run mapped through
/// [`expected_pose_owner`] demands the line its ini's `[Startup] physics` produces;
/// the Q830 physics course demands the characters line whatever the flag selected,
/// and the refusal has to say which of the two it was, or it tells the operator the
/// ini resolves to an owner it never asked for.
pub(crate) fn require_pose_owner(
    log: &Path,
    region: &str,
    owner: &str,
    required_by: &'static str,
) -> Result<(), String> {
    let text = read_capped(log)?;
    if pose_owner_log_ok(&text, owner) {
        Ok(())
    } else {
        let found = [POSE_OWNER_CHARACTERS, POSE_OWNER_STAND_IN]
            .iter()
            .filter(|line| text.contains(*line))
            .copied()
            .collect::<Vec<_>>();
        Err(format!(
            "a Ferroan run did not log the owner of the pose it resolved for {region}: this start's log names {} and `{owner}` is what {required_by} requires",
            match found.len() {
                0 => "neither owner".to_string(),
                1 => format!("only `{}`", found[0]),
                _ => "both owners".to_string(),
            }
        ))
    }
}

/// The one line a Ferroan region logs when its own ini put the frame on Jolt.
///
/// The bytes are `ferroan-scene`'s `JOLT_SELECTION_LINE`
/// (`crates/ferroan-scene/src/frame/character.rs`), held here as a literal
/// because that constant is `pub(crate)`: `xtask` does link `ferroan-scene`
/// (`xtask/Cargo.toml`), but it cannot name a private item, so the copy is
/// what the harness can reach and the two are tied by a test rather than by the
/// linker. The tie is two tests, one in each tree -
/// `ferroan_jolt_selection_matches_the_region` below and
/// `the_jolt_line_is_what_the_harness_reads` in `frame/tests/character.rs`.
const FERROAN_JOLT_SELECTION: &str =
    "[Startup] physics = Jolt; the Jolt characters write an avatar's position";

/// A Ferroan region logged the Jolt selection.
///
/// The one line is the whole witness. Q924 narrowed what it witnesses and left
/// the bytes alone: `physics_selection::select` admits characters for three
/// values and hands this line out for the exact value `Jolt` alone, because the
/// bytes name that value and a region that got here on `ubODE` would otherwise
/// log a claim about its own ini that is not what the ini says. So a region that
/// logs this line is a region whose ini says `Jolt` and whose characters write
/// the pose, which is exactly what a `--physics jolt` run claims.
///
/// A region that never left the stand-in - a near-miss value, an absent key -
/// logs `ferroan-physics`' not-Jolt warning instead (`jolt_config.rs`,
/// `startup_physics_warning`), which carries no selection line, so this one
/// conjunct refuses it. There is no warning conjunct beside it: both lines read
/// the same key through the same config, so on no start can they meet, and a
/// conjunct against the warning would be inert on every reachable log.
fn ferroan_jolt_log_ok(text: &str) -> bool {
    text.contains(FERROAN_JOLT_SELECTION)
}

/// The Ferroan side of a `--physics jolt` run (Q842c).
///
/// [`require_jolt_physics`] reads the C# module's own lines and, by the call
/// site in `grid.rs`, runs for a C# region only: a Ferroan region logs neither
/// `[JOLT SCENE] enabled` nor a `joltc for` record, so before this row nothing
/// read back that the region took the Jolt path at all. What the Ferroan side
/// can witness is the pose owner's decision - `physics_selection::select`
/// admits characters only for the region's own ini, and logs this line only for
/// the exact value `Jolt` this run writes - and the region logs that decision's
/// name once when the scene opens.
///
/// The witness reads **the process capture alone** (Q842c), and not
/// [`physics_log_text`]'s sweep of the region's Serilog files. The capture is
/// this process's own stdout and stderr, `spawn_proc_with_input` truncates it
/// with `fs::File::create` at every start, and `ferroan_log` writes every line
/// to stdout whatever `LOGDIR` holds, so the region's decision is in it and
/// nothing else can put it there. A sweep would let a matching line left by
/// another region, or by an earlier start in a file the window did not measure,
/// satisfy a start whose own process never selected Jolt - evidence from a
/// different log passing as this process's. The C# arm keeps the sweep
/// untouched: Q153a's witness reads the module's own Serilog lines
/// (`JoltScene.cs` 465 and 481) and the window that scopes them, and this fix
/// narrows only the Ferroan arm, whose line the region writes to its own
/// stdout.
pub(crate) fn require_ferroan_jolt_physics(log: &Path, region: &str) -> Result<(), String> {
    let mut budget = PHYSICS_LOG_BYTES;
    // The capture is not windowed: every spawn truncates it, so all of it is
    // this start's and the read begins at zero.
    let capture = read_evidence(log, 0, &mut budget)?;
    let text = String::from_utf8_lossy(&capture);
    if ferroan_jolt_log_ok(&text) {
        Ok(())
    } else {
        Err(format!(
            "--physics jolt did not select Jolt for the Ferroan region {region}: this start's log does not carry `{FERROAN_JOLT_SELECTION}`, so the region never left the stand-in; its own ini must put `[Startup] physics` at exactly `Jolt`"
        ))
    }
}

/// The bytes one `--physics` witness may read as evidence, the
/// `live.physics-log-bytes` bound (Q842c) that `docs/limits` documents.
const PHYSICS_LOG_BYTES: u64 = 32 * 1024 * 1024;

/// The evidence text for one start: the harness's own capture, then the bytes
/// each region Serilog file in [`physics_log_dirs`] -- and in each of the
/// [`RegionLogWindow::extra`] folders -- gained since [`snapshot_region_logs`]
/// measured it.
///
/// The whole text is one bounded read, not one bound per file (Q842c): the
/// witness concatenates the capture and every matching file, so a per-file cap
/// alone leaves the buffer it builds unbounded. [`read_evidence`] takes at most
/// the budget's remaining bytes plus one and charges what it read, and a refusal
/// names `live.physics-log-bytes`.
///
/// This is the C# regions' reader and the `--physics` witness's. The pose-owner
/// witness does not use it: a `ferroan-scene` line lands in the process capture
/// and nowhere else, so [`require_pose_owner`] reads the capture alone through
/// [`read_capped_bytes`], under `live.evidence-log-bytes`.
fn physics_log_text(log: &Path, cwd: &Path, window: &RegionLogWindow) -> Result<String, String> {
    physics_log_text_within(log, cwd, window, PHYSICS_LOG_BYTES)
}

/// [`physics_log_text`] with the budget as a parameter, the way
/// [`read_evidence`]'s cap is: the bound itself then runs in the tests on small
/// files, which is what tells the review's two shapes apart without a 32 MiB
/// fixture. The charge is this start's bytes and no others: each file is read
/// from the length its snapshot recorded, so a retained log this start never
/// wrote to charges nothing and cannot refuse a start whose own evidence is
/// small, while a file that outgrows the budget in one start still refuses.
/// An empty suffix contributes nothing at all - not even its separator - and
/// the separator between two nonempty contributions is evidence too: one byte,
/// charged like the rest, so the count of matching files cannot grow the
/// buffer past the bound.
fn physics_log_text_within(
    log: &Path,
    cwd: &Path,
    window: &RegionLogWindow,
    room: u64,
) -> Result<String, String> {
    let mut budget = room;
    let capture = read_evidence(log, 0, &mut budget)?;
    let mut text = String::from_utf8_lossy(&capture).into_owned();
    // The capture first, then the two folders [`physics_log_dirs`] implies, then
    // the caller's extras, in that order: the set [`snapshot_region_logs`]
    // measured, walked in the order it measured it, so that no folder is read
    // from an offset its snapshot never took.
    let extra = window.extra();
    for dir in physics_log_dirs(log, cwd)
        .into_iter()
        .chain(extra.iter().cloned())
    {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!("could not read {}: {error}", dir.display()));
            }
        };
        for entry in entries {
            let entry =
                entry.map_err(|error| format!("could not read {}: {error}", dir.display()))?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if is_region_server_log(&name) {
                // The offset is the snapshot's length and the read starts
                // there: the bytes before it are an earlier start's, however
                // large the file is. A file the snapshot never recorded starts
                // at zero and is read whole; one that shrank under the offset
                // reads as nothing from it, the bytes it now holds not being
                // this start's, and a whole read admitting another start's -
                // the false green the window refuses. A fragment of a line the
                // previous run left unfinished is *not* dropped: a process that
                // appends without seeking writes its first line at the old
                // file's end, so seeking to the next newline would discard a
                // line this start wrote. The fragment cannot complete a phrase
                // the old bytes began, because a match inside the appended
                // bytes lies wholly inside them.
                let start = u64::try_from(window.length_of(&entry.path())).unwrap_or(u64::MAX);
                let appended = read_evidence(&entry.path(), start, &mut budget)?;
                // An empty suffix is not evidence and adds no separator: forty
                // empty logs would otherwise grow the buffer by forty bytes it
                // never charged, with the outside file count alone.
                if appended.is_empty() {
                    continue;
                }
                // The separator is charged because it is a byte of the text
                // the predicates read, and dropping it instead of charging it
                // would let two files join into one line - a `joltc for`
                // record split across the seam is a false match the bound
                // exists to refuse. At an exhausted budget the run refuses
                // through the limit rather than grow the text past it.
                if !text.is_empty() {
                    if budget == 0 {
                        ferroan_diag::refuse(
                            ferroan_diag::LIVE_PHYSICS_LOG_BYTES,
                            ferroan_diag::Kind::Hard,
                            room,
                            text.len() as u64 + 1,
                            "physics witness evidence separator",
                        );
                        return Err(format!(
                            "the physics witness evidence is at its {} bound: {} bytes of it are in hand and the separator before the next file would pass it",
                            ferroan_diag::LIVE_PHYSICS_LOG_BYTES,
                            text.len()
                        ));
                    }
                    budget -= 1;
                    text.push('\n');
                }
                text.push_str(&String::from_utf8_lossy(&appended));
            }
        }
    }
    Ok(text)
}

fn read_capped(path: &Path) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&read_capped_bytes(path)?).into_owned())
}

/// The bound on the bytes one read of a region's text may hold, reported as
/// `live.evidence-log-bytes` in `docs/limits/`. It covers the pose-owner
/// witness's read of the capture and the readiness read [`log_contains`] makes
/// while it waits for a region to start. The `--physics` witness joins the
/// capture and every Serilog file into one text and is bounded on that total
/// instead, under `live.physics-log-bytes`.
const EVIDENCE_LOG_BYTES: u64 = 32 * 1024 * 1024;

/// Refuse an oversized evidence read, reported as `live.evidence-log-bytes` the
/// way every bound this harness carries reports: the readout names the id, the
/// configured bound and what was observed, and the returned error names what
/// would hold it so the operator can see which read refused.
fn refuse_evidence_bytes(route: &str, observed: u64) -> String {
    ferroan_diag::refuse(
        ferroan_diag::LIVE_EVIDENCE_LOG_BYTES,
        ferroan_diag::Kind::Hard,
        EVIDENCE_LOG_BYTES,
        observed,
        route,
    );
    format!(
        "{route} holds {observed} bytes, past the {} bound",
        ferroan_diag::LIVE_EVIDENCE_LOG_BYTES
    )
}

/// One evidence file, read with its bound enforced **before** it allocates: the
/// reader stops one byte past the bound, so an oversized file costs that one byte
/// and nothing more.
///
/// `fs::read` loaded the whole file and only then compared its length, so a
/// region that wrote a gigabyte put a gigabyte in memory before the check that
/// refuses it ran, and the refusal carried no readout under a limit id. This is
/// the shape the harness's other bounded reads already take
/// ([`read_bounded_sdk`], `avatar_live.rs`'s `read_log_limited`).
///
/// The readout carries the file's own length rather than the truncated read's,
/// taken from the open handle, so it describes the same file the bytes came from.
fn read_capped_bytes(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;

    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    let mut observed = file
        .metadata()
        .map(|meta| meta.len())
        .unwrap_or(EVIDENCE_LOG_BYTES + 1);
    let mut bytes: Vec<u8> = Vec::new();
    // `File` implements both `Read` and `Write` and this module imports the
    // latter, so the borrow is named by trait rather than left to resolve.
    Read::by_ref(&mut file)
        .take(EVIDENCE_LOG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > EVIDENCE_LOG_BYTES {
        observed = observed.max(bytes.len() as u64);
        return Err(refuse_evidence_bytes(&path.display().to_string(), observed));
    }
    Ok(bytes)
}

/// One file of the evidence from `start`, bounded **before** it allocates
/// (Q842c): the read takes at most the budget's remaining bytes plus one and
/// refuses past it, so a runaway log is never allocated whole and the refusal
/// leaves its `live.physics-log-bytes` readout. The budget is the caller's and
/// shrinks as files are read, which is what bounds the text
/// [`physics_log_text`] builds rather than each file alone; the cap is a
/// parameter so the oversize refusal runs in the tests on a small file.
///
/// `start` is the byte the read begins at - the length
/// [`snapshot_region_logs`] recorded for the file, or zero for the capture and
/// for a file the snapshot never saw - and only the bytes read from there are
/// charged, so a retained log this start never wrote to costs the budget
/// nothing however large it is. A file that is not there reads as nothing: the
/// snapshot measures it before the start and the region may not have rolled one
/// yet. A file shorter than `start` reads as nothing from the offset - it
/// shrank under the window and what it holds now is not this start's.
fn read_evidence(path: &Path, start: u64, budget: &mut u64) -> Result<Vec<u8>, String> {
    use std::io::{Read, Seek};
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    if start > 0 {
        file.seek(std::io::SeekFrom::Start(start))
            .map_err(|error| format!("could not seek {}: {error}", path.display()))?;
    }
    let mut bytes = Vec::new();
    file.take(budget.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > *budget {
        ferroan_diag::refuse(
            ferroan_diag::LIVE_PHYSICS_LOG_BYTES,
            ferroan_diag::Kind::Hard,
            *budget,
            bytes.len() as u64,
            "physics witness evidence read",
        );
        return Err(format!(
            "{} exceeds {} ({} bytes left of the bound)",
            path.display(),
            ferroan_diag::LIVE_PHYSICS_LOG_BYTES,
            budget
        ));
    }
    *budget -= bytes.len() as u64;
    Ok(bytes)
}

#[cfg(target_os = "linux")]
pub(crate) fn log_contains(path: &Path, needle: &str) -> Result<bool, String> {
    // The same bounded reader the evidence text uses, so a readiness wait cannot
    // load a file the evidence bound would have refused.
    let text = read_capped(path)?;
    // A missing file reads as empty and answers no, as the read this replaced
    // did; the guard keeps an empty needle from answering yes over nothing.
    Ok(!text.is_empty() && text.contains(needle))
}

#[cfg(target_os = "linux")]
pub(crate) fn log_tail(path: &Path, password: &str) -> String {
    log_tail_secrets(path, &[password])
}

#[cfg(target_os = "linux")]
pub(crate) fn log_tail_secrets(path: &Path, passwords: &[&str]) -> String {
    let Ok(text) = read_bounded_text(path, 64 * 1024 * 1024) else {
        return format!("(log unavailable or over 64 MiB at {})", path.display());
    };
    redacted_tail(&text, passwords)
}

#[cfg(target_os = "linux")]
pub(crate) fn require_listen(pid: u32, ip: Ipv4Addr, port: u16) -> Result<(), String> {
    let sockets = process_sockets(pid)?;
    refuse_unspecified(&sockets)?;
    if sockets
        .iter()
        .any(|socket| socket.listening && socket.local == IpAddr::V4(ip) && socket.port == port)
    {
        Ok(())
    } else {
        Err(format!("expected a TCP listen on {ip}:{port}"))
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn require_udp(pid: u32, ip: Ipv4Addr, port: u16) -> Result<(), String> {
    let sockets = process_sockets(pid)?;
    refuse_unspecified(&sockets)?;
    if sockets
        .iter()
        .any(|socket| socket.udp && socket.local == IpAddr::V4(ip) && socket.port == port)
    {
        Ok(())
    } else {
        Err(format!("expected UDP on {ip}:{port}"))
    }
}

#[cfg(target_os = "linux")]
fn refuse_unspecified(sockets: &[ProcSock]) -> Result<(), String> {
    if sockets.iter().any(|socket| socket.local.is_unspecified()) {
        Err("a harness socket is bound to every interface".to_string())
    } else {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn process_sockets(pid: u32) -> Result<Vec<ProcSock>, String> {
    let inodes = socket_inodes(pid)?;
    let mut sockets = Vec::new();
    for name in ["tcp", "tcp6", "udp", "udp6"] {
        let path = PathBuf::from("/proc/net").join(name);
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let udp = name.starts_with("udp");
        for socket in parse_proc_net(&text, udp) {
            if inodes.contains(&socket.inode) {
                sockets.push(socket);
            }
        }
    }
    Ok(sockets)
}

#[cfg(target_os = "linux")]
fn socket_inodes(pid: u32) -> Result<std::collections::HashSet<u64>, String> {
    let dir = PathBuf::from(format!("/proc/{pid}/fd"));
    let mut inodes = std::collections::HashSet::new();
    let entries =
        fs::read_dir(&dir).map_err(|error| format!("could not read {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("could not read {}: {error}", dir.display()))?;
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        let text = target.to_string_lossy();
        if let Some(rest) = text.strip_prefix("socket:[")
            && let Some(number) = rest.strip_suffix(']')
            && let Ok(inode) = number.parse::<u64>()
        {
            inodes.insert(inode);
        }
    }
    Ok(inodes)
}

#[cfg(target_os = "linux")]
fn region_pid_live(pid: u32) -> bool {
    if process_start_time(pid).is_none() {
        return false;
    }
    let Ok(bytes) = fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let args: Vec<_> = bytes.split(|byte| *byte == 0).collect();
    let config = run_dir().join("config");
    args.first().is_some_and(|arg| {
        arg.rsplit(|byte| *byte == b'/').next() == Some(b"OpenSim.Server.RegionServer".as_slice())
    }) && args.windows(2).any(|pair| {
        pair[0] == b"--inidirectory" && pair[1] == config.as_os_str().as_encoded_bytes()
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn process_start_time(pid: u32) -> Option<u64> {
    if pid <= 1 {
        return None;
    }
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_process_start_time(&stat)
}

#[cfg(any(target_os = "linux", test))]
fn parse_process_start_time(stat: &str) -> Option<u64> {
    // The comm field can itself contain spaces and parentheses. Fields after
    // its final ')' begin with state (3); starttime is field 22.
    let (_, fields) = stat.rsplit_once(')')?;
    let mut fields = fields.split_whitespace();
    if matches!(fields.next()?, "Z" | "X") {
        return None;
    }
    fields.nth(18)?.parse().ok()
}

#[cfg(target_os = "linux")]
fn stop_child(child: &mut std::process::Child) {
    // This handle owns a child launched as its process-group leader. Unlike
    // stop_pid (which validates a saved standalone region PID), this cleanup
    // also serves GridServer and ferroan-robust startup failures. An unreaped
    // child PID cannot be reused for an unrelated process.
    if !matches!(child.try_wait(), Ok(None)) {
        return;
    }
    let pid = child.id();
    let _ = crate::signal::signal_group(crate::signal::Signal::Term, pid);
    let started = Instant::now();
    while started.elapsed() < STOP_TIMEOUT {
        match child.try_wait() {
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Ok(Some(_)) | Err(_) => return,
        }
    }
    let _ = crate::signal::signal_group(crate::signal::Signal::Kill, pid);
    // Also target the owned child if signaling its group failed. Preserve its
    // recorded identity if even KILL cannot finish it within this bound.
    let _ = child.kill();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(5) {
        match child.try_wait() {
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Ok(Some(_)) | Err(_) => return,
        }
    }
}

#[cfg(target_os = "linux")]
fn stop_pid(pid: u32) -> Result<(), String> {
    if !region_pid_live(pid) {
        return Ok(());
    }
    let _ = crate::signal::signal_group(crate::signal::Signal::Term, pid);
    let started = Instant::now();
    while region_pid_live(pid) && started.elapsed() < STOP_TIMEOUT {
        thread::sleep(Duration::from_millis(200));
    }
    if region_pid_live(pid) {
        let _ = crate::signal::signal_group(crate::signal::Signal::Kill, pid);
    }
    let started = Instant::now();
    while region_pid_live(pid) && started.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(200));
    }
    if region_pid_live(pid) {
        Err(format!("pid {pid} did not exit"))
    } else {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn generate_password() -> Result<String, String> {
    let mut bytes = [0u8; PASSWORD_BYTES];
    let mut file = File::open("/dev/urandom")
        .map_err(|error| format!("could not read /dev/urandom: {error}"))?;
    std::io::Read::read_exact(&mut file, &mut bytes)
        .map_err(|error| format!("could not read /dev/urandom: {error}"))?;
    Ok(hex_encode(&bytes))
}

fn saved_password(bytes: Vec<u8>) -> Result<String, String> {
    if bytes.len() != PASSWORD_BYTES * 2 || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return Err("the saved harness password is invalid".to_string());
    }
    String::from_utf8(bytes).map_err(|_| "the saved harness password is invalid".to_string())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

#[cfg(target_os = "linux")]
pub(crate) fn write_secret(path: &Path, text: &str) -> Result<(), String> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    file.set_permissions(fs::Permissions::from_mode(0o600))
        .map_err(|error| format!("could not restrict {}: {error}", path.display()))?;
    file.set_len(0)
        .map_err(|error| format!("could not truncate {}: {error}", path.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn require_under_scratch(path: &Path) -> Result<(), String> {
    let scratch = live_root();
    fs::create_dir_all(&scratch)
        .map_err(|error| format!("could not create {}: {error}", scratch.display()))?;
    let scratch = scratch
        .canonicalize()
        .map_err(|error| format!("could not resolve {}: {error}", scratch.display()))?;
    let resolved = if path.exists() {
        path.canonicalize()
            .map_err(|error| format!("could not resolve {}: {error}", path.display()))?
    } else if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        let parent = parent
            .canonicalize()
            .map_err(|error| format!("could not resolve {}: {error}", parent.display()))?;
        let name = path
            .file_name()
            .ok_or_else(|| format!("{} has no file name", path.display()))?;
        parent.join(name)
    } else {
        path.to_path_buf()
    };
    if resolved.starts_with(&scratch) {
        Ok(())
    } else {
        Err(format!(
            "refusing to change {}; the live harness only writes under .scratch/live",
            resolved.display()
        ))
    }
}

#[cfg(target_os = "linux")]
fn file_hash(path: &Path) -> Result<String, String> {
    let output = Command::new("sha256sum")
        .arg(path)
        .output()
        .map_err(|error| format!("could not run sha256sum: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "sha256sum failed for {}\n{}",
            path.display(),
            output_tail(&output)
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.split_whitespace()
        .next()
        .map(str::to_string)
        .filter(|hash| hash.len() == 64)
        .ok_or_else(|| format!("sha256sum returned nothing for {}", path.display()))
}

#[cfg(target_os = "linux")]
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|error| format!("could not run git: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(format!(
            "git {} failed in {}\n{}",
            args.join(" "),
            dir.display(),
            output_tail(&output)
        ))
    }
}

#[cfg(target_os = "linux")]
fn output_tail(output: &Output) -> String {
    let mut text = String::new();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !stderr.is_empty() {
        text.push_str(stderr.trim());
    }
    if !stdout.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(stdout.trim());
    }
    if text.len() > 4000 {
        let mut start = text.len() - 4000;
        while !text.is_char_boundary(start) {
            start += 1;
        }
        text = text[start..].to_string();
    }
    if text.is_empty() {
        format!("exit {}", output.status)
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn owned_child_cleanup_reaps_a_non_region_process_group() {
        use std::os::unix::process::CommandExt;
        let mut child = Command::new("/bin/sleep")
            .arg("60")
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id();
        stop_child(&mut child);
        assert!(child.try_wait().unwrap().is_some());
        assert!(process_start_time(pid).is_none());
        // Repeated cleanup of a reaped handle never signals a reused PID.
        stop_child(&mut child);
    }

    /// The cross leg's witness, driven over a real repository. The override it
    /// writes is an unstaged change to one tracked file, which is the shape
    /// `git status --porcelain` prints with a leading space; a round of this
    /// item ran the real clone and the witness refused it, because the shared
    /// `git` helper trims the whole output and the path landed a column early.
    /// So the first case below is the regression. The rest are what the witness
    /// owes: a staged override reads as the same one change, a second changed
    /// file and an untracked file refuse and name the count, a HEAD left at
    /// another revision refuses naming it, and an ignored build output — which
    /// a published tree carries and the warm path therefore witnesses — is not
    /// drift.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_single_stanza_diff_witness_reads_the_override_it_writes() {
        fn git_at(dir: &Path, args: &[&str]) -> String {
            let output = Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        }
        let dir = ferroan_testkit::TempDir::new("ferroan-live-stanza");
        let src = dir.path().to_path_buf();
        git_at(&src, &["init", "-b", "main"]);
        git_at(&src, &["config", "user.email", "ferroan@example.invalid"]);
        git_at(&src, &["config", "user.name", "Ferroan"]);
        // What the revision ships and what the pin ships: both are one `sdk`
        // stanza, so `require_sdk_shape` accepts either and the byte comparison
        // is what tells them apart.
        let shipped = b"{\n  \"sdk\": {\n    \"rollForward\": \"latestFeature\",\n    \"version\": \"10.0.400\"\n  }\n}\n".to_vec();
        let stanza = b"{\n  \"sdk\": {\n    \"rollForward\": \"latestMajor\",\n    \"version\": \"10.0.113\"\n  }\n}\n".to_vec();
        fs::write(src.join("global.json"), &shipped).unwrap();
        git_at(&src, &["add", "global.json"]);
        git_at(
            &src,
            &["-c", "commit.gpgsign=false", "commit", "-m", "the revision"],
        );
        let revision = git_at(&src, &["rev-parse", "HEAD"]);
        // The other revision, for the HEAD case below.
        fs::write(src.join("global.json"), &stanza).unwrap();
        git_at(&src, &["add", "global.json"]);
        git_at(
            &src,
            &["-c", "commit.gpgsign=false", "commit", "-m", "another"],
        );
        let other = git_at(&src, &["rev-parse", "HEAD"]);
        git_at(&src, &["checkout", "--quiet", revision.as_str()]);
        // The harness's own order: write the override, then witness it. It is
        // unstaged, which is the case the trimmed status line could not read.
        fs::write(src.join("global.json"), &stanza).unwrap();
        assert_eq!(
            assert_single_stanza_diff(&src, &revision, &stanza),
            Ok(()),
            "the unstaged override must read as the one allowed change"
        );
        // The same override staged reads the same way: the index differs from
        // the revision just as the worktree does.
        git_at(&src, &["add", "global.json"]);
        assert_eq!(
            assert_single_stanza_diff(&src, &revision, &stanza),
            Ok(()),
            "a staged override is the same one change"
        );
        // A second changed file refuses, and names the count.
        fs::write(src.join("other.json"), "{}\n").unwrap();
        let error = assert_single_stanza_diff(&src, &revision, &stanza).unwrap_err();
        assert!(error.contains("in 2 paths"), "{error}");
        fs::remove_file(src.join("other.json")).unwrap();
        // An untracked file refuses too, and an ignored path would not: the
        // published tree's build output is ignored, so it is not drift.
        fs::write(src.join("stray.json"), "{}\n").unwrap();
        let error = assert_single_stanza_diff(&src, &revision, &stanza).unwrap_err();
        assert!(error.contains("in 2 paths"), "{error}");
        fs::remove_file(src.join("stray.json")).unwrap();
        // A HEAD left at another revision refuses before any path is read, and
        // names the revision the clone is actually at.
        git_at(&src, &["checkout", "--quiet", other.as_str()]);
        let error = assert_single_stanza_diff(&src, &revision, &stanza).unwrap_err();
        assert!(error.contains(&other), "{error}");
        // An ignored path is not drift. The warm path witnesses a tree that has
        // already been published, and the revision's own `.gitignore` covers
        // its `bin`, `obj` and `publish` directories, so the path lists have to
        // exclude what git ignores rather than count it.
        git_at(&src, &["checkout", "--quiet", revision.as_str()]);
        fs::write(src.join(".gitignore"), "ignored.json\nbin/\n").unwrap();
        fs::write(src.join("global.json"), &stanza).unwrap();
        git_at(&src, &["add", ".gitignore"]);
        git_at(
            &src,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-m",
                "ignore one path",
            ],
        );
        let head = git_at(&src, &["rev-parse", "HEAD"]);
        fs::write(src.join("ignored.json"), "{}\n").unwrap();
        fs::create_dir_all(src.join("bin")).unwrap();
        fs::write(src.join("bin/out.dll"), b"x").unwrap();
        assert_eq!(
            assert_single_stanza_diff(&src, &head, &stanza),
            Ok(()),
            "an ignored build output is not drift"
        );
    }

    /// The bound and the shape, each refusal pinned. `live.sdk-bytes` caps both
    /// reads of the override — the one out of the pin and the one back from the
    /// clone — and `require_sdk_shape` is what makes the one file the clone may
    /// differ in still a `sdk` stanza; neither had a test, so the refusals are
    /// driven here case by case and every one is compared to the whole message
    /// rather than to a fragment of it. Each shape case carries exactly one
    /// defect, because `require_sdk_shape` reports the first member it fails on
    /// in `rollForward`, `version` order: a case missing both names the first
    /// and would pin the iteration order rather than the message it is there
    /// to pin.
    ///
    /// What is *not* witnessed here is the ordering: that the size is asked for
    /// before the blob is fetched, and that the read stops one byte past the
    /// bound, leaves no trace in a return value, and a test asserting the same
    /// message either way would prove nothing. Those two properties are in the
    /// source and in the bound's own file, and the tests below pin what a
    /// reverted bound would change — the refusal itself, and that an oversized
    /// clone file refuses on the bound rather than on the byte comparison.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_sdk_bound_and_the_stanza_shape_refuse_what_they_advertise() {
        let stanza = b"{\n  \"sdk\": {\n    \"rollForward\": \"latestMajor\",\n    \"version\": \"10.0.113\"\n  }\n}\n"
            .to_vec();
        let length = SDK_BYTES + 904;

        // The shape: the pin's stanza passes, and every way of not being one
        // refuses with the message it carries.
        assert_eq!(require_sdk_shape(&stanza), Ok(()));
        for (bytes, expected) in [
            (b"{ not json".to_vec(), "is not JSON"),
            (b"[]".to_vec(), "is not a JSON object"),
            (
                br#"{"sdk":{"rollForward":"a","version":"b"},"extra":1}"#.to_vec(),
                "has 2 top-level members",
            ),
            (br#"{"sdk":"latestMajor"}"#.to_vec(), "has no `sdk` object"),
            (
                br#"{"sdk":{"rollForward":7,"version":"b"}}"#.to_vec(),
                "has no string `rollForward`",
            ),
            (
                br#"{"sdk":{"rollForward":"","version":"b"}}"#.to_vec(),
                "`rollForward` is empty",
            ),
            (
                br#"{"sdk":{"rollForward":"a"}}"#.to_vec(),
                "has no string `version`",
            ),
            (
                br#"{"sdk":{"rollForward":"a","version":""}}"#.to_vec(),
                "`version` is empty",
            ),
        ] {
            let error = require_sdk_shape(&bytes).unwrap_err();
            assert!(
                error.contains(expected),
                "{error} does not carry {expected:?}"
            );
        }

        // The read back from the clone: exactly at the bound is read, one byte
        // past it refuses, and the refusal names the file's own length rather
        // than the truncated read's.
        let dir = ferroan_testkit::TempDir::new("ferroan-live-sdk-bytes");
        let exact = dir.path().join("exact.json");
        fs::write(&exact, vec![b' '; SDK_BYTES as usize]).unwrap();
        assert_eq!(
            read_bounded_sdk(&exact).unwrap().len(),
            SDK_BYTES as usize,
            "a file exactly at the bound is read"
        );
        let big = dir.path().join("big.json");
        fs::write(&big, vec![b' '; length as usize]).unwrap();
        assert_eq!(
            read_bounded_sdk(&big).unwrap_err(),
            format!(
                "{} is {length} bytes, past the live.sdk-bytes bound",
                big.display()
            )
        );

        // A repository to build the two clone cases over: the revision ships
        // the stanza, and the worktree then holds an oversized file as its only
        // difference.
        let repo_dir = ferroan_testkit::TempDir::new("ferroan-live-sdk-stanza");
        let src = repo_dir.path().to_path_buf();
        let at = |args: &[&str]| git(&src, args).unwrap();
        at(&["init", "-b", "main"]);
        at(&["config", "user.email", "ferroan@example.invalid"]);
        at(&["config", "user.name", "Ferroan"]);
        fs::write(src.join("global.json"), &stanza).unwrap();
        at(&["add", "global.json"]);
        at(&["-c", "commit.gpgsign=false", "commit", "-m", "the revision"]);
        let revision = at(&["rev-parse", "HEAD"]);
        fs::write(src.join("global.json"), vec![b' '; length as usize]).unwrap();
        let held = src.join("global.json");
        assert_eq!(
            assert_single_stanza_diff(&src, &revision, &stanza).unwrap_err(),
            format!(
                "{} is {length} bytes, past the live.sdk-bytes bound",
                held.display()
            ),
            "an oversized clone file refuses on the bound, not on the byte comparison"
        );

        // The read out of the pin. The reference carries one commit with no
        // `global.json`, one with the stanza and one with an oversized file, so
        // the fall-through, the read and the refusal are all witnessed over real
        // objects.
        let pin_dir = ferroan_testkit::TempDir::new("ferroan-live-sdk-pin");
        let reference = pin_dir.path().to_path_buf();
        let pin_at = |args: &[&str]| git(&reference, args).unwrap();
        pin_at(&["init", "-b", "main"]);
        pin_at(&["config", "user.email", "ferroan@example.invalid"]);
        pin_at(&["config", "user.name", "Ferroan"]);
        fs::write(reference.join("README.md"), "the pin\n").unwrap();
        pin_at(&["add", "README.md"]);
        pin_at(&[
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "no global.json",
        ]);
        let absent = pin_at(&["rev-parse", "HEAD"]);
        fs::write(reference.join("global.json"), &stanza).unwrap();
        pin_at(&["add", "global.json"]);
        pin_at(&["-c", "commit.gpgsign=false", "commit", "-m", "the stanza"]);
        let pin = pin_at(&["rev-parse", "HEAD"]);
        assert_eq!(
            pin_sdk_stanza(&reference, &pin).unwrap(),
            stanza,
            "a revision carrying the stanza reads it"
        );
        fs::write(reference.join("global.json"), vec![b' '; length as usize]).unwrap();
        pin_at(&["add", "global.json"]);
        pin_at(&["-c", "commit.gpgsign=false", "commit", "-m", "oversized"]);
        let oversized = pin_at(&["rev-parse", "HEAD"]);
        assert_eq!(
            pin_sdk_stanza(&reference, &oversized).unwrap_err(),
            format!(
                "{}:global.json is {length} bytes, past the live.sdk-bytes bound",
                reference.display()
            )
        );
        // A revision without the file still reports that, with git's own tail:
        // the size probe failing is not the bound, and the precise error the
        // fall-through keeps is what an operator reads.
        let error = pin_sdk_stanza(&reference, &absent).unwrap_err();
        assert!(
            error.starts_with(&format!(
                "{} has no global.json at {absent}",
                reference.display()
            )),
            "{error}"
        );
    }

    #[test]
    fn tranquillity_publish_environment_has_no_github_env() {
        let mut command = Command::new("true");
        command.env("GITHUB_ENV", "/runner/set_env");
        configure_dotnet_publish(&mut command);
        let mut saw_github_env = false;
        let mut saw_telemetry = false;
        let mut saw_nologo = false;
        let mut saw_node_reuse = false;
        for (key, value) in command.get_envs() {
            if key == "GITHUB_ENV" {
                saw_github_env = true;
                assert!(value.is_none());
            } else if key == "DOTNET_CLI_TELEMETRY_OPTOUT" {
                saw_telemetry = value == Some(std::ffi::OsStr::new("1"));
            } else if key == "DOTNET_NOLOGO" {
                saw_nologo = value == Some(std::ffi::OsStr::new("1"));
            } else if key == "MSBUILDDISABLENODEREUSE" {
                saw_node_reuse = value == Some(std::ffi::OsStr::new("1"));
            }
        }
        assert!(saw_github_env);
        assert!(saw_telemetry);
        assert!(saw_nologo);
        assert!(saw_node_reuse);
        assert!(
            tranquillity_publish_properties().contains(&"-p:NBGV_SetCloudBuildVersionVars=false")
        );
    }

    #[test]
    fn cargo_artifact_selects_the_built_binary_in_a_custom_target_directory() {
        let messages = br#"{"reason":"compiler-artifact","target":{"name":"ferroan-robust","kind":["lib"]},"executable":null}
{"reason":"compiler-artifact","target":{"name":"ferroan-robust","kind":["bin"]},"executable":"/custom/build/debug/ferroan-robust"}
{"reason":"build-finished","success":true}
"#;
        assert_eq!(
            artifact_executable(messages, "ferroan-robust").unwrap(),
            PathBuf::from("/custom/build/debug/ferroan-robust")
        );
        assert!(artifact_executable(messages, "ferroan-region").is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rewriting_a_secret_restricts_existing_permissions_before_writing() {
        use std::os::unix::fs::PermissionsExt;
        let path = repo_root()
            .join(".scratch")
            .join(format!("secret-mode-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "old longer value").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        write_secret(&path, "new").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        fs::remove_file(path).unwrap();
    }

    /// Q153a: the physics evidence gate judges one start, not the folder.
    ///
    /// The pin's region writes `OpenSim.Server.RegionServerYYYYMMDD.log` into
    /// its working directory and keeps it - `Program.cs` 126-128 takes the log
    /// directory from `LOGDIR` or `"."`, and the harness sets no `LOGDIR` on a
    /// native region; `OpenSimLoggingBuilderExtensions.cs` 55-57 names the file
    /// and 81-86 appends it with `RollingInterval.Day` and `shared: true`; and
    /// `prepare_region_cwd` leaves runtime files in place. The tree the harness
    /// normally runs in therefore carries the previous runs' lines beside this
    /// one's. Both directions are driven over a real folder, and each is also
    /// driven with the window emptied so the window is the thing that decides: a
    /// whole-file read refuses a Jolt start that did load the module because an
    /// earlier default run left the ubODE line, and accepts a start that reached
    /// "logins enabled" without loading it because an earlier Jolt run left the
    /// success.
    ///
    /// The region-file lines carry the pin's own shape, because the gate reads
    /// them off disk: `OpenSimLogFileFormatter.cs` 23-28 writes
    /// `<yyyy-MM-dd HH:mm:ss,fff> <level right-padded to five> <message>` for
    /// every entry, so `jolt_log_ok`'s `split_once("sha256 ")` has to find the
    /// hash behind that prefix and not at the start of a line. The capture does
    /// not carry it, because the ready line is not a Serilog entry at all:
    /// `RegionReadyModule.cs` 204 sends it through `MainConsole.Instance.Output`,
    /// and `ConsoleBase.cs` 87-110 writes it to stdout and never to Serilog.
    #[test]
    fn the_physics_evidence_judges_one_start_not_the_folder() {
        const SHA: &str = "3afbf34508d824a2272658b17b8ec58a5b95b3721812972714124ed40ae8aee5";
        /// One entry as `OpenSimLogFileFormatter.cs` 23-28 writes it.
        fn entry(stamp: &str, level: &str, message: &str) -> String {
            format!("{stamp} {level:<5} {message}\n")
        }
        // `JoltScene.cs` 465 logs `Describe()`'s line - built at `JoltNative.cs`
        // 102-106 - at Warning for a build the module has no record of, and 481
        // logs the enabled line at Information. `JoltNative.cs` 248 prints
        // upper-case hex, which the predicate compares against the record's
        // lower-case hash. The two entries below are those two lines in the
        // pin's own shape, timestamps and level padding included.
        let loaded = format!(
            "{}{}",
            entry(
                "2026-12-23 06:41:04,274",
                "WARN",
                &format!(
                    "[JOLT SCENE] joltc for linux-x64: /regions/publish/libjoltc.so sha256 {} {JOLT_UNRECORDED}",
                    SHA.to_ascii_uppercase()
                ),
            ),
            entry("2026-12-23 06:41:04,277", "INFO", JOLT_ENABLED),
        );
        // An earlier default run's library line, `ODEModule.cs` 89.
        let earlier_default = entry(
            "2026-12-23 04:04:51,004",
            "INFO",
            &format!("[ubODE] {ODE_LIBRARY_LINE}: ODE_OPENSIM 0.15"),
        );
        // The capture: stdout, so neither the formatter's prefix nor a Serilog
        // line at all.
        let ready = "INITIALIZATION COMPLETE FOR Ferroan Test - LOGINS ENABLED\n";

        let dir = ferroan_testkit::TempDir::new("ferroan-q153a-jolt-window");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        let retained = cwd.join("OpenSim.Server.RegionServer20261223.log");

        // An earlier default run in the same working directory, then the
        // snapshot a start takes before it spawns.
        fs::write(&retained, &earlier_default).unwrap();
        fs::write(&log, "").unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();

        // This start selects Jolt, and both files move after the snapshot.
        fs::write(&log, ready).unwrap();
        fs::write(&retained, format!("{earlier_default}{loaded}")).unwrap();
        let text = physics_log_text(&log, cwd, &window).unwrap();
        assert!(
            jolt_log_ok(&text, SHA),
            "an earlier run's ubODE line refused a Jolt start that loaded the module: {text}"
        );
        assert!(
            !jolt_log_ok(
                &physics_log_text(&log, cwd, &RegionLogWindow::default()).unwrap(),
                SHA
            ),
            "the same folder read whole still carries the earlier run's ubODE line"
        );

        // The other direction, over a folder whose retained file holds an earlier
        // Jolt run's success and nothing else: a start that logged nothing past
        // the ready line must not be satisfied by it.
        fs::write(&retained, &loaded).unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();
        fs::write(&log, ready).unwrap();
        let text = physics_log_text(&log, cwd, &window).unwrap();
        assert!(
            !jolt_log_ok(&text, SHA),
            "a retained success satisfied a start that loaded no module: {text}"
        );
        assert!(
            jolt_log_ok(
                &physics_log_text(&log, cwd, &RegionLogWindow::default()).unwrap(),
                SHA
            ),
            "the same folder read whole still carries the earlier run's success"
        );

        // A file the snapshot never recorded - the day's roll landing after the
        // start began - is read whole, because every byte in it is new. The
        // earlier day goes back to the ubODE run, so the second assertion says
        // the window held that line back rather than that the folder never held
        // one.
        fs::write(&retained, &earlier_default).unwrap();
        fs::write(&log, ready).unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();
        fs::write(cwd.join("OpenSim.Server.RegionServer20261224.log"), &loaded).unwrap();
        let text = physics_log_text(&log, cwd, &window).unwrap();
        assert!(
            jolt_log_ok(&text, SHA),
            "the rolled file was not read: {text}"
        );
        let whole = physics_log_text(&log, cwd, &RegionLogWindow::default()).unwrap();
        assert!(
            whole.contains("ODE_OPENSIM"),
            "the fixture lost the earlier run's line: {whole}"
        );
        assert!(
            !text.contains("ODE_OPENSIM"),
            "the windowed read let the earlier day in: {text}"
        );
        dir.assert_removed();

        // The same window on the basicphysics gate, through its own entry point.
        // The line is the pin's: `RegionModulesControllerPlugin.cs` 397 logs the
        // scene name and the module's own `Name` (`BasicPhysicsScene.cs` 57) at
        // Debug, and the file sink takes Debug
        // (`OpenSimLoggingBuilderExtensions.cs` 81-86), so it is in the region's
        // file and not in the capture. A retained one must not satisfy a start
        // that logged none, and this start's own line appended after the
        // snapshot must satisfy it.
        let dir = ferroan_testkit::TempDir::new("ferroan-q153a-basic-window");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        let retained = cwd.join("OpenSim.Server.RegionServer20261223.log");
        let scene = |stamp: &str| {
            entry(
                stamp,
                "DEBUG",
                "[REGIONMODULE]: Adding scene Ferroan Test to non-shared module basicphysics",
            )
        };
        fs::write(&retained, scene("2026-12-23 04:04:12,331")).unwrap();
        fs::write(&log, "").unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();
        let error = require_basic_physics(&log, cwd, "Ferroan Test", &window).unwrap_err();
        assert!(error.contains("Ferroan Test"), "{error}");
        assert!(
            require_basic_physics(&log, cwd, "Ferroan Test", &RegionLogWindow::default()).is_ok()
        );
        fs::write(&log, ready).unwrap();
        fs::write(
            &retained,
            format!(
                "{}{}",
                scene("2026-12-23 04:04:12,331"),
                scene("2026-12-23 04:06:30,117")
            ),
        )
        .unwrap();
        require_basic_physics(&log, cwd, "Ferroan Test", &window).unwrap();
        dir.assert_removed();

        // A dated file that shrank under the window - replaced between the
        // snapshot and the read by a roll, a truncate or a redeploy - must
        // contribute nothing to this start rather than slice from a byte index
        // the file no longer has. The clamp at the read is the only thing keeping
        // that slice in range, and the direction that matters is the one a whole
        // read gets wrong: the replacement carries a complete Jolt success, so a
        // read from zero - the whole-folder read the window exists to refuse -
        // hands it to the gate as this start's evidence, while the clamped read
        // hands it nothing.
        let dir = ferroan_testkit::TempDir::new("ferroan-q153a-jolt-shrink");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        let retained = cwd.join("OpenSim.Server.RegionServer20261223.log");

        // An earlier default run and a Jolt start's two lines, then the snapshot
        // that records the length both together reach.
        fs::write(&retained, format!("{earlier_default}{loaded}")).unwrap();
        fs::write(&log, ready).unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();
        let recorded = window.length_of(&retained);

        // Replaced by the two Jolt lines alone: shorter than the recorded length,
        // and still a whole success on its own, so the absence assertion below
        // cannot pass on a fixture that lost the line.
        assert!(
            loaded.len() < recorded,
            "the replacement must be shorter than the snapshot's length: {} < {recorded}",
            loaded.len()
        );
        fs::write(&retained, &loaded).unwrap();

        let read = physics_log_text(&log, cwd, &window);
        assert!(
            read.is_ok(),
            "a dated file that shrank under the window must read and not error: {:?}",
            read.as_ref().err()
        );
        let text = read.unwrap();
        assert!(
            !text.contains(JOLT_ENABLED),
            "the shrunken file's bytes were read as this start's: {text}"
        );
        assert!(
            !jolt_log_ok(&text, SHA),
            "a success in a file that shrank under the window satisfied the gate: {text}"
        );
        assert!(
            jolt_log_ok(
                &physics_log_text(&log, cwd, &RegionLogWindow::default()).unwrap(),
                SHA
            ),
            "the same folder read whole still carries the replaced file's success"
        );
        dir.assert_removed();
    }

    /// Q954: the shipped selection's C# half is read off the log, and the window
    /// is what makes it decisive.
    ///
    /// `Physics::Shipped` writes no `[Startup] physics` key on either side, so a
    /// C# region inherits `physics = ubODE` from the pin's
    /// `RegionServerDefaults.ini` 313 and `ODEModule.Initialise` logs its library
    /// line at `ODEModule.cs` 89. The synthetic shapes below are the three
    /// refusals a looser predicate would pass: the module's own refusal, a start
    /// that selected Jolt instead, and a log carrying nothing but the ready line.
    /// The window is driven over a real folder in both directions the way
    /// [`the_physics_evidence_judges_one_start_not_the_folder`] drives the Jolt
    /// gate, because the same retained file outlives every start in it: an
    /// earlier shipped run's line must not answer for a start that selected Jolt,
    /// a retained Jolt run must not answer for a start that logged no module, and
    /// this start's own line appended after the snapshot must.
    #[test]
    fn the_shipped_selection_is_witnessed_on_the_csharp_side() {
        /// One entry as `OpenSimLogFileFormatter.cs` 23-28 writes it.
        fn entry(stamp: &str, level: &str, message: &str) -> String {
            format!("{stamp} {level:<5} {message}\n")
        }
        // `ODEModule.cs` 89's Information line and 70's refusal, in the pin's own
        // shape. The configuration string carries `ODE_OPENSIM`, which
        // `ODEModule.cs` 67-79 indexes to find the version substring.
        let ode = entry(
            "2026-12-23 04:04:51,004",
            "INFO",
            &format!("[ubODE] {ODE_LIBRARY_LINE}: ODE_OPENSIM 0.15"),
        );
        let refusal = entry("2026-12-23 04:04:51,004", "ERROR", ODE_LIBRARY_REFUSAL);
        let jolt = entry("2026-12-23 06:41:04,277", "INFO", JOLT_ENABLED);
        let ready = "INITIALIZATION COMPLETE FOR home - LOGINS ENABLED\n";

        assert!(
            shipped_physics_log_ok(&ode),
            "the module's own library line is the witness for a shipped start"
        );
        assert!(
            !shipped_physics_log_ok(&format!("{ode}{refusal}")),
            "a start whose module refused its library did not enable it, whatever \
             else the same start logged"
        );
        assert!(
            !shipped_physics_log_ok(&jolt),
            "one start selects one module: a Jolt start is not a shipped one"
        );
        assert!(
            !shipped_physics_log_ok(ready),
            "a region that logged no module made no selection this check can read"
        );
        // The shape one start cannot produce and a leaked window can: both
        // modules' enablement lines in one text. Neither assertion above reaches
        // it, because each of those two texts is missing the other's line and so
        // is refused by the first clause alone. The predicate is written against
        // a text and not against a start, so this is the arm that reddens if
        // [`RegionLogWindow`] ever stops scoping, and the reason it is here is
        // that without it the Jolt clause is untested.
        assert!(
            !shipped_physics_log_ok(&format!("{ode}{jolt}")),
            "a text carrying both modules' enablement witnesses neither"
        );
        // The control, in the other direction: the two predicates are not each
        // other's, so a folder that witnesses one does not witness the other.
        assert!(
            !basic_physics_log_ok(&ode, "home"),
            "the ubODE library line is not basicphysics"
        );
        assert!(
            !jolt_log_ok(
                &ode,
                "3afbf34508d824a2272658b17b8ec58a5b95b3721812972714124ed40ae8aee5"
            ),
            "the ubODE library line is not a Jolt start either"
        );

        let dir = ferroan_testkit::TempDir::new("ferroan-q954-shipped-window");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        let retained = cwd.join("OpenSim.Server.RegionServer20261223.log");
        fs::write(&log, "").unwrap();

        // An earlier shipped run in the same working directory, then the snapshot
        // a start takes before it spawns.
        fs::write(&retained, &ode).unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();

        // This start selected Jolt. The earlier run's line is behind the snapshot
        // and this start's own line is in front of it.
        fs::write(&log, ready).unwrap();
        fs::write(&retained, format!("{ode}{jolt}")).unwrap();
        let text = physics_log_text(&log, cwd, &window).unwrap();
        assert!(
            !shipped_physics_log_ok(&text),
            "an earlier shipped run's line satisfied a start that selected Jolt: {text}"
        );
        assert!(
            require_shipped_physics(&log, cwd, "home", &window).is_err(),
            "the entry point passed the same folder the predicate refused"
        );

        // A retained Jolt run and a start that logged no module of its own.
        fs::write(&retained, &jolt).unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();
        fs::write(&log, ready).unwrap();
        let text = physics_log_text(&log, cwd, &window).unwrap();
        assert!(
            !shipped_physics_log_ok(&text),
            "a retained Jolt start satisfied a start that logged no module: {text}"
        );
        assert!(
            require_shipped_physics(&log, cwd, "home", &window).is_err(),
            "the entry point passed a start with no witness at all"
        );

        // The positive: this start's own line, appended after the snapshot.
        fs::write(&retained, "").unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();
        fs::write(&log, ready).unwrap();
        fs::write(&retained, &ode).unwrap();
        let text = physics_log_text(&log, cwd, &window).unwrap();
        assert!(
            shipped_physics_log_ok(&text),
            "this start's own library line did not satisfy the gate: {text}"
        );
        require_shipped_physics(&log, cwd, "home", &window)
            .unwrap_or_else(|error| panic!("the gate refused a start it witnesses: {error}"));
        dir.assert_removed();
    }

    /// Q954: a containerized C# region writes its Serilog file under `LOGDIR`, so
    /// the shipped gate has to read that folder or the process capture alone --
    /// and the capture's console form of the module's line is not the spelling
    /// [`ODE_MODULE_LINE`] asks for, so a healthy containerized neighbour refused
    /// its own start.
    ///
    /// The two renderings below are this worktree's own retained rerun and not
    /// invented ones: `.scratch/logs/rerun/cs-serilog.log` 842 is the region's
    /// Serilog file and `.scratch/logs/rerun/cs-region.log` 137 is the process
    /// capture, both at 04:01:32,837, one event written two ways. The file writes
    /// `[ubODE] <message>` and the capture's console form writes
    /// `[ubODE]: <message>`, so the module's own prefix -- the part that ties the
    /// line to `ODEModule.cs` 89 rather than to a bare substring -- is a prefix of
    /// one rendering and not of the other.
    ///
    /// The folder is read and the predicate is left alone, which is why the
    /// review's second remedy was not taken: teaching the predicate the console
    /// spelling would leave [`JOLT_ENABLED`] -- `[JOLT SCENE] enabled (physics =
    /// Jolt).`, the same `[JOLT SCENE] ` prefix -- failing the same way on a
    /// containerized C# Jolt region, because [`jolt_log_ok`] reads the same
    /// capture. Reading the mounted file fixes all three gates at once and keeps
    /// one spelling per gate. [`basic_physics_log_ok`] already survives both, its
    /// two tests being bracket-free, and it is not changed.
    ///
    /// The layout is the container's: a working directory holding the capture, and
    /// beside it the `docker-log/<container>` folder that is mounted at
    /// `/app/logdata`. The capture is inside [`physics_log_dirs`]'s reach and the
    /// mounted folder is not, which is the whole of the defect; the three phases
    /// below are the pass the folder buys, the window still scoping it, and the
    /// budget still charging it.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_docker_region_s_mounted_log_answers_for_the_start_the_capture_refuses() {
        /// One entry as `OpenSimLogFileFormatter.cs` 23-28 writes it: the stamp,
        /// the level right-padded to five, then the message.
        fn entry(stamp: &str, level: &str, message: &str) -> String {
            format!("{stamp} {level:<5} {message}\n")
        }
        const STAMP: &str = "2027-01-01 04:01:32,837";
        // The two messages, read out of the two retained files. The file's carries
        // the configuration in quotes, which Serilog's own rendering of the
        // `ODEModule.cs` 89 template puts there and the console's does not.
        const FILE_MESSAGE: &str = "[ubODE] ode library configuration: \"ODE ODE_EXT_no_debug ODE_single_precision ODE_OPENSIM OS0.13.4\"";
        const CONSOLE_MESSAGE: &str = "[ubODE]: ode library configuration: ODE ODE_EXT_no_debug ODE_single_precision ODE_OPENSIM OS0.13.4";
        let file_line = entry(STAMP, "INFO", FILE_MESSAGE);
        let console_line = entry(STAMP, "INFO", CONSOLE_MESSAGE);

        // The defect, stated on the two renderings and not on the gate: the file's
        // answers the predicate and the capture's does not, so a start whose
        // evidence is the capture alone has no witness however healthy it was.
        assert!(
            shipped_physics_log_ok(&file_line),
            "the retained file rendering no longer satisfies the predicate: {file_line}"
        );
        assert!(
            !shipped_physics_log_ok(&console_line),
            "the retained console rendering satisfies the predicate too, so the \
             mounted folder is not what this test is about: {console_line}"
        );
        assert!(
            file_line.contains(ODE_MODULE_LINE) && !console_line.contains(ODE_MODULE_LINE),
            "the two renderings no longer differ on the module's own prefix, so \
             what separates them here is something else: {file_line} / {console_line}"
        );

        let dir = ferroan_testkit::TempDir::new("ferroan-q954-docker-mounted-log");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        // `docker::host_log_dir(name)` is `<root>/docker-log/<name>` (`docker.rs`
        // 1267-1274), `docker_mounts` (`grid.rs` 4897-4916) mounts that host
        // folder at `/app/logdata`, and `docker.rs`'s `launch` points `LOGDIR` at
        // it (870), where `Program.cs` 126-128 takes it. The test stands in for
        // `<root>` with a second temporary folder and keeps the two levels below
        // it, so what is on disk is the container's own shape and not a folder the
        // sweep happens to reach: [`physics_log_dirs`] joins the capture's folder
        // and the working directory, and neither is `mounted`.
        let root = dir.path().join("live-root");
        let mounted = root.join("docker-log").join(crate::docker::NAME_NEIGHBOUR);
        let dated = mounted.join("OpenSim.Server.RegionServer20270101.log");
        fs::create_dir_all(&mounted).unwrap();
        // The capture: this start's own stdout, truncated at the spawn, carrying
        // the console form and the ready line and nothing else. The ready line is
        // not a Serilog entry -- `RegionReadyModule.cs` 204 sends it through
        // `MainConsole.Instance.Output` and `ConsoleBase.cs` 87-110 writes it to
        // stdout only -- so it is in the capture and not in the file, which is why
        // the mounted file carries the module's line alone.
        let capture = format!("{console_line}{READY}\n");
        fs::write(&log, &capture).unwrap();
        let extra = vec![mounted.clone()];
        // Both windows are taken before the container writes anything, the way
        // `start_region_with` takes its snapshot above the launch that calls
        // `docker_mounts`: the folder is there and empty, so nothing is recorded
        // and the file the container writes is read whole from an offset of zero.
        let bare = snapshot_region_logs(&log, cwd, &[]).unwrap();
        let window = snapshot_region_logs(&log, cwd, &extra).unwrap();

        // Phase one, the defect. The container writes its dated file after the
        // snapshot.
        fs::write(&dated, &file_line).unwrap();
        let error = require_shipped_physics(&log, cwd, "Ferroan Test", &bare)
            .expect_err("the capture's console form is not the spelling the gate asks for");
        assert!(
            error.contains(ODE_MODULE_LINE),
            "the refusal does not name the line the mounted folder carries: {error}"
        );
        // The sweep that was told about the folder reads it, and the gate passes on
        // bytes the other sweep never saw.
        require_shipped_physics(&log, cwd, "Ferroan Test", &window).unwrap_or_else(|error| {
            panic!("the mounted file's own rendering did not satisfy the gate: {error}")
        });
        let text = physics_log_text(&log, cwd, &window).expect("both folders read");
        assert!(
            text.contains(FILE_MESSAGE),
            "the mounted folder's bytes did not reach the evidence: {text}"
        );
        // The control, and the reason the pass above is the folder's and not the
        // fixture's: the same two folders read without the extra one hold the
        // capture exactly, and no spelling of the module's line in them.
        let bare_text = physics_log_text(&log, cwd, &bare).expect("the capture reads");
        assert_eq!(
            bare_text, capture,
            "the sweep reached a folder it was not told about"
        );
        assert!(
            !bare_text.contains(ODE_MODULE_LINE),
            "the capture alone carries `{ODE_MODULE_LINE}`, so the gate would have \
             passed without the mounted folder: {bare_text}"
        );

        // Phase two, the window still scopes the folder it was told about.
        // `host_log_dir` outlives the run -- `docker_mounts` creates it and nothing
        // removes it -- so a second start in the same container finds the first
        // one's lines in the same dated file, exactly as the region's own Serilog
        // file does. A snapshot taken now records the length the line above
        // reached, the read begins past it, and a file this start never wrote to
        // contributes nothing: the evidence is the capture alone and the gate
        // refuses. The control is the window taken before the file existed, over
        // the same bytes on disk, which passes -- so the offset is what decides and
        // not the folder.
        let scoped = snapshot_region_logs(&log, cwd, &extra).unwrap();
        assert_eq!(
            scoped.length_of(&dated),
            file_line.len(),
            "the snapshot did not record the mounted file's length"
        );
        let error = require_shipped_physics(&log, cwd, "Ferroan Test", &scoped)
            .expect_err("a previous start's line in the mounted folder answered for this one");
        assert!(
            error.contains(ODE_MODULE_LINE),
            "the refusal does not name the line behind the offset: {error}"
        );
        require_shipped_physics(&log, cwd, "Ferroan Test", &window).unwrap_or_else(|error| {
            panic!("the same bytes under the earlier window refused: {error}")
        });

        // Phase three, the budget still bites. The extra folder's bytes are charged
        // against the same `live.physics-log-bytes` bound as every other file, so
        // the capture's own length leaves nothing for them and the mounted file's
        // first byte refuses through the id; one separator plus the file's own
        // length fits it exactly, and the text is the two contributions and their
        // charged separator.
        let room = capture.len() as u64;
        let error = physics_log_text_within(&log, cwd, &window, room).unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_PHYSICS_LOG_BYTES),
            "the mounted folder's bytes did not refuse through the bound: {error}"
        );
        let text = physics_log_text_within(&log, cwd, &window, room + 1 + file_line.len() as u64)
            .expect("the separator and the file's own bytes fit the budget exactly");
        assert_eq!(text, format!("{capture}\n{file_line}"), "{text}");
        // And the folder the bare window walks holds nothing to charge, so the same
        // capture-only room admits the capture and nothing else.
        let text = physics_log_text_within(&log, cwd, &bare, room).expect("the capture alone fits");
        assert_eq!(text, capture, "{text}");
        dir.assert_removed();
    }

    /// The host's standalone start asks the C# region which engine it started too,
    /// and the arm sits where `grid.rs`'s does.
    ///
    /// Q954's FIX 2. `start_region_with` in `grid.rs` had the shipped arm and
    /// `start_region_with_proxy` here did not, so `live up`, `live record-twice`
    /// and `live assets` - each of which passes `Physics::Shipped` outright - and a
    /// standalone `live run` with no flag were each accepted on no evidence of the
    /// engine at all, while `docs/LIVE.md` said the check reads "every non-Ferroan
    /// start with no flag". `ODEModule.cs` 70 is the case it exists for: the module
    /// logs `[ubODE] Native ode library version not supported` and returns without
    /// reaching `m_Enabled = true` at 90, and the scene still opens and still says
    /// "logins enabled", so the wait above the ready branch is answered by a region
    /// with no physics module loaded.
    ///
    /// What neither of the two tests above drives is the arm: the predicate is
    /// driven over temporary folders and this is a count over the production half,
    /// because `start_region_with_proxy` is Linux-only, refuses to run before
    /// `cargo xtask live build` and spawns the region. The run that does is a
    /// standalone `live run`, `live up`, `live record-twice` or `live assets` on the
    /// host with no flag. The witness is not gated on Linux although the arm it
    /// reads is, for the reason `grid.rs`'s gives: it is a count over this file's
    /// text, so on the two platforms CI also builds it guards the same sentence.
    #[test]
    fn the_standalone_start_asks_which_engine_the_region_started() {
        let source = include_str!("live.rs");
        let (production, _) = source
            .split_once("#[cfg(test)]\nmod tests {")
            .expect("the test module this file is split at");
        let squashed: String = production.chars().filter(|c| !c.is_whitespace()).collect();
        // The whole arm, condition and the three statements together: a mutation
        // that keeps the condition and drops the call, that keeps the call and
        // drops `stop_child` or `tracked.forget()`, or that swaps `is_shipped` for
        // `is_jolt` each moves one of the counts below.
        let arm = "ifphysics.is_shipped()\
                   &&letErr(error)=require_shipped_physics(&log,&publish,\"FerroanTest\",&window)\
                   {stop_child(&mutchild);tracked.forget()?;returnErr(error);}";
        assert_eq!(
            squashed.matches(arm).count(),
            1,
            "the host start no longer asks the C# region it spawned, under one \
             condition and with the child cleaned up on a refusal"
        );
        // The call and not the definition, which the arguments tell apart: a second
        // caller in this file would be a second rule for what a host start owes.
        assert_eq!(
            squashed.matches("require_shipped_physics(&log").count(),
            1,
            "the shipped witness is called from {} places in this file's production \
             half and not one",
            squashed.matches("require_shipped_physics(&log").count()
        );
        assert_eq!(
            squashed.matches("is_shipped()").count(),
            1,
            "the selection is read somewhere this witness does not look, so a start \
             may ask a different question than the one below"
        );
        // The three arms in the order `grid.rs` reads them, inside
        // `start_region_with_proxy` and before the `finish_start` that ends the
        // ready branch. `is_jolt()` appears twice in the production half - the
        // library overlay above the spawn and this gate's neighbour - so the
        // ordering is read off each arm's own text and not off a count.
        let function = squashed
            .find("fnstart_region_with_proxy(")
            .expect("the function the arm is installed in");
        let basic = squashed
            .find("ifphysics.is_basic()&&letErr(error)=require_basic_physics(")
            .expect("the Basic arm this one copies");
        let shipped = squashed
            .find("ifphysics.is_shipped()&&letErr(error)=require_shipped_physics(")
            .expect("the shipped arm");
        let jolt = squashed
            .find("ifphysics.is_jolt()&&letErr(error)=require_jolt_physics(")
            .expect("the Jolt arm");
        let finish = squashed
            .find("letmutstarted=finish_start(")
            .expect("the call that ends the ready branch");
        assert!(
            function < basic && basic < shipped && shipped < jolt && jolt < finish,
            "the shipped witness is no longer inside `start_region_with_proxy`, \
             between the Basic arm it copies and the `finish_start` that ends the \
             ready branch, so it is not the host start's own gate"
        );
        // The window the arm reads comes from the snapshot taken above the spawn,
        // over the published folder and an empty extra list: the host start sets no
        // `LOGDIR`, so `Program.cs` 126-128 takes `"."` and the dated file lands in
        // `publish`, which `physics_log_dirs` reaches as the working directory.
        let snapshot = "letwindow=snapshot_region_logs(&log,&publish,&[])?;";
        assert_eq!(
            squashed.matches(snapshot).count(),
            1,
            "the host start's window is no longer taken above the spawn over the \
             published folder with no extra directory, so the arm reads a window \
             measured somewhere else"
        );
    }

    /// The source that writes the two phrases, read at compile time so a rename
    /// on the region's side reddens here and not only in a live run. The harness
    /// and the region are separate crates and the phrases are their contract, so
    /// each side naming the other's words in a comment is not a binding.
    const POSE_OWNER_SOURCE: &str =
        include_str!("../../crates/ferroan-scene/src/frame/character.rs");

    #[test]
    fn the_pose_owner_witness_is_the_line_the_region_writes() {
        for line in [POSE_OWNER_CHARACTERS, POSE_OWNER_STAND_IN] {
            assert!(
                POSE_OWNER_SOURCE.contains(line),
                "the region's `PoseOwner::log_resolved` no longer writes `{line}`, so \
                 every Ferroan run with physics would fail this check"
            );
        }
        assert_eq!(
            POSE_OWNER_SOURCE.matches("[POSE OWNER]").count(),
            2,
            "the region writes one owner line per arm and no other; a third arm would \
             need a third phrase here"
        );
    }

    #[test]
    fn the_pose_owner_check_reads_one_line_and_refuses_the_rest() {
        let characters = format!(
            "ferroan-scene: {POSE_OWNER_CHARACTERS} - the region ini's [Startup] physics is Jolt\n"
        );
        let stand_in = format!(
            "ferroan-scene: {POSE_OWNER_STAND_IN} - the region ini's [Startup] physics is absent or not Jolt\n"
        );
        assert!(
            pose_owner_log_ok(&characters, POSE_OWNER_CHARACTERS),
            "the line a Jolt region writes is the witness for that run"
        );
        assert!(
            pose_owner_log_ok(&stand_in, POSE_OWNER_STAND_IN),
            "the line a run with no physics key writes is the witness for that run"
        );
        assert!(
            !pose_owner_log_ok(&characters, POSE_OWNER_STAND_IN),
            "a run whose ini does not name Jolt cannot be satisfied by the characters line"
        );
        assert!(
            !pose_owner_log_ok(&stand_in, POSE_OWNER_CHARACTERS),
            "a run whose ini names Jolt cannot be satisfied by the stand-in line"
        );
        assert!(
            !pose_owner_log_ok(
                "INITIALIZATION COMPLETE FOR home - LOGINS ENABLED\n",
                POSE_OWNER_STAND_IN
            ),
            "a region that logged no owner at all made no decision this check can read"
        );
        assert!(
            !pose_owner_log_ok(&format!("{characters}{stand_in}"), POSE_OWNER_CHARACTERS),
            "two lines are two answers to one question, and neither is the witness"
        );
        // The mapping the run's own flag decides, read back off the same enum the
        // ini builder reads, so a harness that wrote one key and checked the other
        // cannot pass.
        assert_eq!(
            expected_pose_owner(crate::live_args::Physics::Jolt),
            POSE_OWNER_CHARACTERS
        );
        assert_eq!(
            expected_pose_owner(crate::live_args::Physics::Basic),
            POSE_OWNER_STAND_IN
        );
        assert_eq!(
            expected_pose_owner(crate::live_args::Physics::Shipped),
            POSE_OWNER_CHARACTERS,
            "a run with no `--physics` flag still reads the region's ini, whose `physics` key \
             the pin's shipped master answers as ubODE and which Q924 put among the collision \
             engines, so the constant says what the region would log rather than what the \
             harness asked for"
        );
    }

    /// Q830: the function the gate calls, driven over a log file on disk and not
    /// over a hand-written string. The truth table above is the predicate's; this
    /// is the refusal a run actually gets, and the sentence it carries, which is
    /// what an operator reads when a Ferroan run fails for want of the line.
    #[test]
    fn the_pose_owner_check_refuses_a_run_whose_log_names_the_other_owner() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q830-pose-owner");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        let ready = "INITIALIZATION COMPLETE FOR Ferroan Test - LOGINS ENABLED\n";
        let characters = format!(
            "2026-12-26 22:26:16,495 INFO  ferroan-scene: {POSE_OWNER_CHARACTERS} - the region ini's [Startup] physics is Jolt\n"
        );
        let stand_in = format!(
            "2026-12-26 22:26:16,495 INFO  ferroan-scene: {POSE_OWNER_STAND_IN} - the region ini's [Startup] physics is absent or not Jolt\n"
        );

        // The offset the gate exists for: a run whose ini names Jolt, and whose
        // region logged the stand-in instead.
        fs::write(&log, format!("{ready}{stand_in}")).unwrap();
        let error =
            require_pose_owner(&log, "Ferroan Test", POSE_OWNER_CHARACTERS, "the run's ini")
                .expect_err("a run whose ini names Jolt cannot be satisfied by the stand-in line");
        assert!(
            error.contains("only `") && error.contains(POSE_OWNER_STAND_IN),
            "the refusal does not name the owner the log carried: {error}"
        );
        assert!(
            error.contains(POSE_OWNER_CHARACTERS),
            "the refusal does not name the owner the run's ini resolves to: {error}"
        );

        // The same reader accepts the line the region really wrote, so the refusal
        // above is an offset and not a check that fails every log.
        fs::write(&log, format!("{ready}{characters}")).unwrap();
        require_pose_owner(&log, "Ferroan Test", POSE_OWNER_CHARACTERS, "the run's ini")
            .expect("the line the region wrote is the witness for that run");

        // A start that logged no owner at all made no decision to read.
        fs::write(&log, ready).unwrap();
        let error = require_pose_owner(&log, "Ferroan Test", POSE_OWNER_STAND_IN, "the run's ini")
            .expect_err("a start that logged no owner is not a witness");
        assert!(error.contains("neither owner"), "{error}");

        // Two answers to one question are no answer, and the sentence says which.
        fs::write(&log, format!("{characters}{stand_in}")).unwrap();
        let error =
            require_pose_owner(&log, "Ferroan Test", POSE_OWNER_CHARACTERS, "the run's ini")
                .expect_err("two owners are two answers to one question");
        assert!(error.contains("both owners"), "{error}");
    }

    /// Q830: the negative check the independent review ran. An empty process
    /// capture beside a Serilog file that holds the characters line is the state a
    /// Ferroan region leaves when it wrote its module lines to its own file and
    /// nothing to stdout, and the sibling search read it as a witness.
    ///
    /// The second half of the test is what makes the first one bite: the same two
    /// files, read the way [`physics_log_text`] reads them, *do* hold the line, so
    /// an implementation that searched siblings again would answer `Ok` here and
    /// this test would fail rather than merely stop proving anything.
    #[test]
    fn the_pose_owner_witness_does_not_read_a_sibling_log() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q830-pose-owner-sibling");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        let characters = format!(
            "2026-12-26 22:26:16,495 INFO  ferroan-scene: {POSE_OWNER_CHARACTERS} - the region ini's [Startup] physics is Jolt\n"
        );
        // Empty: this start wrote nothing to its own capture. The window is taken
        // here, before the sibling exists, which is the order a real start runs in
        // and what makes the sibling's whole content count as appended.
        fs::write(&log, "").unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();
        let sibling = cwd.join("OpenSim.Server.RegionServer20261226.log");
        fs::write(&sibling, &characters).unwrap();

        let error = require_pose_owner(
            &log,
            "Ferroan Test",
            POSE_OWNER_CHARACTERS,
            "the physics course, whatever its ini",
        )
        .expect_err("an empty capture witnessed no owner, whatever a file beside it says");
        assert!(error.contains("neither owner"), "{error}");

        // The same files through the sibling search, which is what the gate used to
        // hand this witness. It finds the line, and that is why the search has to
        // stay off this read.
        let joined = physics_log_text(&log, cwd, &window).expect("the sibling reads");
        assert!(
            joined.contains(POSE_OWNER_CHARACTERS),
            "the sibling search is supposed to see the line, so the refusal above is an \
             offset and not two files that hold no witness at all"
        );
    }

    /// Q830: the evidence bound `docs/limits/live.evidence-log-bytes.md`
    /// advertises, over one file exactly at it and one file past it.
    /// `docs/LIMITS.md` asks every bound to leave a readout under a stable id, and
    /// this is the only test in the harness that reads one back for this reader.
    ///
    /// Every file is sparse: the bound is 32 MiB and a test that wrote it would
    /// spend the disk to prove a length comparison. What the test witnesses is the
    /// refusal and the length it reports - the file's own, and not the truncated
    /// read's - and that it leaves one readout behind.
    ///
    /// The readout is a delta and not an absolute: the counter is process-global
    /// and libtest runs a crate's tests on several threads.
    #[test]
    fn the_evidence_bound_refuses_past_itself_and_leaves_a_readout() {
        fn refusals() -> u64 {
            let row = concat!(
                "ferroan_limit_hits_total{limit=\"live.evidence-log-bytes\",",
                "action=\"refuse\"} "
            );
            ferroan_diag::metrics()
                .lines()
                .find_map(|line| line.strip_prefix(row))
                .and_then(|count| count.trim().parse().ok())
                .unwrap_or(0)
        }

        let before = refusals();
        let dir = ferroan_testkit::TempDir::new("ferroan-live-evidence-bytes");
        let sparse = |name: &str, len: u64| {
            let path = dir.path().join(name);
            fs::File::create(&path).unwrap().set_len(len).unwrap();
            path
        };

        let exact = sparse("at-the-bound.log", EVIDENCE_LOG_BYTES);
        assert_eq!(
            read_capped(&exact).unwrap().len(),
            EVIDENCE_LOG_BYTES as usize,
            "a file exactly at the bound is read"
        );

        // Four times the bound, so the reported length cannot be the truncated
        // read's: `take` stops at bound plus one, and the refusal still says the
        // file holds four times that.
        let big = sparse("past-the-bound.log", EVIDENCE_LOG_BYTES * 4);
        let error = read_capped(&big).expect_err("four times the bound is past it");
        assert_eq!(
            error,
            format!(
                "{} holds {} bytes, past the live.evidence-log-bytes bound",
                big.display(),
                EVIDENCE_LOG_BYTES * 4
            )
        );

        assert_eq!(
            refusals() - before,
            1,
            "the file past the bound left one readout and nothing else did"
        );
    }

    /// Q842c: the harness holds the region's witness line as a literal because
    /// the constant that emits it is `pub(crate)` in `ferroan-scene`, which this
    /// crate links but cannot name, the way [`JOLT_ENABLED`] holds the pin's.
    /// This reads the constant out of the source at compile time, so
    /// a reword in either tree reddens a test here rather than the next live
    /// run. The region's tree carries the other half:
    /// `the_jolt_line_is_what_the_harness_reads` in `frame/tests/character.rs`
    /// opens a frame through each door and requires the emitted bytes to carry
    /// the region's own constant - the one this test pins to the literal - so
    /// it stays green across a reword and catches a line that stops being
    /// emitted or is emitted on the wrong door.
    #[test]
    fn ferroan_jolt_selection_matches_the_region() {
        const REGION: &str = include_str!("../../crates/ferroan-scene/src/frame/character.rs");
        let (_, rest) = REGION
            .split_once("JOLT_SELECTION_LINE: &str =")
            .expect("the region's pose-owner module carries the constant");
        let literal = rest
            .split('"')
            .nth(1)
            .expect("its value is a string literal");
        assert_eq!(literal, FERROAN_JOLT_SELECTION);
    }

    /// The log a near-miss region leaves: `ferroan-physics`' not-Jolt warning
    /// for the value `jolt` and nothing else, the shape every start whose ini
    /// does not carry the exact `Jolt` produces. The gate reads no warning -
    /// the refusal of this shape is the missing selection line - and the copy
    /// is tied to the emitter's source by
    /// `the_near_miss_log_is_the_emitter_s_own_line` below.
    const FERROAN_NEAR_MISS_LOG: &str = "[Startup] physics = \"jolt\" is not Jolt; running Jolt.\n";

    /// Q842c: the Ferroan witness. The third case is the stand-in's own log: a
    /// region whose ini asked for a near-miss value stays on the stand-in and
    /// logs the not-Jolt warning instead of the selection, so the refusal is
    /// the missing line. That is a shape a real run leaves - every start whose
    /// ini does not carry the exact `Jolt` logs the warning - and it reddens a
    /// predicate loosened to any `[Startup] physics` line or to the word `Jolt`
    /// alone, which the first two cases do not catch.
    ///
    /// The fourth case is this fix's own (Q842c): the witness reads the process
    /// capture alone, so a region-server file in the same folder that holds the
    /// selection line answers for nothing. That is the shape the review
    /// reproduced - an empty capture plus a matching side log - which the sweep
    /// of [`physics_log_text`] passed, and the last assertion is what shows the
    /// two paths really differ rather than the case passing for another reason.
    #[test]
    fn the_ferroan_witness_reads_one_start_and_refuses_a_near_miss() {
        assert!(
            ferroan_jolt_log_ok(&format!("noise\n{FERROAN_JOLT_SELECTION}\n")),
            "a start that logged the witness was refused"
        );
        assert!(
            !ferroan_jolt_log_ok("INITIALIZATION COMPLETE FOR Ferroan Test - LOGINS ENABLED\n"),
            "a start that logged nothing satisfied the witness"
        );
        assert!(
            !ferroan_jolt_log_ok(FERROAN_NEAR_MISS_LOG),
            "a near-miss region's log was read as a pass"
        );

        let dir = ferroan_testkit::TempDir::new("ferroan-q842c-jolt-witness");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        fs::write(&log, "").unwrap();
        let error = require_ferroan_jolt_physics(&log, "Ferroan Test").unwrap_err();
        assert!(error.contains("Ferroan Test"), "{error}");

        // The region's own Serilog file carries the line and the process capture
        // is empty: evidence from a different log, refused by the capture alone.
        let side = cwd.join("OpenSim.Server.RegionServer20261226.log");
        fs::write(&side, format!("{FERROAN_JOLT_SELECTION}\n")).unwrap();
        let error = require_ferroan_jolt_physics(&log, "Ferroan Test").unwrap_err();
        assert!(error.contains("Ferroan Test"), "{error}");
        assert!(
            physics_log_text(&log, cwd, &RegionLogWindow::default())
                .unwrap()
                .contains(FERROAN_JOLT_SELECTION),
            "the sweep the witness no longer uses would have read the side log"
        );

        fs::write(&log, format!("{FERROAN_JOLT_SELECTION}\n")).unwrap();
        require_ferroan_jolt_physics(&log, "Ferroan Test").unwrap();
        dir.assert_removed();
    }

    /// Q842c's other half of the fix: the evidence read is bounded before it
    /// allocates and refuses through its own limit id, and the bound is on the
    /// whole evidence rather than on one file, because the witness concatenates
    /// the capture and every matching region log. The production cap is the
    /// 32 MiB `docs/limits/live.physics-log-bytes.md` documents, which this test
    /// does not write; the bound itself runs on small files with small budgets,
    /// the way `experience_live.rs`'s capture cap does.
    #[test]
    fn the_evidence_read_is_bounded_before_it_allocates_and_names_its_limit() {
        assert_eq!(
            PHYSICS_LOG_BYTES,
            32 * 1024 * 1024,
            "docs/limits/live.physics-log-bytes.md says 32 MiB"
        );
        let dir = ferroan_testkit::TempDir::new("ferroan-q842c-evidence-cap");
        let log = dir.path().join("region.log");
        fs::write(&log, b"0123456789").unwrap();
        let mut budget = 10;
        assert_eq!(read_evidence(&log, 0, &mut budget).unwrap(), b"0123456789");
        assert_eq!(budget, 0, "the read charged what it took");

        let mut budget = 9;
        let error = read_evidence(&log, 0, &mut budget).unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_PHYSICS_LOG_BYTES),
            "{error}"
        );

        // The window's offset (Q842c's second FIX): the bytes before it are an
        // earlier start's, neither read nor charged, and an offset at or past
        // the end - the file shrank under the window - reads as nothing.
        let mut budget = 10;
        assert_eq!(read_evidence(&log, 6, &mut budget).unwrap(), b"6789");
        assert_eq!(budget, 6, "only the four bytes from the offset are charged");
        let mut budget = 10;
        assert!(read_evidence(&log, 10, &mut budget).unwrap().is_empty());
        assert!(read_evidence(&log, 11, &mut budget).unwrap().is_empty());
        assert_eq!(budget, 10, "an empty read charges nothing");

        // Two files that each fit alone do not fit the evidence together: the
        // second read is the one that stops the witness.
        let side = dir.path().join("OpenSim.Server.RegionServer20261226.log");
        fs::write(&side, b"abcdefghij").unwrap();
        let mut budget = 12;
        assert!(read_evidence(&log, 0, &mut budget).is_ok());
        assert!(read_evidence(&side, 0, &mut budget).is_err());

        // A file the snapshot measured and the region never rolled reads as
        // nothing and charges nothing.
        let mut budget = 4;
        assert!(read_evidence(&dir.path().join("absent.log"), 0, &mut budget).is_ok());
        assert_eq!(budget, 4);
        dir.assert_removed();
    }

    /// Q937's bounds walk reached `texture_bytes` on the walk's own path: the
    /// pin's `rainbow.j2c` is outside input like every other read of the pin,
    /// and `fs::read` loaded the whole file and only then compared its length,
    /// so an oversized clone cost an allocation of its own size before the
    /// refusal ran and that refusal carried no readout. The read now charges as
    /// it goes. The production cap is the 2 MiB
    /// `docs/limits/live.texture-file-bytes.md` documents and this test does not
    /// write it; the bound itself runs on small files, the way the physics
    /// evidence cap does, and the one oversize case runs on the production cap
    /// against a sparse file four times it.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_walk_s_texture_read_is_bounded_before_it_allocates_and_names_its_limit() {
        assert_eq!(
            TEXTURE_FILE_BYTES,
            2 * 1024 * 1024,
            "docs/limits/live.texture-file-bytes.md says 2 MiB"
        );
        let id = ferroan_diag::LIVE_TEXTURE_FILE_BYTES;
        assert_eq!(id, "live.texture-file-bytes");
        // The readout is a delta and not an absolute: the counter is
        // process-global and libtest runs a crate's tests on several threads.
        fn refusals() -> u64 {
            let id = ferroan_diag::LIVE_TEXTURE_FILE_BYTES;
            let row = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
            ferroan_diag::metrics()
                .lines()
                .find_map(|line| line.strip_prefix(&row))
                .and_then(|count| count.trim().parse().ok())
                .unwrap_or(0)
        }

        let dir = ferroan_testkit::TempDir::new("ferroan-q937-texture-cap");
        // The pin's two marker bytes and two more, under a cap of eight.
        let codestream = dir.path().join("rainbow.j2c");
        fs::write(&codestream, [0xff, 0x4f, b'a', b'b']).unwrap();
        assert_eq!(
            read_texture(&codestream, 8, id).unwrap(),
            [0xff, 0x4f, b'a', b'b']
        );

        // Both marker refusals, and the two lengths that cannot carry a marker.
        for (name, bytes) in [
            ("one.j2c", vec![0xff]),
            ("empty.j2c", Vec::new()),
            ("wrong.j2c", vec![0x4f, 0xff, b'a', b'b']),
        ] {
            let path = dir.path().join(name);
            fs::write(&path, &bytes).unwrap();
            let error = read_texture(&path, 8, id).unwrap_err();
            assert_eq!(
                error,
                format!("{} is not a JPEG 2000 codestream", path.display())
            );
        }

        // An absent file is the harness's own no-reference-checkout case and
        // reads as a refusal naming the open and not as an empty codestream.
        let error = read_texture(&dir.path().join("absent.j2c"), 8, id).unwrap_err();
        assert!(error.contains("could not open"), "{error}");

        // Past the bound on the production cap. The file is sparse, so four
        // times the bound costs no disk, and the read stops at the bound plus
        // one chunk, so the refusal names the id and the bound rather than the
        // file's whole length and leaves its readout under the id.
        let big = dir.path().join("huge.j2c");
        fs::File::create(&big)
            .unwrap()
            .set_len(TEXTURE_FILE_BYTES * 4)
            .unwrap();
        let before = refusals();
        let error = read_texture(&big, TEXTURE_FILE_BYTES, id).expect_err("four times the bound");
        assert!(
            error.contains(id) && error.contains(&TEXTURE_FILE_BYTES.to_string()),
            "{error}"
        );
        assert_eq!(
            refusals(),
            before + 1,
            "the refusal left a readout under its own id"
        );
        dir.assert_removed();
    }

    /// Q842c's second FIX, the review's own reproduction in miniature: two
    /// unchanged region logs far larger than the budget's remainder and a fresh
    /// 21-byte capture carrying the witness line. Reading each file whole and
    /// slicing after - the shape the review reproduced with two unchanged
    /// 16 MiB logs and a 21-byte capture - charges the old bytes against the
    /// start and refuses it with `live.physics-log-bytes` although this start's
    /// evidence is the 21 bytes. The read now begins at the snapshot's length,
    /// so the unchanged files charge nothing, the bytes a file did append are
    /// read and charged, and an append that outgrows the budget still refuses.
    #[test]
    fn retained_logs_the_window_measured_cannot_refuse_a_small_start() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q842c-retained-logs");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        // The review's capture: 21 bytes carrying the scene name, and the
        // whole of this start's evidence while both files stand still.
        let capture = "basicphysics/Example\n";
        assert_eq!(capture.len(), 21, "the review's 21-byte capture");
        fs::write(&log, capture).unwrap();
        // Two unchanged logs of 40 bytes of an earlier start each - together
        // more than twice the 32-byte budget below, so a whole read refuses.
        let old = "0123456789".repeat(4);
        assert_eq!(old.len(), 40);
        let first = cwd.join("OpenSim.Server.RegionServer20261225.log");
        let second = cwd.join("OpenSim.Server.RegionServer20261226.log");
        fs::write(&first, &old).unwrap();
        fs::write(&second, &old).unwrap();
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();

        // Unchanged: nothing appended, nothing charged, nothing refused.
        let text = physics_log_text_within(&log, cwd, &window, 32).unwrap();
        assert_eq!(text, capture, "the old bytes entered the evidence");
        assert!(
            basic_physics_log_ok(&text, "Example"),
            "the start's own line did not reach the gate: {text}"
        );

        // A file that did append gives its bytes to the evidence and charges
        // them, separator included: 21 + 1 + 11 is the whole budget.
        fs::write(&first, format!("{old}this start\n")).unwrap();
        let text = physics_log_text_within(&log, cwd, &window, 33).unwrap();
        assert_eq!(text, format!("{capture}\nthis start\n"), "{text}");
        assert!(
            !text.contains("0123456789"),
            "an earlier start's bytes entered the evidence: {text}"
        );

        // An append that outgrows the budget still refuses, and names the id:
        // 21 bytes of capture leave 11 and the append is 12.
        fs::write(&first, &old).unwrap();
        fs::write(&second, format!("{old}this start!\n")).unwrap();
        let error = physics_log_text_within(&log, cwd, &window, 32).unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_PHYSICS_LOG_BYTES),
            "{error}"
        );
        dir.assert_removed();
    }

    /// Q842c's third FIX: forty empty logs grow nothing, and the separator
    /// between two nonempty contributions is charged like the rest. The shape
    /// the review reproduced pushed a newline for every matching entry, so
    /// forty empty files put forty bytes of evidence into the buffer from zero
    /// input bytes - growth the outside file count alone could drive, past the
    /// 32 MiB bound. An empty suffix now contributes nothing at all, a first
    /// contribution after an empty capture carries no leading separator, and a
    /// budget one byte short of the text refuses through the id rather than
    /// join two files without their separator.
    #[test]
    fn empty_logs_add_no_evidence_and_the_separator_is_charged() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q842c-empty-logs");
        let cwd = dir.path();
        let log = cwd.join("region.log");
        let capture = "INITIALIZATION COMPLETE FOR Ferroan Test - LOGINS ENABLED\n";
        fs::write(&log, capture).unwrap();
        // The count the review reproduced with: forty empty region logs.
        for index in 0..40 {
            let name = format!("OpenSim.Server.RegionServer2026{:04}.log", index);
            fs::write(cwd.join(name), "").unwrap();
        }
        let window = snapshot_region_logs(&log, cwd, &[]).unwrap();

        // The evidence is exactly the capture: forty empty files add forty
        // bytes of nothing under the old shape and none under this one.
        let text = physics_log_text_within(&log, cwd, &window, capture.len() as u64).unwrap();
        assert_eq!(
            text, capture,
            "an empty log's separator entered the evidence"
        );
        assert_eq!(text.len(), capture.len());

        // An empty capture and a first nonempty file: no leading separator,
        // the file's bytes exactly.
        fs::write(&log, "").unwrap();
        fs::write(cwd.join("OpenSim.Server.RegionServer20260000.log"), "x\n").unwrap();
        let text = physics_log_text_within(&log, cwd, &window, 2).unwrap();
        assert_eq!(text, "x\n", "{text}");

        // Two nonempty contributions and the separator between them, charged
        // to the byte: the capture is empty and both files carry two bytes, so
        // 2 + 1 + 2 = 5 fits exactly and 4 refuses the separator through the
        // id. The order `read_dir` gives the two files is not this test's to
        // assume, so the text is matched by length and membership, not exactly.
        fs::write(cwd.join("OpenSim.Server.RegionServer20260001.log"), "y\n").unwrap();
        let text = physics_log_text_within(&log, cwd, &window, 5).unwrap();
        assert_eq!(text.len(), 5, "the separators were not charged: {text}");
        assert!(text.contains("x\n") && text.contains("y\n"), "{text}");
        let error = physics_log_text_within(&log, cwd, &window, 4).unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_PHYSICS_LOG_BYTES),
            "{error}"
        );
        dir.assert_removed();
    }

    /// Q842c's first-pass fix: the near-miss log is `ferroan-physics`' own
    /// warning for that value, and the emitter's constant is private to its
    /// crate, so the copy is tied to its source the way
    /// [`FERROAN_JOLT_SELECTION`] is tied by
    /// `ferroan_jolt_selection_matches_the_region`. A reword of the emitter
    /// reddens this rather than leaving the illustration stale.
    #[test]
    fn the_near_miss_log_is_the_emitter_s_own_line() {
        const PHYSICS: &str = include_str!("../../crates/ferroan-physics/src/jolt_config.rs");
        // The emitter's format string as it stands in the source: the log's
        // value interpolated and the quotes escaped the way the literal writes
        // them.
        let shape = FERROAN_NEAR_MISS_LOG
            .trim_end_matches('\n')
            .replace("jolt", "{value}")
            .replace('"', "\\\"");
        assert!(
            PHYSICS.contains(&shape),
            "ferroan-physics no longer formats the warning the near-miss log copies: {shape}"
        );
    }

    #[test]
    fn the_region_ini_has_the_const_keys_and_the_report_omits_the_password() {
        let standalone = |capture, public_port, private_port, asset_include, physics| {
            region_server_ini(&StandaloneIni {
                regions_dir: Path::new("regions"),
                capture_file: capture,
                public_port,
                private_port,
                password: "0123456789abcdef",
                asset_include,
                http_bind: Ipv4Addr::LOCALHOST,
                physics,
            })
            .unwrap()
        };
        let ini = standalone(
            Some(Path::new("regions/capture-udp.cap")),
            9100,
            9103,
            None,
            Physics::Shipped,
        );
        assert!(ini.contains("BaseURL = http://${Const|BaseHostname}"));
        assert!(ini.contains("CaptureFile = \"regions/capture-udp.cap\""));
        assert!(ini.contains("ServiceProbe = true"));
        let quiet = standalone(None, 9100, 9103, None, Physics::Shipped);
        assert!(!quiet.contains("CaptureFile"));
        assert!(quiet.contains("ServiceProbe = true"));
        let pointed = standalone(
            None,
            9100,
            9103,
            Some(Path::new("regions/AssetOverride.ini")),
            Physics::Shipped,
        );
        assert!(pointed.contains("Include-Asset = \"regions/AssetOverride.ini\""));
        assert!(
            pointed.find("Include-Architecture").unwrap() < pointed.find("Include-Asset").unwrap()
        );
        assert!(ini.contains("PrivURL = ${Const|BaseURL}"));
        assert!(ini.contains("PrivatePort = \"9103\""));
        assert!(ini.contains("bind_ip_address = \"127.0.0.1\""));
        assert!(ini.contains(ESTATE_OWNER));
        assert!(ini.contains("DefaultEstateOwnerPassword = \"0123456789abcdef\""));
        assert!(ini.contains("regionload_regionsdir = \"regions\""));
        assert!(!ini.contains("physics ="));
        // The pin's own words, `RegionModulesControllerPlugin.cs` 397: the scene
        // name and the module's `Name` (`BasicPhysicsScene.cs` 57) with no quotes
        // around either.
        assert!(basic_physics_log_ok(
            "Adding scene Ferroan Test to non-shared module basicphysics\n",
            "Ferroan Test"
        ));
        assert!(basic_physics_log_ok(
            "physics scene basicphysics/Ferroan Test\n[ubODE] ode library configuration\n",
            "Ferroan Test"
        ));
        assert!(!basic_physics_log_ok(
            "[ubODE] ode library configuration\nAdding scene to module \"basicphysics\"\n",
            "Ferroan Test"
        ));
        assert!(!basic_physics_log_ok("region ready\n", "Ferroan Test"));
        let basic = standalone(None, 9100, 9103, None, Physics::Basic);
        assert!(basic.contains("physics = basicphysics"));
        assert!(basic.find("physics = basicphysics").unwrap() < basic.find("[Network]").unwrap());
        assert!(basic.find("[Startup]").unwrap() < basic.find("physics = basicphysics").unwrap());
        // BasicPhysics carries no meshing key and no `[Jolt]` section, which is
        // what it carried before Q153a: the pin throws on a missing meshing key
        // only when `physics` names Jolt.
        assert!(!basic.contains("meshing"));
        assert!(!basic.contains("[Jolt]"));
        assert!(!basic.contains("AllowUnrecordedNative"));
        // Q153a: the Jolt selection writes both keys the pin reads, in the
        // pin's own casing, inside `[Startup]`, and the key that lets the
        // loader take a library it has no record of.
        let jolt = standalone(None, 9100, 9103, None, Physics::Jolt);
        assert!(jolt.contains("physics = Jolt"));
        assert!(jolt.contains("meshing = Meshmerizer"));
        assert!(jolt.contains("[Jolt]\n    AllowUnrecordedNative = true\n"));
        assert!(!jolt.contains("physics = basicphysics"));
        for key in ["physics = Jolt", "meshing = Meshmerizer"] {
            assert!(
                jolt.find("[Startup]").unwrap() < jolt.find(key).unwrap(),
                "{key}"
            );
            assert!(
                jolt.find(key).unwrap() < jolt.find("[Network]").unwrap(),
                "{key}"
            );
        }
        assert!(jolt.find("meshing = Meshmerizer").unwrap() < jolt.find("[Network]").unwrap());
        // The evidence check, over the two lines the pin logs and the two it
        // must not have logged.
        let sha = "3afbf34508d824a2272658b17b8ec58a5b95b3721812972714124ed40ae8aee5";
        let loaded = format!(
            "[JOLT SCENE] joltc for linux-x64: /regions/publish/libjoltc.so sha256 {upper} {unrecorded}\n[JOLT SCENE] enabled (physics = Jolt).\nINITIALIZATION COMPLETE\n",
            upper = sha.to_ascii_uppercase(),
            unrecorded = JOLT_UNRECORDED,
        );
        assert!(jolt_log_ok(&loaded, sha));
        // The stock package's hash is not the record's, so an overlay that did
        // not land is refused rather than read as a load.
        assert!(!jolt_log_ok(
            &loaded.replace(
                &sha.to_ascii_uppercase(),
                "1ACCF71DC32C4125C161C989AF26D1EDAC9C8361AD7B3DA0EF23B55EC5D43232"
            ),
            sha
        ));
        // The lower-case form the record carries is the same line.
        assert!(jolt_log_ok(
            &loaded.replace(&sha.to_ascii_uppercase(), sha),
            sha
        ));
        // A region that threw on meshing, one that ran ubODE, and one that
        // loaded a recorded build are each not this.
        assert!(!jolt_log_ok(
            &format!("[JOLT SCENE] {JOLT_MESHING_REFUSAL}\n"),
            sha
        ));
        assert!(!jolt_log_ok(
            &format!("{loaded}[ubODE] {ODE_LIBRARY_LINE}\n"),
            sha
        ));
        assert!(!jolt_log_ok(
            &loaded.replace(
                JOLT_UNRECORDED,
                "(stock JoltPhysics.Native 1.3.0; one job pool)"
            ),
            sha
        ));
        assert!(!jolt_log_ok(
            &loaded.replace(JOLT_ENABLED, "[JOLT SCENE] enabled (physics = ubODE)."),
            sha
        ));
        let home = 25_000 + crate::ports::Slot::Home as u16;
        let private = 25_000 + crate::ports::Slot::StandalonePrivate as u16;
        let moved = standalone(None, home, private, None, Physics::Shipped);
        let regions = regions_ini(home);
        let rendered = format!("{moved}{regions}");
        assert!(
            crate::ports::ports_outside(&rendered, &[home, private]).is_empty(),
            "{rendered}"
        );
        let hardcoded = format!("{rendered}\nhttp_listener_port = 9000\n");
        assert_eq!(
            crate::ports::ports_outside(&hardcoded, &[home, private]),
            vec![9000]
        );
        assert!(!crate::ports::isolated());
        assert_eq!(run_dir(), live_root().join("run"));
        let report = up_report(9100, Path::new(".scratch/live/run/region.log"));
        assert!(report.contains("login: http://127.0.0.1:9100/"));
        assert!(!report.contains("0123456789abcdef"));
        assert_eq!(
            redact_secrets("password 0123456789abcdef done", &["0123456789abcdef"]),
            "password <redacted> done"
        );
    }

    #[test]
    fn passwords_across_the_log_tail_cut_are_redacted_before_slicing() {
        let password = "synthetic-password-crossing-the-cut";
        let other = "second-synthetic-secret";
        // The old last-4000-bytes slice starts halfway through the password.
        let text = format!(
            "{}{}{}{}",
            "prefix".repeat(1000),
            password,
            "x".repeat(3950),
            other
        );
        let raw_tail = &text[text.len() - 4000..];
        assert!(!raw_tail.contains(password));
        assert!(raw_tail.contains("crossing-the-cut"));
        let tail = redacted_tail(&text, &[password, other]);
        assert!(!tail.contains("crossing-the-cut"));
        assert!(!tail.contains(other));
        assert!(tail.contains("<redacted>"));
        assert!(tail.len() <= 4000);
        let unicode = redacted_tail(&"€".repeat(2000), &[]);
        assert!(unicode.len() <= 4000);
        assert!(!unicode.contains('\u{fffd}'));
    }

    #[test]
    fn proc_addresses_match_the_kernel_byte_order() {
        assert_eq!(
            parse_proc_addr("0100007F:0050"),
            Some((IpAddr::V4(Ipv4Addr::LOCALHOST), 80))
        );
        assert_eq!(
            parse_proc_addr("00000000:1F90"),
            Some((IpAddr::V4(Ipv4Addr::UNSPECIFIED), 8080))
        );
        assert_eq!(
            parse_proc_addr("00000000000000000000000001000000:0050"),
            Some((IpAddr::V6(Ipv6Addr::LOCALHOST), 80))
        );
    }

    #[test]
    fn an_unspecified_listen_is_rejected() {
        let sockets = parse_proc_net(
            "  sl local rem st tx:rx tr tm retr uid timeout inode\n   0: 00000000:238C 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 10 1 0 0 0\n",
            false,
        );
        let error = loopback_report(&sockets, 9100).unwrap_err();
        assert!(error.contains("not on 127.0.0.1"));
    }

    #[test]
    fn loopback_tcp_and_udp_are_accepted() {
        let header = "  sl local rem st tx:rx tr tm retr uid timeout inode\n";
        let tcp = format!(
            "{header}   0: 0100007F:238C 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 10 1 0 0 0\n"
        );
        let udp = format!(
            "{header}   1: 0100007F:238C 00000000:0000 07 00000000:00000000 00:00000000 00000000 0 0 11 1 0 0 0\n"
        );
        let mut sockets = parse_proc_net(&tcp, false);
        sockets.extend(parse_proc_net(&udp, true));
        assert!(loopback_report(&sockets, 0x238c).is_ok());
        let tcp_only = parse_proc_net(&tcp, false);
        assert!(http_loopback_report(&tcp_only, 0x238c).is_ok());
        assert!(loopback_report(&tcp_only, 0x238c).is_err());
    }

    #[test]
    fn the_pin_row_is_read_from_the_references_table() {
        let markdown = "| `OpenSim-Tranquillity` | develop | `713857f10b8e91a639a967d4354a4682b080793c` | notes |\n";
        assert_eq!(
            pinned_tranquillity(markdown).unwrap(),
            "713857f10b8e91a639a967d4354a4682b080793c"
        );
    }

    #[test]
    fn state_round_trips() {
        let dir = ferroan_testkit::TempDir::new("ferroan-live-state");
        let path = dir.path().join("state");
        write_state(
            &path,
            &RunState {
                pid: 42,
                public_port: 9100,
                private_port: 9103,
                assets: None,
            },
        )
        .unwrap();
        let state = read_state(&path).unwrap().unwrap();
        assert_eq!(state.pid, 42);
        assert_eq!(state.public_port, 9100);
        assert_eq!(state.private_port, 9103);
    }

    #[test]
    fn persistent_state_requires_a_complete_safe_asset_identity() {
        let dir = repo_root()
            .join(".scratch")
            .join(format!("state-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("state");
        let state = RunState {
            pid: 42,
            public_port: 9100,
            private_port: 9103,
            assets: Some(AssetState {
                pid: 43,
                port: 9200,
                start_time: 987654,
            }),
        };
        write_state(&path, &state).unwrap();
        let parsed = read_state(&path).unwrap().unwrap();
        let asset = parsed.assets.unwrap();
        assert_eq!(
            (asset.pid, asset.port, asset.start_time),
            (43, 9200, 987654)
        );
        for fields in [
            "asset_pid=43\n",
            "asset_pid=0\nasset_start_time=987654\nasset_port=9200\n",
            "asset_pid=43\nasset_start_time=987654\nasset_port=65536\n",
        ] {
            fs::write(
                &path,
                format!("pid=42\npublic_port=9100\nprivate_port=9103\n{fields}"),
            )
            .unwrap();
            assert!(read_state(&path).is_err());
        }
        fs::write(&path, "pid=0\npublic_port=9100\nprivate_port=9103\n").unwrap();
        assert!(read_state(&path).is_err());
        fs::write(&path, "x".repeat(4097)).unwrap();
        assert!(read_state(&path).err().unwrap().contains("size limit"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn process_identity_handles_comm_parentheses_and_excludes_zombies() {
        let tail = format!("{}987654 0", "0 ".repeat(18));
        assert_eq!(
            parse_process_start_time(&format!("42 (name ) with spaces) S {tail}")),
            Some(987654)
        );
        assert_eq!(
            parse_process_start_time(&format!("42 (name) Z {tail}")),
            None
        );
        assert_eq!(parse_process_start_time("42 (broken) S 0"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn live_down_cleans_standalone_after_a_grid_state_stop_error() {
        let root = repo_root()
            .join(".scratch")
            .join(format!("down-both-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        // Not a process-group leader: stop must refuse before any signal.
        // /proc cmdline can be empty for a moment after exec.
        let child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        struct Reap(std::process::Child);
        impl Drop for Reap {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut child = Reap(child);
        let grid = root.join("grid-state");
        let pid = child.0.id();
        let visible = Instant::now() + Duration::from_secs(2);
        loop {
            assert!(
                child.0.try_wait().unwrap().is_none(),
                "sleep fixture exited before its identity was recorded"
            );
            match crate::grid_state::write_ungrouped_stop_failure(&grid, pid) {
                Ok(()) => break,
                Err(error) if error == "the process has exited" && Instant::now() < visible => {
                    thread::sleep(Duration::from_millis(1));
                }
                Err(error) => panic!("{error}"),
            }
        }
        let standalone = root.join("state");
        let run = root.join("run");
        fs::create_dir_all(&run).unwrap();
        write_state(
            &standalone,
            &RunState {
                pid: u32::MAX - 1,
                public_port: 1,
                private_port: 2,
                assets: None,
            },
        )
        .unwrap();
        fs::write(run.join("password"), b"not-a-grid-secret").unwrap();
        let error = shutdown_at(&grid, &standalone, &run).unwrap_err();
        assert!(error.contains("group leader"), "{error}");
        assert!(!standalone.exists(), "standalone state was not removed");
        assert!(!run.join("password").exists());
        assert!(
            grid.exists(),
            "a failed grid stop keeps its state for a retry"
        );
        drop(child);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_generated_password_can_be_saved_and_invalid_secrets_are_not_reported() {
        let password = hex_encode(&[0xab; PASSWORD_BYTES]);
        assert_eq!(
            saved_password(password.clone().into_bytes()).unwrap(),
            password
        );
        for bytes in [
            b"private-invalid-password".to_vec(),
            vec![b'g'; PASSWORD_BYTES * 2],
            vec![b'a'; PASSWORD_BYTES * 2 + 1],
        ] {
            assert_eq!(
                saved_password(bytes).unwrap_err(),
                "the saved harness password is invalid"
            );
        }
    }

    /// Q993's regression, over a throwaway crate rather than the region: a second
    /// identical nested build must be up to date.
    ///
    /// Cargo records, for every `cargo:rerun-if-env-changed` name a build script
    /// emits, the value that name had in the environment of the cargo process
    /// that ran the script, and compares it against the environment of the cargo
    /// process checking it. A nested build therefore inherits a fingerprint of
    /// how the task was launched: `cargo xtask` is `cargo run -p xtask`, and cargo
    /// sets `CARGO_MANIFEST_DIR` for the child. The crate below declares that one
    /// name, so the first two builds -- one with the variable in its environment
    /// the way `cargo run` puts it there, one without, both through the drop --
    /// must leave one run of the script. The last two are the control: the same
    /// pair without the drop, where the records differ and the script runs twice,
    /// which is the cascade every live step paid in the nested build and again in
    /// the next outer one.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_nested_build_is_up_to_date_whatever_environment_it_inherits() {
        use std::process::Stdio;

        /// One nested build of the throwaway crate. The variable is removed
        /// first, so `leaked` and `dropped` are the only two things the four
        /// builds below differ in.
        fn nested_build(package: &Path, target: &Path, leaked: Option<&Path>, dropped: bool) {
            let mut command = Command::new("cargo");
            command
                .arg("build")
                .arg("--manifest-path")
                .arg(package.join("Cargo.toml"))
                .arg("--target-dir")
                .arg(target)
                .current_dir(package)
                .env_remove("CARGO_MANIFEST_DIR")
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if let Some(leaked) = leaked {
                command.env("CARGO_MANIFEST_DIR", leaked);
            }
            if dropped {
                drop_cargo_run_environment(&mut command);
            }
            assert!(
                command.status().unwrap().success(),
                "the nested build of the throwaway crate failed"
            );
        }

        /// How many times the build script ran, counted from the line it appends
        /// to its own output directory on every run.
        fn build_script_runs(target: &Path) -> usize {
            fn walk(dir: &Path, total: &mut usize) {
                let Ok(entries) = fs::read_dir(dir) else {
                    return;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        walk(&path, total);
                    } else if path.file_name().is_some_and(|name| name == "runs") {
                        *total += fs::read_to_string(&path)
                            .map(|text| text.lines().count())
                            .unwrap_or(0);
                    }
                }
            }
            let mut total = 0;
            walk(target, &mut total);
            total
        }

        let dir = ferroan_testkit::TempDir::new("ferroan-live-nested-build");
        let package = dir.path().join("declares-the-manifest-directory");
        let target = dir.path().join("target");
        let leaked = dir.path().join("the-directory-cargo-run-sets");
        fs::create_dir_all(package.join("src")).unwrap();
        fs::create_dir_all(&leaked).unwrap();
        fs::write(
            package.join("Cargo.toml"),
            "[package]\nname = \"nested-manifest-directory\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .unwrap();
        fs::write(package.join("src/lib.rs"), "pub const RUNS: u8 = 1;\n").unwrap();
        fs::write(
            package.join("build.rs"),
            r#"use std::{env, fs, io::Write, path::Path};

fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_MANIFEST_DIR");
    let out_dir = env::var_os("OUT_DIR").expect("the build script has an output directory");
    let mut runs = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(Path::new(&out_dir).join("runs"))
        .expect("the counter opens");
    writeln!(runs, "run").expect("the counter writes");
}
"#,
        )
        .unwrap();

        nested_build(&package, &target, Some(&leaked), true);
        nested_build(&package, &target, None, true);
        assert_eq!(
            build_script_runs(&target),
            1,
            "the drop did not make the two environments agree"
        );

        nested_build(&package, &target, Some(&leaked), false);
        assert_eq!(
            build_script_runs(&target),
            2,
            "the control did not re-run it"
        );
        nested_build(&package, &target, None, false);
        assert_eq!(
            build_script_runs(&target),
            3,
            "the control did not re-run it on the way back"
        );
        dir.assert_removed();
    }

    /// Q993's coverage, over the whole crate and not over one call site.
    ///
    /// The throwaway crate above holds [`drop_cargo_run_environment`]; a call site
    /// that went back to naming the program itself would put the two records out
    /// of step and leave every step paying the cascade with the suite green. The
    /// two live builds are not the only nested cargo commands in the crate: the
    /// oracle verify tasks run `cargo test -p <crate>` the same way, from the
    /// files beside this one, and each of those is a child of the same
    /// `cargo run -p xtask`.
    ///
    /// So the census walks every source file under `xtask/src`, directories
    /// included, and requires the production half of the crate -- everything
    /// before a file's own test module, which builds its commands on purpose --
    /// to name the program in three spellings and nowhere else: the argument of
    /// a `Command::new(`, the `"cargo"` literal and the `"CARGO"` name. Every
    /// such naming must fall inside one of the four items of this file allowed
    /// to make one, and both builders must be the ones that drop.
    ///
    /// Matching a shape rather than two spellings is what makes that a guard and
    /// not a tautology: a call site holding the program in a binding
    /// (`let cargo = "cargo"; Command::new(cargo)`) names it without either of
    /// the two literals the first version of this test matched, inherited all 17
    /// variables and left the suite green, and a module in a subdirectory of
    /// `xtask/src` was never read at all. The residual hole is a name assembled
    /// from parts neither spelling contains, which no text scan sees. (Q993)
    ///
    /// The first-pass review of that census found two more of its own, both
    /// witnessed on a throwaway module of two call sites outside this one, read
    /// by the census from disk and deleted again. An argument was read to the
    /// next `)` and not to the one that closes the call, which is not the same
    /// parenthesis wherever the argument carries a call of its own: the census
    /// read its own `Command::new(cargo_program())` as `cargo_program(`, and a
    /// name after an inner call's closing parenthesis was never seen. And a
    /// bare identifier was read as its own text, so `let program =
    /// cargo_program(); Command::new(program)` -- the door an exported
    /// `cargo_program` opens, the program arriving in a binding whose name
    /// carries no `cargo` -- read as nothing at all. An argument now runs to the
    /// parenthesis that balances it, a bare identifier is followed to the
    /// binding this file writes before the call, and a mention of the spelling
    /// inside a line comment is not a call site; `cargo_program` is private, so
    /// the door is shut at its own end as well. (Q993)
    #[test]
    fn every_cargo_command_in_the_crate_comes_from_the_constructor() {
        /// Everything before the file's own test module.
        fn production_half(text: &str) -> &str {
            text.split_once("\nmod tests")
                .map_or(text, |(head, _)| head)
        }

        /// The items of this file's production half allowed to name the program,
        /// each with the range of text it covers: the list of names the drop
        /// removes, and the three functions that hand out or resolve a command.
        /// All four are top-level items, so the first line holding only the
        /// item's closing bracket ends it.
        fn allowed_ranges(text: &str) -> Vec<(&'static str, usize, usize)> {
            const ITEMS: [(&str, &str); 4] = [
                ("const CARGO_RUN_ENVIRONMENT", "\n]"),
                ("fn nested_cargo_build()", "\n}"),
                ("fn cargo_program()", "\n}"),
                ("fn nested_cargo_build_from_cargo()", "\n}"),
            ];
            ITEMS
                .map(|(item, close)| {
                    let start = text
                        .find(item)
                        .unwrap_or_else(|| panic!("`{item}` is gone from live.rs"));
                    let stop = start
                        + text[start..]
                            .find(close)
                            .map_or(text.len() - start, |at| at + close.len());
                    (item, start, stop)
                })
                .to_vec()
        }

        /// The argument of a `Command::new(`: `rest` is the text after its open
        /// parenthesis, and the argument runs to the `)` that closes it, so
        /// every parenthesis the argument opens is counted. The next `)` is not
        /// that one wherever the argument carries a call of its own --
        /// `nested_cargo_build_from_cargo` writes `Command::new(cargo_program())`
        /// and the first `)` there closes the inner call, so a read to the next
        /// one takes `cargo_program(` and misses every name after it. The count
        /// is of parentheses and does not step over a string literal's, and no
        /// argument of the crate's own holds one.
        fn argument_of(rest: &str) -> &str {
            let mut depth = 1usize;
            for (offset, character) in rest.char_indices() {
                match character {
                    '(' => depth += 1,
                    ')' if depth == 1 => return &rest[..offset],
                    ')' => depth -= 1,
                    _ => {}
                }
            }
            // No parenthesis closes it, which is a text scan's problem and not
            // the compiler's. The line bounds that read rather than the file,
            // so one unbalanced spelling in a comment cannot take the rest of
            // the file as a single argument.
            rest.get(..rest.find('\n').unwrap_or(rest.len()))
                .unwrap_or(rest)
        }

        /// The values `ident` holds in `text`: the text after the `=` of every
        /// `let`, `let mut`, `const` or `static` of that name written before
        /// `before`, read to the `;` that ends the statement. An identifier the
        /// file binds nowhere before the call is a parameter's, and its value is
        /// the caller's, which no read of one file sees.
        fn bound_values<'a>(text: &'a str, ident: &str, before: usize) -> Vec<&'a str> {
            let head = &text[..before];
            let mut values = Vec::new();
            for (at, _) in head.match_indices(ident) {
                let whole = !head[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                    && !head[at + ident.len()..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_');
                if !whole {
                    continue;
                }
                let words: Vec<&str> = head[..at]
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .filter(|word| !word.is_empty())
                    .collect();
                let binds = match words.last().copied() {
                    Some("let") | Some("const") | Some("static") => true,
                    Some("mut") => {
                        words.get(words.len().checked_sub(2).unwrap_or(0)) == Some(&"let")
                    }
                    _ => false,
                };
                if !binds {
                    continue;
                }
                // The `=` of the binding, with nothing between the identifier
                // and it but a type annotation.
                let tail = &head[at + ident.len()..];
                let assignment = tail.find('=').filter(|at_equals| {
                    !tail[..*at_equals].contains([';', '{', '}', '(', '&', ',', '<'])
                });
                let Some(at_equals) = assignment else {
                    continue;
                };
                let start = at + ident.len() + at_equals + 1;
                let stop = text[start..]
                    .find(';')
                    .map_or(text.len(), |semi| start + semi);
                values.push(text[start..stop].trim());
            }
            values
        }

        /// What an argument of a `Command::new(` says about the program, when it
        /// says anything. The argument's own text names cargo outright, as
        /// `nested_cargo_build`'s does; a bare identifier -- neither a literal
        /// nor a call -- names it through whatever this file binds it to, which
        /// is the shape a program handed over from outside the file takes.
        fn naming_of(text: &str, argument: &str, at: usize) -> Option<String> {
            if argument.to_ascii_lowercase().contains("cargo") {
                return Some(format!("Command::new({argument})"));
            }
            let bare = !argument.is_empty()
                && argument
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphabetic() || c == '_')
                && argument.chars().all(|c| c.is_alphanumeric() || c == '_');
            if !bare {
                return None;
            }
            let value = bound_values(text, argument, at)
                .into_iter()
                .find(|value| value.to_ascii_lowercase().contains("cargo"))?;
            Some(format!("Command::new({argument}) bound to {value}"))
        }

        /// Is the `Command::new(` at `at` the whole of what precedes it on its
        /// line but comments, whitespace and the backticks that mark inline
        /// code? A mention inside a line comment names no program, and reading
        /// one as a call takes the argument to the first `)` of the code below
        /// it -- `cargo_program`'s own doc comment mentions the spelling and
        /// read the four items after it. A comment after code on the same line
        /// is not a mention, and neither is a `//` inside a string, which this
        /// rule does not try to tell apart.
        fn in_comment(text: &str, at: usize) -> bool {
            let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
            text[line..at]
                .chars()
                .all(|c| c.is_whitespace() || matches!(c, '/' | '*' | '`'))
        }

        /// Every naming of the program in `text`: the offset it starts at, which
        /// of the three spellings it is, and what it says. The spellings are the
        /// argument of a `Command::new(` when that argument names cargo -- in
        /// its own text, or through a binding of this file's own -- and every
        /// quoted `"cargo"` and `"CARGO"` token.
        fn namings(text: &str) -> Vec<(usize, usize, String)> {
            let mut found = Vec::new();
            for (at, _) in text.match_indices("Command::new(") {
                if in_comment(text, at) {
                    continue;
                }
                let rest = &text[at + "Command::new(".len()..];
                if let Some(naming) = naming_of(text, argument_of(rest).trim(), at) {
                    found.push((at, 0, naming));
                }
            }
            for (kind, needle) in [(1, "\"cargo\""), (2, "\"CARGO\"")] {
                for (at, _) in text.match_indices(needle) {
                    found.push((at, kind, needle.into()));
                }
            }
            found
        }

        /// Every `.rs` file under `dir`, subdirectories included. The depth bound
        /// bounds the walk and not the tree: `xtask/src` holds one subdirectory
        /// and no module here is nested two deep, so the only way to reach it is
        /// a symlink loop, and a red test is a better failure than one that never
        /// ends.
        fn walk(dir: &Path, depth: usize, files: &mut Vec<PathBuf>) {
            assert!(
                depth < 8,
                "`{}` is nested deeper than the census walks",
                dir.display()
            );
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, depth + 1, files);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    files.push(path);
                }
            }
        }

        let sources = crate::repo_root().join("xtask").join("src");
        let live_path = sources.join("live.rs");
        let live_text = fs::read_to_string(&live_path).unwrap();
        let live = production_half(&live_text);
        let allowed = allowed_ranges(live);
        let mut files = Vec::new();
        walk(&sources, 0, &mut files);
        files.sort();
        assert!(
            files.len() > 100,
            "the census read {} files from {}, which is not this crate's src",
            files.len(),
            sources.display()
        );
        let mut counts = [0usize; 3];
        let mut stray: Vec<String> = Vec::new();
        for path in &files {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let whole = fs::read_to_string(path).unwrap();
            let text = production_half(&whole);
            for (at, kind, naming) in namings(text) {
                let inside = path == &live_path
                    && allowed
                        .iter()
                        .any(|(_, start, stop)| *start <= at && at < *stop);
                if inside {
                    counts[kind] += 1;
                } else {
                    stray.push(format!("{name} byte {at}: {naming}"));
                }
            }
        }
        assert!(
            stray.is_empty(),
            "a file outside the four items names the cargo program, and a nested \
             build that names it itself inherits what `cargo run` set for the task: \
             the workspace's build scripts read that name as a change, so the two \
             invocations of one step disagree and each pays the cascade. Take the \
             command from `nested_cargo_build` or `nested_cargo_build_from_cargo`. \
             Found {}",
            stray.join("; ")
        );
        assert_eq!(
            counts,
            [2, 2, 2],
            "the crate's production half names the program {counts:?} times over the \
             three spellings and must name it twice in each: the argument of each \
             builder's `Command::new(`, the `\"cargo\"` literal in `nested_cargo_build` \
             and in `cargo_program`'s fallback, and the `\"CARGO\"` name in \
             `CARGO_RUN_ENVIRONMENT` and in `cargo_program`'s read of it"
        );
        for (name, start, stop) in &allowed {
            if !name.starts_with("fn nested_cargo_build") {
                continue;
            }
            assert!(
                live[*start..*stop].contains("drop_cargo_run_environment(&mut command)"),
                "`{name}` no longer applies the drop, so every nested build in the \
                 crate inherits the 17 variables again"
            );
        }
    }
}
