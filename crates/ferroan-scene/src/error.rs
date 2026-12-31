// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

use thiserror::Error;

#[derive(Debug, Error)]
pub enum TerrainError {
    #[error("terrain edge is outside 16..=4096 or is not a multiple of 16")]
    Edge,
    #[error("terrain blob exceeds the byte cap")]
    Blob,
    /// A file-level load's named file is past
    /// [`MAX_HEIGHTMAP_FILE_BYTES`](crate::terrain_formats::MAX_HEIGHTMAP_FILE_BYTES),
    /// refused before a byte of it is kept. Ferroan's own refusal and not the
    /// pin's: `LoadFromFile` (355-400) reads the whole file with no ceiling.
    /// It reports through `terrain.file-bytes`, the payload the length that
    /// crossed it (Q734).
    #[error("terrain file is {bytes} bytes, past the byte cap")]
    FileTooLarge { bytes: u64 },
    /// A `link_message` post's `str` is longer than
    /// [`ferroan_scripting::POST_LINK_TEXT_BYTES`]. Refused before the frame
    /// walks the targeted prim's items, because the script thread enforces the
    /// same cap only after the walk has handed it a post per item; reporting on
    /// `script.link-message-bytes` once here keeps one oversized fan-out from
    /// reading as one refusal per item. A post that reaches the script thread
    /// from elsewhere is still refused there, under the same limit id.
    #[error("link message text exceeds the byte cap")]
    LinkMessageText,
    /// A collision event's collider list is longer than
    /// `COLLIDER_LIST_CAP` in `frame::scene_collision_detect`, 32,768 ids —
    /// the contact ring's own ceiling, which is the most one struck part's
    /// delivered set can name. Refused at the door
    /// `TerrainFrame::collision_events` before the detect array is reserved,
    /// on the same reasoning as [`TerrainError::LinkMessageText`]:
    /// `CreateColliderArgs` reserves the array to the list's full length and
    /// walks it twice, once for the struck part and once for its root, and the
    /// only cap downstream, `script.object-post-detect`, refuses at the script
    /// thread once every record has been built. It reports on
    /// `physics.collider-list`, and the two caps are not the same bound — the
    /// script thread counts records after the filter has dropped colliders,
    /// this counts the ids the list names (Q928).
    #[error("collision event's collider list exceeds the cap")]
    ColliderList,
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
    /// RAW32 terrain could not be decoded, and the pin's loader throws no
    /// `IOException` for it: a dimension that will not cast to an `int`, a cell
    /// count that will not multiply, a negative section edge, or a changed
    /// sample whose taint bit lands in a word `TerrainTaintsArray` never
    /// allocated — an `IndexOutOfRangeException` there, which
    /// `fixtures/oar-raw32`'s `taint.txt` records. A body that runs out of
    /// stream is [`TerrainError::Raw32Truncated`].
    #[error("RAW32 terrain could not be decoded")]
    Raw32,
    /// The body ran out of stream at a cell's `ReadSingle` (`RAW32.cs`
    /// 122-141), where the pin's `BinaryReader` answers `EndOfStreamException`
    /// — which derives from `IOException` — and `fixtures/oar-raw32`'s
    /// `short.txt` records it. [`TerrainError::is_io_exception`] is why this is
    /// not [`TerrainError::Raw32`].
    #[error("RAW32 terrain ran out of stream at a cell read")]
    Raw32Truncated,
    /// LLRAW terrain could not be decoded, and the pin's loader throws no
    /// `IOException` for it: a length whose square root will not cast to an
    /// `int`, which the guard refuses where the C# cast is undefined, as the
    /// RAW32 guard does, or one of this loader's unrepresentable-index guards.
    /// A body that runs out of stream is [`TerrainError::LlrawTruncated`], and
    /// a square trimmed above 4096 reports `terrain.edge` before the allocation
    /// the pin makes.
    #[error("LLRAW terrain could not be decoded")]
    Llraw,
    /// The body ran out of stream at a cell's `ReadByte` (`LLRAW.cs` 164-176),
    /// where the pin's `BinaryReader` answers `EndOfStreamException` and
    /// `fixtures/llraw` records it. A body one to eleven bytes under the full
    /// square does not run out there: the last cell's `ReadBytes(11)` (173)
    /// short-reads and the pin answers a complete channel, as this loader does.
    /// [`TerrainError::is_io_exception`] is why this is not
    /// [`TerrainError::Llraw`].
    #[error("LLRAW terrain ran out of stream at a cell read")]
    LlrawTruncated,
    /// The file-level load's path held no file. `TerrainModule.LoadFromFile`
    /// (355-400 at Pin10) opens through the loaders' `LoadFile` — `RAW32.cs`
    /// 48-57's `FileInfo.Open`, and the Terragen and LLRAW rows likewise — so
    /// a missing name is a `FileNotFoundException`, which the catch at 382-386
    /// logs and wraps as
    /// `TerrainException("unable to load heightmap: file {filename} not found
    /// (or permissions do not allow access")`. The image rows never reach that
    /// catch: `SKBitmap.Decode(filename)` answers null on a missing file
    /// (`GenericSystemDrawing.cs` 62-70, measured on net10.0 at the pin's
    /// SkiaSharp 4.157.0), so the loader throws its own `IOException` — which
    /// none of the three catches covers and the dispatch reports verbatim —
    /// and [`TerrainError::ImageDecode`] is that row's answer. The
    /// remote-admin body formats the wrapped text; this variant only says the
    /// file was not there (Q734).
    #[error("terrain file was not found")]
    FileMissing,
    /// An open or write failure the pin lets through with .NET's own message.
    /// On the **load** path this carries all three shapes — the
    /// `UnauthorizedAccessException` of "Access to the path '{0}' is denied.",
    /// the `DirectoryNotFoundException` of "Could not find a part of the path
    /// '{0}'.", and the `strerror` text of any other `IOException` — because
    /// `LoadFromFile`'s three catches (377, 382, 387) are typed and take none
    /// of them, so each reaches the body and is thrown as the reply's `error`.
    /// On the **save** path it carries only the `UnauthorizedAccessException`:
    /// `SaveToFile`'s `catch (IOException)` (420-423) takes the
    /// `DirectoryNotFoundException` and every other `IOException`, which ride
    /// [`FileSave::Io`](crate::terrain_formats::FileSave::Io) instead — logged
    /// at 422, fallen through to 425-426 and answered `success` true all the
    /// same (TB436) — so the body throws none of those texts as a reply's
    /// `error`. The payload is the finished message, with the filename already
    /// interpolated and Rust's ` (os error N)` suffix already cut, because the
    /// pin interpolates neither (Q734).
    #[error("{0}")]
    IoText(String),
    /// The body decoded as no format the pin's Skia carries a codec for. The
    /// pin throws `IOException("Failed to decode image from stream")` here
    /// (`GenericSystemDrawing.cs` 106-107), and that is what a conformant
    /// baseline TIFF body gets at Pin10: the `libSkiaSharp.so` the pin builds
    /// against carries no `SkTiffCodec` ([D187](../../../docs/DECISIONS.md)).
    #[error("terrain image could not be decoded from its stream")]
    ImageDecode,
    /// A terrain image this loader will not carry: an edge outside 16..=4096, a
    /// decoder that answered a size other than the one the body's header
    /// declared, a cell count that will not fit a buffer, or a colour the
    /// palette's index would take out of range. Only the edge is a bound and
    /// only the edge reports, through `terrain.image-edge`, before an allocation;
    /// the counts cannot overflow behind the edge bound that already passed, and
    /// the rest are bodies and cells the pin's own code throws on rather than
    /// sizes this repository capped. The pin bounds none of them, because
    /// `LoadBitmap` (`GenericSystemDrawing.cs` 112-130) sizes the channel from
    /// whatever bitmap `SKBitmap.Decode` answered.
    #[error("terrain image is outside the edge and size bounds")]
    Image,
    /// `JPEG.LoadStream` (`JPEG.cs` 52-55), which throws
    /// `NotImplementedException`, and which `TerrainModule.LoadFromStream`
    /// catches at 465 to throw
    /// `TerrainException("unable to load heightmap: parser JPEG does not
    /// support loading")` at 468. The JPEG loader is save-only at this pin.
    #[error("the JPEG terrain loader does not support loading")]
    JpegLoadUnsupported,
    /// `TerrainModule.LoadFromStream` (450-478) found no row of its loader
    /// table (735-745) whose key the filename ends with, and logs 476 before
    /// throwing `TerrainException("unable to load heightmap from file
    /// {filename}: no loader available for that format")` at 477. The
    /// fixture records the pin's text for an unknown extension, the same
    /// extension in upper case — the match is case-sensitive — and a name
    /// with no extension at all.
    #[error("no terrain loader is available for that file format")]
    NoLoader,
    /// A loader answered `NotImplementedException` and `LoadFromStream`
    /// wrapped it at 465-468 as `TerrainException("unable to load heightmap:
    /// parser {loader} does not support loading")`, the payload
    /// interpolating the loader's `ToString()`. The only default-table
    /// loader that throws is `JPEG` (`JPEG.cs` 52-55);
    /// [`TerrainError::JpegLoadUnsupported`] is the loader-level refusal the
    /// dispatch in `crate::terrain_formats` maps to this wrap.
    #[error("the {0} terrain parser does not support loading")]
    ParserUnsupported(String),
    /// This repository's encoder could not write the bitmap the pin's loader
    /// encodes. The pin's encoder is Skia's and Ferroan links none, so a
    /// failure here is Ferroan's own and has no counterpart at the pin.
    #[error("terrain image could not be encoded: {0}")]
    ImageEncode(String),
    /// A `.ter` body that ended mid-chunk, mid-`ALTW` or with no `ALTW` at
    /// all. The pin's `BinaryReader` throws `EndOfStreamException` there
    /// (`Terragen.cs` 194-205: the typed reads throw, and the loop at a true
    /// end of file reads a zero-byte tag that falls to the default arm's
    /// `ReadInt32`), and the fixture records both throws.
    #[error("terrain Terragen body ended before the loader did")]
    TerragenTruncated,
    /// An edge a `.ter` body declares outside 16..=4096, refused before the
    /// cell buffer is allocated and reported through `terrain.terragen-edge`.
    /// The pin answers these bodies with its own throws — an edge under the
    /// floor throws `IndexOutOfRangeException` on the first cell, because
    /// `TerrainData` sizes its taint array `SizeX / 16 * SizeY / 16` words and
    /// answers zero under the floor, and a negative edge throws
    /// `OverflowException` in the array construction — or, for a zero edge,
    /// with an empty channel; the fixture records which.
    #[error("terrain Terragen edge is outside 16..=4096")]
    TerragenEdge,
    /// A value the pin's `Convert.ToInt16` refuses in `SaveStream`
    /// (`Terragen.cs` 279, 280 and 296): a scale, a base, a width or a
    /// non-finite elevation outside `Int16` after its half-to-even rounding.
    /// The pin throws `OverflowException` there, measured on net10.0 for NaN,
    /// both infinities and 40000; the payload names the value that crossed.
    /// The pin's message has two shapes, measured on net10.0 for Q733: the
    /// conversion's internal int32 step throws first — naming **Int32** — for
    /// a value that also leaves int32's range and for the non-finite values
    /// (3e9, NaN, both infinities), and names **Int16** for a value that
    /// leaves only the short's range (40000, 32768, 2147483647). The
    /// `terrain-formats` fixture's `3e9` save scene records the Int32 shape
    /// through the module; this variant refuses both shapes alike.
    #[error("terrain Terragen save: {0} is outside Int16")]
    TerragenRange(String),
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
    /// The script thread refused an observation-seam read (Q445): its command
    /// mailbox is closed or full, so
    /// [`TerrainFrame::script_session_state`](crate::TerrainFrame::script_session_state)
    /// cannot answer a held session's run state and queue depth. The frame's
    /// own failures — a stopped frame, a worker with no thread — answer
    /// [`TerrainError::Stopped`] and [`TerrainError::Thread`] instead.
    #[error("script thread did not answer the read-back: {0}")]
    ScriptThread(#[from] ferroan_scripting::ScheduleError),
    /// The physics engine's thread would not answer a read the frame thread made
    /// on the region's behalf: it has stopped, or its request queue is full
    /// ([`ferroan_physics::Refusal`], reported through `physics.request-queue`).
    /// The pin has no such state — `SceneObjectPart` holds `m_part.PhysActor` as
    /// a field beside the part, so `PhysicsCost` (1881-1904) answers whatever the
    /// actor holds and the capability replies 200 with numbers — so this is a
    /// Ferroan failure with no counterpart at the reference, and it is carried
    /// out to the caller rather than answered with the null actor's cost. The
    /// three states are kept apart: `None` from an engine read is the pin's null
    /// actor and still costs the 0.1 at 1897-1898, while a refusal says nothing
    /// about the part and answers nothing (Q919). The same split is
    /// [`TerrainError::ScriptThread`]'s for the script thread's reads, and the
    /// script door's own wording — "the worker did not answer" — is what
    /// `crate::frame::scene_velocity_mass::worker_silence` gives the same state
    /// on a script call.
    #[error("physics engine did not answer the read: {0}")]
    Physics(#[from] ferroan_physics::NativeError),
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

impl TerrainError {
    /// Whether the pin's own loader throws an exception assignable to
    /// `IOException` for the body this variant refuses, and so
    /// `HandleTerrainApplication`'s first catch (`EstateManagementModule.cs`
    /// 1756-1762) takes it and sends 1759's alert rather than 1777's general
    /// one at 1780.
    ///
    /// Four variants answer `true`, and each is the pin's `IOException` or a
    /// subclass of it, measured on .NET 10:
    ///
    /// * [`TerrainError::ImageDecode`] — `GenericSystemDrawing.LoadStream`
    ///   throws `new IOException("Failed to decode image from stream")` when
    ///   `SKBitmap.Decode` answers null (106-107). `TerrainModule`'s catch at
    ///   465-469 is a `NotImplementedException` alone, so that `IOException`
    ///   leaves the lock and is caught at 1756.
    /// * [`TerrainError::LlrawTruncated`] and [`TerrainError::Raw32Truncated`] —
    ///   `BinaryReader`'s typed reads past the end of a stream answer
    ///   `System.IO.EndOfStreamException`, whose base is `System.IO.IOException`
    ///   (`LLRAW.cs` 164-176, `RAW32.cs` 122-141). `ReadBytes` is the exception:
    ///   it returns the bytes a stream has instead, which is why a body one to
    ///   eleven bytes under a full `.raw` square loads at the pin and refuses
    ///   here.
    /// * [`TerrainError::TerragenTruncated`] — a `.ter` body that entered the
    ///   chunk walk throws the same `EndOfStreamException` from `ReadInt16` or
    ///   `ReadInt32` (`Terragen.cs` 178-205).
    ///
    /// Everything else answers `false` and reaches the general catch. The two
    /// that matter most are the ones this predicate must *not* take: a
    /// `TerrainException`, which `TerrainModule` throws at 468 and 477 and which
    /// derives from `Exception` alone (`TerrainException.cs` 30), and the
    /// loader's own length, edge and taint-word refusals, which at the pin are
    /// `IndexOutOfRangeException`, `OverflowException` or an undefined cast —
    /// all `SystemException` and no `IOException`.
    ///
    /// .NET's `SecurityException` (1763) and `UnauthorizedAccessException`
    /// (1770) sit between the two catches and derive from `SystemException`, so
    /// neither takes an `EndOfStreamException`; neither can fire from a load
    /// whose bytes are already in memory, at the pin as much as here.
    pub fn is_io_exception(&self) -> bool {
        matches!(
            self,
            Self::ImageDecode
                | Self::LlrawTruncated
                | Self::Raw32Truncated
                | Self::TerragenTruncated
        )
    }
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
