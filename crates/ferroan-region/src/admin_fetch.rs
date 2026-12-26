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
//   Source/OpenSim.Framework/WebUtil.cs
//     (OpenHttpStream 402-420, GetLegacyHttpClient 333-350,
//      CreateLegacyHttpHandler 351-360, SetupHTTPClients 143-277)
//   Source/OpenSim.Framework.Servers/BaseOpenSimServer.cs
//     (m_NoVerifyCertChain and m_NoVerifyCertHostname 72-73,
//      ValidateServerCertificate 75-91, StartupSpecific 95-106)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The bounded HTTP GET the remote-admin URL paths fetch with (Q734, P5.77a).
//!
//! `WebUtil.OpenHttpStream` (402-420 at Pin10) is the pin's fetch, and the
//! remote-admin heightmap URL and scene XML URL paths both run through it:
//! `TerrainModule.LoadFromStream` (436) reaches it through `URIFetch` (510-513),
//! and the XML readers reach an equivalent fetch inside `XmlTextReader` itself.
//! The pin's client carries `Timeout = 100,000` ms and
//! `MaxResponseContentBufferSize = 250 * 1024 * 1024` (`GetLegacyHttpClient`
//! 333-350, passed at 404), but `OpenHttpStream` sends with
//! `HttpCompletionOption.ResponseHeadersRead`, so the timeout bounds the
//! request only up to the response headers and the body read the terrain
//! loaders make afterwards has no deadline at all; the buffer size bounds only
//! `HttpClient`'s buffered reads, which this path never makes. The pin's
//! handler follows up to ten redirects (`SetupHTTPClients` 213-214),
//! decompresses nothing, takes the system proxy (`CreateLegacyHttpHandler`
//! 351-360, `UseProxy = true` over `HttpClient.DefaultProxy`) and answers
//! whatever certificate the server presents under the pin's default startup
//! configuration (`BaseOpenSimServer.cs` 72-73: both `NoVerifyCert` flags
//! default true, so the shared handler's callback strips chain and hostname
//! errors, 143-277).
//!
//! Ferroan keeps that acceptance and puts bounds where the pin has none: the
//! pin's own 100 seconds cover the whole fetch and read
//! (`remote-admin.url-fetch-timeout`), and the pin's own declared 262,144,000
//! bytes are charged as the chunks arrive (`remote-admin.url-fetch-bytes`),
//! `read_limited`'s shape in `remote_asset.rs` — reading one chunk past the
//! bound before the refusal. Each refusal reports through `ferroan-diag`
//! under the route `remote-admin`. The divergences — the enforced deadline and
//! cap, the pooled client against the pin's `ConnectionClose` request header,
//! the canonical reason phrase against the wire's, and the certificate flags
//! being fixed where the pin reads them from `[Startup]` — are recorded in
//! `docs/found/Q734.md`.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use ferroan_diag::{self, Kind, REMOTE_ADMIN_URL_FETCH_BYTES, REMOTE_ADMIN_URL_FETCH_TIMEOUT};

/// The byte bound: the pin's declared `MaxResponseContentBufferSize`,
/// `250 * 1024 * 1024` (`WebUtil.cs` 345), enforced here where the pin only
/// declares it. See `docs/limits/remote-admin.url-fetch-bytes.md`.
pub const MAX_URL_FETCH_BYTES: u64 = 262_144_000;

/// The time bound: the pin's legacy-client `Timeout` of 100,000 ms
/// (`WebUtil.cs` 344), put here over the whole fetch and read, where the pin's
/// bounds the response headers only. See
/// `docs/limits/remote-admin.url-fetch-timeout.md`.
pub const URL_FETCH_SECONDS: u64 = 100;

/// The route every refusal in this module reports under.
const ROUTE: &str = "remote-admin";

/// A fetch failure. The body is not kept on any failure.
#[derive(Debug)]
pub enum FetchFailure {
    /// The pin's `EnsureSuccessStatusCode` (411): a `HttpRequestException`
    /// whose message is
    /// `Response status code does not indicate success: {code} ({reason}).`
    /// and reaches the admin dispatch verbatim, the module's catches covering
    /// only `NotImplementedException`. The reason is the status code's
    /// canonical phrase; the pin reads the wire's, which HTTP/2 never carries.
    Status { code: u16, reason: String },
    /// The pin's empty-file `IOException` (412-413):
    /// `{uri} returned an empty file`, with the parsed URL as the pin's
    /// `Uri.ToString()` answers it. A body that arrives with no
    /// `Content-Length` header at all skips this check in the pin and here
    /// alike, and fails later in the decode.
    Empty { uri: String },
    /// The body passed [`MAX_URL_FETCH_BYTES`], charged before the read when
    /// the `Content-Length` header announces it and chunk by chunk while the
    /// body arrives. The pin enforces no cap.
    TooLarge,
    /// The fetch passed [`URL_FETCH_SECONDS`]. The pin's timeout bounds the
    /// headers only, so this failure the pin cannot answer.
    TimedOut,
    /// Anything the transport answers: a name the URL parser refuses (the
    /// pin's `Uri` construction and `XmlTextReader`'s fetch answer their own
    /// texts here), a connection, DNS or TLS failure, a redirect past ten, and
    /// a body read that breaks after the headers. The pin's send phase answers
    /// `HttpRequestException("An error occurred while sending the request.")`,
    /// which is this variant's text; its body phase answers the loader's own
    /// `IOException` texts, which vary by loader.
    Transport,
}

impl std::fmt::Display for FetchFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status { code, reason } => {
                write!(
                    formatter,
                    "Response status code does not indicate success: {code} ({reason})."
                )
            }
            Self::Empty { uri } => write!(formatter, "{uri} returned an empty file"),
            Self::TooLarge => {
                formatter.write_str("the response passed the remote-admin.url-fetch-bytes bound")
            }
            Self::TimedOut => formatter.write_str(
                "the response did not complete within the remote-admin.url-fetch-timeout bound",
            ),
            Self::Transport => formatter.write_str("An error occurred while sending the request."),
        }
    }
}

impl std::error::Error for FetchFailure {}

/// The pin's legacy client, built once and kept: the certificate acceptance of
/// the pin's default startup configuration, ten redirects, no decompression
/// (the crate's reqwest carries no codec features) and the system proxy
/// (reqwest's default, matching `HttpClient.DefaultProxy`). The pin builds a
/// client per call over a shared pooled handler and asks each request to close
/// (`ConnectionClose`, 409); the pooled client here reuses idle connections
/// instead, which no admin answer observes.
fn client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::limited(10))
                .danger_accept_invalid_certs(true)
                .danger_accept_invalid_hostnames(true)
                .build()
                .ok()
        })
        .as_ref()
}

/// Fetches `url` under the production bounds, the way `OpenHttpStream` (402-420)
/// answers a successful GET: the whole body, or a [`FetchFailure`] carrying the
/// pin's text where the pin has one.
pub async fn fetch(url: &str) -> Result<Vec<u8>, FetchFailure> {
    fetch_within(
        url,
        Duration::from_secs(URL_FETCH_SECONDS),
        MAX_URL_FETCH_BYTES,
    )
    .await
}

/// Whether `text` is an absolute URL, read by the `LoadHeightmap` helper's
/// `Uri.IsWellFormedUriString(file, UriKind.Absolute)` gate (`RemoteAdminPlugin.cs`
/// 2679). The two grammars diverge at the edges: .NET's gate answers any
/// well-formed absolute URI, and this parser answers any scheme the `url`
/// crate parses — `file:` included — so a `file:` name takes the URL branch
/// here as it does at the pin, and both then refuse it: the pin inside its
/// `HttpClient`, this side inside the bounded fetch, which reports the
/// transport failure. `docs/found/Q734.md` records the reading.
///
/// One edge the two grammars do not diverge on, and this side had to be told:
/// .NET reads an ASCII letter before the colon as a drive and never as a
/// scheme, and its well-formedness gate refuses that reading, so a Windows
/// host's own path reaches `LoadFromFile` (2690) at the pin. Measured on
/// dotnet 10.0.15 on a Linux host: the gate answers false for
/// `C:\Users\example\AppData\Local\Temp\body.r32`, `C:\foo`, `c:/foo`,
/// `z:/foo`, `a://host/x` and `a:foo`, each of which the `url` crate parses
/// as a one-letter scheme, and true for the two-letter `ab://host/x`,
/// `abc://host/x` and `ab:foo`. .NET's own reading says why — the one-letter
/// names come back `scheme="file"` and `IsFile`, the letter taken as a drive,
/// the two-letter ones `scheme="ab"` — so the rule is the letter's length and
/// not the DOS shape. None of this was measured on a Windows host, and
/// `docs/found/Q734.md` carries the reading as open there.
/// Without it a Windows host's temp path took this side's URL branch and
/// answered the fetch's transport text where the pin answers a file load. The
/// gate's other measured divergence, a name carrying a character that must be
/// escaped (`http://host/a b.xml`, which .NET refuses and this parser accepts
/// by escaping it into the request), is left standing: both sides refuse the
/// name and only the texts differ, and closing it needs .NET's
/// well-formedness character rules ported and measured, which this row does
/// not carry.
pub fn is_absolute_url(text: &str) -> bool {
    match reqwest::Url::parse(text) {
        // A one-letter scheme: .NET reads the letter as a drive, not a scheme.
        Ok(url) if url.scheme().len() == 1 => false,
        Ok(_) => true,
        Err(_) => false,
    }
}

/// Whether `text` carries an `http` or `https` scheme — the two the v2 XML
/// reader's own fetch answers (`SceneXmlLoader.cs` 235–240: `XmlTextReader`
/// fetches those schemes and reads every other name as a path). The v1 gate
/// (49) is narrower still — a case-sensitive `http:` prefix, which `https:` is
/// not — and [`is_absolute_url`] is not it either; the XML body reads the
/// prefix itself, as the pin does.
pub fn is_http_url(text: &str) -> bool {
    match reqwest::Url::parse(text) {
        Ok(url) => matches!(url.scheme(), "http" | "https"),
        Err(_) => false,
    }
}

/// [`fetch`] with the bounds as parameters, so a test fires each bound without
/// a 250 MB body or a 100 s wait. The deadline covers the whole fetch and read
/// in one `tokio::time::timeout`, where the pin's client timeout covers the
/// headers only.
async fn fetch_within(
    url: &str,
    deadline: Duration,
    max_bytes: u64,
) -> Result<Vec<u8>, FetchFailure> {
    let parsed = reqwest::Url::parse(url).map_err(|_| FetchFailure::Transport)?;
    let started = Instant::now();
    match tokio::time::timeout(deadline, read(parsed.as_str(), max_bytes)).await {
        Ok(result) => result,
        Err(_elapsed) => {
            let observed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let configured = u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX);
            ferroan_diag::refuse(
                REMOTE_ADMIN_URL_FETCH_TIMEOUT,
                Kind::Hard,
                configured,
                observed,
                ROUTE,
            );
            Err(FetchFailure::TimedOut)
        }
    }
}

/// The send-and-read half under one deadline: the status the pin's
/// `EnsureSuccessStatusCode` (411) checks, the zero-length `ContentLength` the
/// pin's empty-file check (412-413) throws over, then the byte bound in
/// `read_limited`'s shape — the `Content-Length` header charged before the
/// first chunk, and each chunk charged as it arrives, one chunk past the bound
/// before the refusal.
async fn read(uri: &str, max_bytes: u64) -> Result<Vec<u8>, FetchFailure> {
    let Some(http) = client() else {
        return Err(FetchFailure::Transport);
    };
    let mut response = http
        .get(uri)
        .send()
        .await
        .map_err(|_| FetchFailure::Transport)?;
    if !response.status().is_success() {
        return Err(FetchFailure::Status {
            code: response.status().as_u16(),
            reason: response
                .status()
                .canonical_reason()
                .unwrap_or_default()
                .to_owned(),
        });
    }
    if response.content_length() == Some(0) {
        return Err(FetchFailure::Empty {
            uri: uri.to_owned(),
        });
    }
    if let Some(length) = response
        .content_length()
        .filter(|length| *length > max_bytes)
    {
        ferroan_diag::refuse(
            REMOTE_ADMIN_URL_FETCH_BYTES,
            Kind::Hard,
            max_bytes,
            length,
            ROUTE,
        );
        return Err(FetchFailure::TooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| FetchFailure::Transport)?
    {
        let next = bytes.len().saturating_add(chunk.len());
        if next > max_bytes as usize {
            ferroan_diag::refuse(
                REMOTE_ADMIN_URL_FETCH_BYTES,
                Kind::Hard,
                max_bytes,
                next as u64,
                ROUTE,
            );
            return Err(FetchFailure::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// The refuse count the diagnostics hold for `id`, read the way
    /// `linkset_store`'s bound test reads it.
    fn hits(id: &str) -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find(|line| {
                line.contains(&format!("limit=\"{id}\"")) && line.contains("action=\"refuse\"")
            })
            .and_then(|line| line.rsplit_once(' '))
            .and_then(|(_, count)| count.parse().ok())
            .unwrap_or(0)
    }

    /// The serial guard on the two fetch-bound reporting sites. The counters
    /// behind `remote-admin.url-fetch-bytes` and `remote-admin.url-fetch-timeout`
    /// are process-wide and libtest runs these tests in parallel, so every test
    /// that drives a refusal of either id — reading its delta or not — takes
    /// this guard: a mover left unguarded reddens the measuring test on one run
    /// and greens on the next. The guard is tokio's because these tests await
    /// under it, and a std guard held across an await is the lint the workspace
    /// turns into an error.
    static BOUND_GUARD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    async fn bound_guard() -> tokio::sync::MutexGuard<'static, ()> {
        BOUND_GUARD.lock().await
    }

    /// A listener on an ephemeral loopback port, with the base URL to fetch.
    async fn listener() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        (listener, base)
    }

    /// Reads a GET's request head, up to its `\r\n\r\n` terminator, so the
    /// reply below is written the way a real server writes it. A server that
    /// answers before the request has even left is not an HTTP server: hyper
    /// cancels the connection as an unexpected message when the reply races
    /// the request out, which a reply written after the request never does.
    async fn read_request_head(socket: &mut tokio::net::TcpStream) {
        let mut buf = [0u8; 1024];
        let mut received = Vec::new();
        loop {
            let Ok(Ok(count)) =
                tokio::time::timeout(Duration::from_secs(5), socket.read(&mut buf)).await
            else {
                return;
            };
            if count == 0 {
                return;
            }
            received.extend_from_slice(&buf[..count]);
            if received.windows(4).any(|window| window == b"\r\n\r\n") || received.len() > 8192 {
                return;
            }
        }
    }

    /// Serves one canned reply head and body on the listener, then holds the
    /// socket open for `hold` before closing it, so a test can watch what a
    /// fetch does before or without the body arriving. The request head is
    /// read first; see [`read_request_head`].
    async fn serve_head(listener: TcpListener, head: &'static str, body: Vec<u8>, hold: Duration) {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        read_request_head(&mut socket).await;
        if socket.write_all(head.as_bytes()).await.is_err()
            || socket.write_all(&body).await.is_err()
        {
            return;
        }
        let _ = socket.flush().await;
        tokio::time::sleep(hold).await;
    }

    #[tokio::test]
    async fn a_good_answer_is_the_whole_body() {
        let (listener, base) = listener().await;
        tokio::spawn(serve_head(
            listener,
            "HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n",
            b"the body !.".to_vec(),
            Duration::from_secs(1),
        ));
        let bytes = fetch(&format!("{base}/terrain.png"))
            .await
            .expect("the fetch");
        assert_eq!(bytes, b"the body !.");
    }

    #[tokio::test]
    async fn a_non_success_answer_is_the_pin_s_text() {
        let (listener, base) = listener().await;
        tokio::spawn(serve_head(
            listener,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\n",
            b"no".to_vec(),
            Duration::from_secs(1),
        ));
        let error = fetch(&format!("{base}/terrain.png"))
            .await
            .expect_err("a 404 must fail the fetch");
        assert!(
            matches!(&error, FetchFailure::Status { code: 404, reason } if reason == "Not Found"),
            "the failure is {error:?}"
        );
        assert_eq!(
            error.to_string(),
            "Response status code does not indicate success: 404 (Not Found).",
            "the pin's EnsureSuccessStatusCode text"
        );
    }

    #[tokio::test]
    async fn a_zero_content_length_is_the_empty_file() {
        let (listener, base) = listener().await;
        tokio::spawn(serve_head(
            listener,
            "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n",
            Vec::new(),
            Duration::from_secs(1),
        ));
        // The fetch names the path, and the parsed URL the pin's `Uri`
        // normalization would show; the empty-file text carries it.
        let error = fetch(&format!("{base}/"))
            .await
            .expect_err("an empty file must fail the fetch");
        let expected = format!("{base}/");
        assert!(
            matches!(&error, FetchFailure::Empty { uri } if *uri == expected),
            "the failure is {error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!("{expected} returned an empty file"),
            "the pin's IOException text"
        );
    }

    #[tokio::test]
    async fn a_header_past_the_bound_refuses_before_the_body() {
        let _guard = bound_guard().await;
        let (listener, base) = listener().await;
        tokio::spawn(serve_head(
            listener,
            "HTTP/1.1 200 OK\r\nContent-Length: 300000000\r\n\r\n",
            Vec::new(),
            Duration::from_secs(2),
        ));
        let before = hits(REMOTE_ADMIN_URL_FETCH_BYTES);
        let error = fetch_within(&format!("{base}/"), Duration::from_secs(10), 64)
            .await
            .expect_err("the header must refuse before any body arrives");
        assert!(
            matches!(error, FetchFailure::TooLarge),
            "the failure is {error:?}"
        );
        assert_eq!(
            hits(REMOTE_ADMIN_URL_FETCH_BYTES),
            before + 1,
            "the refusal reports the byte bound"
        );
    }

    #[tokio::test]
    async fn a_body_past_the_bound_refuses_while_it_arrives() {
        let _guard = bound_guard().await;
        let (listener, base) = listener().await;
        // No `Content-Length`: the body is delimited by the close, and the
        // chunk loop is what refuses it — 200 bytes against a 64-byte bound.
        tokio::spawn(serve_head(
            listener,
            "HTTP/1.1 200 OK\r\n\r\n",
            vec![b'x'; 200],
            Duration::from_secs(1),
        ));
        let before = hits(REMOTE_ADMIN_URL_FETCH_BYTES);
        let error = fetch_within(&format!("{base}/"), Duration::from_secs(10), 64)
            .await
            .expect_err("the body must refuse at the bound");
        assert!(
            matches!(error, FetchFailure::TooLarge),
            "the failure is {error:?}"
        );
        assert_eq!(
            hits(REMOTE_ADMIN_URL_FETCH_BYTES),
            before + 1,
            "the refusal reports the byte bound"
        );
    }

    #[tokio::test]
    async fn a_stalled_fetch_reports_the_time_bound() {
        let _guard = bound_guard().await;
        let (listener, base) = listener().await;
        // The head promises 100 bytes and 5 of them arrive; the rest never
        // does, so only the deadline ends the fetch.
        tokio::spawn(serve_head(
            listener,
            "HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n",
            b"never".to_vec(),
            Duration::from_secs(5),
        ));
        let before = hits(REMOTE_ADMIN_URL_FETCH_TIMEOUT);
        let error = fetch_within(
            &format!("{base}/"),
            Duration::from_millis(500),
            MAX_URL_FETCH_BYTES,
        )
        .await
        .expect_err("a stalled fetch must fail at the deadline");
        assert!(
            matches!(error, FetchFailure::TimedOut),
            "the failure is {error:?}"
        );
        assert_eq!(
            hits(REMOTE_ADMIN_URL_FETCH_TIMEOUT),
            before + 1,
            "the refusal reports the time bound"
        );
    }

    #[tokio::test]
    async fn a_transport_failure_is_the_pin_s_send_text() {
        // A port nothing listens on — bound and dropped at once, so the
        // connection is refused instead of accepted into a backlog: the pin's
        // send phase answers its generic HttpRequestException text there.
        let base = {
            let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", closed.local_addr().unwrap());
            drop(closed);
            base
        };
        let error = fetch(&format!("{base}/terrain.png"))
            .await
            .expect_err("a closed port must fail the fetch");
        assert!(
            matches!(error, FetchFailure::Transport),
            "the failure is {error:?}"
        );
        assert_eq!(
            error.to_string(),
            "An error occurred while sending the request."
        );
        // A name the URL parser refuses answers the same variant: the v1 gate
        // (`StartsWith("http:")`) lets a degenerate name through, and the pin's
        // reader answers its own text there.
        let error = fetch("http://")
            .await
            .expect_err("a degenerate name must fail the fetch");
        assert!(
            matches!(error, FetchFailure::Transport),
            "the failure is {error:?}"
        );
    }

    #[tokio::test]
    async fn a_file_scheme_name_takes_the_url_branch_and_is_refused_inside_it() {
        // The v1 gate is `Uri.IsWellFormedUriString(file, UriKind.Absolute)`
        // (`RemoteAdminPlugin.cs` 2679), and the predicate standing in for it
        // parses any scheme the `url` crate parses. A `file:` name is therefore
        // absolute here exactly as it is at the pin, so `admin_load_heightmap`
        // takes its URL branch and is refused inside the bounded fetch — the
        // pin inside its `HttpClient`, this side inside `read`. No recorded
        // case drives a `file:` name, so this is the witness for both halves of
        // the divergence `docs/found/Q734.md` records. Narrowing the predicate
        // to the two http schemes, which is what a reader might guess the gate
        // means, reddens the first assertion.
        assert!(
            is_absolute_url("file:///tmp/terrain.r32"),
            "the gate reads a file: name as absolute, as the pin's does"
        );
        assert!(
            !is_absolute_url("terrain.r32"),
            "a bare name is not absolute, so it takes the file branch"
        );
        let error = fetch("file:///tmp/terrain.r32")
            .await
            .expect_err("the bounded fetch must refuse a file: name");
        assert!(
            matches!(error, FetchFailure::Transport),
            "the failure is {error:?}"
        );
        assert_eq!(
            error.to_string(),
            "An error occurred while sending the request."
        );
    }

    /// The pin's gate reads a one-letter prefix as a drive and not as a
    /// scheme, so a Windows host's own name takes the file branch here as it
    /// does there: measured false on dotnet 10.0.15 on a Linux host for every
    /// one-letter form in the first loop, and each of those is a name the
    /// `url` crate parses as a one-letter scheme — which is how a Windows
    /// temp path reached this side's fetch and answered the transport text
    /// where the pin answers a file load. The second loop holds the other
    /// side, every name the same probe answered true, so narrowing the
    /// predicate to the two http schemes reddens it.
    #[test]
    fn a_dos_drive_path_is_a_file_and_not_a_url() {
        for text in [
            r"C:\Users\example\AppData\Local\Temp\body.r32",
            r"C:\foo",
            "c:/foo",
            "z:/foo",
            "a://host/x",
            "a:foo",
        ] {
            assert!(
                !is_absolute_url(text),
                "{text} is a drive path, so the pin's gate refuses it"
            );
        }
        for text in [
            "file:///tmp/terrain.r32",
            "http://host/x.r32",
            "https://host/x.r32",
            "ab://host/x",
            "ab:foo",
        ] {
            assert!(is_absolute_url(text), "{text} is an absolute URL");
        }
    }

    #[tokio::test]
    async fn a_redirect_chain_past_ten_fails() {
        // The pin's handler allows ten redirects (`WebUtil.cs` 213-214), and
        // the chain below asks for an eleventh hop; both clients stop at the
        // same count. Each reply closes its connection, so every hop is one
        // more accepted connection and one more served reply.
        let (listener, base) = listener().await;
        let served = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = std::sync::Arc::clone(&served);
        let redirect_base = base.clone();
        tokio::spawn(async move {
            let head = format!(
                "HTTP/1.1 302 Found\r\nLocation: {redirect_base}/loop\r\n\
                 Content-Length: 0\r\nConnection: close\r\n\r\n"
            );
            while counter.load(std::sync::atomic::Ordering::SeqCst) < 20 {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                read_request_head(&mut socket).await;
                if socket.write_all(head.as_bytes()).await.is_err() {
                    return;
                }
                let _ = socket.flush().await;
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        let error = fetch(&format!("{base}/terrain.png"))
            .await
            .expect_err("an endless chain must fail");
        assert!(
            matches!(error, FetchFailure::Transport),
            "the failure is {error:?}"
        );
        // The client answers once the tenth redirect's reply points at the
        // eleventh hop; the server's count settles a moment later, so give the
        // increment its turn before reading it.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            served.load(std::sync::atomic::Ordering::SeqCst),
            11,
            "the initial request plus ten redirects, the pin's own count"
        );
    }
}
