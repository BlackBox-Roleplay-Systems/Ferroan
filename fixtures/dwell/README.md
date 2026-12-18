# Dwell observations from Pin10

`observations.json` records what the pinned `DefaultDwellModule`
(`Source/OpenSim.Region.CoreModules/World/Land/DwellModule.cs` 40-106 at
Tranquillity `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) answers — the
`[Dwell]` verdict, the subscription, and the `ParcelDwellReply` or the
silence — for 17 inputs. `tools/dwell-oracle` produces the file and the three
capture files beside it; [the oracle's README](../../tools/dwell-oracle/README.md)
carries the harness. `cargo xtask dwell verify` re-runs both against the pin
and requires the same bytes; the live workflow runs it.

Each record carries the input (the `config` text, the `parcels` with their
local id, dwell and inclusive cell rectangles, the `request`'s local id) and
what the pin observed (`observed`: `registered`, `subscribed`, and `reply` —
`localId`, `parcelId`, `dwell` — or null for silence). The top level carries
the `revision`, the `regionSize` (256), the `handle`
(`Util.UIntsToLong(65536, 65536)` = 281474976776192, the region's own handle
from world location 256, 256) and the `agent` the capture carries.

`reply.bin` / `reply.txt` / `reply.sha256` are the `dwell-sent` case's
datagram, captured off the socket: the text names the pin, the sender chain,
the parameters and the header (`reliable true zerocoded false sequence 1 id
219` — the template's `ParcelDwellReply Low 219 Trusted Unencoded` at
`crates/ferroan-protocol/message_template.msg` 4954), and the digest covers
the text and the bytes. The reply rides the pin's Land throttle category
(`OutPacket(pd, ThrottleOutPacketType.Land)`, LLClientView.cs 4437-4450);
the circuit routes it to the same bucket.

## Case design

- The ten config cases fix the `[Dwell]` verdict (DwellModule.cs 52-63):
  the section absent (off — the field initializer, 40), the shipped section
  verbatim including its `;;` comment line, the section with the key absent
  (on — the `GetString` default), a comment-only section (on), another
  module's name (off), an empty value (off — the empty string, not the
  default), and the key copied into `[Startup]` and `[Modules]` (off — the
  module reads its own section and nothing third).
- `key-case-miss` and `section-case-miss` record what Nini does with a
  differently-cased key or section: the module reads `Configs["Dwell"]` and
  `GetString("DwellModule", …)` as it spells them, and both reads are
  case-sensitive — the lowercase key misses and the module takes the
  `GetString` default (on), the lowercase section answers nothing (off).
  The money oracle's `lowercase-key-miss` / `upper-key-miss` variants and
  `ferroan-config`'s parse agree. The record is what the Rust loader must
  match, not an assumption — `ferroan-region`'s
  `the_dwell_fixture_configs_agree_with_the_pin` replays every `config`
  text through `dwell_module_enabled` and compares the verdict.
- The walk shapes fix which cell `UpdateGeometryValues` (LandObject.cs
  1203-1332) ends on and therefore which fake id the reply packs:
  `dwell-sent` covers the region and ends at (63, 63) → (252, 252); the two
  parcel cases put a west parcel (cells x 0-31) and an east one (x 32-63)
  side by side, so each request answers its own parcel's id — west ends at
  (31, 63) → (124, 252), east at (63, 63) → (252, 252) — and `l-shape`'s
  column-plus-row ends at (31, 0) → (124, 0), which neither the bounding
  box's corner (124, 252) nor the walk's first cell (0, 0) gives.
  `empty-bitmap` is the `tempArea == 0` branch (1264-1275): the reply packs
  (0, 0) and still carries the parcel's dwell.
- The silences fix the two null returns (99-105): `missing-parcel` requests
  a local id the channel does not hold, and `null-land-data` answers a land
  object whose `LandData` getter is null. The frame's map cannot hold the
  second state — a stored parcel *is* its land data — so that case carries
  `replayable: false`: the config test reads it like any other, the frame
  replay skips it, and the missing-parcel case is its replayed counterpart.
- The capture agent's digits repeat, so its wire bytes, its text spelling and
  the Rust test's `Uuid` cannot disagree about byte order (the money
  fixtures' `0x1111…` agent, for the same reason).

## Who reads the file

- `ferroan-scene`'s `the_dwell_cases_answer_as_the_pin_did` replays every
  replayable case through the frame's inbound door: the config verdict is
  the installed module flag, the parcels the map, the recorded reply the
  `ParcelDwellReply` the seated viewer's feed holds.
- `ferroan-region`'s `the_dwell_module_follows_the_dwell_section` fixes the
  loader's verdicts by hand and `the_dwell_fixture_configs_agree_with_the_pin`
  replays every recorded `config` through it.
- `ferroan-client`'s `the_dwell_reply_matches_the_captured_datagram`
  observes the reply waiting on the land bucket — the routing the capture's
  category stands for — with the task outbox empty, compares the circuit's
  reply against `reply.bin` on its packet number, reliable and zerocoded bits
  and decoded body, re-encodes the capture byte for byte through Ferroan's
  writer, and checks the digest over the capture's text and bytes;
  `the_dwell_request_forwards_its_local_id` forwards the request and drops a
  mismatched session at the generic check.
- `ferroan-region`'s `a_dwell_request_answers_the_seated_viewer_over_the_wire`
  runs the whole region over a real socket.