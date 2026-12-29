// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Owned capture proxies: drain exchanges and reject any failed exchange.
#![cfg(target_os = "linux")]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use ferroan_capture::{DEFAULT_REPLY_TIMEOUT, ProxyStatus};

pub(crate) struct Proxies {
    runtime: tokio::runtime::Runtime,
    /// One per bind, in the order `start` was given them, with its capture.
    statuses: Vec<(ProxyStatus, PathBuf)>,
}

impl Proxies {
    /// Start and join the grid's UDP recorder on the same owned runtime.
    pub(crate) fn block_on<F: std::future::Future>(&self, future: F) -> F::Output {
        self.runtime.block_on(future)
    }

    pub(crate) fn start(
        binds: &[(SocketAddr, SocketAddr, PathBuf)],
    ) -> Result<(Vec<SocketAddr>, Self), String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| format!("could not start proxy runtime: {error}"))?;
        let (addresses, statuses) = runtime.block_on(async {
            let mut addresses = Vec::new();
            let mut statuses = Vec::new();
            for (listen, upstream, path) in binds {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|error| format!("could not create proxy directory: {error}"))?;
                }
                let listener = tokio::net::TcpListener::bind(listen)
                    .await
                    .map_err(|error| format!("could not bind proxy on {listen}: {error}"))?;
                addresses.push(listener.local_addr().map_err(|error| error.to_string())?);
                let status = ProxyStatus::default();
                statuses.push((status.clone(), path.clone()));
                let upstream = *upstream;
                let path = path.clone();
                tokio::spawn(async move {
                    // The shared status preserves errors for finish(), even if
                    // a scenario succeeds after an exchange failed.
                    if let Err(error) = ferroan_capture::serve_on_with_status(
                        listener,
                        upstream,
                        &path,
                        DEFAULT_REPLY_TIMEOUT,
                        status,
                    )
                    .await
                    {
                        eprintln!("live: proxy {} stopped: {error}", path.display());
                    }
                });
            }
            Ok::<_, String>((addresses, statuses))
        })?;
        Ok((addresses, Self { runtime, statuses }))
    }

    /// The harness is about to stop the upstream of bind `index` on purpose.
    ///
    /// A request that reaches that proxy afterwards and finds the upstream gone
    /// (refused, or reset, closed or broken before any response byte) is kept
    /// in its capture and is not a failure. In the grid, the C#
    /// neighbour closes its child agent on the home region after the bot logs
    /// out of the neighbour, on its own thread; that DELETE can come after the
    /// home region has been stopped (PR #249's run 45546454682). A refusal
    /// before this call still fails the run.
    pub(crate) fn upstream_stopping(&self, index: usize) {
        if let Some((status, _)) = self.statuses.get(index) {
            status.upstream_stopping();
        }
    }

    /// The status `stop_in_order` marks for bind `index`.
    #[cfg(test)]
    pub(crate) fn status(&self, index: usize) -> Option<ProxyStatus> {
        self.statuses.get(index).map(|(status, _)| status.clone())
    }

    /// Serve on listeners that are already bound, each with an upstream this
    /// module binds and holds: a service that is there and gives no answer.
    ///
    /// The listeners are the caller's, so a bind of port 0 here is never given
    /// a number the caller has already drawn. Each upstream is a listener of
    /// this module's own, bound while that proxy's listener is still bound, so
    /// the two numbers cannot be the same; it is served on the proxies' own
    /// runtime and lives as long as this value does. It takes the connection,
    /// reads the request and closes without a response byte.
    ///
    /// The old shape asked a host for a port that surely refuses: a bind of
    /// port 0 whose socket was dropped, or a socket held and never listened on.
    /// Neither promise is a host's to make. A dropped number can be taken by
    /// another process between the draw and this run's connect, which is the
    /// race #297 records, and a held one is refused on Linux and Windows but
    /// not on macOS, where the connect waits for the host's timeout instead
    /// (TASKS.md's R41 row carries #311's record of it). A service that is
    /// there and gives nothing back reaches the same arm of the product: the
    /// request is kept, counted by `refused_after_stop` when the owner has
    /// marked the proxy, and a failure when it has not. So the tests below ask
    /// for what they actually depend on — no answer — and no longer ask a host
    /// for a refusal it never promised.
    #[cfg(test)]
    pub(crate) fn start_bound(
        listeners: Vec<std::net::TcpListener>,
        paths: &[PathBuf],
    ) -> Result<(Vec<SocketAddr>, Self), String> {
        if listeners.len() != paths.len() {
            return Err("proxy listeners and paths differ in length".to_string());
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| format!("could not start proxy runtime: {error}"))?;
        let paths = paths.to_vec();
        let (addresses, statuses) = runtime.block_on(async move {
            use tokio::io::AsyncReadExt as _;
            let mut addresses = Vec::new();
            let mut statuses = Vec::new();
            for (listener, path) in listeners.into_iter().zip(paths) {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|error| format!("could not create proxy directory: {error}"))?;
                }
                listener
                    .set_nonblocking(true)
                    .map_err(|error| format!("could not set proxy nonblocking: {error}"))?;
                let listener = tokio::net::TcpListener::from_std(listener)
                    .map_err(|error| format!("could not use proxy listener: {error}"))?;
                addresses.push(listener.local_addr().map_err(|error| error.to_string())?);
                let upstream = tokio::net::TcpListener::bind("127.0.0.1:0")
                    .await
                    .map_err(|error| format!("could not bind a silent upstream: {error}"))?;
                let upstream_address = upstream.local_addr().map_err(|error| error.to_string())?;
                tokio::spawn(async move {
                    loop {
                        let Ok((mut socket, _)) = upstream.accept().await else {
                            break;
                        };
                        // Read the request, then close without answering. The
                        // read keeps the client's write from failing first, so
                        // the exchange ends on the missing response rather than
                        // on a broken pipe; either way the product reaches the
                        // same arm, and the count is what the tests ask about.
                        let mut buffer = [0u8; 1024];
                        let _ = socket.read(&mut buffer).await;
                        drop(socket);
                    }
                });
                let status = ProxyStatus::default();
                statuses.push((status.clone(), path.clone()));
                tokio::spawn(async move {
                    // The shared status preserves errors for finish(), even if
                    // a scenario succeeds after an exchange failed.
                    if let Err(error) = ferroan_capture::serve_on_with_status(
                        listener,
                        upstream_address,
                        &path,
                        DEFAULT_REPLY_TIMEOUT,
                        status,
                    )
                    .await
                    {
                        eprintln!("live: proxy {} stopped: {error}", path.display());
                    }
                });
            }
            Ok::<_, String>((addresses, statuses))
        })?;
        Ok((addresses, Self { runtime, statuses }))
    }

    pub(crate) fn finish(self) -> Result<(), String> {
        self.runtime.block_on(async {
            let mut failure = None;
            for (status, path) in self.statuses {
                let result = status
                    .finish(DEFAULT_REPLY_TIMEOUT + Duration::from_secs(20))
                    .await;
                let late = status.refused_after_stop();
                if late > 0 {
                    println!(
                        "live: proxy {} kept {late} request(s) that came after its upstream was stopped",
                        path.display()
                    );
                }
                if let Err(error) = result {
                    failure.get_or_insert_with(|| format!("capture proxy failed: {error}"));
                }
            }
            failure.map_or(Ok(()), Err)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A request that meets an upstream which gives no answer, after the
    /// harness has marked that proxy's upstream as stopping, is kept and is not
    /// a failure; the same request against a proxy the harness did not mark is
    /// one.
    ///
    /// Both proxies are served on listeners this test bound and on upstreams
    /// `start_bound` holds to its end, each of which takes the request and
    /// closes without a response byte. The old shape put nothing at the
    /// upstream's number at all and required a real `ConnectionRefused`; that
    /// refusal is a host's to give, and it gives nothing on macOS for a held
    /// socket and nothing at all once another process has taken a dropped one
    /// (#297's race, TASKS.md's R41 row and #311's record). What this test is
    /// about is the harness's counting, not the shape of the error, so it asks
    /// for a service that gives no answer and accepts every error a stopped
    /// upstream can give.
    #[test]
    fn a_refusal_after_the_harness_stops_that_upstream_is_not_a_failure() {
        let paths: Vec<PathBuf> = ["stopped", "up"]
            .iter()
            .map(|name| {
                crate::repo_root()
                    .join(".scratch")
                    .join(format!("proxy-{name}-{}.cap", uuid::Uuid::new_v4()))
            })
            .collect();
        // The two proxy listeners are bound here and handed to `start_bound`,
        // which serves each on an upstream it binds and holds.
        let listeners: Vec<std::net::TcpListener> = (0..2)
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect();
        let (addresses, proxies) = Proxies::start_bound(listeners, &paths).unwrap();
        assert_eq!(addresses.len(), 2);
        assert_ne!(addresses[0], addresses[1], "one proxy is served twice");
        // The harness is about to stop the first proxy's upstream on purpose;
        // the second is meant to be up.
        proxies.upstream_stopping(0);
        for address in &addresses {
            let mut client = std::net::TcpStream::connect(address).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            client
                .write_all(b"DELETE /agent/x/ HTTP/1.1\r\nHost: localhost\r\n\r\n")
                .unwrap();
            let mut response = Vec::new();
            let _ = client.read_to_end(&mut response);
            assert!(response.is_empty());
        }
        // Read the counters before `finish` consumes the proxies, then check
        // them once every exchange has settled: only the unmarked proxy's
        // request counts as a failure.
        let stopped = proxies.status(0).unwrap();
        let up = proxies.status(1).unwrap();
        let error = proxies.finish().unwrap_err();
        assert!(error.contains("recorded 1 failure(s)"), "{error}");
        assert_eq!(stopped.refused_after_stop(), 1);
        assert_eq!(stopped.failures(), 0);
        assert_eq!(up.refused_after_stop(), 0);
        assert_eq!(up.failures(), 1);
        for path in paths {
            let records = ferroan_capture::read_capture(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(records.len(), 1, "{}", path.display());
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn a_forced_upstream_error_fails_the_harness_proxy_run() {
        let path = crate::repo_root()
            .join(".scratch")
            .join(format!("proxy-error-{}.cap", uuid::Uuid::new_v4()));
        let upstream = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (addresses, proxies) = Proxies::start(&[(
            "127.0.0.1:0".parse().unwrap(),
            upstream.local_addr().unwrap(),
            path.clone(),
        )])
        .unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = upstream.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = [0; 1024];
            assert!(stream.read(&mut request).unwrap() > 0);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort")
                .unwrap();
        });
        let mut client = std::net::TcpStream::connect(addresses[0]).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut response = Vec::new();
        client.read_to_end(&mut response).unwrap();
        server.join().unwrap();
        assert!(
            proxies
                .finish()
                .unwrap_err()
                .contains("capture proxy failed")
        );
        std::fs::remove_file(path).unwrap();
    }
}
