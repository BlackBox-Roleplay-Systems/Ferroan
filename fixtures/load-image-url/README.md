# URL image fetch recording

`record.json` is written by `cargo xtask load-image-url generate` from the pinned
`LoadImageURLModule` at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, over the twenty-two
committed input images in `inputs/` — not from a live run, not from a network fetch and not from a
Ferroan round trip. The [oracle](../../tools/load-image-url-oracle/README.md) names what runs and why
the `csproj` names the SkiaSharp packages instead of the pin's project; this file names the fields.

- `pin`, `sources`, `skia`, `culture`: the revision the run is bound to, the one C# file it reads, the
  SkiaSharp managed and native versions it resolved together with what `SKSamplingOptions.Default` is
  at that version, and the forced culture. `culture.current` and `culture.invariant` are both the empty
  string on .NET 10, where the invariant culture has no name; the pair records that the forced culture
  *is* the invariant one.
- `layout`: what each digest and flag in a case covers, in the recording's own words, so a reader does
  not have to go to the oracle to learn whether the rows are premultiplied or padded.
- `inputs`: one entry per committed image — its name, its path, its SHA-256, the size Skia decoded, its
  format, whether the decode is opaque, and `decoded`, the colour type, alpha type, row bytes and the
  SHA-256 of the decoded rows in Skia's own layout. `decoded.raw_sha256` is what the Rust side checks
  its own PNG decode against, before any ladder or resize runs.
- `cases`: one entry per input, in the same order. `source` is the size Skia decoded, `ladder` the rung
  the image landed on, `resized` whether 249–267 ran rather than 268–272, `snapshot` the pre-encode
  bitmap the pin encoded — its size, row bytes, whether the row bytes are padded, colour type, alpha
  type, the SHA-256 of its raw rows and, for a case whose input decoded with real alpha, those rows in
  full as base64 — and `stored` the JPEG's byte count and SHA-256 beside the committed file's own path,
  SHA-256 and whether the two are equal.

`snapshot` is named for the resized branch and holds the decode itself where the two sizes were equal:
the pin creates no surface there, so the bitmap it encodes is the one `SKImage.FromEncodedData`
returned. The rows are premultiplied wherever the alpha type says `Premul` and no un-premultiply is
applied, so a comparison is against Skia's own layout and not against a rounding rule the oracle would
have to invent. `padded` is true when `row_bytes != width * 4`; in this recording it is false for every
case, and the field is here because the digest covers exactly the bytes the buffer holds and a surface
that padded would move it.

## The inputs and the committed JPEGs

`inputs/*.png` and `pin/*.jpg` are **committed**, read in both modes and checked against the digests
the recording holds before the run uses them, so a fixture cannot be regenerated against bytes the run
invented. The oracle never writes under either directory: a `pin/*.jpg` that the pin's own path does
not reproduce byte for byte stops the run in both modes, naming both digests and both lengths, and a
`generate` over inputs that moved stops rather than blessing them.

The twenty-two inputs cover every rung of the ladder and both sides of every bound. The `&&` in the
pin's rungs is load-bearing and the set is built around it: `wide2000` (2000 × 10) and `tall10x2000`
(10 × 2000) fall through all five rungs to the last because only one dimension is ever under a bound,
`mixed255x256` skips the 256 rung on the same ground, and `mixed63x64`, `mixed64x63`, `mixed127x128`
and `mixed128x127` put one dimension exactly on a bound and the other one below it, so the rung they
answer is the one below the bound both would have reached alone. Five cases take the no-surface branch
at 268–272 because their ladder size equals their source size: `edge64`, `edge128`, `edge256`,
`edge512` and `grad1024`. The other seventeen are resized. `alpha63` is the one input with real alpha,
and so the one case carrying `rows_base64`.

Twelve of the twenty-two have a committed JPEG under `pin/` — `alpha63`, `check100`, `edge128`,
`edge64`, `grad100`, `grad200`, `grad63`, `mixed127x128`, `mixed128x127`, `mixed63x64`, `mixed64x63`
and `radial63` — and those twelve are the evidence the Rust side decodes against its own output within
the mean absolute error per channel of [section 5 item 1](../../docs/plans/PHASE5-REGION-FEATURES.md).
The other ten carry `committed`, `committed_sha256` and `committed_matches` as null and are compared by
their own recorded digests only.

## The digest

`record.json` is the run's own output and `digest.txt` its SHA-256 over the file's bytes, with a
trailing newline; `verify` rebuilds the recording in memory and compares both byte for byte. The
recording carries no timestamp, no random id and no per-run value, so a regeneration over unchanged
inputs is byte-identical — the oracle's own `generate` over a copy of this directory reproduces the
committed file exactly.

`crates/ferroan-modules/src/url_image/recordings.rs` replays this recording: it checks the pin and the source list before believing any of it, then compares this side's decode of every committed input, the ladder every case took, and the pre-encode bitmap of every case against the digests above — exact, not within a tolerance — and decodes the pin's committed JPEG and this side's encode of the same bitmap with one decoder at the mean absolute error section 5 item 1 names. [docs/testing/oracles/load-image-url-oracle.md](../../docs/testing/oracles/load-image-url-oracle.md) describes the verify task and what it does not settle.

Regenerate with `cargo xtask load-image-url generate`, check with `cargo xtask load-image-url verify`.
Neither starts a region or the live harness, and the Linux live workflow does not yet run either.