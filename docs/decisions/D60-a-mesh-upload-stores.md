# D60

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D60 | A mesh upload stores nothing | At `c401bceecd`, the final mesh POST builds a scene object from the model and stores that object. The fee request can refuse when the model cost is too high. A viewer that posts the model expects either a rezzable object or a refusal. Ferroan keeps the fee URL, with the fee fields at zero, until that POST or the 120 second timer. The POST answers `state: error` and stores no asset and no inventory item. Building the object, and refusing on model cost, is noted for the manager to queue. The live upload scenario does not post a mesh | Recorded by QR24 |
