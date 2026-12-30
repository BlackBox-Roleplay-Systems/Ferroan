# `UserProfilesHandlers.NotesUpdate` answers true when the write failed

## Location

`UserProfilesHandlers.cs` 316-340 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`,
the failure arm at 334-339. Registered at `UserProfilesConnector.cs` 97 as
`avatar_notes_update`. The caller is `UserProfileModule.NotesUpdate`
(`OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs` 1438-1470)
at 1464, which goes through the `ref object` overload of
`JsonRpcRequestManager.cs` 65; the test that reply has to carry a `result` is
113-118.

## The bug

```csharp
        string result = string.Empty;
        UserProfileNotes note = new UserProfileNotes();
        object Notes = (object) note;
        OSD.DeserializeMembers(ref Notes, (OSDMap)tmpParams);
        if(Service.NotesUpdate(ref note, ref result))
        {
            response.Result = OSD.SerializeMembers(note);
            return true;
        }
        return true;
```

339 is reached only when `Service.NotesUpdate` returned `false` — the notes were
not written — and it answers `true` with `response.Result` unset and
`response.Error` unset, so the wire carries a response with neither member:
`{"id":"1","jsonrpc":"2.0"}`. JSON-RPC 2.0 requires one of the two. `result`,
330's out-parameter, is never read, so the service's own reason is dropped on
the floor.

Every other failure arm in the file sets an error. The read beside this one,
`AvatarNotesRequest` 311-313, sets `"Error reading notes"` and returns false;
the two deletes set a fixed `"data error removing record"` (150-151 and
281-282); and ten more take the service's text,
`response.Error.Message = string.Format("{0}", result)`, at 128, 182, 229, 365,
393, 423, 452, 481, 534 and 562 — among them `UserPreferenecesUpdate` 480-483,
the other write the same region module calls at 1487-1507. 339 is the only one
that sets nothing.

The two deletes are not a precedent for it. `ClassifiedDelete` 148 and
`PicksDelete` 279 answer `true` with no `Result` on the **success** path, and
their caller is the `ref OSD` overload at `JsonRpcRequestManager.cs` 142, which
tests only `error` (174-179) and otherwise assigns the reply and returns true
(182-183) — a bare reply is that overload's success shape. `NotesUpdate`'s
caller is the `ref object` overload, which requires a `result` (113-118), so the
same bytes mean failure to it. Any module that called `avatar_notes_update`
through the other overload would read a failed write as a succeeded one.

## How it was seen

The bare reply is **read at 339 and not observed** from a live service: no step
of `fixtures/profiles/service.json` makes `Service.NotesUpdate` return false,
and its three `avatar_notes_update` steps answer a `result` (the write, the
empty-note write with `Notes` dropped by `SerializeJsonString`, and a sharded
request that never reaches the handler).

What is observed is the shape 339 produces, from the deletes:
`service.json`'s `picks_delete` step — recorded from the pinned service over a
migrated SQLite store, after `picks_update` created `55555555-…` and
`avatarpicksrequest` listed it — answers `{"id":"1","jsonrpc":"2.0"}` and
nothing else, which is 279's bare `true`.

And what is measured is the consequence on the region side.
`fixtures/profiles/writes.json`'s `notes-no-result-refused` scenario (Q905) runs
`UserProfileModule.NotesUpdate` against a stub answering that same bare reply,
and the row holds `sent: ["alert"]` with one (135) whose `message_text` is
`/Error updating note` and whose `modal` is `false` — the alert 1466-1468
raises, under `SendAgentAlertMessage`'s slash (`LLClientView.cs` 3236-3238).
The refusal is
113-118's, not 106-110's: the module never learns a reason because none was
sent. Its `reply_note` names this file.

## Ferroan's approach

Ferroan carries the behaviour, not the fix, on both sides of the call. The
service's handler is `crates/ferroan-services/src/profiles/handlers.rs`
456-482: `Ok(false) => {}` at 476 leaves the reply the bare envelope, and the
comment at 474-475 says which lines it is. The region's handler answers
`SceneReply::Alert` with the module's own text
(`crates/ferroan-region/src/profile_writes.rs` 448), and the recording's row is
compared against it byte for byte in
`the_recording_s_rows_are_what_the_module_posts_and_leaves`. A pin move that
fixes this upstream regenerates `writes.json` against the fixed behaviour; the
row's `reply` and its `message_text` change and nothing in the Rust does but the
line numbers.

## Upstream fix

Give the failure arm what its neighbours give it:

```csharp
        response.Error.Code = ErrorCode.InternalError;
        response.Error.Message = string.Format("{0}", result);
        return false;
```

This changes nothing for the region module, which is the only caller in the
tree: `JsonRpcRequestManager.cs` 106-110 reads a reply carrying an `error` as
false exactly as 113-118 reads a bare one, so the alert at 1466-1468 is raised
either way, and a handler answering false with an error set still puts that error on
the wire — `service.json`'s `picks_update no params` step witnesses it. What
changes is the reply itself, which stops being a response with neither member
and stops meaning success to a caller through the `ref OSD` overload. Both
halves are behaviour changes, so both belong upstream first (D7).