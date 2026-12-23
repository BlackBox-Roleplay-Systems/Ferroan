# D108

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D108 | `ParcelProperties` region-deny fields follow `GetRegionFlags` | Send `RegionDenyAnonymous`, `RegionDenyIdentified`, `RegionDenyTransacted` and `RegionDenyAgeUnverified` from the bits `EstateManagementModule.GetRegionFlags` sets. Leave them false while that method leaves the four bits unset (TB152). | Viewers enforce the fields in the event. Filling them from `GetEstateFlags` would disagree with a Pin8 region on the same estate. Recorded by Q61. The encode item proves the body against the capture. |
