# Land-buy observations from Pin10

`observations.json` records what the pinned land buy produces for 31 inputs:
`Scene.ProcessParcelBuy` (`Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs`
301-313 at Tranquillity `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) through the
real `TriggerValidateLandBuy` and `TriggerLandBuy` (`EventManager.cs` 2339-2359,
2317-2337) into the real `LandManagementModule` handlers —
`EventManagerOnValidateLandBuy` (1827-1864), `CanResell` (1870-1874),
`HasGroupPowers` (1878-1882) and `EventManagerOnLandBuy`'s gate (1806-1821) —
over the real `LandObject.UpdateLandSold` (748-770) and the module's own
`UpdateLandObject` (252-275). `tools/land-buy-oracle` produces the file: a real
`Scene` over a real `RegionInfo`, the real `LandManagementModule` wired the way
`ServicesConnectorModule` wires it, the real `DefaultPermissionsModule`, and
where the case subscribes it the shipped `SampleMoneyModule` — its two private
land-buy handlers (708-728) subscribed as delegates over the methods, the
subscription the module's own `AddRegion` (168-169) makes minus its
`MainServer.Instance.DefaultServer` registration (135), which needs an HTTP
server the oracle process does not have. Nothing here reimplements the decision.

Each record carries the input (`cases[].input`: the seeded parcel's owner,
group, flags, sale price and authorised buyer, the owner's account level, the
packet's blocks, the region and estate answers, the money shape) and what the
pin observed (`cases[].observed`: `afterValidate`, `afterBuy` and
`afterTransfer` — the five mutable `LandBuyArgs` fields at the end of each
phase, snapshotted by a recorder subscribed last in that phase — `storedLocalId`,
`claimDateUpdated`, and the full `LandData` before and after). The claim date
is the one field the record omits: `UpdateLandSold` stamps the epoch at the
transfer (756) and no fixture may pin a wall clock, so the record proves it
moved. The region holds no clients and no presences, so the transfer handler's
two sends (1818-1819) and `SellLandObjects`' presence lookups have nothing to
walk; the sends are P5.38's and are not recorded. The `numbers` section carries
the four sale and directory bits and the two group powers the handlers read and
write, named bit by bit and read off the package the pin binds — `ForSale` 4,
`ForSaleObjects` 128, `SellParcelObjects` 65536, `ShowDirectory` 4096,
`LandDeed` 4096, `LandSetSale` 16384, and the 69764 mask the transfer clears —
so the port's constants are the pin's numbers and not a reading of them. The
`console` section is the proof the run reached `RegisterCommands` (181, 2698-2716)
rather than faulting there: the five commands the permissions and land modules
put on the console.

## Case design

- The row's named cases are all here. The same inputs Pin9 sees — not
  `ForSale` (`buy-not-for-sale-objects-bit-only`,
  `buy-not-for-sale-for-sale-objects-bit-only`, `buy-not-for-sale-plain`),
  price short (`buy-price-short`, and the signed comparison's
  `buy-negative-price`), wrong authorised buyer
  (`buy-wrong-authorised-buyer`), resale blocked (`buy-resale-blocked`), group
  buy without `LandDeed` (`buy-group-without-deed`) — leave `landValidated`
  false and transfer nothing, and a buy the checks admit
  (`buy-admitted`, `buy-price-above-sale`, `buy-right-authorised-buyer`) sets
  `landValidated` and `parcelOwnerID`.
- The gate's three terms each have a case that fails exactly one:
  `buy-no-money-module` and `buy-no-money-module-price-zero` fail
  `economyValidated` (the row's "with no callback the flags stay false and
  nothing transfers, including price 0" — the state this row's production code
  is in until P5.38 subscribes the module);
  `buy-standin-debit-short` fails the coverage term with `amountDebited` one
  under the price (`buy-standin-debit-exact` is its admitted pair); and every
  refused-by-land case above fails `landValidated` while the money half ran
  anyway — the money module validates and charges whatever the land half
  answered.
- The money half comes in the shapes the record can carry: the shipped module
  (most cases), no handler at all (the two `buy-no-money-module` cases), and a
  stand-in supplying the gate's inputs directly (the two `buy-standin-debit-*`
  cases — the shipped module always debits the full price, so a debit short of
  the price exists only as an input). `buy-sell-disabled-price-positive` and
  `buy-sell-disabled-price-zero` are TB220's two outcomes: `SellEnabled` off
  refuses a priced buy and still validates a price of 0.
- The claim price is the packet's price, not the debit: `buy-standin-debit-over`
  debits 700 against a price of 500 — the gate admits (700 covers 500) and the
  recorded `claimPrice` is 500, because `UpdateLandSold` is called with
  `e.parcelPrice` (LandManagementModule.cs 1817). The shipped module always
  debits the full price, so no stored case of its own can tell the two apart.
- The transfer mask is recorded bit by bit: `buy-clears-all-four-bits` seeds
  all four sale and directory bits beside the default seven and records the
  post-transfer flags as exactly `0x2800204b`. No other case sets
  `ForSaleObjects`, `SellParcelObjects` or `ShowDirectory`, so clearing them
  is invisible there; this case makes the port's mask constants observable.
  The `SellParcelObjects` bit makes `UpdateLandSold` call `SellLandObjects`
  (767-768), which returns at the missing BuySellModule (1872-1900; P5.38's).
- The phase order is in the recording: every case's `afterValidate.amountDebited`
  is 0 (the charge runs in `OnLandBuy`, after every validate handler, 1802-1804),
  and `afterTransfer` equals `afterBuy` in every case (the transfer handler
  writes no flag — 1806-1821 reads the three and stores). The replay test
  asserts both as the fixture's own cross-checks.
- 1829's guard is observable: `buy-prevalidated-guard-skips-validation` marks
  the buy validated with a stand-in subscribed before the land module's, on a
  parcel that is not `ForSale` at a price short of its sale price, and the buy
  transfers anyway — with `parcelOwnerID` still nil, because the guard skips
  the handler that would have set it. `buy-missing-parcel-prevalidated` is its
  missing-parcel pair: the gate passes and the transfer handler's own lookup
  (1810-1815) finds nothing, so nothing stores. `buy-missing-parcel` is the
  unvalidated pair: the validate handler's lookup fails and returns, the money
  half still runs, and the gate refuses on `landValidated`.
- `CanResell` asks about the parcel's owner, and each of its three terms has
  its cases: the estate's `AllowLandResell` on (every default case) and off
  with the owner nobody (`buy-resale-blocked`), the estate owner
  (`buy-resale-estate-owner`) and a listed manager (`buy-resale-manager`)
  selling with the flag off, the owner a grid administrator with the account
  service answering level 200 (`buy-resale-admin-owner`), and the two modes
  that answer for a non-nil owner whatever the rules —
  `buy-resale-bypass` (`serverside_object_permissions = false` installs the
  module's bypass value, 641-643) and `buy-resale-no-permissions-module` (the
  handler-less `Scene.Permissions`, 911-923).
- The group buy needs the buyer's `LandDeed` power in the group being bought
  for (1850-1852): a member with only `LandSetSale` refuses
  (`buy-group-without-deed`), the member with the power buys for the group and
  the stored owner and group are the group's with the parcel group-owned
  (`buy-group-with-deed`), a zero group id refuses whatever the powers say
  (`buy-group-zero-id`), and no membership at all is no powers
  (`buy-group-not-member`). `buy-personal-keeps-packet-group` pins 752-753's
  split: a personal buy stores the packet's group field unconditionally while
  the owner is the buyer and the parcel stays personal.
- Every case sets the parcel's flags to `0x2800204b` (`LandData`'s own default,
  LandData.cs 60-64) plus the sale bits it needs, so the stored flags show the
  four-bit clear (760) against those seven; `buy-not-for-sale-objects-bit-only`
  carries `SellParcelObjects` alone, the bit the viewer's "Cancel land sale"
  leaves set (1842-1845), and `buy-not-for-sale-for-sale-objects-bit-only`
  carries `ForSaleObjects` alone — the bit `llSetParcelForSale`'s
  `PARCEL_SALE_OBJECTS` option sets beside `ForSale` (LSLSystemAPI.cs 10502) —
  and both record the refusal, so each object bit of the family the transfer
  clears has a validate-side decoy beside the transfer mask's.
- The stored parcel records what `UpdateLandSold` writes and leaves alone:
  `claimPrice` is the offered price (757, `buy-price-above-sale` at 700),
  `salePrice` and `authBuyerID` clear (758-759), the `AuctionID` write is
  commented out at the pin (755) so the recorded auction id never moves, and
  the `area` parameter is unread (748-770 stores no area), so the recorded area
  never moves either.

## Reproduce

```sh
FERROAN_REF=<the reference checkouts root> cargo xtask land-buy generate
FERROAN_REF=<the reference checkouts root> cargo xtask land-buy verify
```

`verify` rebuilds the observations and compares the file byte for byte. The
build needs the task-owned clone at
`.scratch/oracle-sources/OpenSim-Tranquillity` deepened past depth 1: the
shared reference is a depth-1 clone and Nerdbank.GitVersioning fails with
"Shallow clone lacks the objects required to calculate version height"
(`docs/found/Q341.md` records the repair; `git fetch --depth=1000 <the
Tranquillity upstream> develop` inside the clone is what worked here). The
revision in the file must be the Pin10 row of `docs/REFERENCES.md`.

The scene tests replay the file: `cargo test -p ferroan-scene parcels::buy`
runs the ported pipeline over every case, with the money half entering as the
recorded callback flags — the row's "the callback's flags are the inputs" —
and compares the three phase snapshots, the stored parcel and the claim-date
move.