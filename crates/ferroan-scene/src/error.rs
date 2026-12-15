// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

use thiserror::Error;

#[derive(Debug, Error)]
pub enum TerrainError {
    #[error("terrain edge is outside 16..=4096 or is not a multiple of 16")]
    Edge,
    #[error("terrain blob exceeds the byte cap")]
    Blob,
    /// A `link_message` post's `str` is longer than
    /// [`ferroan_scripting::POST_LINK_TEXT_BYTES`]. Refused before the frame
    /// walks the targeted prim's items, because the script thread enforces the
    /// same cap only after the walk has handed it a post per item; reporting on
    /// `script.link-message-bytes` once here keeps one oversized fan-out from
    /// reading as one refusal per item. A post that reaches the script thread
    /// from elsewhere is still refused there, under the same limit id.
    #[error("link message text exceeds the byte cap")]
    LinkMessageText,
    #[error("terrain revision {0} is not Variable2D (22) or Variable2DGzip (23)")]
    Revision(i32),
    #[error("terrain blob is truncated or not gzip")]
    Damaged,
    #[error("terrain store: {0}")]
    Store(String),
    #[error("terrain frame stopped")]
    Stopped,
    #[error("terrain frame thread did not start")]
    Thread,
    #[error("terrain frame has no heightmap")]
    NoMap,
    #[error("scene inbound queue is full")]
    InboundFull,
    #[error("an object say is already in flight")]
    SayInFlight,
    #[error("RAW32 terrain could not be decoded")]
    Raw32,
    /// The region ini's OSSL gate could not be read: `AllowOSFunctions` or
    /// `PermissionErrorToOwner` is neither `true` nor `false`. The pin's
    /// `PhloxEngine.Initialise` throws there, and the region does not start.
    #[error("OSSL configuration: {0}")]
    Ossl(#[from] ferroan_scripting::OsslConfigError),
    /// The region ini's engine throttles could not be read:
    /// `FormatStringThrottle` or `ChatThrottle` is neither `true` nor
    /// `false`. The pin's `PhloxEngine.Initialise` throws there too
    /// (`PhloxEngine.cs` 304, 310), and the region does not start (Q348).
    #[error("engine throttle configuration: {0}")]
    EngineThrottle(#[from] ferroan_scripting::EngineThrottleError),
    /// The region ini's simulator environment could not be read: a
    /// `[Chat]` distance Nini's `GetInt` cannot convert. The pin's
    /// `PhloxEngine.Initialise` throws there (`PhloxEngine.cs` 279-285),
    /// and the region does not start (Q460).
    #[error("simulator configuration: {0}")]
    SimulatorConfig(String),
    /// The region ini's `[Startup] UpdateTerrainEveryNFrames` could not be
    /// read: it is not a signed integer, or outside 1..=1000000. The frame's
    /// terrain tick divides by it (`Scene.cs` 1775), so the region does not
    /// start, as the backup interval does not (`region.backup-frames`, Q382).
    #[error("terrain tick configuration: {0}")]
    TerrainConfig(String),
    /// The region ini's notecard knobs could not be read: `NotecardThrottle`,
    /// `NotecardPause` or `NotecardCache` is neither `true` nor `false`, or
    /// `NotecardLineReadCharsMax` is not a signed 32-bit integer. The pin's
    /// Nini reads throw the same way (`PhloxEngine.cs` 304-323, the lazy cap
    /// at `LSLSystemAPI.cs` 466-485), and the region does not start (Q375).
    #[error("notecard configuration: {0}")]
    Notecard(#[from] crate::notecard::NotecardConfigError),
}

#[derive(Debug, Error)]
pub enum ObjectError {
    #[error("region store: {0}")]
    Store(String),
    #[error("region prim count {observed} exceeds {configured}")]
    Objects { configured: u64, observed: u64 },
    #[error("unreadable prim row count {observed} exceeds {configured}")]
    Unreadable { configured: u64, observed: u64 },
    #[error("linkset prim count {observed} exceeds {configured}")]
    Linkset { configured: u64, observed: u64 },
    #[error("task inventory count {observed} exceeds {configured}")]
    TaskItems { configured: u64, observed: u64 },
}
