# UDP avatar picker reply packets

[`picker.json`](picker.json) is the complete recorded output of [tools/profiles-oracle](../../tools/profiles-oracle/README.md) mode `picker` (Q920, row P6.46): every datagram the pinned `LLClientView.SendAvatarPickerReply` (`LLClientView.cs` 3096-3160) puts on the wire for a viewer's `AvatarPickerRequest` (26), at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, plus the inbound `Utils.BytesToString` of the `Data.Name` byte fields `HandleAvatarPickerRequest` (9527-9536) decodes at 9535.

The recording cannot be derived from Ferroan's side and a Ferroan round trip proves nothing about it. The pin hand-writes the datagram — it copies a ten-byte literal at 3102, `m_agentId.ToBytes(data, 10)` at 3103 and `QueryID.ToBytes(data, 26)` at 3104, and never touches `AvatarPickerReplyPacket`, which exists in the NuGet package with ID 28 and is not used — and its split rule is its own: flush at `pos >= LLUDPServer.MAXPAYLOAD - 120`, which is 1080 against `MAXPAYLOAD = 1200` (`LLUDPServer.cs` 239), then start a fresh buffer from a copy of the first **42** bytes with `pos = 43` and `count = 0` (3140-3149). `crates/ferroan-protocol/src/split.rs` packs with `TRIGGER_MARGIN = 20` and per-section counts, so the two rules disagree and only the recording settles which bytes a C# region sends. `AvatarPickerReply` is `Unencoded` (`crates/ferroan-protocol/message_template.msg` 563), so there is no zero-coded form to record and the plain datagram is the whole of it.

## What is in the file

Top level: `pin` (measured, not hardcoded — see below), `pin_source`, `runtime`, `openmetaverse`, `template` (the `message_template.msg` 559-575 declaration and why no zero-coded form exists), `sender`, `header_literal`, `header_literal_hex`, `inbound`, `inbound_call`, `seam`, `constants`, `viewer`, `remote_end_point`, `synthetic_values`, `cases`, `name_arrays`, `bytes_to_string` and `overloads`.

`constants` is read out of the assemblies rather than copied: `maxpayload` 1200, `mtu` 1400, `split_threshold` 1080, `pooled_buffer_size` 4096 (`OpenSimUDPBase.PooledBufferSize`, the allocation `UDPPacketBuffer.Data` is), `throttle_categories` 8, `category` `Task` with `category_value` 4, `header_bytes` 10, and the three offsets the sender writes to — `agent_id_offset` 10, `query_id_offset` 26, `count_offset` 42, `record_start` 43.

`header_literal_hex` is `400000000000ffff001c`, the ten bytes of `AvatarPickerReplyHeader` (3089-3094): flags `0x40` (`Helpers.MSG_RELIABLE`), four zero sequence bytes, the extra byte, and the id `ff ff 00 1c` big-endian. Every datagram below carries `header_literal_matches: true`, and `agent_id_matches` and `query_id_matches` are each true on every datagram, so the two id fields are the viewer's and the case's own query id in `UUID.ToBytes` order and not something else.

`cases` is sixteen entries. Each carries `name`, `why` (the C# lines it exercises), `query_id`, `user_count`, `users`, `datagram_count`, `datagrams` and `threw`. Each datagram carries `index`, `type`, `type_id`, `type_id_hex`, `zerocoded`, `hex`, `len`, `data_capacity`, `flags`, `flags_reliable`, `flags_zerocoded`, `sequence_hex`, `sequence_number`, `extra`, the two ids and their `*_matches`, `count_offset`, `count`, `category`, `category_value`, `resend_count`, `unacked_method_assigned`, `remote_end_point`, `prefix42_hex`, `header_literal_matches`, and — on every datagram after the first — `prefix_matches_first`.

The sixteen cases, and what each settles:

| Case | Users | Datagram(s) | What it witnesses |
| --- | --- | --- | --- |
| `zero-users` | 0 | 43 bytes, count 0 | The early return at 3106-3112: `data[42] = 0` written by hand, `DataLength` fixed at 43, and no record loop |
| `one-user-ascii` | 1 | 78 bytes, count 1 | The ordinary record and the trailing send at 3154-3159 |
| `empty-first-name` | 1 | 69 bytes, count 1 | 3123 false: the length byte is 0, nothing is copied, `pos` still advances by one |
| `empty-last-name` | 1 | 70 bytes, count 1 | The same zero-length arm for the second name, 3130 false |
| `both-names-empty` | 1 | 61 bytes, count 1 | The smallest record this method can write, 18 bytes, which is what decides how many users fit before the split |
| `multi-byte-utf8-name` | 1 | 79 bytes, count 1 | `Éclair` and `日本語`: length bytes 8 and 10 against 6 and 3 code units |
| `astral-name` | 1 | 68 bytes, count 1 | U+1F600: two code units, four UTF-8 bytes, a length byte of 5 |
| `name-array-255` | 1 | 316 bytes, count 1 | `(byte)255` at 3122 is still the array's own length — the widest the count byte can report |
| `name-array-256-count-wraps` | 1 | 317 bytes, count 1 | `(byte)256` is **0** while 3123 is true and 3125 copies all 256 bytes: a 256-byte name behind a length byte of zero, and every field after it misaligned. Recorded as the pin writes it |
| `embedded-nul-name` | 1 | 65 bytes, count 1 | `a\0b` goes out as `61 00 00 00` under a length byte of 4: the copy stops at the NUL, the `b` is dropped, and the terminator lands in the last slot |
| `trailing-nul-name` | 1 | 63 bytes, count 1 | `a\0` goes out as `61 00` under a length byte of 2 — the count drops a *trailing* NUL and only a trailing one |
| `nul-only-name` | 1 | 61 bytes, count 1 | A name that is one NUL produces the empty array, so the record is the same 18 bytes as `both-names-empty` from a name that is not empty |
| `split-after-the-twenty-sixth-user` | 27 | 1083 bytes count 26, then 83 bytes count 1 | 3137-3152 with users left: `pos` reaches 1083 at index 25, the fresh buffer at 3144 carries nothing but the first 42 bytes, and `prefix_matches_first` is true on the second |
| `split-on-the-last-user` | 26 | 1083 bytes, count 26 | The same 26 records, and the flush block runs on the last index: `u < users.Count - 1` at 3142 is false, so no fresh buffer is taken, `count` is reset to 0 at 3151 and the `count > 0` test at 3154 is false — one datagram and no second |
| `three-hundred-users` | 300 | 1087 ×5 count 58, then 223 count 10 | The split firing five times at indices 57, 115, 173, 231 and 289. The largest count byte any datagram carries is **58**, so `(byte)count` at 3139 and 3156 cannot reach 256 through this route: 58 eighteen-byte records already put `pos` past 1080 |
| `name-wider-than-the-buffer` | 1 | none — `threw` | A 4100-unit name: the uncapped one-argument `StringToBytes` returns 4101 bytes, `(byte)4101` is 5, and `Buffer.BlockCopy` at 3125 asks for 4101 bytes at offset 60 of a 4096-byte buffer and raises `ArgumentException`. Nothing between the viewer's request and that copy bounds the name, because the flush test at 3137 runs only *after* a whole record |

The three split cases are the only ones whose record width is chosen rather than incidental, and the arithmetic is worth spelling out because every index in the table above depends on it. A record is 16 id bytes, a length byte and the first name's array, a length byte and the last name's array: 40 bytes for two ten-letter names, 18 for two empty ones. `pos` starts at 43, so 40-byte records cross the 1080 threshold on the 26th (43 + 26 × 40 = 1083) and 18-byte ones on the 58th (43 + 58 × 18 = 1087) — which is where `three-hundred-users` gets 58, 58, 58, 58, 58 and 10, the last ten going out through the trailing send at 3154-3159 rather than the flush at 3137-3141.

`name_arrays` is fourteen rows of `Utils.StringToBytes` over the shapes the picker's own calls at 3121 and 3128 can be handed, each with `input_units`, `input_bytes`, `input_utf8_hex`, `out_hex`, `out_len`, `count_byte` (what `(byte)out_len` at 3122 writes) and `threw`. The two rows a reader is most likely to want are `array-256-count-wraps` (255 in, `out_len` 256, `count_byte` 0) and `lone-high-surrogate` (`\uD800` as the whole name, which `threw: IndexOutOfRangeException` — the count walks out of its loop with `nbytes` still 0 and `lastc` still 0, the trailing-NUL rule takes `nbytes` to -1, `nbytes == 0` is false, `new byte[nbytes + 1]` is a zero-length array and `dstarray[nbytes]` indexes it at -1). Its neighbour `text-then-lone-high-surrogate` is the same surrogate with a letter in front: `lastc` is no longer 0, the count is not decremented, and the array is `61 00` with the surrogate dropped without a trace.

`bytes_to_string` is thirteen rows of `Utils.BytesToString` over the `Data.Name` shapes a viewer can put in a field: empty, one NUL, two NULs, terminated, unterminated, embedded NUL, multi-byte, astral, invalid UTF-8 (`ff fe` → two U+FFFD), a truncated lead byte both terminated and not, and the two wide arrays from the outbound table read back. The rule the rows between them settle is that exactly one trailing NUL is stripped (1898-1901) and an embedded one survives into the string the picker hands on, so invalid bytes arrive as U+FFFD with no record of what was sent.

Every line number in this table, and the two the `lone-high-surrogate` row quotes, are `OpenMetaverse.Types/UtilsConversions.cs` at the `libopenmetaverse` revision `docs/REFERENCES.md` records for the OpenMetaverse build Tranquillity ships — that file is not in the pin, and `tools/profiles-oracle/README.md` says the package's behaviour is read by running it. The two readings agree here rather than resting on one: the surrogate row's `IndexOutOfRangeException` is the `-1` index that source predicts, and no recorded value anywhere in the file comes from the source alone.

`overloads` names every public static signature the package declares under `StringToBytes` and `BytesToString`, sorted, so the fixture says which one a call binds to: the picker's two calls take `StringToBytes(ReadOnlySpan<char>)`, the uncapped one, and 9535 takes `BytesToString(byte[])`.

## What it does not witness

The bytes are what `LLUDPServer.SendUDPPacket` (912-922) was handed, read back off `LLUDPClient.m_packetOutboxes` after `EnqueueOutgoing` (513-528) took them. `SendPacketFinal` (1077) never runs — it is `internal` and non-virtual, and the only route to it is `EnqueueOutgoing` answering false, which it does not for `ThrottleOutPacketType.Task` — so no sequence number is written over bytes 1-4, no ACK block is appended, no socket is opened and no buffer is freed. That is why `sequence_number` is 0 and `sequence_hex` is `00000000` on every datagram here: on a real region those four bytes carry the client's own counter. Everything else in the datagram is the pin's own. `unacked_method_assigned` is true on every row because the header's flags byte is reliable and 917-918 assigns the resend delegate.

Nor does it witness the search that produces the user list. `UserManagementModule.HandleAvatarPickerRequest` (240-247) calls `GetUserData(query, 500, 1)` and hands the answer to `SendAvatarPickerReply`; this recording calls `SendAvatarPickerReply` directly with a list the oracle builds, so row order, the prefix match, deduplication, the account-service leg and the `m_userCacheByID` leg are all outside it. The 500 and the 1 are passed by the handler and never read by `GetUserData`'s body, so there is no paging in this door.

Every id, name and address in the file is invented by `PickerCases.cs` and names nobody: the viewer is the nil-ish id `botprofile` uses, the query ids and the user ids are counter-filled placeholders in three distinct blocks (`00000000-…`, `22222222-…`, `33333333-…`), and the endpoint is the RFC 5737 documentation address `192.0.2.7:54616`. No captured traffic and no grid account is involved.

## Reproduce

From the repository root, with a task-owned clone of the pin at `.scratch/oracle-sources`:

```sh
dotnet .scratch/profiles-oracle/artifacts/bin/ProfilesOracle/release/ProfilesOracle.dll picker \
  > fixtures/avatar-picker/picker.json
```

Build first with the command at the top of [tools/profiles-oracle/README.md](../../tools/profiles-oracle/README.md). The mode takes no arguments, needs no database, no server, no stdin and no wall clock, and writes one JSON object to stdout.

`pin` is measured, not written down. The project binds the reference root it compiled against into the assembly as `FerroanRef` metadata, and `PickerCases.MeasuredPin` reads it back, runs `git rev-parse HEAD` on that checkout, requires it to equal the revision `docs/REFERENCES.md` records for the `OpenSim-Tranquillity` row through `ReferencePins.Revision`, and requires `git status --porcelain` to be empty. A pin move, a dirty checkout or a build against a checkout at the wrong revision all fail the run rather than record a revision they did not run against. The root is deliberately *not* compared against `FERROAN_REF`: the documented build points `FerroanRef` at the task clone while the environment variable names the shared checkout the clone was made from, and the two are different directories by design.

The recording is deterministic. Two consecutive runs of the command above produced byte-identical output — SHA-256 `12e7de794d0eae5344a2dd4648fa961aded7add2d8486d239b58e86d7e6b2ddd`, 160742 bytes, both runs exiting 0 with an empty stderr — and the fixed UUIDs, the absence of a database, a server, stdin and a clock, and the sorted `overloads` table are what make that so. There is no `verify` counterpart the way `tools/compressed-split-oracle` has `generate|verify` against a recorded digest: this mode is generate-only, so the digest above is a check a reader can run and not one the oracle runs for them. `runtime` is the one field that names the machine's .NET patch level (`.NET 10.0.15` at the write), as `botprofile.json`'s does.