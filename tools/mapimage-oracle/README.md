# Map image oracle

Records the pinned map image service (Q30, row P1.7) over HTTP and directly.
The three public connectors of `OpenSim.Server.Handlers` — add (`/map`),
get (`/map/...`) and remove (`/removemap`) — run on a loopback
`BaseHttpServer` over a real `MapImageService` loaded through
`LocalServiceModule` exactly as Robust loads it, writing into a temporary
tiles folder. A second server, used by the grid phases, turns the grid check
on through the `[GridService]` key and serves over the pin's own `NullRegionData`
seeded with five regions. The service itself is also called directly for the
values the wire does not show: `GetMapTile`'s format out-parameter and the
static `WaterJPEG` bytes.

```
cargo xtask mapimage generate
cargo xtask mapimage verify
```

The runner allocates the serving port and appends `--port <n>`; the grid-on
server probes its own second port inside the run. That port is not part of the
recorded document, so regenerating is deterministic.

## What the document carries

`fixtures/mapimage/observations.json` holds, per phase, every exchange: the
method, the target string, **the wire path the server actually sees** (the
client `Uri` collapses literal dot segments and decodes some escapes, so the
target and the wire path can differ — Ferroan replays the wire), the form
fields with their exact wire text, the shard header when one was set, the
status, the content type, the watched response headers (`Retry-After` and the
CORS trio) and the reply. A reply whose bytes equal a committed fixture file
(the water JPEG, an input, a tile file of a recorded phase) is recorded as a
reference to that file with its SHA-256 instead of hex.

`fixtures/mapimage/inputs/` holds the four uploaded inputs — a gradient JPEG, a
checkerboard PNG, a 100x100 PNG and the pin's own 256x256 J2K brick — read in
**both** modes, so a fixture cannot be regenerated against bytes the run
invented. `fixtures/mapimage/water.jpg` is the pin's ocean tile.
`fixtures/mapimage/tiles/<phase>/` holds every tile file the service wrote,
with a name-to-SHA-256 manifest per phase, snapshotted after the zoom queue's
work has gone quiet.

The phases, in order: `empty` (the request shapes with no tiles on disk: the
ocean reply, the 9-zero-byte bad-scope reply, the 404 empty segment, traversal
and prefix quirks, the CORS reply), `adds` (uploads of each input, the guards:
size, the 10-byte floor, bad base64, bad coordinates; scope parsing: plain,
braced, hyphen-less, not-a-UUID; negative and extreme coordinates; the
duplicate-key rule; the add endpoint's no-DATA remove path; an overwrite; and
planted non-tile files), `get-tiles` (level-1 files, four-child composites and
single-child chains up to level 8, the planted files), `removes` (scoped and
unscoped removal, the missing-coordinate 400s, the ignored DATA, and the
removal of all four children of the zero-scope 2x2 block, which cascades the
deletion of its whole pyramid), `get-after-removes`, `grid-on` (the grid
check's branches: the add check is log-only, the remove check returns, and the
remove handler checks `UUID.Zero` whatever `SCOPE` says; the `0.0.0.0` and
missing-`serverPort` regions take the null-reference path), `get-after-grid`,
and `direct`.

## Why the run is deterministic

The pin re-encodes every upload to JPEG at quality 80 through SkiaSharp, which
is deterministic for the same input; the zoom queue fires its fuse five
seconds after the first enqueue following idle and later enqueues do not
extend it, and its 4-sibling removal merges the parent chains so each parent
file is written at most once per batch. The recorder waits for 12 quiet
seconds after the last change before each snapshot. `verify` byte-compares
`observations.json` and every fixture file; a pin move or an encoder change
fails it.

## Reference clone

The task clones the pin under the worktree's `.scratch` and does not use the
shared reference checkout directly. The shared `~/Git/reference` checkout is a
shallow clone, which fails the build in Nerdbank.GitVersioning; point
`FERROAN_REF` at a deep clone (on this host, the durable full Pin10 clone in
the task cache, `ferroan-oracle-src`) the way [docs/found/Q264.md](../../docs/found/Q264.md)
records for other rows. It does not start the live harness.
