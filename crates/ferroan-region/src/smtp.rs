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
//   Source/OpenSim.Region.CoreModules/Scripting/EMailModules/EmailModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's outbound mail transport (Q370b, row P4.F3.6b).
//!
//! [`crate::email`] ports `EmailModule.cs`'s decisions — the caps, the throttles
//! and the message the pin builds — and records what it would have sent, because
//! at that row `World.RequestModuleInterface<IEmailModule>()` answered nothing and
//! no mail could leave. This module is the other half: the `[SMTP]` settings that
//! say which server to talk to, and one bounded queue that carries the message
//! there off the frame.
//!
//! The pin hands every message to MailKit on the thread that called `SendEmail`
//! and bounds nothing (`Source/OpenSim.Region.CoreModules/Scripting/EMailModules/EmailModule.cs`
//! 468-506 at Pin10 `7dbaf74dd6`), so a server that accepts the connection and
//! then stalls holds a script for as long as its socket does. Ferroan queues the
//! message for a single transport task instead: [`Egress::submit`] never blocks, a
//! full queue or a message past the byte bound drops the mail and reports it, and
//! the connect and the whole dialogue each carry a deadline
//! (`docs/limits/email.egress-queue.md`, `email.egress-bytes.md`,
//! `email.connect-seconds.md`, `email.send-seconds.md`,
//! `email.reply-line-bytes.md` and `email.reply-bytes.md`).
//!
//! Nothing here logs a mail's text, and nothing here can print the password:
//! [`Secret`] carries no `Debug`, so [`SmtpSettings`] and [`Egress`] carry no
//! derived one either and both write their own, which name the host and the
//! queue's depth and nothing else. The one line the transport writes about a
//! delivered mail names the recipient address and the sending object, which is
//! what the pin's `LogInformation` at 509 does.

use std::fmt;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant, SystemTime};

use base64::Engine;
use ferroan_diag::{Kind, drop_bound, refuse};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::{Notify, mpsc};

use crate::email::SmtpRecord;

const ROUTE: &str = "email";

/// Depth of the egress queue (`docs/limits/email.egress-queue.md`).
pub const EGRESS_QUEUE: usize = 64;

/// Bytes of message text the egress queue holds at once
/// (`docs/limits/email.egress-bytes.md`).
pub const EGRESS_BYTES: usize = 8 * 1024 * 1024;

/// Seconds one outbound connect may take (`docs/limits/email.connect-seconds.md`).
pub const CONNECT_SECONDS: u64 = 10;

/// Seconds one outbound mail's whole dialogue may take, connect included
/// (`docs/limits/email.send-seconds.md`).
pub const SEND_SECONDS: u64 = 60;

/// Bytes one inbound SMTP reply line may occupy
/// (`docs/limits/email.reply-line-bytes.md`).
pub const REPLY_LINE_BYTES: usize = 4096;

/// Bytes one whole inbound reply may occupy, its lines together
/// (`docs/limits/email.reply-bytes.md`). The line bound above does not bound a
/// reply: a host answering `250-a` forever sends one line after another and none
/// of them ends the reply, so without this the lines [`Reader::read_reply`]
/// keeps grow until [`SEND_SECONDS`] runs out.
pub const REPLY_BYTES: usize = 64 * 1024;

/// Challenges one `AUTH LOGIN` dialogue answers
/// (`docs/limits/email.login-challenges.md`). The LOGIN mechanism answers the
/// host's first challenge with the configured login and its second with the
/// password, so a third challenge is past what the mechanism has to say. The
/// count is the mechanism's own and not the host's: a host that keeps answering
/// `334` is refused under [`Failure::AuthTooManyChallenges`] rather than sent
/// another credential, however many challenges it sends.
pub const LOGIN_CHALLENGES: usize = 2;

/// Bytes read from the socket at a time.
const READ_CHUNK: usize = 512;

/// The two deadlines [`deliver`] runs under, nested rather than consecutive: the
/// send deadline wraps the whole delivery, the connect included, and the connect
/// deadline runs inside it, so one mail holds the transport for at most the send's
/// figure however slow the host is.
///
/// Production always takes [`Default`], which is the pair
/// `docs/limits/email.connect-seconds.md` and `email.send-seconds.md` record, and
/// the readout [`refuse`] writes carries those same values. The crate-private
/// setter exists so the two deadline branches can be exercised without a
/// ten-second and a sixty-second wait: a test shortens them and asserts the
/// refusal is reported under the right id, and a separate test pins
/// [`CONNECT_SECONDS`] and [`SEND_SECONDS`] against the two files, so shortening
/// one here cannot move the production bound.
#[derive(Clone, Copy)]
struct Deadlines {
    connect: Duration,
    send: Duration,
}

impl Default for Deadlines {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(CONNECT_SECONDS),
            send: Duration::from_secs(SEND_SECONDS),
        }
    }
}

/// `System.Net.Security.SslPolicyErrors` at the .NET the pin builds against.
/// `EmailModule.cs` 177-182 inverts a mask made of these two flags and
/// `smptValidateServerCertificate` at 363-367 accepts only when
/// `(sslPolicyErrors & mask) == SslPolicyErrors.None`.
const POLICY_NONE: i32 = 0;
pub(crate) const POLICY_NAME_MISMATCH: i32 = 2;
pub(crate) const POLICY_CHAIN_ERRORS: i32 = 4;

/// A configured secret. No `Debug` on purpose: a derived one would put the
/// password in every log line and every error that carries a `SmtpSettings`.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: String) -> Self {
        Self(text)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The one reader is [`authenticate`], which writes it to the server and
    /// nowhere else.
    fn wire(&self) -> &str {
        &self.0
    }
}

/// What `SMTP_SERVER_TLS` asks for. `EmailModule.cs` 491-499 passes
/// `SecureSocketOptions.StartTls` when the key is true and MailKit's two-argument
/// `Connect` — which is `SecureSocketOptions.Auto` — when it is not, so a false
/// still upgrades to TLS when the server advertises `STARTTLS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tls {
    /// Upgrade, and fail when the server does not advertise `STARTTLS`.
    StartTls,
    /// Upgrade when the server advertises `STARTTLS`, and stay in the clear when
    /// it does not.
    Auto,
}

/// The `[SMTP]` block after `Initialise` (`EmailModule.cs` 113-214 at Pin10),
/// reduced to what a transport needs. The module's own decisions — the caps, the
/// throttles and the message — stay in [`crate::email::EmailConfig`].
///
/// `Clone` because [`crate::config::RegionConfig`] derives it and carries the
/// whole `[SMTP]` block; the password rides along as the pin's own string field
/// does, and [`Secret`] has no `Debug` so a clone cannot be printed.
#[derive(Clone)]
pub struct SmtpSettings {
    /// `SMTP_SERVER_HOSTNAME`. `Initialise` has already resolved it once (158-164).
    pub host: String,
    /// `SMTP_SERVER_PORT`, default 25. The pin stores `Convert.ToInt32`'s answer,
    /// which is any signed 32-bit value including one outside [0, 65535], and
    /// fails at connect; [`deliver`] refuses one that does not fit with the same
    /// line a failed connect writes, so the module starts as the pin's does.
    pub port: i32,
    /// `SMTP_SERVER_TLS`, default false.
    pub tls: Tls,
    /// `SMTP_SERVER_LOGIN`, empty when the key is absent.
    pub login: String,
    /// `SMTP_SERVER_PASSWORD`, empty when the key is absent. Never printed.
    pub password: Secret,
    /// `SMTP_VerifyCertChain`, default true.
    pub verify_chain: bool,
    /// `SMTP_VerifyCertNames`, default true.
    pub verify_names: bool,
    /// The name the transport gives in `EHLO`. MailKit sends the machine's own
    /// name there; Ferroan has no portable way to read one, so it sends the
    /// region's configured host name, which is the identity the pin already puts
    /// in the `From:` address. `docs/found/Q370b.md` records the difference.
    pub ehlo: String,
}

impl fmt::Debug for SmtpSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpSettings")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("tls", &self.tls)
            .field("login", &self.login)
            .field(
                "password",
                &if self.password.is_empty() {
                    "<empty>"
                } else {
                    "<set>"
                },
            )
            .field("verify_chain", &self.verify_chain)
            .field("verify_names", &self.verify_names)
            .field("ehlo", &self.ehlo)
            .finish()
    }
}

/// One message waiting for the transport.
///
/// Public because [`Egress::new`] hands its receiver out and [`Egress::spawn`]
/// takes it back, and a private type cannot appear in either signature; its
/// fields stay private, so this is an opaque token between the two calls and
/// nothing outside the module can read a queued message.
pub struct Queued {
    /// What the transport may log: the recipient's display form and the sending
    /// object. The message text stays in `encoded`.
    to: String,
    task_id: String,
    /// The bare recipient address, which is what `RCPT TO` takes.
    to_address: String,
    /// The bare sender address, which is what `MAIL FROM` takes.
    /// `SmtpRecord::from` is `MailboxAddress.ToString()` and carries a display
    /// name when the operator configured one.
    from_address: String,
    encoded: Vec<u8>,
    bytes: usize,
}

/// The bounded queue between `EmailModule::send` and the one transport task.
#[derive(Clone)]
pub struct Egress {
    tx: mpsc::Sender<Queued>,
    depth: Arc<AtomicUsize>,
    bytes: Arc<AtomicUsize>,
    settings: Arc<SmtpSettings>,
    deadlines: Deadlines,
}

impl fmt::Debug for Egress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Egress")
            .field("settings", &self.settings)
            .field("queued", &self.depth.load(Ordering::Acquire))
            .field("queued_bytes", &self.bytes.load(Ordering::Acquire))
            .finish()
    }
}

/// Where one message stopped. Every [`Failure::text`] is a fixed string, so a
/// failure can be logged without the mail's text or the password reaching it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Connect,
    Greeting,
    StartTlsRequired,
    Handshake,
    Ehlo,
    AuthUnsupported,
    AuthRejected,
    AuthTooManyChallenges,
    MailFrom,
    RcptTo,
    Data,
    Message,
    ReplyLine,
    ReplyBytes,
}

impl Failure {
    /// The pin logs `"[EMAIL]: DefaultEmailModule Exception: " + e.Message`
    /// (511-514). This is the fixed text Ferroan puts where the exception message
    /// was, so no line here can carry a script's text or the password.
    fn text(self) -> &'static str {
        match self {
            Self::Connect => "the mail host could not be reached",
            Self::Greeting => "the mail host did not answer 220",
            Self::StartTlsRequired => "the server did not advertise STARTTLS",
            Self::Handshake => "the TLS handshake failed",
            Self::Ehlo => "the server refused EHLO",
            Self::AuthUnsupported => "the server advertised no authentication Ferroan supports",
            Self::AuthRejected => "the server refused the login",
            Self::AuthTooManyChallenges => {
                "the server kept challenging after the login and the password"
            }
            Self::MailFrom => "the server refused MAIL FROM",
            Self::RcptTo => "the server refused RCPT TO",
            Self::Data => "the server refused DATA",
            Self::Message => "the server refused the message",
            Self::ReplyLine => "the server's reply ran past the line bound",
            Self::ReplyBytes => "the server's reply ran past the reply bound",
        }
    }
}

impl Egress {
    /// Build the queue and the receiver its transport task drains.
    pub fn new(settings: SmtpSettings) -> (Self, mpsc::Receiver<Queued>) {
        let (tx, rx) = mpsc::channel(EGRESS_QUEUE);
        (
            Self {
                tx,
                depth: Arc::new(AtomicUsize::new(0)),
                bytes: Arc::new(AtomicUsize::new(0)),
                settings: Arc::new(settings),
                deadlines: Deadlines::default(),
            },
            rx,
        )
    }

    /// Shorten the two deadlines. Tests only: see [`Deadlines`].
    #[cfg(test)]
    pub(crate) fn with_deadlines(mut self, connect: Duration, send: Duration) -> Self {
        self.deadlines = Deadlines { connect, send };
        self
    }

    /// Hand one message to the transport. Never blocks and never waits for the
    /// server: `false` means the mail was dropped, which [`ferroan_diag`] has
    /// already counted and logged under the bound it crossed.
    ///
    /// The two counters are made before the message crosses to the worker and
    /// handed back on either refusal, and the order is the point: the worker
    /// subtracts what it receives, so a count made after `try_send`
    /// can be subtracted before it is made — the worker's task runs on another
    /// thread the instant the message is in the channel, and a submitter preempted
    /// between the send and the add leaves both counters reading wrapped for the
    /// window, a concurrent submit refusing a mail that fits under an observed
    /// figure near `usize::MAX`, and the held report carrying the same wrapped
    /// figure. Made before the send, the add always precedes the message's
    /// visibility and the subtraction can never outrun it.
    pub fn submit(&self, record: &SmtpRecord) -> bool {
        let encoded = encode(record, &self.settings.ehlo);
        let len = encoded.len();
        // One check, not two: a message over the bound on its own crosses it the same
        // way as one that only crosses it once the queue's own bytes are added, and
        // `0 + len` is `len`.
        let held = self.bytes.load(Ordering::Acquire);
        if held.saturating_add(len) > EGRESS_BYTES {
            drop_bound(
                ferroan_diag::EMAIL_EGRESS_BYTES,
                Kind::Hard,
                EGRESS_BYTES as u64,
                held.saturating_add(len) as u64,
                ROUTE,
            );
            return false;
        }
        self.depth.fetch_add(1, Ordering::AcqRel);
        self.bytes.fetch_add(len, Ordering::AcqRel);
        match self.tx.try_send(Queued {
            to: record.to.clone(),
            task_id: record.task_id.clone(),
            to_address: record.address.clone(),
            from_address: record.from_address.clone(),
            encoded,
            bytes: len,
        }) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                self.depth.fetch_sub(1, Ordering::AcqRel);
                self.bytes.fetch_sub(len, Ordering::AcqRel);
                drop_bound(
                    ferroan_diag::EMAIL_EGRESS_QUEUE,
                    Kind::Hard,
                    EGRESS_QUEUE as u64,
                    self.depth.load(Ordering::Acquire) as u64 + 1,
                    ROUTE,
                );
                false
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                self.depth.fetch_sub(1, Ordering::AcqRel);
                self.bytes.fetch_sub(len, Ordering::AcqRel);
                drop_bound(
                    ferroan_diag::EMAIL_EGRESS_QUEUE,
                    Kind::Hard,
                    EGRESS_QUEUE as u64,
                    0,
                    ROUTE,
                );
                false
            }
        }
    }

    /// The transport task. One task for the region's lifetime, not one per call
    /// ([D6]): it drains the queue until the region tells it to stop, and mail
    /// still held at that point is dropped and counted, because the pin's
    /// `Close()` leaves the module's own queues to its disposal and an outbound
    /// message the pin never queued has no equivalent to keep.
    ///
    /// The count rides on `HeldReporter`, a guard inside the future, and not on
    /// the statements after the loop. The region's close notifies and then
    /// aborts the handle in one synchronous block (`crate::startup`'s
    /// `EmailEgress::drop`), and an aborted task's future is dropped without being
    /// polled again, so a report written after the loop would be skipped on the
    /// one path it exists for. A guard is dropped however its future ends: by the
    /// stop, by the sender closing, or by the cancellation.
    pub fn spawn(
        &self,
        mut rx: mpsc::Receiver<Queued>,
        shutdown: Arc<Notify>,
    ) -> tokio::task::JoinHandle<()> {
        let settings = self.settings.clone();
        let depth = self.depth.clone();
        let bytes = self.bytes.clone();
        let deadlines = self.deadlines;
        let held_report = HeldReporter {
            depth: Arc::clone(&depth),
        };
        tokio::spawn(async move {
            let _held_report = held_report;
            let stopped = shutdown.notified();
            tokio::pin!(stopped);
            loop {
                // `biased`, and the stop first: when the region closes with mail
                // still queued, both branches are ready and an unordered `select!`
                // would deliver another message before noticing. The region's close
                // ends the worker, so the held count is the whole queue.
                tokio::select! {
                    biased;
                    _ = &mut stopped => break,
                    item = rx.recv() => {
                        let Some(queued) = item else { break };
                        depth.fetch_sub(1, Ordering::AcqRel);
                        bytes.fetch_sub(queued.bytes, Ordering::AcqRel);
                        deliver(&settings, &queued, deadlines).await;
                    }
                }
            }
        })
    }
}

/// Counts the mail the egress queue still held when its worker's future ended.
///
/// A `Drop` guard and not a statement after the worker's loop, so that the count
/// is written when the task is cancelled as well as when it stops of its own;
/// see [`Egress::spawn`]. The queue's depth is the counter, and a worker that
/// drained it holds nothing to report.
struct HeldReporter {
    depth: Arc<AtomicUsize>,
}

impl Drop for HeldReporter {
    fn drop(&mut self) {
        let held = self.depth.load(Ordering::Acquire);
        if held > 0 {
            drop_bound(
                ferroan_diag::EMAIL_EGRESS_QUEUE,
                Kind::Hard,
                EGRESS_QUEUE as u64,
                held as u64,
                ROUTE,
            );
        }
    }
}

/// One message's whole delivery — the connect and the dialogue — under the send
/// deadline, with the connect inside it under its own, shorter bound.
///
/// The deadlines are nested and not consecutive, so the elapsed the send refusal
/// reads is the whole delivery's and cannot run past the bound it is reported
/// under; the connect's deadline is the shorter of the two in production, so a
/// connect that stalls is refused under [`CONNECT_SECONDS`] before the send's can
/// fire. Both refusals read their observed figure from this one `started`: the
/// connect's is the connect's own elapsed, which is what
/// `docs/limits/email.connect-seconds.md` and the catalog's comment for that id
/// both promise the readout carries.
async fn deliver(settings: &SmtpSettings, queued: &Queued, deadlines: Deadlines) {
    let started = Instant::now();
    // A configured port outside [0, 65535] cannot be connected to. The pin starts
    // with it and MailKit throws at `Connect`, which 511-514 catches into one
    // `LogError`; this writes the same line and drops the mail.
    let Ok(port) = u16::try_from(settings.port) else {
        tracing::error!(host = %settings.host, "{}", Failure::Connect.text());
        return;
    };
    let delivered = tokio::time::timeout(deadlines.send, async {
        let stream = match tokio::time::timeout(deadlines.connect, async {
            TcpStream::connect((settings.host.as_str(), port)).await
        })
        .await
        {
            Err(_) => {
                let configured = deadlines.connect.as_millis();
                let elapsed = started.elapsed().as_millis();
                refuse(
                    ferroan_diag::EMAIL_CONNECT_SECONDS,
                    Kind::Hard,
                    u64::try_from(configured).unwrap_or(u64::MAX),
                    u64::try_from(elapsed).unwrap_or(u64::MAX),
                    ROUTE,
                );
                return;
            }
            Ok(Err(_)) => {
                tracing::error!(host = %settings.host, "{}", Failure::Connect.text());
                return;
            }
            Ok(Ok(stream)) => stream,
        };

        let mut reader = Reader {
            wire: Some(Wire::Plain(stream)),
            buf: Vec::new(),
        };
        match dialogue(&mut reader, settings, queued).await {
            Ok(()) => tracing::info!(
                address = %queued.to,
                object = %queued.task_id,
                host = %settings.ehlo,
                "EMail sent to: {} from object: {}@{}",
                queued.to,
                queued.task_id,
                settings.ehlo
            ),
            Err(failure) => tracing::error!(
                step = ?failure,
                "DefaultEmailModule Exception: {}",
                failure.text()
            ),
        }
    })
    .await;
    if delivered.is_err() {
        let elapsed = started.elapsed().as_millis();
        refuse(
            ferroan_diag::EMAIL_SEND_SECONDS,
            Kind::Hard,
            u64::try_from(deadlines.send.as_millis()).unwrap_or(u64::MAX),
            u64::try_from(elapsed).unwrap_or(u64::MAX),
            ROUTE,
        );
    }
}

/// Greeting, `EHLO`, the optional upgrade and the `EHLO` that follows it, then
/// the message.
async fn dialogue(
    reader: &mut Reader,
    settings: &SmtpSettings,
    queued: &Queued,
) -> Result<(), Failure> {
    await_code(reader, 220, Failure::Greeting).await?;
    let mut advertised = ehlo(reader, settings).await?;
    if advertised.starttls {
        advertised = upgrade(reader, settings).await?;
    } else if matches!(settings.tls, Tls::StartTls) {
        return Err(Failure::StartTlsRequired);
    }
    authenticate(reader, settings, &advertised).await?;
    mail_from(reader, queued, &advertised).await?;
    reader
        .write_line(format!("RCPT TO:<{}>", envelope(&queued.to_address)))
        .await
        .map_err(|_| Failure::Connect)?;
    await_code(reader, 250, Failure::RcptTo).await?;
    reader
        .write_line("DATA".to_owned())
        .await
        .map_err(|_| Failure::Connect)?;
    await_code(reader, 354, Failure::Data).await?;
    reader
        .write_all(&queued.encoded)
        .await
        .map_err(|_| Failure::Message)?;
    // A DATA section ends with a line holding a single dot preceded by the CRLF that
    // closes the line before it, written whether or not the message already ended with
    // one. `fixtures/email-wire`'s `body-empty` case fixes this: its text ends with two
    // line feeds, [`body`] reduces them to one CRLF, and the message the recording
    // captured still ends with that CRLF — so the pair follows it rather than standing
    // in for it. The receiver therefore sees one blank line before the dot, which is
    // what the pin's own client puts on the wire.
    reader
        .write_all(b"\r\n.\r\n")
        .await
        .map_err(|_| Failure::Message)?;
    reader.flush().await.map_err(|_| Failure::Message)?;
    await_code(reader, 250, Failure::Message).await?;
    reader.write_line("QUIT".to_owned()).await.ok();
    Ok(())
}

/// What the server's last `EHLO` advertised.
struct Advertised {
    size: bool,
    starttls: bool,
    auth_plain: bool,
    auth_login: bool,
}

/// `EHLO <name>` and the extensions the reply advertises. MailKit re-sends
/// `EHLO` after a `STARTTLS` upgrade and Ferroan does the same, so the reply the
/// rest of the dialogue trusts is always the one after the upgrade.
async fn ehlo(reader: &mut Reader, settings: &SmtpSettings) -> Result<Advertised, Failure> {
    reader
        .write_line(format!("EHLO {}", envelope(&settings.ehlo)))
        .await
        .map_err(|_| Failure::Connect)?;
    let reply = reader.read_reply().await?;
    if reply.code != 250 {
        return Err(Failure::Ehlo);
    }
    let mut advertised = Advertised {
        size: false,
        starttls: false,
        auth_plain: false,
        auth_login: false,
    };
    for line in &reply.lines {
        let (keyword, rest) = split_keyword(line);
        match keyword.as_str() {
            "SIZE" => advertised.size = true,
            "STARTTLS" => advertised.starttls = true,
            "AUTH" => {
                advertised.auth_plain = rest
                    .split(|b| b.is_ascii_whitespace())
                    .any(|m| m.eq_ignore_ascii_case(b"PLAIN"));
                advertised.auth_login = rest
                    .split(|b| b.is_ascii_whitespace())
                    .any(|m| m.eq_ignore_ascii_case(b"LOGIN"));
            }
            _ => {}
        }
    }
    Ok(advertised)
}

/// One reply line's keyword and the rest of it, the separator and the leading
/// blanks removed. The keyword is upper-cased because RFC 5321 4.2 makes an
/// extension keyword case-insensitive and MailKit compares it that way, so a
/// server answering `250-starttls` is read the same as one answering
/// `250-STARTTLS`.
fn split_keyword(line: &[u8]) -> (String, &[u8]) {
    let mut rest = line;
    if rest.first().is_some_and(|b| *b == b'-' || *b == b' ') {
        rest = &rest[1..];
    }
    while rest.first().is_some_and(|b| *b == b' ' || *b == b'\t') {
        rest = &rest[1..];
    }
    match rest.iter().position(|b| b.is_ascii_whitespace()) {
        Some(at) => (
            String::from_utf8_lossy(&rest[..at]).to_ascii_uppercase(),
            &rest[at..],
        ),
        None => (
            String::from_utf8_lossy(rest).to_ascii_uppercase(),
            &rest[rest.len()..],
        ),
    }
}

/// `STARTTLS`, the handshake, and the `EHLO` that follows it.
async fn upgrade(reader: &mut Reader, settings: &SmtpSettings) -> Result<Advertised, Failure> {
    reader
        .write_line("STARTTLS".to_owned())
        .await
        .map_err(|_| Failure::Connect)?;
    await_code(reader, 220, Failure::Handshake).await?;
    let Some(wire) = reader.wire.take() else {
        return Err(Failure::Handshake);
    };
    let plain = match wire {
        Wire::Plain(stream) => stream,
        Wire::Tls(_) => return Err(Failure::Handshake),
    };
    reader.buf.clear();
    // `SMTP_SERVER_HOSTNAME` is the text the pin hands MailKit and the text the
    // socket is opened to; a handshake needs the host alone, so the configured
    // text goes through the same `OSHHTPHost` grammar the DNS gate used and the
    // host it kept is the name the certificate is checked against.
    let host = match ferroan_config::grid_info::HostUri::parse(&settings.host) {
        ferroan_config::grid_info::Parsed::Valid(parsed) => parsed.host().to_owned(),
        ferroan_config::grid_info::Parsed::Empty | ferroan_config::grid_info::Parsed::Invalid => {
            return Err(Failure::Handshake);
        }
    };
    let name = rustls::pki_types::ServerName::try_from(host).map_err(|_| Failure::Handshake)?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(client_config(settings)?));
    let stream = connector
        .connect(name, plain)
        .await
        .map_err(|_| Failure::Handshake)?;
    reader.wire = Some(Wire::Tls(Pin::new(Box::new(stream))));
    ehlo(reader, settings).await
}

/// The mechanism the pin's MailKit picks, from the two a configured login and
/// password can be handed for. `EmailModule.cs` 501-502 calls
/// `Authenticate(login, password)` with no mechanism preference, and MailKit
/// 4.18.2 ranks the server's advertised mechanisms by its own security order —
/// SCRAM, NTLM, DIGEST-MD5 and CRAM-MD5 above PLAIN, PLAIN above LOGIN
/// (`SaslMechanism.RankedAuthenticationMechanisms`) — and uses the first one it
/// can build from those credentials, whatever order the server listed them in.
/// A host advertising `AUTH PLAIN` therefore gets the `AUTH PLAIN` token; a host
/// advertising only `AUTH LOGIN` gets the LOGIN challenge flow the
/// `auth-login-only` recording case fixes: the bare command, then the login and
/// the password as two base64 responses under the 334s the server sends between
/// them. `SaslMechanismLogin` sends no initial response and ignores the
/// challenge text; MailKit accepts a 235 wherever it comes and any other code
/// is a refusal. The pin authenticates only when the login and the password are
/// both non-empty.
///
/// A host answering `334` past [`LOGIN_CHALLENGES`] is refused under
/// [`Failure::AuthTooManyChallenges`]: the mechanism has a response for the
/// login and for the password and for nothing after them, so the number of
/// challenges answered comes from the mechanism and not from the host.
/// MailKit's own driver, asked for a response once the mechanism is
/// authenticated, puts an empty line on the wire and loops while the host keeps
/// answering `334`;
/// [D-Q370b-the-login-loop-is-bounded-at-two-challenges](../../../docs/decisions/D-Q370b-the-login-loop-is-bounded-at-two-challenges.md)
/// records why Ferroan refuses there instead.
///
/// Ferroan implements PLAIN and LOGIN only, so a host advertising just one of
/// the stronger mechanisms is refused under [`Failure::AuthUnsupported`] where
/// the pin would negotiate it; the crate's entry records that difference.
async fn authenticate(
    reader: &mut Reader,
    settings: &SmtpSettings,
    advertised: &Advertised,
) -> Result<(), Failure> {
    if settings.login.is_empty() || settings.password.is_empty() {
        return Ok(());
    }
    if advertised.auth_plain {
        let secret = format!("\0{}\0{}", settings.login, settings.password.wire());
        let token = base64::engine::general_purpose::STANDARD.encode(secret.as_bytes());
        reader
            .write_line(format!("AUTH PLAIN {token}"))
            .await
            .map_err(|_| Failure::Connect)?;
        await_code(reader, 235, Failure::AuthRejected).await?;
        return Ok(());
    }
    if !advertised.auth_login {
        return Err(Failure::AuthUnsupported);
    }
    reader
        .write_line("AUTH LOGIN".to_owned())
        .await
        .map_err(|_| Failure::Connect)?;
    // The bound is the mechanism's and not the host's: two challenges answered,
    // then a refusal whatever the host sends. [`LOGIN_CHALLENGES`] carries the
    // figure and the divergence it records.
    let mut challenges = 0;
    loop {
        let reply = reader.read_reply().await?;
        if reply.code == 235 {
            return Ok(());
        }
        if reply.code != 334 {
            return Err(Failure::AuthRejected);
        }
        challenges += 1;
        if challenges > LOGIN_CHALLENGES {
            refuse(
                ferroan_diag::EMAIL_LOGIN_CHALLENGES,
                Kind::Hard,
                LOGIN_CHALLENGES as u64,
                challenges as u64,
                ROUTE,
            );
            return Err(Failure::AuthTooManyChallenges);
        }
        let bytes = if challenges == 1 {
            settings.login.as_bytes()
        } else {
            settings.password.wire().as_bytes()
        };
        respond(reader, bytes).await?;
    }
}

/// One LOGIN challenge response: the credential's bytes base64-encoded, on
/// their own line, which is the shape `SaslMechanismLogin`'s answers take.
async fn respond(reader: &mut Reader, bytes: &[u8]) -> Result<(), Failure> {
    let token = base64::engine::general_purpose::STANDARD.encode(bytes);
    reader.write_line(token).await.map_err(|_| Failure::Connect)
}

async fn mail_from(
    reader: &mut Reader,
    queued: &Queued,
    advertised: &Advertised,
) -> Result<(), Failure> {
    let mut command = format!("MAIL FROM:<{}>", envelope(&queued.from_address));
    if advertised.size {
        command.push_str(&format!(" SIZE={}", queued.bytes));
    }
    reader
        .write_line(command)
        .await
        .map_err(|_| Failure::Connect)?;
    await_code(reader, 250, Failure::MailFrom).await?;
    Ok(())
}

/// The connection, and the bytes of it read but not yet split into lines. The
/// wire is optional so the `STARTTLS` upgrade can take the plain stream out and
/// put the encrypted one in its place.
struct Reader {
    wire: Option<Wire>,
    buf: Vec<u8>,
}

/// The connection, in the clear or after a `STARTTLS` upgrade. The encrypted
/// stream is boxed so `Wire` is `Unpin` whatever `TlsStream` needs of itself.
enum Wire {
    Plain(TcpStream),
    Tls(Pin<Box<tokio_rustls::client::TlsStream<TcpStream>>>),
}

impl AsyncRead for Wire {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Wire::Plain(stream) => Pin::new(stream).poll_read(cx, buf),
            // `as_mut` hands back the `Pin<&mut TlsStream>` the boxed stream
            // already is, so no further pinning is needed and neither variant
            // asks `TlsStream` to be `Unpin`.
            Wire::Tls(stream) => stream.as_mut().poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Wire {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Wire::Plain(stream) => Pin::new(stream).poll_write(cx, buf),
            Wire::Tls(stream) => stream.as_mut().poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Wire::Plain(stream) => Pin::new(stream).poll_flush(cx),
            Wire::Tls(stream) => stream.as_mut().poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Wire::Plain(stream) => Pin::new(stream).poll_shutdown(cx),
            Wire::Tls(stream) => stream.as_mut().poll_shutdown(cx),
        }
    }
}

impl AsyncRead for Reader {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut().wire.as_mut() {
            Some(wire) => Pin::new(wire).poll_read(cx, buf),
            None => Poll::Ready(Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the connection is gone",
            ))),
        }
    }
}

impl AsyncWrite for Reader {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut().wire.as_mut() {
            Some(wire) => Pin::new(wire).poll_write(cx, buf),
            None => Poll::Ready(Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the connection is gone",
            ))),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut().wire.as_mut() {
            Some(wire) => Pin::new(wire).poll_flush(cx),
            None => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut().wire.as_mut() {
            Some(wire) => Pin::new(wire).poll_shutdown(cx),
            None => Poll::Ready(Ok(())),
        }
    }
}

impl Reader {
    async fn write_line(&mut self, line: String) -> io::Result<()> {
        self.write_all(line.as_bytes()).await?;
        self.write_all(b"\r\n").await?;
        self.flush().await
    }

    /// Read one reply line. The buffer holds the line being read plus the
    /// remainder of the chunk that brought it, so the bound is on the line and
    /// not on the socket's whole reply. A line reaching [`REPLY_LINE_BYTES`] with
    /// no terminator in it is refused under
    /// `docs/limits/email.reply-line-bytes.md`, the readout carrying the bytes read
    /// without one, and the mail is dropped.
    async fn line(&mut self) -> Result<Vec<u8>, Failure> {
        loop {
            if let Some(at) = self.buf.iter().position(|b| *b == b'\n') {
                let mut line = self.buf.drain(..=at).collect::<Vec<u8>>();
                if line.last() == Some(&b'\n') {
                    line.pop();
                }
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(line);
            }
            if self.buf.len() >= REPLY_LINE_BYTES {
                refuse(
                    ferroan_diag::EMAIL_REPLY_LINE_BYTES,
                    Kind::Hard,
                    REPLY_LINE_BYTES as u64,
                    self.buf.len() as u64,
                    ROUTE,
                );
                return Err(Failure::ReplyLine);
            }
            let mut chunk = [0u8; READ_CHUNK];
            let read = self.read(&mut chunk).await.map_err(|_| Failure::Connect)?;
            if read == 0 {
                return Err(Failure::Connect);
            }
            self.buf.extend_from_slice(&chunk[..read]);
        }
    }

    /// Read a whole reply: the code of its first line and the text of every
    /// line, continuations followed to the one that ends them.
    ///
    /// [`REPLY_LINE_BYTES`] bounds one line and says nothing about how many lines
    /// a reply may hold, so the reply carries a second bound of its own
    /// ([`REPLY_BYTES`], `docs/limits/email.reply-bytes.md`): a host answering
    /// `250-a` forever never ends the reply, and without the second bound the
    /// lines kept here grow until the dialogue deadline runs out. The check is
    /// before the push, so the bytes that cross the bound are never held.
    async fn read_reply(&mut self) -> Result<Reply, Failure> {
        let mut code = 0u16;
        let mut lines = Vec::new();
        let mut held = 0usize;
        loop {
            let line = self.line().await?;
            let head = &line[..line.len().min(3)];
            let got = std::str::from_utf8(head)
                .ok()
                .and_then(|text| text.parse::<u16>().ok())
                .unwrap_or(0);
            if lines.is_empty() {
                code = got;
            }
            let rest = line.get(3..).unwrap_or(b"");
            let continues = rest.first() == Some(&b'-');
            held += line.len();
            if held >= REPLY_BYTES {
                refuse(
                    ferroan_diag::EMAIL_REPLY_BYTES,
                    Kind::Hard,
                    REPLY_BYTES as u64,
                    held as u64,
                    ROUTE,
                );
                return Err(Failure::ReplyBytes);
            }
            lines.push(rest.to_vec());
            if !continues {
                return Ok(Reply { code, lines });
            }
        }
    }
}

/// One SMTP reply: the code and the text of each of its lines, separator still
/// attached so the caller can tell a continuation from the last one.
///
/// No `Debug` on purpose. The lines are the mail host's own text and the same
/// rule that keeps a mail's text out of a formatted output keeps this out of
/// one, so a test that wants the refusal compares the [`Failure`] and not the
/// reply.
struct Reply {
    code: u16,
    lines: Vec<Vec<u8>>,
}

/// Read one reply and require its code, answering `failure` when it is not the
/// code asked for.
///
/// Not called `expect`: this is a free function over a reply the mail host
/// wrote, not [`Result::expect`], and a name that reads as one makes an audit of
/// "no `unwrap` or `expect` on external input" spend its time clearing eight
/// lines that are none of that. Nothing here unwraps — the refusal is the
/// `Failure` the caller names.
async fn await_code(reader: &mut Reader, code: u16, failure: Failure) -> Result<(), Failure> {
    let reply = reader.read_reply().await?;
    if reply.code != code {
        return Err(failure);
    }
    Ok(())
}

/// The message the pin builds (`EmailModule.cs` 468-489) written the way MailKit
/// writes it: the same header order, CRLF between every line, and a body whose
/// bare line feeds become CRLF with a dot stuffed onto every line that starts
/// with one.
fn encode(record: &SmtpRecord, message_host: &str) -> Vec<u8> {
    let mut out = Vec::new();
    header(&mut out, "From", &record.from);
    header(&mut out, "Date", &rfc2822_date(record.date));
    header(&mut out, "Subject", &record.subject);
    header(
        &mut out,
        "Message-Id",
        &format!("<{}@{}>", record.message_id, envelope(message_host)),
    );
    header(&mut out, "To", &record.to);
    header(&mut out, "X-Owner-ID", &record.owner_id);
    header(&mut out, "X-Task-ID", &record.task_id);
    out.extend_from_slice(b"MIME-Version: 1.0\r\n");
    out.extend_from_slice(b"Content-Type: text/plain; charset=utf-8\r\n");
    out.extend_from_slice(b"\r\n");
    body(&mut out, &record.body);
    out
}

/// The `Date` header's text.
///
/// MimeKit writes an RFC 2822 date carrying the sending machine's numeric zone
/// offset, which `fixtures/email-wire` records with its digits masked because
/// that offset is not portable across the machines the recording is verified
/// on. Ferroan has no portable way to read a zone offset, so it writes UTC and
/// `docs/found/Q370b.md` records the difference. The day, month and time come
/// from `httpdate`, whose own text ends in the three letters `GMT` — an
/// HTTP-date's zone, which is not a `Date:` header's.
fn rfc2822_date(unix: i64) -> String {
    let seconds = u64::try_from(unix).unwrap_or(0);
    let text =
        httpdate::fmt_http_date(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)).to_string();
    // The zone goes, not the three letters: `httpdate` writes an HTTP-date's ` GMT`,
    // and dropping only the letters would leave that space and put another in front
    // of the offset.
    match text.strip_suffix(" GMT") {
        Some(stem) => format!("{stem} +0000"),
        None => text,
    }
}

/// One header line. A value carrying a line break, a NUL, a backslash or a byte
/// outside printable ASCII is written as `?` in its place, so a script cannot add
/// a header or a second recipient with a subject: the pin's
/// `MailboxAddress.Parse` strips the breaks from an address and MimeKit encodes a
/// non-ASCII subject, and `docs/found/Q370b.md` records what Ferroan does
/// instead and why it is the safer of the two.
fn header(out: &mut Vec<u8>, name: &str, value: &str) {
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(b": ");
    for byte in value.bytes() {
        out.push(if (0x20..0x7f).contains(&byte) && byte != b'\\' {
            byte
        } else {
            b'?'
        });
    }
    out.extend_from_slice(b"\r\n");
}

/// The same reduction for a value that goes inside angle brackets on the wire,
/// where a break or a bracket would end the address and start a new command.
fn envelope(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | '\\' | ' '))
        .collect()
}

/// The body, with CRLF between every line and a dot stuffed onto a line that
/// starts with one (RFC 5321 4.5.2).
///
/// MimeKit writes a `TextPart`'s text one line ending per line ending in the text
/// and **drops a final empty one**, which four recorded cases in
/// `fixtures/email-wire` between them fix: `plain-ascii` and `body-dot` end their
/// text with a line feed and record neither a CRLF nor a blank line after their
/// last word, `body-no-trailing-feed` ends without one and records none either,
/// and `body-empty`'s text is empty, so the three object lines end the message and
/// the CRLF the recording keeps after `Local-Position` is the first of the
/// terminator's own two. The text is therefore reduced by one trailing line feed
/// before it is split, and [`dialogue`] then ends the section with the
/// `<CRLF>.<CRLF>` pair whatever the message's own last line was.
///
/// A CRLF inside the text is one line ending, not two, and a lone CR is one too;
/// MimeKit normalises both to LF before it writes. The recording carries no CR, so
/// that normalisation is Ferroan's own reading of RFC 5321 4.5.2 and
/// `docs/found/Q370b.md` names it as unexercised.
fn body(out: &mut Vec<u8>, text: &str) {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.strip_suffix('\n').unwrap_or(&text);
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.extend_from_slice(b"\r\n");
        }
        if line.starts_with('.') {
            out.push(b'.');
        }
        out.extend_from_slice(line.as_bytes());
    }
}

/// rustls configured the way the pin's certificate callback lets a server
/// through. `EmailModule.cs` 177-182 builds `~mask` from the two `SMTP_Verify*`
/// keys and `smptValidateServerCertificate` at 363-367 accepts only when
/// `(sslPolicyErrors & mask) == SslPolicyErrors.None`, so a flag turned off drops
/// that one class of failure and keeps the rest. Ferroan sorts rustls's
/// certificate errors into the same two classes and applies the same test.
struct MaskVerifier {
    inner: Arc<rustls::client::WebPkiServerVerifier>,
    off: i32,
}

impl fmt::Debug for MaskVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MaskVerifier")
            .field("off", &self.off)
            .finish()
    }
}

impl rustls::client::danger::ServerCertVerifier for MaskVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        intermediates: &[rustls::pki_types::CertificateDer<'_>],
        server_name: &rustls::pki_types::ServerName<'_>,
        ocsp_response: &[u8],
        now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        match self.inner.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        ) {
            Ok(verified) => Ok(verified),
            Err(error) => {
                let mut seen = POLICY_NONE;
                if is_name_error(&error) {
                    seen |= POLICY_NAME_MISMATCH;
                } else {
                    seen |= POLICY_CHAIN_ERRORS;
                }
                if (seen & !self.off) == POLICY_NONE {
                    return Ok(rustls::client::danger::ServerCertVerified::assertion());
                }
                Err(error)
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

/// rustls raises a name mismatch as `NotValidForName` or
/// `NotValidForNameContext` and every other certificate failure as a chain,
/// expiry, revocation or encoding error.
fn is_name_error(error: &rustls::Error) -> bool {
    matches!(
        error,
        rustls::Error::InvalidCertificate(rustls::CertificateError::NotValidForName)
            | rustls::Error::InvalidCertificate(
                rustls::CertificateError::NotValidForNameContext { .. }
            )
    )
}

fn client_config(settings: &SmtpSettings) -> Result<rustls::ClientConfig, Failure> {
    let mut store = rustls::RootCertStore::empty();
    store
        .roots
        .extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut off = 0i32;
    if !settings.verify_chain {
        off |= POLICY_CHAIN_ERRORS;
    }
    if !settings.verify_names {
        off |= POLICY_NAME_MISMATCH;
    }
    let verifier = Arc::new(MaskVerifier {
        inner: rustls::client::WebPkiServerVerifier::builder_with_provider(
            Arc::new(store),
            provider.clone(),
        )
        .build()
        .map_err(|_| Failure::Handshake)?,
        off,
    });
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| Failure::Handshake)?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth())
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::Notify;

    use super::*;
    use crate::email::SmtpRecord;

    /// The password the configuration under test names. It is a test secret, not a
    /// grid credential, and every address here is under `example.com` or `.test`.
    const PASSWORD: &str = "retest-secret";

    /// Every counter these tests read is process-wide and libtest runs the tests in
    /// one binary in parallel threads, so the tests that compare a difference take
    /// this lock and read across their own body alone.
    ///
    /// A `tokio` mutex because some of the bodies below are `async`, and a
    /// `std` guard held across an await parks the runtime thread that holds it
    /// while it waits for another test — which is what `clippy::await_holding_lock`
    /// is about. It is still one lock, not two: the bodies that are not `async`
    /// take it through [`counters`] and `blocking_lock`, which is the same mutex
    /// and the same wait and is legal off a runtime worker.
    static COUNTERS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    fn counters() -> tokio::sync::MutexGuard<'static, ()> {
        COUNTERS.blocking_lock()
    }

    /// The same lock for a body that is `async`: [`counters`] would block the
    /// runtime thread while it waits.
    async fn counters_async() -> tokio::sync::MutexGuard<'static, ()> {
        COUNTERS.lock().await
    }

    fn settings() -> SmtpSettings {
        settings_on(25)
    }

    fn settings_on(port: u16) -> SmtpSettings {
        SmtpSettings {
            host: "127.0.0.1".to_owned(),
            port: i32::from(port),
            tls: Tls::Auto,
            login: "operator@example.com".to_owned(),
            password: Secret::new(PASSWORD.to_owned()),
            verify_chain: true,
            verify_names: true,
            ehlo: "ferroan.test".to_owned(),
        }
    }

    fn record(address: &str, subject: &str, body: &str) -> SmtpRecord {
        SmtpRecord {
            from: "Ferroan <sender@example.com>".to_owned(),
            from_address: "sender@example.com".to_owned(),
            to: "Recipient <recipient@example.com>".to_owned(),
            address: address.to_owned(),
            subject: subject.to_owned(),
            body: body.to_owned(),
            owner_id: "0a1b2c3d-4e5f-4061-8293-a4b5c6d7e8f9".to_owned(),
            task_id: "6f1c2b3a-4d5e-4f60-8192-a3b4c5d6e7f8".to_owned(),
            date: 1_798_286_400,
            message_id: uuid::Uuid::from_u128(0x370),
        }
    }

    /// One bound's counter from a metrics snapshot, the way `give_drive.rs`'s
    /// row-cap test reads it. `action` is the label [`ferroan_diag`] writes for the
    /// call that made it: `refuse` for a deadline and a reply line, `drop` for a
    /// bound the mail itself crossed.
    fn hit(limit: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// Wait, bounded, for `limit`'s counter to move by `wanted`. A refusal is
    /// observed rather than timed, so an assertion after it cannot pass on a worker
    /// that has not reached the branch yet.
    async fn wait_for_hit(limit: &str, action: &str, before: u64, wanted: u64) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            if hit(limit, action).saturating_sub(before) >= wanted {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "{limit} under {action} never reached {wanted}"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// The figure a `docs/limits` row records for `id`, in the unit the row's own
    /// value cell names. Reading the file rather than repeating the number keeps a
    /// constant and its row from drifting apart.
    fn limit_figure(id: &str) -> usize {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/limits")
            .join(format!("{id}.md"));
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{} could not be read: {error}", path.display()));
        let row = text
            .lines()
            .find(|line| line.starts_with(&format!("| `{id}` |")))
            .unwrap_or_else(|| panic!("{id}: no row names it"));
        let value = row.split('|').nth(2).unwrap_or_default().trim().to_owned();
        let digits: String = value.chars().take_while(char::is_ascii_digit).collect();
        let number: usize = digits
            .parse()
            .unwrap_or_else(|_| panic!("{id}: the value cell {value:?} names no figure"));
        let scale = if value.contains("MiB") {
            1024 * 1024
        } else if value.contains("KiB") {
            1024
        } else {
            1
        };
        number * scale
    }

    /// A port on the loopback nothing listens on, bound and dropped so a connect to
    /// it is refused rather than answered.
    fn closed_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("its address").port();
        drop(listener);
        port
    }

    /// What a receiver advertising `AUTH LOGIN` runs the challenge into.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum LoginHost {
        /// Not a LOGIN host: any `AUTH` line gets `235`.
        None,
        /// The two challenges the recorded dialogue carries, then the acceptance
        /// MailKit's loop looks for.
        Two,
        /// The two challenges and then a `334` under every further line — the
        /// host the mechanism's two responses do not cover.
        Endless,
    }

    /// A receiver on the loopback that speaks enough SMTP to carry one message
    /// through [`dialogue`] and keeps every command line the client sent. Nothing
    /// here reaches a mail server: the address is 127.0.0.1 and every name is under
    /// `example.com` or `.test`.
    struct Receiver {
        addr: SocketAddr,
        lines: Arc<Mutex<Vec<String>>>,
    }

    impl Receiver {
        /// A receiver advertising `AUTH PLAIN LOGIN` and answering any `AUTH`
        /// command with `235`.
        async fn start() -> Self {
            Self::start_advertising("AUTH PLAIN LOGIN", LoginHost::None).await
        }

        /// A receiver whose `EHLO` reply advertises `advertise` — an empty string
        /// leaves the reply without an `AUTH` line — and, by `login`, what a bare
        /// `AUTH LOGIN` runs into, recording the responses the client sends under
        /// the challenges as the commands they are.
        async fn start_advertising(advertise: &str, login: LoginHost) -> Self {
            // The spawned task outlives the argument, so it owns its copy.
            let advertise = advertise.to_owned();
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let lines = Arc::new(Mutex::new(Vec::<String>::new()));
            let seen = Arc::clone(&lines);
            tokio::spawn(async move {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                // `TcpStream` is not an `AsyncBufRead`, so the reading half goes
                // through a buffer and the writing half stays unbuffered: nothing the
                // receiver writes may sit in a buffer when the loop breaks.
                let (read, mut write) = tokio::io::split(stream);
                let mut read = tokio::io::BufReader::new(read);
                write.write_all(b"220 ferroan.test ESMTP\r\n").await.ok();
                let mut in_data = false;
                loop {
                    let mut line = Vec::new();
                    if read.read_until(b'\n', &mut line).await.unwrap_or(0) == 0 {
                        break;
                    }
                    let text = String::from_utf8_lossy(&line).trim_end().to_owned();
                    if in_data {
                        if text == "." {
                            in_data = false;
                            write.write_all(b"250 Ok: queued\r\n").await.ok();
                        }
                        continue;
                    }
                    seen.lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .push(text.clone());
                    let upper = text.to_ascii_uppercase();
                    if upper.starts_with("QUIT") {
                        write.write_all(b"221 Bye\r\n").await.ok();
                        break;
                    }
                    if upper.starts_with("EHLO") {
                        let mut reply = String::from("250-ferroan.test\r\n");
                        if advertise.is_empty() {
                            reply.push_str("250 SIZE 10485760\r\n");
                        } else {
                            reply.push_str(&format!("250 {advertise} SIZE 10485760\r\n"));
                        }
                        write.write_all(reply.as_bytes()).await.ok();
                        continue;
                    }
                    if login != LoginHost::None && upper == "AUTH LOGIN" {
                        // The two challenges and the response under each.
                        write.write_all(b"334 VXNlciA=\r\n").await.ok();
                        let mut response = Vec::new();
                        if read.read_until(b'\n', &mut response).await.unwrap_or(0) == 0 {
                            break;
                        }
                        seen.lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .push(String::from_utf8_lossy(&response).trim_end().to_owned());
                        write.write_all(b"334 UGFzc3dvcmQ=\r\n").await.ok();
                        let mut response = Vec::new();
                        if read.read_until(b'\n', &mut response).await.unwrap_or(0) == 0 {
                            break;
                        }
                        seen.lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .push(String::from_utf8_lossy(&response).trim_end().to_owned());
                        if login == LoginHost::Two {
                            // The acceptance MailKit's loop looks for.
                            write.write_all(b"235 Ok\r\n").await.ok();
                            continue;
                        }
                        // `Endless`: a `334` under every further line, recorded
                        // like the rest. The fixed transport refuses the third
                        // challenge and writes nothing more, so this reads one
                        // line and the connection ends; a client that kept
                        // answering would be recorded here for as long as it
                        // wrote, which is the witness the test reads.
                        loop {
                            write.write_all(b"334 VXNlciA=\r\n").await.ok();
                            let mut response = Vec::new();
                            if read.read_until(b'\n', &mut response).await.unwrap_or(0) == 0 {
                                break;
                            }
                            seen.lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .push(String::from_utf8_lossy(&response).trim_end().to_owned());
                        }
                        break;
                    }
                    let reply: &[u8] = if upper.starts_with("AUTH") {
                        b"235 Ok\r\n"
                    } else if upper.starts_with("DATA") {
                        in_data = true;
                        b"354 Go ahead\r\n"
                    } else {
                        b"250 Ok\r\n"
                    };
                    write.write_all(reply).await.ok();
                }
            });
            Self { addr, lines }
        }

        fn commands(&self) -> Vec<String> {
            self.lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone()
        }
    }

    /// Wait, bounded, for the receiver to see a command beginning with `prefix`.
    /// `QUIT` is the client's last line, so once it is there the list is complete.
    async fn wait_for_command(receiver: &Receiver, prefix: &str) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            if receiver
                .commands()
                .iter()
                .any(|line| line.starts_with(prefix))
            {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the receiver never saw a command beginning {prefix:?}"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// A `MakeWriter` collecting everything the subscriber formats, as
    /// `terrain_save.rs`'s capture harness does, so what a delivered mail logs is
    /// an observed fact rather than a claim about the code.
    #[derive(Clone)]
    struct CapturedLines(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    #[test]
    fn the_seven_bounds_are_the_figures_their_limit_files_record() {
        assert_eq!(
            CONNECT_SECONDS as usize,
            limit_figure(ferroan_diag::EMAIL_CONNECT_SECONDS)
        );
        assert_eq!(
            SEND_SECONDS as usize,
            limit_figure(ferroan_diag::EMAIL_SEND_SECONDS)
        );
        assert_eq!(EGRESS_QUEUE, limit_figure(ferroan_diag::EMAIL_EGRESS_QUEUE));
        assert_eq!(EGRESS_BYTES, limit_figure(ferroan_diag::EMAIL_EGRESS_BYTES));
        assert_eq!(
            REPLY_LINE_BYTES,
            limit_figure(ferroan_diag::EMAIL_REPLY_LINE_BYTES)
        );
        assert_eq!(REPLY_BYTES, limit_figure(ferroan_diag::EMAIL_REPLY_BYTES));
        assert_eq!(
            LOGIN_CHALLENGES,
            limit_figure(ferroan_diag::EMAIL_LOGIN_CHALLENGES)
        );
        // The deadlines the transport runs under are that pair, so shortening one in
        // a test below cannot move the production bound.
        let deadlines = Deadlines::default();
        assert_eq!(deadlines.connect, Duration::from_secs(CONNECT_SECONDS));
        assert_eq!(deadlines.send, Duration::from_secs(SEND_SECONDS));
    }

    #[test]
    fn one_message_past_the_byte_bound_is_dropped_and_reported() {
        let _counters = counters();
        // Past the bound on its own, before anything else is held.
        let mut text = String::new();
        while text.len() < EGRESS_BYTES + 1024 {
            text.push('x');
        }
        let (egress, _queue) = Egress::new(settings());
        let before = hit(ferroan_diag::EMAIL_EGRESS_BYTES, "drop");
        assert!(
            !egress.submit(&record("recipient@example.com", "hello", &text)),
            "a message past the byte bound was queued"
        );
        assert_eq!(
            hit(ferroan_diag::EMAIL_EGRESS_BYTES, "drop") - before,
            1,
            "the drop left no readout under the byte bound"
        );
    }

    #[test]
    fn messages_past_their_running_total_are_dropped_and_reported() {
        let _counters = counters();
        // Each fits the bound on its own; three together do not, which is the case a
        // depth bound alone leaves open.
        let each = EGRESS_BYTES / 3 + EGRESS_BYTES / 64;
        let (egress, _queue) = Egress::new(settings());
        let before = hit(ferroan_diag::EMAIL_EGRESS_BYTES, "drop");
        for index in 0..3 {
            let mut text = String::new();
            while text.len() < each {
                text.push('x');
            }
            let queued = egress.submit(&record("recipient@example.com", "hello", &text));
            if index < 2 {
                assert!(
                    queued,
                    "message {} was dropped before the total crossed the bound",
                    index + 1
                );
            } else {
                assert!(
                    !queued,
                    "message {} took the total past the bound and was queued anyway",
                    index + 1
                );
            }
        }
        assert_eq!(
            hit(ferroan_diag::EMAIL_EGRESS_BYTES, "drop") - before,
            1,
            "the drop left no readout under the byte bound"
        );
    }

    #[test]
    fn a_full_queue_drops_the_next_message_and_reports_it() {
        let _counters = counters();
        let (egress, _queue) = Egress::new(settings());
        for _ in 0..EGRESS_QUEUE {
            assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
        }
        let before = hit(ferroan_diag::EMAIL_EGRESS_QUEUE, "drop");
        assert!(
            !egress.submit(&record("recipient@example.com", "hello", "one more\n")),
            "the queue took a message past its depth"
        );
        assert_eq!(
            hit(ferroan_diag::EMAIL_EGRESS_QUEUE, "drop") - before,
            1,
            "the drop left no readout under the queue's depth"
        );
    }

    #[test]
    fn a_queue_whose_receiver_was_dropped_reports_the_drop() {
        let _counters = counters();
        let (egress, queue) = Egress::new(settings());
        drop(queue);
        let before = hit(ferroan_diag::EMAIL_EGRESS_QUEUE, "drop");
        assert!(
            !egress.submit(&record("recipient@example.com", "hello", "a line\n")),
            "a closed queue took a message"
        );
        assert_eq!(
            hit(ferroan_diag::EMAIL_EGRESS_QUEUE, "drop") - before,
            1,
            "the drop left no readout under the queue's depth"
        );
    }

    /// The queue is counted before the message crosses to the worker, and both
    /// refusals hand the count back before they read a figure from it.
    ///
    /// A source-structure witness, in the shape `startup.rs`'s
    /// `stage_listeners_hands_the_authentication_client_over` uses, and the only
    /// honest one for this property: the window the ordering closes is the two
    /// instructions between `try_send` returning and the add landing, the
    /// worker's subtraction has to preempt the submitter inside it to land
    /// first, and no test can order that on purpose — a stress loop is green on
    /// both orderings and witnesses nothing. The needle reddens the mutation
    /// that puts the count back after the send, and the refund-before-readout
    /// assertion reddens a refund placed after the figure it keeps honest, which
    /// would read the refused message's own charge as still held.
    #[test]
    fn the_queue_is_counted_before_the_message_crosses_to_the_worker() {
        let source = include_str!("smtp.rs");
        let (_, after_submit) = source.split_once("pub fn submit(").expect("submit");
        let body: String = after_submit
            .split_once("pub fn spawn(")
            .map(|(before, _)| before)
            .expect("spawn follows submit")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let add = body
            .find("self.depth.fetch_add(1,Ordering::AcqRel);")
            .expect("the depth charge");
        let send = body.find("self.tx.try_send(Queued{").expect("the send");
        assert!(
            add < send,
            "the counters are made after the message crosses to the worker, so \
             the worker can subtract a charge that has not been made: both \
             counters read wrapped for the window, a concurrent submit refuses \
             a mail that fits under an observed figure near usize::MAX, and the \
             held report can carry the same wrapped figure"
        );
        let full = body
            .find("Err(mpsc::error::TrySendError::Full(_))=>{")
            .expect("the full arm");
        let full_refund = body[full..]
            .find("self.depth.fetch_sub(1,Ordering::AcqRel);")
            .expect("the full arm hands its charge back");
        let full_readout = body[full..]
            .find("self.depth.load(Ordering::Acquire)asu64+1")
            .expect("the full arm's readout");
        assert!(
            full_refund < full_readout,
            "the full arm reads its figure before handing its charge back, so \
             the readout counts the refused message twice"
        );
        let closed = body
            .find("Err(mpsc::error::TrySendError::Closed(_))=>{")
            .expect("the closed arm");
        let closed_refund = body[closed..]
            .find("self.depth.fetch_sub(1,Ordering::AcqRel);")
            .expect("the closed arm hands its charge back");
        let closed_report = body[closed..]
            .find("drop_bound(ferroan_diag::EMAIL_EGRESS_QUEUE,")
            .expect("the closed arm's report");
        assert!(
            closed_refund < closed_report,
            "the closed arm reports before handing its charge back"
        );
    }

    /// The connect refusal reads a measured elapsed figure in its observed slot,
    /// the way the send branch reads the whole delivery's, which is what
    /// `docs/limits/email.connect-seconds.md` and the catalog's comment for the
    /// id both promise the readout carries.
    ///
    /// A source-structure witness, in the shape the queue-counting witness above
    /// uses, because no behavioural assertion can tell the two slots apart: the
    /// figure's own test asserts the readout's observed figure is no less than
    /// the bound, and both the measured elapsed and the configured bound satisfy
    /// that — a timer fires no earlier than its deadline, and the microseconds
    /// between `started` and the timer truncate away at the test's millisecond
    /// resolution on an idle machine. A paused clock would separate them and
    /// bring the flake family with it. The needle reddens the mutations that
    /// put the configured bound back in the observed slot or swap the two
    /// figures' slots.
    #[test]
    fn the_connect_refusal_reads_a_measured_elapsed_figure() {
        let source = include_str!("smtp.rs");
        let (_, after_deliver) = source.split_once("async fn deliver(").expect("deliver");
        let body: String = after_deliver
            .split_once("async fn dialogue(")
            .map(|(before, _)| before)
            .expect("dialogue follows deliver")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let id = body
            .find("ferroan_diag::EMAIL_CONNECT_SECONDS,Kind::Hard,")
            .expect("the connect refusal's id and kind");
        let configured = body[id..]
            .find("u64::try_from(configured)")
            .expect("the connect refusal's limit slot");
        let observed = body[id..]
            .find("u64::try_from(elapsed)")
            .expect("the connect refusal's observed slot");
        let route = body[id..]
            .find("ROUTE")
            .expect("the connect refusal's route");
        assert!(
            configured < observed && observed < route,
            "the connect refusal reports the configured bound where the elapsed \
             belongs — its own route ends the call before any elapsed figure is \
             read, or the two slots carry each other's figure — and \
             docs/limits/email.connect-seconds.md and the catalog's comment for \
             the id both promise the readout carries the elapsed milliseconds"
        );
    }

    /// The region's close ends the worker with mail still queued, and that mail is
    /// dropped and counted rather than delivered after the region is gone.
    ///
    /// Twenty trials, because what is under test is the order the select polls its
    /// two branches in and an unordered `select!` draws that order at random: on a
    /// worker without `biased` one trial passes about half the time, which is a coin
    /// flip and not a witness. Each trial starts its own worker with the stop already
    /// signalled, so the worker that delivers first is caught on the trial it
    /// delivers on rather than escaped by the one before it.
    #[tokio::test]
    async fn mail_held_when_the_region_closes_is_dropped_and_reported() {
        let _counters = counters_async().await;
        for trial in 0..20 {
            let (egress, queue) = Egress::new(settings_on(closed_port()));
            let shutdown = Arc::new(Notify::new());
            for _ in 0..3 {
                assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
            }
            // One permit, stored before the worker exists: its first poll finds the
            // stop already signalled, so both branches are ready and only the order
            // tells them apart.
            shutdown.notify_one();
            let before = hit(ferroan_diag::EMAIL_EGRESS_QUEUE, "drop");
            egress
                .spawn(queue, Arc::clone(&shutdown))
                .await
                .expect("the transport task ended without panicking");
            assert_eq!(
                hit(ferroan_diag::EMAIL_EGRESS_QUEUE, "drop") - before,
                1,
                "trial {trial}: mail held when the region closed left no readout"
            );
            // One readout for the whole queue, and nothing taken off it: the worker
            // stopped rather than deliver mail after the region was gone.
            let printed = format!("{egress:?}");
            assert!(
                printed.contains("queued: 3"),
                "trial {trial}: the worker took mail off the queue before the region closed: {printed}"
            );
        }
    }

    /// The same outcome on the path the region's close actually takes.
    /// `crate::startup`'s `EmailEgress::drop` notifies and then aborts the handle
    /// in one synchronous block, and an aborted task's future is dropped without
    /// being polled again, so a count written after the worker's loop would never
    /// run. The test above awaits the handle and so witnesses the loop's own
    /// exit; this one cancels it and witnesses that the count survives the
    /// cancellation.
    #[tokio::test]
    async fn mail_held_when_the_worker_is_cancelled_is_still_reported() {
        let _counters = counters_async().await;
        let (egress, queue) = Egress::new(settings_on(closed_port()));
        for _ in 0..3 {
            assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
        }
        let before = hit(ferroan_diag::EMAIL_EGRESS_QUEUE, "drop");
        let handle = egress.spawn(queue, Arc::new(Notify::new()));
        // Nothing awaited between the two, which is the shape of the real close.
        handle.abort();
        let _ = handle.await;
        wait_for_hit(ferroan_diag::EMAIL_EGRESS_QUEUE, "drop", before, 1).await;
        assert_eq!(
            hit(ferroan_diag::EMAIL_EGRESS_QUEUE, "drop") - before,
            1,
            "the cancelled worker left no readout under the queue's depth"
        );
        let printed = format!("{egress:?}");
        assert!(
            printed.contains("queued: 3"),
            "the cancelled worker took mail off the queue: {printed}"
        );
    }

    /// A connect that is not answered inside its deadline is refused under
    /// `docs/limits/email.connect-seconds.md` and the mail is dropped.
    ///
    /// Reaching that branch needs a connect that neither completes nor is refused,
    /// so a listener that never accepts fills its accept queue first and the next
    /// connect is dropped rather than answered. A closed port will not do it: the
    /// kernel answers that with a refusal in milliseconds, which is the
    /// `Failure::Connect` line below rather than this bound. [`CONNECT_SECONDS`]
    /// against its own limit file is pinned above, so shortening one here cannot
    /// move the production bound. The readout is asserted here as well as
    /// counted: its configured figure is the bound and its observed figure the
    /// measured elapsed, which is no less than the bound because a timer fires
    /// no earlier than its deadline.
    #[tokio::test]
    async fn a_connect_past_its_deadline_is_refused_and_reported() {
        let _counters = counters_async().await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mut pending = Vec::new();
        for _ in 0..512 {
            match tokio::time::timeout(Duration::from_millis(20), TcpStream::connect(addr)).await {
                Ok(Ok(stream)) => pending.push(stream),
                _ => break,
            }
        }
        assert!(
            pending.len() < 512 && !pending.is_empty(),
            "this kernel's accept queue never filled, so the connect deadline cannot be reached here"
        );

        let (egress, queue) = Egress::new(settings_on(addr.port()));
        let egress = egress.with_deadlines(Duration::from_millis(200), Duration::from_secs(30));
        assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
        let shutdown = Arc::new(Notify::new());
        let before = hit(ferroan_diag::EMAIL_CONNECT_SECONDS, "refuse");
        let worker = egress.spawn(queue, Arc::clone(&shutdown));
        wait_for_hit(ferroan_diag::EMAIL_CONNECT_SECONDS, "refuse", before, 1).await;
        let report = ferroan_diag::render();
        let observed = report
            .lines()
            .find_map(|line| {
                line.split_once("limit email.connect-seconds hard refuse configured=200 observed=")?
                    .1
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or_else(|| {
                panic!("the connect refusal left no readout carrying its figure: {report}")
            });
        assert!(
            observed >= 200,
            "the connect refusal reports {observed} ms against its own 200 ms bound"
        );
        shutdown.notify_waiters();
        worker
            .await
            .expect("the transport task ended without panicking");
    }

    /// The mirror image of the test above, with the two deadlines swapped: a
    /// connect that stalls is inside the send deadline that wraps the whole
    /// delivery, so with the send's figure the shorter one the mail is refused
    /// under `docs/limits/email.send-seconds.md` and not under the connect's,
    /// and the elapsed its readout reports is the whole delivery's and cannot
    /// run past the bound it is reported under. This is the witness that the two
    /// deadlines are nested and not consecutive: under consecutive bounds the
    /// connect's longer figure would hold the mail for thirty seconds and the
    /// send's refusal would never come. The accept queue is filled the same way,
    /// so the connect is the part that stalls.
    #[tokio::test]
    async fn a_stalled_connect_inside_a_short_send_bound_is_refused_under_the_send_id() {
        let _counters = counters_async().await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mut pending = Vec::new();
        for _ in 0..512 {
            match tokio::time::timeout(Duration::from_millis(20), TcpStream::connect(addr)).await {
                Ok(Ok(stream)) => pending.push(stream),
                _ => break,
            }
        }
        assert!(
            pending.len() < 512 && !pending.is_empty(),
            "this kernel's accept queue never filled, so the connect cannot be stalled here"
        );

        let (egress, queue) = Egress::new(settings_on(addr.port()));
        let egress = egress.with_deadlines(Duration::from_secs(30), Duration::from_millis(200));
        assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
        let shutdown = Arc::new(Notify::new());
        let connect_before = hit(ferroan_diag::EMAIL_CONNECT_SECONDS, "refuse");
        let send_before = hit(ferroan_diag::EMAIL_SEND_SECONDS, "refuse");
        let worker = egress.spawn(queue, Arc::clone(&shutdown));
        wait_for_hit(ferroan_diag::EMAIL_SEND_SECONDS, "refuse", send_before, 1).await;
        assert_eq!(
            hit(ferroan_diag::EMAIL_CONNECT_SECONDS, "refuse"),
            connect_before,
            "the connect's own bound fired inside the send's, so the two are not nested"
        );
        shutdown.notify_waiters();
        worker
            .await
            .expect("the transport task ended without panicking");
    }

    /// A host that accepts the connection and then never answers is refused under
    /// `docs/limits/email.send-seconds.md`: the bound is on the whole dialogue, so a
    /// stalled host cannot hold the region's one transport task.
    #[tokio::test]
    async fn a_host_that_accepts_and_stalls_is_refused_and_reported() {
        let _counters = counters_async().await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        // Accept and hold every connection open without writing a greeting.
        let holding = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((stream, _)) = listener.accept().await {
                held.push(stream);
            }
            held.len()
        });
        let (egress, queue) = Egress::new(settings_on(port));
        let egress = egress.with_deadlines(Duration::from_secs(30), Duration::from_millis(200));
        assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
        let shutdown = Arc::new(Notify::new());
        let before = hit(ferroan_diag::EMAIL_SEND_SECONDS, "refuse");
        let worker = egress.spawn(queue, Arc::clone(&shutdown));
        wait_for_hit(ferroan_diag::EMAIL_SEND_SECONDS, "refuse", before, 1).await;
        shutdown.notify_waiters();
        worker
            .await
            .expect("the transport task ended without panicking");
        holding.abort();
        let _ = holding.await;
    }

    /// A host that answers without ever ending the line grows the reader's buffer
    /// without limit; the bound stops it, reports the bytes it read, and drops the
    /// mail.
    #[tokio::test]
    async fn a_reply_line_past_its_bound_is_refused_and_reported() {
        let _counters = counters_async().await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut line = vec![b'x'; REPLY_LINE_BYTES];
            line.extend_from_slice(b"\r\n");
            stream.write_all(&line).await.unwrap();
            stream.flush().await.unwrap();
        });
        let stream = TcpStream::connect(addr).await.unwrap();
        let mut reader = Reader {
            wire: Some(Wire::Plain(stream)),
            buf: Vec::new(),
        };
        let before = hit(ferroan_diag::EMAIL_REPLY_LINE_BYTES, "refuse");
        assert_eq!(
            reader.line().await.expect_err("a line with no terminator"),
            Failure::ReplyLine
        );
        assert_eq!(
            hit(ferroan_diag::EMAIL_REPLY_LINE_BYTES, "refuse") - before,
            1,
            "the bound left no readout under the reply line's id"
        );
        server.await.unwrap();
    }

    /// A host that answers every line as a continuation never ends the reply, and
    /// every one of those lines is inside the bound above, so a line bound alone
    /// would let the reader keep them without limit until the dialogue deadline
    /// ran out. The reply's own bound stops it, reports the bytes it read, and
    /// drops the mail.
    #[tokio::test]
    async fn a_reply_that_never_ends_is_refused_and_reported() {
        let _counters = counters_async().await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            // Every line is half `REPLY_LINE_BYTES` as the reader sees it, so each
            // is inside the bound above and it is the reply's own bound that stops
            // this: thirty-two of them cross it and forty leaves the figure room to
            // move. A write that fails means the reader has stopped and gone, which
            // is the outcome under test and not an error here.
            for _ in 0..40 {
                let mut line = b"250-a".to_vec();
                line.extend_from_slice(&vec![b'x'; REPLY_LINE_BYTES / 2 - 5]);
                line.extend_from_slice(b"\r\n");
                if stream.write_all(&line).await.is_err() {
                    break;
                }
            }
            let _ = stream.flush().await;
        });
        let stream = TcpStream::connect(addr).await.unwrap();
        let mut reader = Reader {
            wire: Some(Wire::Plain(stream)),
            buf: Vec::new(),
        };
        let before = hit(ferroan_diag::EMAIL_REPLY_BYTES, "refuse");
        let failure = reader.read_reply().await.err();
        assert_eq!(
            failure.as_ref(),
            Some(&Failure::ReplyBytes),
            "a reply that never ends was not refused under the reply's own bound"
        );
        assert_eq!(
            hit(ferroan_diag::EMAIL_REPLY_BYTES, "refuse") - before,
            1,
            "the bound left no readout under the reply's id"
        );
        // Gone before the server is awaited, so a server still writing into a
        // socket nobody reads ends on the failed write rather than on the test.
        drop(reader);
        server.await.unwrap();
    }

    #[test]
    fn the_queue_reports_how_much_it_holds() {
        let (egress, _queue) = Egress::new(settings());
        let printed = format!("{egress:?}");
        assert!(printed.contains("queued: 0"), "{printed}");
        assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
        let printed = format!("{egress:?}");
        assert!(printed.contains("queued: 1"), "{printed}");
        assert!(
            printed.contains("queued_bytes: "),
            "the queue's Debug did not say how many bytes it holds: {printed}"
        );
    }

    /// The password is configuration, so it must not appear in any `Debug` output:
    /// [`Secret`] carries none and both structs holding one write their own.
    #[test]
    fn no_debug_output_carries_the_password() {
        let printed = format!("{:?}", settings());
        assert!(
            !printed.contains(PASSWORD),
            "the settings' Debug carried the password"
        );
        assert!(
            printed.contains("<set>"),
            "the Debug did not say a password was set: {printed}"
        );
        let (egress, _queue) = Egress::new(settings());
        let printed = format!("{egress:?}");
        assert!(
            !printed.contains(PASSWORD),
            "the queue's Debug carried the password"
        );
        // An absent key is an empty password, and the Debug says so rather than
        // showing nothing.
        let mut blank = settings();
        blank.password = Secret::new(String::new());
        assert!(
            format!("{blank:?}").contains("<empty>"),
            "an empty password was not reported as empty"
        );
    }

    /// Every failure line is a fixed string, so the line the transport logs about a
    /// failure cannot carry the mail's text or the password whatever the server said.
    /// The list below names every variant of [`Failure`]; one added without an arm
    /// here is untested rather than failing, so it grows with the enum.
    #[test]
    fn every_failure_line_is_a_fixed_string() {
        for failure in [
            Failure::Connect,
            Failure::Greeting,
            Failure::StartTlsRequired,
            Failure::Handshake,
            Failure::Ehlo,
            Failure::AuthUnsupported,
            Failure::AuthRejected,
            Failure::AuthTooManyChallenges,
            Failure::MailFrom,
            Failure::RcptTo,
            Failure::Data,
            Failure::Message,
            Failure::ReplyLine,
            Failure::ReplyBytes,
        ] {
            let text = failure.text();
            assert!(!text.is_empty(), "{failure:?} has no line");
            assert!(
                !text.contains(['\n', '\r']),
                "{failure:?} spans more than one line"
            );
            assert!(
                !text.contains(PASSWORD),
                "{failure:?} carried the configured password"
            );
        }
    }

    /// One message through the real path — the queue, the transport task and the
    /// dialogue — against a receiver on the loopback. What it logs names the
    /// recipient and the sending object, which is what the pin's `LogInformation`
    /// at `EmailModule.cs` 509 writes, and nothing of the message itself.
    #[tokio::test]
    async fn a_sent_mail_logs_the_address_and_nothing_of_the_message() {
        let receiver = Receiver::start().await;
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .with_max_level(tracing::Level::TRACE)
            .finish();
        // This thread's default, set before the worker spawns: the runtime is
        // current-thread, so the worker is polled here and its lines reach it.
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let (egress, queue) = Egress::new(settings_on(receiver.addr.port()));
        let subject = "the subject under test";
        let text = "the text of the mail under test";
        assert!(egress.submit(&record(
            "recipient@example.com",
            subject,
            &format!("Object-Name: Prim Name\r\n{text}\n")
        )));
        let shutdown = Arc::new(Notify::new());
        let worker = egress.spawn(queue, Arc::clone(&shutdown));
        wait_for_command(&receiver, "QUIT").await;
        shutdown.notify_waiters();
        worker
            .await
            .expect("the transport task ended without panicking");

        let logged = String::from_utf8_lossy(
            &lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .to_string();
        assert!(
            logged.contains("EMail sent to:"),
            "the delivery left no line at all: {logged}"
        );
        for secret in [PASSWORD, subject, text] {
            assert!(
                !logged.contains(secret),
                "a log line carried the configured password or the mail's own text"
            );
        }
        // The password went to the server, which is the one place it belongs.
        let commands = receiver.commands();
        let token = commands
            .iter()
            .find_map(|line| line.strip_prefix("AUTH PLAIN "))
            .unwrap_or_else(|| panic!("the receiver saw no AUTH command"));
        assert_eq!(
            base64::engine::general_purpose::STANDARD
                .decode(token)
                .unwrap_or_default(),
            format!("\0operator@example.com\0{PASSWORD}").into_bytes(),
            "AUTH PLAIN carried something other than the configured login and password"
        );
    }

    /// A host advertising only `AUTH LOGIN` gets the LOGIN challenge flow: the
    /// bare command, then the login and the password as two base64 responses
    /// under the two 334s. This is the negotiation MailKit 4.18.2 runs when
    /// PLAIN is not advertised — `SaslMechanism` ranks PLAIN above LOGIN, so a
    /// host advertising both gets the token above — and the
    /// `auth-login-only` case of `fixtures/email-wire` fixes the same bytes
    /// from the pin's side.
    #[tokio::test]
    async fn a_server_advertising_only_login_gets_the_login_challenge_flow() {
        let receiver = Receiver::start_advertising("AUTH LOGIN", LoginHost::Two).await;
        let (egress, queue) = Egress::new(settings_on(receiver.addr.port()));
        assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
        let shutdown = Arc::new(Notify::new());
        let worker = egress.spawn(queue, Arc::clone(&shutdown));
        wait_for_command(&receiver, "QUIT").await;
        shutdown.notify_waiters();
        worker
            .await
            .expect("the transport task ended without panicking");

        let commands = receiver.commands();
        let encode = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
        let at = commands
            .iter()
            .position(|line| line == "AUTH LOGIN")
            .unwrap_or_else(|| panic!("the receiver saw no bare AUTH LOGIN: {commands:?}"));
        assert_eq!(
            commands.get(at + 1).map(String::as_str),
            Some(encode("operator@example.com").as_str()),
            "the first challenge response was not the configured login: {commands:?}"
        );
        assert_eq!(
            commands.get(at + 2).map(String::as_str),
            Some(encode(PASSWORD).as_str()),
            "the second challenge response was not the configured password: {commands:?}"
        );
        assert!(
            !commands.iter().any(|line| line.starts_with("AUTH PLAIN")),
            "a host advertising only LOGIN received an AUTH PLAIN token: {commands:?}"
        );
        assert!(
            commands.iter().any(|line| line.starts_with("MAIL FROM:")),
            "authentication never completed and the message never followed: {commands:?}"
        );
    }

    /// A host answering a third `334` is refused without a third credential and
    /// without an empty line on the wire: the mechanism has a response for the
    /// login and for the password and for nothing after them, so the number of
    /// challenges answered is the mechanism's and not the host's. Driving the
    /// cached MailKit 4.18.2 binary exactly as `EmailModule.cs` 491-506 drives it
    /// against such a host gave one login response, one password response and an
    /// empty line under each further `334`, and refusing where the pin puts that
    /// empty line is the divergence
    /// [D-Q370b-the-login-loop-is-bounded-at-two-challenges](../../../docs/decisions/D-Q370b-the-login-loop-is-bounded-at-two-challenges.md)
    /// records. The witness is the fixed log line, the readout under the id and
    /// the record of what the receiver saw: the password went out once, nothing
    /// followed it, and the message never did.
    #[tokio::test]
    async fn a_host_answering_a_third_334_is_refused_without_a_third_credential() {
        let _counters = counters_async().await;
        let receiver = Receiver::start_advertising("AUTH LOGIN", LoginHost::Endless).await;
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .with_max_level(tracing::Level::TRACE)
            .finish();
        // This thread's default, set before the worker spawns: the runtime is
        // current-thread, so the worker is polled here and its lines reach it.
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let (egress, queue) = Egress::new(settings_on(receiver.addr.port()));
        assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
        let shutdown = Arc::new(Notify::new());
        let before = hit(ferroan_diag::EMAIL_LOGIN_CHALLENGES, "refuse");
        let worker = egress.spawn(queue, Arc::clone(&shutdown));
        wait_for_hit(ferroan_diag::EMAIL_LOGIN_CHALLENGES, "refuse", before, 1).await;

        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            let logged = String::from_utf8_lossy(
                &lines
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .clone(),
            )
            .to_string();
            if logged.contains(Failure::AuthTooManyChallenges.text()) {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the refusal never logged anything: {logged}"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        shutdown.notify_waiters();
        worker
            .await
            .expect("the transport task ended without panicking");

        let commands = receiver.commands();
        let encode = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
        let at = commands
            .iter()
            .position(|line| line == "AUTH LOGIN")
            .unwrap_or_else(|| panic!("the receiver saw no bare AUTH LOGIN: {commands:?}"));
        assert_eq!(
            commands.get(at + 1).map(String::as_str),
            Some(encode("operator@example.com").as_str()),
            "the first challenge response was not the configured login: {commands:?}"
        );
        assert_eq!(
            commands.get(at + 2).map(String::as_str),
            Some(encode(PASSWORD).as_str()),
            "the second challenge response was not the configured password: {commands:?}"
        );
        // The bound itself: nothing after the password — no repeated credential
        // and no empty line — and the password exactly once in the whole
        // dialogue, which is what the pin's own mechanism does.
        assert_eq!(
            commands.len(),
            at + 3,
            "the client wrote past the mechanism's two responses: {commands:?}"
        );
        assert_eq!(
            commands
                .iter()
                .filter(|line| *line == &encode(PASSWORD))
                .count(),
            1,
            "the configured password went out more than once: {commands:?}"
        );
        assert!(
            !commands.iter().any(String::is_empty),
            "an empty line reached the wire where the pin puts one and Ferroan refuses: {commands:?}"
        );
        assert!(
            !commands.iter().any(|line| line.starts_with("MAIL FROM:")),
            "the refusal came before the message, which never followed: {commands:?}"
        );
    }

    /// A host advertising no `AUTH` at all is refused before any credential
    /// reaches the wire: the pin's MailKit throws `NotSupportedException` there
    /// and the pin's catch at `EmailModule.cs` 511-514 logs one line, and
    /// Ferroan logs its own fixed line for the same refusal. The refusal is a
    /// log line and not a command, so the witness is the line itself, waited
    /// for, and then the record of what the receiver did see.
    #[tokio::test]
    async fn a_server_advertising_no_auth_is_refused_without_sending_one() {
        let receiver = Receiver::start_advertising("", LoginHost::None).await;
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .with_max_level(tracing::Level::TRACE)
            .finish();
        // This thread's default, set before the worker spawns: the runtime is
        // current-thread, so the worker is polled here and its lines reach it.
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let (egress, queue) = Egress::new(settings_on(receiver.addr.port()));
        assert!(egress.submit(&record("recipient@example.com", "hello", "a line\n")));
        let shutdown = Arc::new(Notify::new());
        let worker = egress.spawn(queue, Arc::clone(&shutdown));

        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            let logged = String::from_utf8_lossy(
                &lines
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .clone(),
            )
            .to_string();
            if logged.contains(Failure::AuthUnsupported.text()) {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the refusal never logged anything: {logged}"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        shutdown.notify_waiters();
        worker
            .await
            .expect("the transport task ended without panicking");

        let commands = receiver.commands();
        assert!(
            commands.iter().any(|line| line.starts_with("EHLO")),
            "the refusal came before EHLO, which is where the advertisement is read: {commands:?}"
        );
        assert!(
            !commands.iter().any(|line| line.starts_with("AUTH")),
            "a host advertising no AUTH received one: {commands:?}"
        );
    }

    /// The same address through the real path: the break, the brackets and the blanks
    /// go, so the server sees one command and no second recipient.
    #[tokio::test]
    async fn an_address_carrying_a_break_reaches_the_server_as_one_command() {
        let receiver = Receiver::start().await;
        let (egress, queue) = Egress::new(settings_on(receiver.addr.port()));
        assert!(egress.submit(&record(
            "recipient@example.com\r\nRCPT TO:<evil@example.com>",
            "hello",
            "a line\n"
        )));
        let shutdown = Arc::new(Notify::new());
        let worker = egress.spawn(queue, Arc::clone(&shutdown));
        wait_for_command(&receiver, "QUIT").await;
        shutdown.notify_waiters();
        worker
            .await
            .expect("the transport task ended without panicking");

        let commands = receiver.commands();
        assert_eq!(
            commands
                .iter()
                .find(|line| line.starts_with("RCPT TO:"))
                .map(String::as_str),
            Some("RCPT TO:<recipient@example.comRCPTTO:evil@example.com>"),
            "the address's own break reached the server as something else: {commands:?}"
        );
        assert_eq!(
            commands
                .iter()
                .filter(|line| line.starts_with("RCPT TO:"))
                .count(),
            1,
            "one address produced more than one recipient command"
        );
    }

    /// A line break in a header value cannot add a header: the break is written as
    /// `?` and the value stays on the one line it started on.
    #[test]
    fn a_break_in_a_header_value_adds_no_header() {
        let encoded = encode(
            &record(
                "recipient@example.com",
                "real\r\nX-Injected: yes\r\n",
                "a line\n",
            ),
            "ferroan.test",
        );
        let end = encoded
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("a message always has a blank line after its headers");
        // The header block: every line up to and including the last one's own CRLF,
        // and not the blank line that ends the block.
        let headers = &encoded[..end + 2];
        assert_eq!(
            headers.iter().filter(|byte| **byte == b'\n').count(),
            9,
            "nine header lines: From, Date, Subject, Message-Id, To, X-Owner-ID, \
             X-Task-ID, MIME-Version and Content-Type"
        );
        assert!(
            !headers
                .split_inclusive(|byte| *byte == b'\n')
                .any(|line| line.starts_with(b"X-Injected")),
            "the subject's own break added a header line"
        );
    }

    #[test]
    fn a_break_in_an_address_adds_no_command() {
        let value = envelope("recipient@example.com\r\nRCPT TO:<evil@example.com>");
        assert_eq!(value, "recipient@example.comRCPTTO:evil@example.com");
        assert!(
            !value.chars().any(char::is_control),
            "the address still carries a control character"
        );
    }

    #[test]
    fn a_body_is_written_one_line_ending_per_line_and_dots_are_stuffed() {
        // `plain-ascii`, as `fixtures/email-wire` recorded it.
        let mut out = Vec::new();
        body(&mut out, "a line\nanother\n");
        assert_eq!(out, b"a line\r\nanother");

        // `body-dot`: a line of its own starting with a dot is stuffed, and so is a
        // line that already starts with two.
        let mut out = Vec::new();
        body(&mut out, "first\n.dotted\n..doubled\nlast\n");
        assert_eq!(out, b"first\r\n..dotted\r\n...doubled\r\nlast");

        // `body-no-trailing-feed`, and `body-empty`.
        let mut out = Vec::new();
        body(&mut out, "a line\nlast");
        assert_eq!(out, b"a line\r\nlast");
        let mut out = Vec::new();
        body(&mut out, "");
        assert!(
            out.is_empty(),
            "an empty text wrote {:?}",
            String::from_utf8_lossy(&out)
        );

        // A CRLF in the text is one line ending, and so is a lone CR. The recording
        // carries no CR, so this normalisation is Ferroan's own reading of RFC 5321
        // 4.5.2 and `docs/found/Q370b.md` names it as unexercised.
        let mut out = Vec::new();
        body(&mut out, "one\r\ntwo\r\n");
        assert_eq!(out, b"one\r\ntwo");
        let mut out = Vec::new();
        body(&mut out, "one\rtwo\r");
        assert_eq!(out, b"one\r\ntwo");
    }

    #[test]
    fn the_date_header_carries_a_numeric_zone_and_one_space() {
        assert_eq!(rfc2822_date(0), "Thu, 01 Jan 1970 00:00:00 +0000");
        assert_eq!(
            rfc2822_date(1_798_286_400),
            "Sat, 26 Dec 2026 12:00:00 +0000"
        );
        // A negative clock reading cannot be a `SystemTime` and the pin's
        // `Util.UnixTimeSinceEpoch()` never produces one; the epoch is what the
        // message carries rather than a panic on a value from outside.
        assert_eq!(rfc2822_date(-1), "Thu, 01 Jan 1970 00:00:00 +0000");
    }

    #[test]
    fn an_extension_keyword_is_read_whatever_case_the_server_wrote() {
        assert_eq!(
            split_keyword(b"-starttls"),
            ("STARTTLS".to_owned(), &b""[..])
        );
        assert_eq!(
            split_keyword(b" auth PLAIN LOGIN"),
            ("AUTH".to_owned(), &b" PLAIN LOGIN"[..])
        );
        assert_eq!(
            split_keyword(b"Size 10485760"),
            ("SIZE".to_owned(), &b" 10485760"[..])
        );
        assert_eq!(
            split_keyword(b"250-HELP"),
            ("250-HELP".to_owned(), &b""[..])
        );
    }
}
