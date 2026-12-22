# TB259

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB259 | 9 Dec 2026, Q35 | Pin10 `7dbaf74dd6`, `EstateSettings.cs` `EstateSettings(Dictionary<string, object>)` (604–637) | The constructor sets a property only when its current value is a `string`, `uint`, `bool` or `UUID`. `BillableFactor` (float), `PricePerMeter`, `RedirectGridX`, `RedirectGridY` (int) and `SunPosition` (double) keep their defaults, so `POST /estates/estate/` with `OP=STORE` writes 0, 1, 0, 0 and 0 over what the region sent. Seen in `fixtures/estate-service/service*.json` (`store full`, then `eid after store`). | Nothing depends on losing the values. | Writes the defaults, as the pin does. Whether to keep the sent values is open (docs/found/Q35.md). | Not filed yet |
