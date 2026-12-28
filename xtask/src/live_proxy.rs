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

    /// Serve on listeners that are already bound, one closed upstream each.
    ///
    /// Does not bind port 0. [`listeners_and_closed`] has already chosen the
    /// upstreams, and a new bind of port 0 could be given one of them.
    #[cfg(test)]
    pub(crate) fn start_bound(
        listeners: Vec<std::net::TcpListener>,
        upstreams: &[SocketAddr],
        paths: &[PathBuf],
    ) -> Result<(Vec<SocketAddr>, Self), String> {
        if listeners.len() != upstreams.len() || listeners.len() != paths.len() {
            return Err("proxy listeners, upstreams and paths differ in length".to_string());
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| format!("could not start proxy runtime: {error}"))?;
        let upstreams = upstreams.to_vec();
        let paths = paths.to_vec();
        let (addresses, statuses) = runtime.block_on(async move {
            let mut addresses = Vec::new();
            let mut statuses = Vec::new();
            for ((listener, upstream), path) in listeners.into_iter().zip(upstreams).zip(paths) {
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
                let status = ProxyStatus::default();
                statuses.push((status.clone(), path.clone()));
                tokio::spawn(async move {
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

/// A localhost port with nothing listening, and the socket that keeps it so.
///
/// Chosen after the proxy listeners. `taken` are the listen ports and any
/// closed ports already chosen; the result is none of them.
///
/// The number used to be a bind of port 0 whose socket was dropped, and an
/// operating system offers a dropped number to the next bind: another test of
/// this binary, or another process on a busy host (#297's race). Whoever takes
/// it is listening, so the proxy's connect succeeds and the refusal the harness
/// is about to ask for never arrives — a connection left in that listener's
/// backlog ends at the reply deadline and reads as something else. Holding the
/// socket shuts both doors: a socket that bound and never listens answers a
/// connect with a refusal, and no other bind is given the number while it is
/// held.
///
/// [`probe_refusal`] asks this host what a connect to the held number is
/// answered with, and the draw acts on the answer rather than on the silence:
/// **stops** where the host answers with something other than a refusal, because
/// an answer means something else holds the number and listens on it, and **draws
/// again** where the host has not answered inside its waits, because the run is
/// about to make the same connect to the same endpoint, and a number this host
/// has just refused to answer is a number whose refusal has not been seen.
///
/// A number the host has not refused is not handed out **held**: its holder goes
/// with it and a fresh number is drawn, which is not #297's race, because no run
/// of this harness draws on a number nothing of this test's uses, so a stranger
/// taking it cannot answer for the refusal the run asks for. Handing one out held
/// anyway left the exchange dependent on the host refusing after all, and the run
/// then ended at its own deadline on something other than the refusal it asked
/// for.
///
/// A host that refuses **nothing** it is asked about is not one the draw stops
/// on, because holding is what makes such a number unrefusable: a socket bound
/// and never listened on is not a closed port on every host, and TASKS.md's R41
/// row records macOS as one, where that row's own connect timed out while a port
/// with nothing bound was refused on Linux, macOS and Windows alike. So once the
/// draws are exhausted the number comes back with **nothing holding it** — the
/// shape this family used before the port was held, and the one that row records
/// as refused on all three. The window that leaves is a stranger taking the
/// number between the drop and the run's connect: #297's race, which R41's order
/// already closes for every listener in the run, and which no held socket can
/// close on a host that will not refuse it.
///
/// The number comes back beside its holder, which is `None` on that path, and
/// the caller keeps the holder to the end of the run that drew it, past every
/// connect that asks for the refusal.
#[cfg(test)]
fn closed_upstream(taken: &[SocketAddr]) -> (SocketAddr, Option<tokio::net::TcpSocket>) {
    closed_upstream_where(taken, probe_refusal)
}

/// The draw with what the host answers supplied, so that both paths that hand a
/// number out are proved and not only the first: the number handed out held, and
/// the number handed out with nothing holding it. [`closed_upstream`] is this
/// with [`probe_refusal`], which on every host CI runs per pull request refuses
/// at once and so never reaches the second.
#[cfg(test)]
fn closed_upstream_where(
    taken: &[SocketAddr],
    refused: impl Fn(SocketAddr) -> bool,
) -> (SocketAddr, Option<tokio::net::TcpSocket>) {
    for _ in 0..32 {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let address = socket.local_addr().unwrap();
        if taken.contains(&address) {
            continue;
        }
        if refused(address) {
            return (address, Some(socket));
        }
        // Not handed out held, and the holder goes with it: nothing of this
        // test's draws on a number this host did not refuse.
        drop(socket);
    }
    // The host refused none of them, so holding is what keeps a number from
    // being refused on it, and the draw gives the holder up rather than hand out
    // an endpoint its own connect would run out of time on.
    for _ in 0..32 {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let address = socket.local_addr().unwrap();
        if taken.contains(&address) {
            continue;
        }
        drop(socket);
        return (address, None);
    }
    panic!(
        "every number the host offered in 32 draws was one of the proxy's listen ports, and \
         the draw has no closed upstream left to hand out, held or not"
    );
}

/// How many times a connect that has not answered inside its wait is asked
/// again before the draw stops asking. The first connect to a number this
/// process has just bound can be spent on the bind still being seen by the host,
/// so one unanswered probe is not yet an answer, and a host that has still not
/// answered by the last one is one this helper will not hand out held: the draw
/// takes a fresh number, and a host that will not refuse any of them is given a
/// number nothing holds.
#[cfg(test)]
const PROBE_ATTEMPTS: usize = 3;

/// Ask this host what a connect to `address` is answered with: `true` where it
/// refused, which is the answer this family's runs are asked to end on, and
/// `false` where it had not answered inside its waits.
///
/// A refusal comes back at once from the loopback. The wait is short and is
/// only ever spent on a host that does not answer at once; it is not a bound on
/// anything that comes from outside.
///
/// A host that answers otherwise is not worked around. Something else holds
/// the number and may be listening on it, so the draw fails here and names the
/// address and the answer instead. A host that does not answer at all is
/// `false`, and its caller draws a fresh number rather than handing out an
/// endpoint it has watched fail to answer: the connect the run makes is the same
/// connect, and a number that has not refused once is not a number whose refusal
/// is on offer. A host that answers that way to every draw is one whose holder is
/// given up, because on it holding is what keeps the number from being refused.
#[cfg(test)]
fn probe_refusal(address: SocketAddr) -> bool {
    let wait = Duration::from_secs(1);
    for attempt in 1..=PROBE_ATTEMPTS {
        match std::net::TcpStream::connect_timeout(&address, wait) {
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => return true,
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => continue,
            answered => panic!(
                "the closed upstream {address} was answered with {answered:?} on probe \
                 attempt {attempt} of {PROBE_ATTEMPTS}, so something other than a held \
                 socket answers a connect to a number this process bound, and the draw \
                 will not hand out a number it cannot reserve"
            ),
        }
    }
    false
}

/// Bind `count` proxy listeners, then one closed upstream per listener.
///
/// Listeners stay bound. Each closed port is chosen only after that, so it
/// is not a listen port, and the caller must not bind port 0 afterwards. The
/// addresses come back beside the sockets that hold them, so a caller that
/// hands the addresses to a proxy can still keep the sockets for as long as
/// its run asks for those addresses to be refused. A draw whose host *answers*
/// a held port with something other than a refusal stops here rather than
/// handing out a number something else listens on, and a draw whose host has
/// not answered takes a fresh number rather than handing out an endpoint it has
/// watched fail to refuse. A host that refuses none of them comes back with
/// nothing holding it, and there is no socket to keep for it.
#[cfg(test)]
pub(crate) fn listeners_and_closed(
    count: usize,
) -> (
    Vec<std::net::TcpListener>,
    Vec<SocketAddr>,
    Vec<tokio::net::TcpSocket>,
) {
    let listeners: Vec<_> = (0..count)
        .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
        .collect();
    let mut taken: Vec<SocketAddr> = listeners
        .iter()
        .map(|listener| listener.local_addr().unwrap())
        .collect();
    let mut addresses = Vec::with_capacity(count);
    let mut holds = Vec::with_capacity(count);
    for _ in 0..count {
        let (address, hold) = closed_upstream(&taken);
        taken.push(address);
        addresses.push(address);
        // Only where the number came back held: on a host that refuses nothing
        // it holds, the address is handed out with no socket behind it.
        if let Some(hold) = hold {
            holds.push(hold);
        }
    }
    (listeners, addresses, holds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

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
        // Two upstreams with nothing listening: one the harness is stopping,
        // one that is meant to be up. Listeners are bound first. Each closed
        // port is a bind of port 0 held by a socket that never listens, so it
        // is not a listen port and no other draw is given it. The sockets are
        // kept to the end of this test, past every connect that asks for the
        // refusal and past the harness's own exchange with them.
        let (listeners, closed, _holds) = listeners_and_closed(2);
        let stopped = closed[0];
        let up = closed[1];
        let refused = std::net::TcpStream::connect(stopped).unwrap_err();
        assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused);
        let (addresses, proxies) = Proxies::start_bound(listeners, &[stopped, up], &paths).unwrap();
        assert!(
            addresses
                .iter()
                .all(|address| *address != stopped && *address != up)
        );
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
        // Only the refusal while the upstream was meant to be up counts.
        let error = proxies.finish().unwrap_err();
        assert!(error.contains("recorded 1 failure(s)"), "{error}");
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

    /// A host that refuses none of the numbers it is asked about is not stopped:
    /// it is given a number with nothing holding it, because holding is what
    /// makes such a number unrefusable, and the unheld number is the shape
    /// TASKS.md's R41 row records as refused on every platform.
    #[test]
    fn a_host_that_refuses_nothing_is_given_a_number_nothing_holds() {
        let asked = std::sync::Mutex::new(Vec::new());
        let (address, hold) = closed_upstream_where(&[], |candidate| {
            asked
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(candidate);
            false
        });
        assert_eq!(
            asked
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .len(),
            32,
            "the draw gave the holder up before it ran out of numbers"
        );
        assert!(
            hold.is_none(),
            "a host that refuses none was given a number something holds"
        );
        // Free, which is what the fallback promises and what makes the number a
        // refused one where a held socket draws silence. Given up at once, so
        // this proof is not the number's next holder.
        let free = std::net::TcpListener::bind(address).expect("the number is not free");
        drop(free);
    }

    /// The number handed out is the one this host refused, and a number it did
    /// not refuse is passed over for a fresh draw and not given out.
    #[test]
    fn the_draw_passes_over_a_number_the_host_did_not_refuse() {
        let asked = std::sync::Mutex::new(Vec::new());
        let (address, hold) = closed_upstream_where(&[], |candidate| {
            let mut asked = asked.lock().unwrap_or_else(|poison| poison.into_inner());
            asked.push(candidate);
            asked.len() > 1
        });
        let asked = asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(asked.len(), 2, "the silent number was asked for again");
        assert_eq!(
            address, asked[1],
            "the number handed out is not the refused one"
        );
        let error = std::net::TcpStream::connect(asked[1]).unwrap_err();
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::ConnectionRefused,
            "the number handed out does not refuse"
        );
        drop(hold);
    }
}
