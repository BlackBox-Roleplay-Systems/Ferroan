# GodsModule reads binaryBucket[0] of a nonlocal kick with no length test

## Location

`Source/OpenSim.Region.CoreModules/Avatar/Gods/GodsModule.cs` 332-346 at Pin10 `7dbaf74dd6`, subscribed at 65-66, with the bucket it indexes produced at `Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs` 376-384.

## The bug

```csharp
private void OnIncomingInstantMessage(GridInstantMessage msg)
{
    if (msg.dialog == (uint)250) // Nonlocal kick
    {
        ...
        uint kickMode = (uint)msg.binaryBucket[0];
```

`binary_bucket` is optional on the wire. `MessageTransferModule` starts it at `Array.Empty<byte>()` (234), sets it empty again when the field is absent or empty (377-380), decodes base64 only otherwise (383), assigns it at 400 and raises the message at 408. A grid instant message with `dialog` 250 and no `binary_bucket` therefore reaches this subscriber with a zero-length array, and 339 throws `IndexOutOfRangeException`.

`EventManager.TriggerIncomingInstantMessage` 2125-2144 wraps each delegate in its own `try` and logs at 2136-2140, so the region survives and every later subscriber still runs — but the kick this message asked for does not happen, and the only record is one log line naming the delegate that threw.

The same event's inventory subscriber bounds before it indexes: `InventoryTransferModule` 431 returns on `im.binaryBucket.Length < 17` and 474 on `< 1`. Nothing on the 250 path does.

## Impact

- A nonlocal kick sent without a bucket is dropped, with the target still seated.
- `kickMode` cannot be validated, because the throw happens on the read that produces it.
- The failure is invisible to the sending region: 402-411 sets `successful` from the presence search, so the sender is told `TRUE`.

## How it was seen

Read while listing the pin's subscribers of `OnIncomingInstantMessage` for Q907, which builds two of them and warns with the dialog number for every message no built subscription takes. Dialog 250 is one of those messages here.

## Ferroan's approach

Ferroan does not load `GodsModule`, so nothing subscribes to 250 and the message is answered with the presence search's reply and one warning line carrying `dialog=250` (`crates/ferroan-region/src/grid_instant_message.rs`). The bound is owed by the row that ports the kick, and `crate::instant_message`'s `decode_bucket` already runs before the raise: it caps the base64 text and the decoded bytes and answers an empty vector for an absent field, so the row inherits a length it can test instead of reproducing the read.

## Upstream fix

Test the length before indexing, the way 431 and 474 do — `msg.binaryBucket.Length < 1` returns, or a `kickMode` of 0 stands in for an absent bucket if the kick is meant to fire without one. The second is a behaviour decision and belongs to whoever owns the kick.
