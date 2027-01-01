# AvatarAppearance.Unpack leaves null layers when a wearable element is not an array

## Location

`Source/OpenSim.Framework/AvatarAppearance.cs` 978–985 and 1064–1067 at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`. The `try` opens at 960 and its
closing brace is 1063, so the whole wearable, texture and attachment read is
inside it. Reached from `AvatarAppearance(OSDMap)` and from every door that
reads a stored appearance row back, which is the avatar service's own row and
the `appearance_data` column a bot's saved outfit is written to.

## The bug

The wearable array is allocated at its recorded length and then filled element
by element, and each element is cast with no type test:

```csharp
OSDArray wears = (OSDArray)tmpOSD;
if(wears.Count + wears8Count > 0)
{
    m_wearables = new AvatarWearable[wears.Count + wears8Count];

    for (int i = 0; i < wears.Count; ++i)
        m_wearables[i] = new AvatarWearable((OSDArray)wears[i]);
    if (wears8Count > 0)
    {
        for (int i = 0; i < wears8Count; ++i)
            m_wearables[i + wears.Count] = new AvatarWearable((OSDArray)wears8[i]);
    }
}
```

The key itself is type-tested — `(tmpOSD is OSDArray)` at 973 and 967 — but no
element is. A row whose `wearables` array holds one element that is not an array
throws `InvalidCastException` at 981 (or 985 for `wrbls8`), and the one `catch`
takes it:

```csharp
catch (Exception e)
{
    m_log.LogError("[AVATAR APPEARANCE]: unpack failed badly: {0}{1}", e.Message, e.StackTrace);
}
```

The appearance is left half-built. `m_wearables` was already resized at 978, so
every element the loop had not reached is a null `AvatarWearable`, and the
method returns normally: the caller has no way to tell a row it read from a row
it failed to read. The nulls are reachable through the `Wearables` property
(160), which hands the array out as it stands; through the wide copy's
`copyWearables` branch (259–269), which dereferences each layer at 266; and
through `SetWearable` (516–531), whose `Clear` at 528 lands on one. The same
shape applies to the attachment loop, whose element cast at 1055 is equally
untested, though there the failure leaves the attachments list short rather than
holding nulls.

## Impact

- A stored row with one wrong-typed element produces an appearance whose layer
  count is right and whose contents are mostly null, with no error reported to
  the caller and one `LogError` line naming neither the row nor the key.
- Every reader of `m_wearables` after that point dereferences a null: the
  viewer's appearance packet, the wide copy a bot create or an outfit save
  makes, and `SetWearable`'s clear-then-add.
- Because `Unpack` returns void and swallows, a resident whose row was written
  by an older or a buggy writer loses their whole outfit at the next read, and
  the next appearance save writes the loss back.

## Ferroan's approach

`crates/ferroan-scene/src/appearance_data.rs`'s `unpack` type-tests both the key
and every element and answers `AppearanceDataError::Value` for either, so a
wrong-typed row is an error the caller handles and not a half-built appearance
it dereferences. The element guard is the one this file records: `array_of`
already guarded the key-level cast at 969, 975 and 1052 and the attachment
loop already guarded its element at 1055, and the layer element was the one
cast left unguarded until Q899's first-pass review named it. Ferroan does not
reproduce the swallow, because the nulls it leaves are not observable behaviour
any viewer or server depends on — AGENTS §1 reproduces a reference bug only
where something depends on it. What the read answers for a row that is empty
rather than wrong-typed is unchanged and is not this file's subject: an empty
array is the service saying the resident wears nothing, and
`crates/ferroan-region/entries/outfit-arrival-q899.md` names why a read that
failed must not be collapsed into that answer.

## Upstream fix

Type-test each element before casting it, and on a wrong type abandon the read
rather than returning a resized array: build the layers into a local list,
assign `m_wearables` only once every element has been read, and let the failure
reach the caller as an exception or an out-parameter the caller checks. The
attachment loop's element at 1055 wants the same test.