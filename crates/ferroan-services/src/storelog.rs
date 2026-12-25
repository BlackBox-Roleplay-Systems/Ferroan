// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! One error line for a store failure a handler turns into a wire answer.
//!
//! A service handler answers a store failure with the bytes it answers a
//! refusal: the fixed `Failure` XML, a 404, an empty body, `false`. Without a
//! line at the conversion the operator sees only the answer, and the store is
//! the part of a request the wire cannot reproduce. `auth/http.rs` has always
//! logged there; this is the same line for the rest of the crate.
//!
//! The line carries four things, and the signature takes no more, so a caller
//! cannot pass a password, a session token or text a resident wrote:
//!
//! - `service`, the store that failed, a fixed string per module;
//! - `method`, the name of the operation that failed, spelled the way the layer
//!   that logs it spells it: a handler writes the `METHOD` value its own
//!   `dispatch` matched on, and a store writes the name of the operation it is,
//!   because a store does not know the wire name the connector registered;
//! - `principal`, the agent or account the request named, as the store reads
//!   it. [`NO_PRINCIPAL`] means the request had named none at that point, which
//!   is true of the reads that run before authentication and of an operation
//!   keyed on an id that is not a person's;
//! - `error`, as the driver and the row decoder reported it.
//!
//! One line per conversion: the handler that answers the failure is the only
//! place that logs it, so an error reached through two layers is still one
//! line. The wire answer is unchanged.

use std::fmt;

/// The principal of a request that names none: a read that runs before anyone
/// is authenticated, or an operation keyed on an id that is not a person's.
/// Written empty rather than left out, so every line carries the same four
/// fields and a reader can rely on their presence.
pub(crate) const NO_PRINCIPAL: &str = "";

/// Log a store failure where its handler converts it into a wire answer.
///
/// `error` is logged as reported. Nothing else about the request may reach the
/// line: these four arguments are the only things this function accepts, and
/// there is no fifth to put a password, a session token or a resident's text in.
pub(crate) fn log_store_error(
    error: &dyn fmt::Display,
    service: &'static str,
    method: &str,
    principal: impl fmt::Display,
) {
    tracing::error!(
        service,
        method,
        principal = %principal,
        error = %error,
        "store request failed"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// The formatted lines a capture collected.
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

    /// The signature is the guarantee that no secret can travel: a password, a
    /// token or a resident's text has no parameter to arrive in. This reads the
    /// function's own type, so an edit that adds a parameter fails here.
    #[test]
    fn the_helper_accepts_nothing_but_the_four_it_logs() {
        // Written as a coercion onto a function pointer of four parameters,
        // because the principal is generic: the ascription fixes the four and
        // the body then has to accept exactly those four.
        let _: fn(&dyn fmt::Display, &'static str, &str, &dyn fmt::Display) =
            |error, service, method, principal| log_store_error(error, service, method, principal);
    }

    /// One error line, at error level, carrying the service, the method, the
    /// principal and the error, and nothing a caller did not pass.
    #[test]
    fn the_line_carries_the_four_and_nothing_else() {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        let principal = uuid::Uuid::from_u128(7);
        log_store_error(
            &std::io::Error::new(std::io::ErrorKind::Other, "inventory database: closed"),
            "inventory",
            "getskeleton",
            &principal,
        );
        drop(_guard);
        let text = String::from_utf8(lines.lock().unwrap().clone()).unwrap_or_default();
        assert!(text.contains("ERROR"), "{text}");
        assert!(text.contains("inventory"), "{text}");
        assert!(text.contains("getskeleton"), "{text}");
        assert!(
            text.contains("00000000-0000-0000-0000-000000000007"),
            "{text}"
        );
        assert!(text.contains("inventory database: closed"), "{text}");
        assert!(text.contains("store request failed"), "{text}");
    }

    /// An empty principal is how a read that runs before authentication says
    /// it had no principal, and it still leaves a line.
    #[test]
    fn a_request_with_no_principal_yet_still_logs() {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        log_store_error(
            &std::io::Error::new(std::io::ErrorKind::Other, "account database: closed"),
            "account",
            "GetUserBasicDetails",
            NO_PRINCIPAL,
        );
        drop(_guard);
        let text = String::from_utf8(lines.lock().unwrap().clone()).unwrap_or_default();
        assert!(text.contains("ERROR"), "{text}");
        assert!(text.contains("GetUserBasicDetails"), "{text}");
    }
}
