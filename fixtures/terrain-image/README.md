# Terrain image fixture

What the pinned terrain JPEG and TIFF loaders answer at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, for P5.18n (Q730). The oracle that writes it is [tools/terrain-image-oracle](../../tools/terrain-image-oracle/README.md), which documents every recorded line and the C# it comes from; this file covers the inputs and how to regenerate.

```
cargo xtask terrain-image generate   # needs FERROAN_REF, and a clone that carries history
cargo xtask terrain-image verify     # what the Linux live workflow runs
```

The task clones the pin under the worktree's `.scratch` and does not use the shared reference checkout. It does not start the live harness, and `cargo xtask check` does not build it.

## Inputs

Four files are **inputs**: committed, read in both modes, and checked against the digests below before the run uses them, so a fixture cannot be regenerated against bytes the run invented.

| File | Bytes | SHA-256 | What it is |
| --- | --- | --- | --- |
| `tiff-body.bin` | 378 | `3ff11ee20e979e94dcdeec3c5905a14578d152ffa1b2311beefd0893403d3e62` | A conformant baseline grayscale TIFF: an `II` header, one IFD of nine tags in ascending order, every SHORT inside its own four-byte field, one uncompressed 16×16 8-bit strip with `PhotometricInterpretation` BlackIsZero over one sample, and a zero next-IFD offset. Pixel `(x, y)` is `(x * 17 + y * 3) % 256`. It is what decides whether the pin refuses a TIFF because Skia carries no codec or because the body is bad, and the repository's own 2×2 [D187](../../docs/DECISIONS.md) control is not it: `image` 0.25.10's TIFF decoder refuses that one for its photometric interpretation. |
| `translucent-body.png` | 79 | `75e025a8e465d4591500ce833683cf46fe87c21c75597b5136e2bb802f550547` | A 4×1 RGBA PNG: opaque red, half green, quarter blue and transparent white. The half-green pixel is the one that tells a premultiplied reading from a straight one, because 255 over an alpha of 128 rounds to 128 or to 127 depending on which side of the halfway point the encoder adds. Its short edge is also the case [`terrain.image-edge`](../../docs/LIMITS.md) refuses: the pin's own taint array is `SizeX / 16 * SizeY / 16` bits and answers zero words for it, so the pin throws `IndexOutOfRangeException` on its first cell. |
| `alpha-body.png` | 978 | `53214f55dcd08da627295ca662f0d9afd50f21d9ab69dcb0986cf1c3d56b6a51` | A 16×16 RGBA PNG, inside the floor so the pin answers a channel where the 4×1 body cannot. Red runs across the columns (`x * 16`), green down the rows (`y * 16`), blue is `x * y`, and alpha is `x + y * 16`, so alpha and red are independent and the body carries both the discriminating cell — `(15, 0)` is red 240 over an alpha of 15, which is 240 read straight and 14 read premultiplied — and the control where they agree, `(15, 15)` at alpha 255. |
| `defaultstripe.png` | 887 | `bcf0812aba3d923dd27cbda3fe0379790e33a29c93902eaccae606fd260b3fbf` | The palette `JPEG.CreateBitmapFromMap` (`JPEG.cs` 193) decodes from the process working directory, a 1×512 RGB stripe. **Neither pin's tree carries it** (TB391), so the pin's JPEG save throws for every input; the oracle places this file in a temporary working directory of its own and runs the pinned path. It is the historical `bin/defaultstripe.png`, recovered byte-identical from this repository's object store as git blob `9db19c84bee5371f6027b81cfcb3db6519ef7a8f`, added by `ef494fdf9c` (2007-06-17) and deleted by `6921f5742f` (2026-01-17); BSD-3-Clause as part of that tree, with no notice of its own. `crates/ferroan-scene/src/terrain_image.rs` embeds this same file, so the oracle and the library read one copy ([D263](../../docs/DECISIONS.md), [NOTICE.md](../../NOTICE.md)). |

The three PNG and TIFF bodies are hand-built: the byte layout follows the formats, and no encoder on the build host produced them. The stripe is the one input that is copied rather than written, and its identity is above.

## Recordings

`cases.txt` is the run's own output and `digest.txt` its SHA-256; `verify` compares both byte for byte. `tiff-save.png` is the pin's `TIFF.SaveStream` over the ladder map, written in `generate` mode and compared byte for byte in `verify` mode — and it is also the body the successful TIFF load is measured on, so one committed file carries both halves of that comparison.

`alpha-pixels.txt` is the whole of the pin's reading of `alpha-body.png`: all 256 pixels `SKBitmap.GetPixel` answered, one `R,G,B,A;` per pixel, row major from the top left, written in `generate` mode and compared byte for byte in `verify` mode. It is 3472 bytes and it is not in `cases.txt`, whose `decode alpha-body` line carries the digest of the same string and eight cells instead.

It exists because eight cells cannot settle a rounding rule. The body's alpha is `(x + y * 16) % 256`, so over 256 pixels every alpha from 0 to 255 appears exactly once, and eight sampled cells cover eight of them: the round trip in `crates/ferroan-scene/src/terrain_image.rs` was fitted against those eight and then missed the recording's own 256-pixel digest, because it rounds six of the body's ties the other way. The six are at alphas 72, 132, 134, 140 and 216 for a red of 128, and at alpha 210 for a blue of 26 — and no single rounding rule reaches them, because the pin answers 127 for 28 over an alpha of 56 and 128 for 36 over an alpha of 72 where `28 * 255 / 56` and `36 * 255 / 72` are both exactly 127.5. The full dump is what makes that a measurement rather than a guess, and it is what `a_translucent_body_is_read_as_the_pins_pixels_are` compares against cell by cell.

The ladder map is not a file: the oracle tiles the eighteen values on `cases.txt`'s `ladder-values` line over a 16×16 channel at `(x + 2y) % 18`, which is asymmetric in x and in y, so a transposed or a vertically flipped reading moves the digest instead of passing.
