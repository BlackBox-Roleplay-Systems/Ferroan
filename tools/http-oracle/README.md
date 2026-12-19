# HTTP oracle

A small C# program that calls Tranquillity `ServerUtils.ParseQueryString`, `BuildQueryString`, `BuildXmlResponse` and `ParseXmlResponse`, and writes what those methods return.

`ServerUtils.cs` is not copied into this repository. The program references `OpenSim.Server.Base` in the read-only checkout named by `FERROAN_REF` (default `~/Git/reference`). Build output goes under the Ferroan worktree's `.scratch/http-oracle/`, via `UseArtifactsOutput`.

```sh
cargo xtask http generate
cargo xtask http verify
cargo xtask http status-generate
cargo xtask http status-verify
cargo xtask http auth-generate
cargo xtask http auth-verify
cargo xtask http estate-generate
cargo xtask http estate-verify
```

The auth commands call Pin8's authorization and authentication handlers and its web-key service with an isolated data plugin. See the [authentication edge fixtures](../../fixtures/auth-edges/README.md).

The estate commands construct the pin's real `EstateSimpleRequestHandler` over an `EstateModule` with an empty scene list — the construction `EstateModule.Initialise` ends with — and record the status, the closed connection and the exact reply bytes each body answers under each configured token. They also write a second file, `teleport-flags.json`: the pin's compiled `OpenSim.Framework.Constants.TeleportFlags` read by reflection, every member's name and value. That recording is what measures the flag byte of the pre-start the handler's two home methods send (`SendTeleportStart(16)`, `EstateRequestHandler.cs` 162 and 196, assigned unchanged by `LLClientView.SendTeleportStart` 2299–2307), so the Rust side binds its constant to a measurement of the pin's enum instead of to a comment. See the [estate handler fixtures](../../fixtures/estate-handler/README.md).

The status commands also capture Pin8 simulation transfer fields and neighbour refusal reasons in `simulation-transfer.json`.

The [Linux live workflow](../../.github/workflows/live.yml) runs `cargo xtask http verify`, `status-verify`, `auth-verify` and `estate-verify` (lines 204–207). Ordinary CI runs the Rust tests comparing `ferroan-http` with the committed files, and the estate tests with both committed fixture files.

`status-generate` and `status-verify` call the pinned Grid, Presence and GridUser connector methods against a loopback responder. The responder injects HTTP 200, 201, 302 without a `Location`, and 500, each with valid-looking success XML. Each case runs twice and must produce the same request and connector result. The build uses the task-owned clone under `.scratch/oracle-sources`, the same clone as `http verify`, and does not write into the read-only reference checkout. The fixtures are [fixtures/http-status](../../fixtures/http-status/README.md).
