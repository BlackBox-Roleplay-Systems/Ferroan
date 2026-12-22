## Object properties and delete

Each open viewer keeps a property queue beside its entity queue. A family request queues the root and a select queues each live part. The drain sends `ObjectProperties`, then `ObjectPropertiesFamily`, and an `ObjectPhysicsProperties` event for an object-flag update. A queued update for the root of a removed group becomes one more root kill in that pass.
