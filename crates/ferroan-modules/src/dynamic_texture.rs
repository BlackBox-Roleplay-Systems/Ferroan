// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/Scripting/VectorRender/VectorRenderModule.cs
//   Source/OpenSim.Framework/Cache.cs
//   Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The reuse cache `AddDynamicTextureData` consults, and the two `[Textures]`
//! flags that govern it.
//!
//! `DynamicTextureModule` at Pin10 `7dbaf74dd6` answers a script's
//! `osSetDynamicTextureData` by asking `VectorRenderModule` to draw the list
//! and encoding the bitmap. With `[Textures] ReuseDynamicTextures` on
//! (334–335, read in `Initialise` at 331–341, both keys defaulting to false),
//! the module also keeps the drawn textures in a cache — `Cache(CacheMedium.Memory,
//! CacheStrategy.Conservative)` with `DefaultTTL` of 24 hours (87–88) — and a
//! second call with the same data and parameters reuses the first call's
//! texture instead of drawing again. This module is that cache and the rules
//! around it: the two flags and what Nini's `GetBoolean` answers for them, the
//! two keys the pin builds, the gate that decides what may be stored, the
//! expiry the row's sentence rests on, and the count cap Ferroan adds where the
//! pin has none.
//!
//! The recording is
//! [fixtures/vector-render/reuse.json](../../../fixtures/vector-render/reuse.json),
//! written by `tools/dynamic-texture-reuse-oracle` against the compiled pin: the
//! Nini probes over the spellings an operator might write, the cache facts the
//! row's expiry sentence rests on (24-hour TTL, first-value-wins store, and no
//! count eviction — 1025 keys past the nominal size all survive), and twelve
//! reuse cases driven through a real scene: reuse off, expiry of the old asset
//! with reuse off, a hit, mixed-case parameters, blending, an `Image` command,
//! a low-data refusal, an expired entry, a removed asset, two keys, and the
//! low-data-stored case with `ReuseDynamicLowDataTextures` on.
//!
//! Five places the pin and this module part company, each recorded:
//!
//! * **The row's "return the cached id" is the cache's answer, not the
//!   module's return value.** The pin's hit path (295–304) applies the cached
//!   id with `UpdatePart` and never sets `updater.newTextureID`, so
//!   `AddDynamicTextureData` answers `UUID.Zero` on a hit — the recording
//!   holds it. [`plan_add`] answers the cached id, which is what the cache
//!   holds and what a Ferroan caller needs to apply the texture; the pin's
//!   zero is a quirk of its updater plumbing, and
//!   [docs/found/Q607.md](../../../docs/found/Q607.md) carries the evidence.
//! * **The lookup key and the store key are not the same string.** The lookup
//!   key (263) is `GenerateReusableTextureKey(data, extraParams)` — the raw
//!   concatenation (309–312) of the data and the parameters *as written*. The
//!   store key (127–131) concatenates the data with `texture.InputParams`,
//!   which is `Draw`'s normalised copy — `Trim` then `ToLower`
//!   (`VectorRenderModule.cs` 303–304). Mixed-case parameters therefore never
//!   hit the entry their own call stored, while a later all-lowercase call
//!   does hit it; [`lookup_key`] and [`store_key`] reproduce the asymmetry, and
//!   the recording holds both halves.
//! * **Expiry is clean, not stale-once-more.** `Cache.GetItem` (Cache.cs
//!   341–356) captures the item before the sweep runs, so an entry whose TTL
//!   has passed can be returned one more time when the 30-second sweep
//!   (215) happens to fire on that exact `Get`. The row's contract is "the
//!   same data and parameters return the cached id inside 24 hours and a new
//!   id after it", and [`ReuseCache::get`] answers exactly that: an entry at
//!   or past its expiry is removed and misses. The store side carries the same
//!   cleanness, as a departure and not a copy: the pin's `Store` calls
//!   `Expire` before its contains test (Cache.cs 449, 451), but `Expire`
//!   sweeps only when `m_nextExpire` is due (493–496, the 30-second gap at
//!   215), so inside the window between sweeps an expired entry still blocks a
//!   re-store there. [`ReuseCache::store`] replaces an entry it finds at or
//!   past its expiry rather than answering [`StoreOutcome::AlreadyPresent`]
//!   for an id the cache will never answer — the row's sentence, on a clock
//!   this module does not carry. The pin's race window depends on the sweep
//!   clock, not on anything a script can observe deterministically.
//! * **The count is capped where the pin's is not.** The Conservative strategy
//!   expires by TTL only; `Cache.Size`'s nominal 1024 (Cache.cs 212) is never
//!   enforced, as the recording's 1025-key case holds. Ferroan bounds what the
//!   cache retains at [`MAX_CACHE_ENTRIES`] — the pin's own nominal size:
//!   expired entries are evicted first, and a store past that answers
//!   [`StoreOutcome::Refused`] after reporting `modules.dynamic-texture-cache-entries`
//!   ([docs/LIMITS.md](../../../docs/LIMITS.md)). The texture is still
//!   generated and applied either way; the cache degrades, the answer never
//!   does.
//! * **Entries are keyed by digest.** The cache retains a SHA-256 digest of
//!   the key string, so what it holds is bounded whatever length the draw
//!   list reaches; the draw list itself is bounded by the row that lands the
//!   draw-list bound. A digest collision would answer one texture for another
//!   key — the same failure a 32-bit hash of the full string would, at one
//!   two-billionth of the collision probability, and bounded retention is what
//!   the brief's size rule names.
//!
//! Two phases, because Ferroan renders on the region frame loop while the
//! pin's `AsyncConvertData` is synchronous in name only ("XXX: This isn't
//! actually being done asynchronously!", `VectorRenderModule.cs` 152):
//! [`plan_add`] answers what a request will do — reuse the cached id, or
//! generate with the `disp` the caller's flags become once 243–244 has run —
//! and [`finish_generated`] stores what the render produced through the gate
//! at 125–132. Reading the `[Textures]` section out of a `RegionConfig`
//! belongs to the wiring row, as the map-tile keys' do; this module takes the
//! resolved values through [`TexturesSettings::from_values`].
//!
//! Nothing here spawns a thread, task or process, holds no unsafe code, and
//! gates nothing on the platform: every item is portable.

pub mod blend;

#[cfg(test)]
mod recordings;

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use ferroan_diag::{DYNAMIC_TEXTURE_CACHE_ENTRIES, Kind, refuse};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::draw::dotnet;

/// The route name a cache refusal readout carries.
const ROUTE: &str = "dynamic-texture.reuse";

/// `DISP_EXPIRE` (`DynamicTextureModule.cs` 46): the flag that asks for the
/// asset to expire when the part drops it.
pub const DISP_EXPIRE: i32 = 1;
/// `DISP_TEMP` (47): the flag that marks the asset temporary (532).
pub const DISP_TEMP: i32 = 2;
/// `ALL_SIDES` (44): the face value the seven-argument overload passes (222).
pub const ALL_SIDES: i32 = -1;

/// The cache's `DefaultTTL` (87–88, 340): a stored entry expires 24 hours
/// after the instant it was stored at.
pub const CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// The most entries [`ReuseCache`] holds. The pin's `Cache.Size` carries the
/// same 1024 as a nominal figure (Cache.cs 212) and its Conservative strategy
/// never enforces it; Ferroan enforces it, evicting expired entries first and
/// refusing the store — never the texture — when they free nothing, and
/// reporting `modules.dynamic-texture-cache-entries` on the refusal.
pub const MAX_CACHE_ENTRIES: usize = 1024;

/// The two `[Textures]` keys `Initialise` reads (331–341), as resolved values.
///
/// Both default to false: the auto-properties carry no initializer (52, 63)
/// and `GetBoolean`'s second argument is `false` (334–335), so an absent
/// section leaves the module at both defaults (331–333's null test) and an
/// absent key answers the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TexturesSettings {
    /// `ReuseDynamicTextures` (334): the reuse cache is consulted and stored
    /// to, and 243–244 drops the caller's expire flag.
    pub reuse_dynamic_textures: bool,
    /// `ReuseDynamicLowDataTextures` (335): the size arm of the gate (128)
    /// opens for every drawable texture, small ones included.
    pub reuse_dynamic_low_data_textures: bool,
}

/// Why a `[Textures]` value is not a boolean.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TexturesError {
    /// Nini's `GetBoolean` throws `System.ArgumentException` — "Alias value
    /// not found: {value}. Add it to the Alias property." — for a value that
    /// is neither `true` nor `false` once trimmed and compared without regard
    /// to case. The recording's probes hold "yes", "1", "0", the empty string,
    /// "garbage", "truefalse" and "TrU e" throwing, and "true", "True",
    /// "TRUE", "tRue", "false", "False", "FALSE", " true " and "\ttrue"
    /// answering; this side reads the ASCII case variants the recording names
    /// and refuses the rest as a structured error rather than a throw.
    #[error(
        "the [Textures] key {key} holds {value:?}, which Nini's GetBoolean reads as neither true nor false"
    )]
    NotABoolean {
        /// The key the value was read from.
        key: &'static str,
        /// The value as the caller passed it.
        value: String,
    },
}

impl TexturesSettings {
    /// Resolve the two keys the way `Initialise`'s reads at 334–335 resolve
    /// them: `None` is the absent key and answers the default, false; a value
    /// answers through [`get_boolean`].
    ///
    /// # Errors
    ///
    /// [`TexturesError::NotABoolean`] when either value is neither `true` nor
    /// `false` once trimmed and compared without regard to case, which Nini
    /// throws on and this side reports.
    pub fn from_values(
        reuse_dynamic_textures: Option<&str>,
        reuse_dynamic_low_data_textures: Option<&str>,
    ) -> Result<Self, TexturesError> {
        Ok(Self {
            reuse_dynamic_textures: get_boolean("ReuseDynamicTextures", reuse_dynamic_textures)?,
            reuse_dynamic_low_data_textures: get_boolean(
                "ReuseDynamicLowDataTextures",
                reuse_dynamic_low_data_textures,
            )?,
        })
    }
}

/// Nini's `GetBoolean` over one value: the absent key answers the default
/// both keys carry at 334–335; a present value is trimmed and compared
/// without regard to case against `true` and `false`, and anything else is
/// the throw the recording holds.
fn get_boolean(key: &'static str, value: Option<&str>) -> Result<bool, TexturesError> {
    let Some(raw) = value else {
        return Ok(false);
    };
    let trimmed = dotnet::trim(raw);
    if trimmed.eq_ignore_ascii_case("true") {
        return Ok(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return Ok(false);
    }
    Err(TexturesError::NotABoolean {
        key,
        value: raw.to_string(),
    })
}

/// `GenerateReusableTextureKey(data, extraParams)` (309–312), the lookup side
/// of the key (263): `string.Format("{0}{1}", data, extraParams)` — the raw
/// concatenation of the draw list and the parameters as the caller wrote them.
pub fn lookup_key(data: &str, extra_params: &str) -> String {
    format!("{data}{extra_params}")
}

/// The key a generated texture is stored under (127–131): the same
/// concatenation over `texture.InputCommands` and `texture.InputParams`, and
/// `InputParams` is the extra parameters as `Draw` normalised them — `Trim`
/// then `ToLower` (`VectorRenderModule.cs` 303–304), the invariant simple
/// mapping the recording's culture section pins. The asymmetry with
/// [`lookup_key`] is the pin's and is reproduced: mixed-case parameters never
/// hit the entry their own call stored, and a later all-lowercase call hits it.
pub fn store_key(data: &str, extra_params: &str) -> String {
    format!("{data}{}", dotnet::to_lower(dotnet::trim(extra_params)))
}

/// The discard-level-2 threshold `IsDataSizeReuseable` computes (155):
/// `(int)Math.Ceiling((Width >> 2) * (Height >> 2) * 0.5)`. The integer form
/// `(pixels + 1) / 2` is the ceiling for every non-negative product; the
/// negative arm is `Math.Ceiling` for a negative product, which the reachable
/// domain cannot carry — the parameter walk clamps both dimensions to
/// 1..=2048 (`params.rs`), so the product stops at 262,144 and the threshold
/// at 131,072. The `i64` product is total for the same reason C#'s `int`
/// product cannot overflow in that domain.
fn size_threshold(width: i32, height: i32) -> i64 {
    let pixels = (i64::from(width) >> 2) * (i64::from(height) >> 2);
    if pixels >= 0 {
        (pixels + 1) / 2
    } else {
        pixels / 2
    }
}

/// `IsDataSizeReuseable` (153–163): the data is reuseable by size when the
/// discard-level-2 threshold is below the encoded length — the workaround the
/// pin's comment names for a viewer bug where small data relative to the
/// pixel size is not redisplayed from cache. `width` and `height` are the
/// canvas the draw resolved to; `data_len` the encoded J2K body's length.
pub fn is_data_size_reuseable(width: i32, height: i32, data_len: usize) -> bool {
    size_threshold(width, height) < i64::try_from(data_len).unwrap_or(i64::MAX)
}

/// 243–244: with reuse on, the caller's request to expire the asset is
/// dropped before anything reads `disp` — "If we want to reuse dynamic
/// textures then we have to ignore any request from the caller to expire
/// them." With reuse off the flags pass through untouched.
pub fn disp_for_add(disp: i32, reuse_dynamic_textures: bool) -> i32 {
    if reuse_dynamic_textures {
        disp & !DISP_EXPIRE
    } else {
        disp
    }
}

/// One cached entry: the texture id and the instant it expires, which is the
/// store instant plus [`CACHE_TTL`] (Cache.cs 470–471: `expires = UtcNow +
/// DefaultTTL` at store).
#[derive(Clone, Copy)]
struct Entry {
    id: Uuid,
    expires: SystemTime,
}

/// SHA-256 of the key string: what the cache retains in place of the key, so
/// retention is bounded whatever length the draw list reaches. A collision
/// would answer one texture for another key, which the module doc carries.
fn digest(key: &str) -> [u8; 32] {
    Sha256::digest(key.as_bytes()).into()
}

/// What [`ReuseCache::store`] answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreOutcome {
    /// Stored under the digest of the key; the entry expires
    /// [`CACHE_TTL`] after the `now` it was stored at.
    Stored,
    /// The key was already held **and its entry still live** at `now`: the
    /// first value wins, and the second store neither replaces it nor refreshes
    /// its expiry. The pin's `Store` does nothing when the index holds the key
    /// and the flags carry no `AllowUpdate` (Cache.cs 449–462, and the module's
    /// two-argument `Store` at 419 carries none), but its `Expire` runs before
    /// the contains test (449, 451) and sweeps only when `m_nextExpire` is due,
    /// so an entry at or past its expiry is replaced here instead — the
    /// qualifier [`ReuseCache::store`]'s own doc carries, and the rule
    /// `an_expired_entry_never_blocks_the_store_that_replaces_it` holds.
    AlreadyPresent,
    /// The cache holds [`MAX_CACHE_ENTRIES`] entries and evicting the expired
    /// freed nothing. The refusal reported
    /// `modules.dynamic-texture-cache-entries`; the texture the caller was
    /// generating is still generated and applied — the cache degrades, the
    /// answer never does.
    Refused {
        /// The cap: [`MAX_CACHE_ENTRIES`].
        configured: usize,
        /// The entries held at the refusal, which is the cap.
        observed: usize,
    },
}

/// The reuse cache `AddDynamicTextureData` consults: the port of the
/// `Cache(CacheMedium.Memory, CacheStrategy.Conservative)` at 87, keyed by
/// digest with the TTL-only expiry the Conservative strategy carries, plus
/// Ferroan's count cap.
#[derive(Default)]
pub struct ReuseCache {
    entries: HashMap<[u8; 32], Entry>,
}

impl ReuseCache {
    /// An empty cache. The pin's constructor builds one at module creation
    /// (87–88) and `Initialise` replaces it when reuse is on (337–341); both
    /// end at the same empty cache with the same TTL, and the gate keeps an
    /// empty cache untouched while reuse is off.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The entries held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache holds no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `Cache.Get` (Cache.cs 362–370) over the lookup key: the cached id when
    /// the entry is live at `now`, and nothing when the key is absent or the
    /// entry has reached its expiry — an entry at or past its expiry is
    /// removed here, matching the sweep's `expires <= now` test (503–510) and
    /// the row's "a new id after it" sentence rather than the pin's
    /// capture-before-sweep race the module doc carries.
    pub fn get(&mut self, key: &str, now: SystemTime) -> Option<Uuid> {
        let hashed = digest(key);
        if let Some(entry) = self.entries.get(&hashed)
            && now < entry.expires
        {
            return Some(entry.id);
        }
        self.entries.remove(&hashed);
        None
    }

    /// `Cache.Store` (Cache.cs 442–476) over the store key: first value wins
    /// when the key is already held **and live** — the pin's `Store` calls
    /// `Expire` before its contains test (449, 451), but `Expire` sweeps only
    /// when `m_nextExpire` is due (493–496, the 30-second gap at 215), so
    /// inside the window between sweeps an expired entry still blocks a
    /// re-store there, and the clean rule that [`ReuseCache::get`] applies at
    /// the get holds here too: an entry at or past its expiry is replaced
    /// rather than answered `AlreadyPresent` for an id the cache will never
    /// answer —
    /// the row's sentence, on a clock this module does not carry.
    /// Past the cap the expired entries are evicted and, when they free
    /// nothing, the store is refused and the refusal reported. The entry
    /// expires [`CACHE_TTL`] after `now`.
    pub fn store(&mut self, key: &str, id: Uuid, now: SystemTime) -> StoreOutcome {
        let hashed = digest(key);
        if let Some(entry) = self.entries.get(&hashed)
            && now < entry.expires
        {
            return StoreOutcome::AlreadyPresent;
        }
        if self.entries.len() >= MAX_CACHE_ENTRIES {
            // The pin never evicts by count; Ferroan's cap evicts the expired
            // first, which is the same TTL rule the sweep runs (503–510), just
            // on the store's own clock.
            self.entries.retain(|_, entry| now < entry.expires);
            if self.entries.len() >= MAX_CACHE_ENTRIES {
                let observed = self.entries.len();
                refuse(
                    DYNAMIC_TEXTURE_CACHE_ENTRIES,
                    Kind::Hard,
                    MAX_CACHE_ENTRIES as u64,
                    observed as u64,
                    ROUTE,
                );
                return StoreOutcome::Refused {
                    configured: MAX_CACHE_ENTRIES,
                    observed,
                };
            }
        }
        self.entries.insert(
            hashed,
            Entry {
                id,
                expires: now + CACHE_TTL,
            },
        );
        StoreOutcome::Stored
    }

    /// `Cache.Invalidate` (Cache.cs 555–563): drop the entry, which the
    /// module's metadata check runs when the cached asset is gone (266–275).
    pub fn invalidate(&mut self, key: &str) {
        self.entries.remove(&digest(key));
    }
}

/// What one `AddDynamicTextureData` call brought (224–244). The alpha, the
/// face and the content type travel with the request through the wiring row;
/// none of them changes what the cache answers, so none is carried here.
#[derive(Clone, Copy, Debug)]
pub struct AddRequest<'a> {
    /// The draw-list body — `texture.InputCommands` on the store side.
    pub data: &'a str,
    /// The extra parameters as the caller wrote them — the lookup key's
    /// second half (263); the store side normalises them itself.
    pub extra_params: &'a str,
    /// `SetBlending` (224): blending with the old texture rules the request
    /// out of both the lookup (262) and the gate (126).
    pub blending: bool,
    /// The caller's `disp` (224), which 243–244 clears the expire flag from
    /// when reuse is on.
    pub disp: i32,
}

/// What [`plan_add`] answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddPlan {
    /// The cache holds a live entry whose asset is still present: apply this
    /// texture id. The pin's own return value on this path is `UUID.Zero`
    /// (295–304 and the module doc), which is its updater plumbing and not
    /// the cache's answer.
    Reuse {
        /// The cached texture id.
        id: Uuid,
    },
    /// Generate: draw the list, then answer [`finish_generated`] with what
    /// the render produced. `disp` is the caller's flags with 243–244 run.
    Generate {
        /// The `disp` the generation runs with.
        disp: i32,
    },
}

/// What a request will do, decided the way 262–275 decides it: with reuse on
/// and no blending, look the raw key up; a live entry whose asset the
/// `asset_alive` check still finds (the pin's `scene.AssetService.GetMetadata`
/// test at 266–275) is the answer, and an entry whose asset is gone is
/// invalidated and the request generates. `now` is the cache's clock.
pub fn plan_add(
    cache: &mut ReuseCache,
    settings: &TexturesSettings,
    request: AddRequest<'_>,
    now: SystemTime,
    asset_alive: impl FnOnce(Uuid) -> bool,
) -> AddPlan {
    if settings.reuse_dynamic_textures && !request.blending {
        let key = lookup_key(request.data, request.extra_params);
        if let Some(id) = cache.get(&key, now) {
            if asset_alive(id) {
                return AddPlan::Reuse { id };
            }
            cache.invalidate(&key);
        }
    }
    AddPlan::Generate {
        disp: disp_for_add(request.disp, settings.reuse_dynamic_textures),
    }
}

/// What the render produced: the new texture id, whether `GDIDraw` found the
/// list reusable (`VectorRenderModule.cs` 558–560 and 663–667 — an `Image`
/// command makes it not, "since that image can change"), the canvas the draw
/// resolved to, and the encoded body's length.
#[derive(Clone, Copy, Debug)]
pub struct Rendered {
    /// The new texture id (the pin's `ReturnData` receives it at 122).
    pub id: Uuid,
    /// `GDIDraw`'s `reuseable` out parameter.
    pub is_reusable: bool,
    /// The canvas width the parameter walk resolved to.
    pub width: i32,
    /// The canvas height the parameter walk resolved to.
    pub height: i32,
    /// The encoded J2K body's length in bytes — `texture.Data.Length` on the
    /// gate's size arm (163).
    pub data_len: usize,
}

/// Why the store gate (125–132) declined, in the pin's evaluation order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreGate {
    /// All four arms passed; the cache takes the entry.
    Open,
    /// `ReuseTextures` is off (125): nothing is ever stored.
    ReuseOff,
    /// The request blends with the old texture (126): "We cannot reuse a
    /// dynamic texture if the data is going to be blended with something
    /// already there." The pin reaches this arm on the blend calls whose face
    /// resolves to no asset: the `oldAsset != null` guard (509–510) skips the
    /// blend, `ReturnData` runs and the gate declines. The recording's
    /// `reuse-on-blend` call 0 is that call — it answers, and it stores
    /// nothing (`cache_count: 0`), which the replay holds the case to as no
    /// cache key at all. Its call 1, whose face resolves to call 0's asset,
    /// takes the blend instead and throws before `ReturnData` runs, because
    /// `BlendTextures` (551–554) decodes the JPEG 2000 codestream `Draw` just
    /// produced with a SkiaSharp that carries no JPEG2000 decoder (TB390). So
    /// this decline is the cache-side truth a Ferroan blend request gets
    /// either way.
    Blending,
    /// The draw list holds an `Image` command (127, `VectorRenderModule.cs`
    /// 663–667): the fetched image can change, so the texture is not
    /// reusable.
    NotReusable,
    /// `ReuseLowDataTextures` is off and the encoded data is at or below the
    /// size threshold (128, 153–163).
    DataTooSmall {
        /// The threshold the size arm compares against.
        threshold: i64,
        /// The encoded data's length.
        data_len: usize,
    },
}

/// The gate at 125–132 — `ReuseTextures && !BlendWithOldTexture &&
/// texture.IsReuseable && (ReuseLowDataTextures || IsDataSizeReuseable)` —
/// evaluated in the pin's order, so the declined reason is the first arm that
/// failed.
#[must_use]
pub fn store_gate(
    settings: &TexturesSettings,
    request: AddRequest<'_>,
    rendered: &Rendered,
) -> StoreGate {
    if !settings.reuse_dynamic_textures {
        return StoreGate::ReuseOff;
    }
    if request.blending {
        return StoreGate::Blending;
    }
    if !rendered.is_reusable {
        return StoreGate::NotReusable;
    }
    if settings.reuse_dynamic_low_data_textures {
        return StoreGate::Open;
    }
    let threshold = size_threshold(rendered.width, rendered.height);
    if !is_data_size_reuseable(rendered.width, rendered.height, rendered.data_len) {
        return StoreGate::DataTooSmall {
            threshold,
            data_len: rendered.data_len,
        };
    }
    StoreGate::Open
}

/// What [`finish_generated`] answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// The gate declined; nothing was stored, and the reason is the first arm
    /// that failed.
    Declined(StoreGate),
    /// The gate opened and the cache took the entry under the digest of the
    /// store key.
    Stored,
    /// The gate opened and the key was already held **with its entry still
    /// live**: first value wins, as the recording's store-without-update fact
    /// holds. An entry at or past its expiry is replaced rather than answered
    /// this way, which is [`StoreOutcome::AlreadyPresent`]'s own qualifier.
    AlreadyPresent,
    /// The gate opened and the cache was past its cap with nothing expired to
    /// evict: the store was refused and reported, and the texture stands.
    Refused {
        /// The cap.
        configured: usize,
        /// The entries held.
        observed: usize,
    },
}

/// Store what the render produced, through the gate at 125–132 and under the
/// store key at 127–131. This is the pin's `ReturnData` tail (124–132): the
/// gate, then the store, then the new id becomes the updater's answer — which
/// for Ferroan the wiring row applies to the part.
pub fn finish_generated(
    cache: &mut ReuseCache,
    settings: &TexturesSettings,
    request: AddRequest<'_>,
    rendered: &Rendered,
    now: SystemTime,
) -> Finish {
    match store_gate(settings, request, rendered) {
        StoreGate::Open => match cache.store(
            &store_key(request.data, request.extra_params),
            rendered.id,
            now,
        ) {
            StoreOutcome::Stored => Finish::Stored,
            StoreOutcome::AlreadyPresent => Finish::AlreadyPresent,
            StoreOutcome::Refused {
                configured,
                observed,
            } => Finish::Refused {
                configured,
                observed,
            },
        },
        declined => Finish::Declined(declined),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    /// An instant `secs` seconds past the epoch, the cache's clock.
    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn settings(reuse: bool, low_data: bool) -> TexturesSettings {
        TexturesSettings {
            reuse_dynamic_textures: reuse,
            reuse_dynamic_low_data_textures: low_data,
        }
    }

    fn request<'a>(data: &'a str, params: &'a str) -> AddRequest<'a> {
        AddRequest {
            data,
            extra_params: params,
            blending: false,
            disp: DISP_TEMP | DISP_EXPIRE,
        }
    }

    fn rendered(id: Uuid, data_len: usize) -> Rendered {
        Rendered {
            id,
            is_reusable: true,
            width: 256,
            height: 256,
            data_len,
        }
    }

    // ------------------------------------------------------------ Nini mirror

    #[test]
    fn an_absent_key_answers_the_default_and_a_boolean_spelling_answers() {
        // 334-335's GetBoolean defaults: absent answers false. The spellings
        // the recording's probes hold: case-insensitive true and false, and a
        // padded value trimmed before the comparison.
        let none = TexturesSettings::from_values(None, None).expect("absent resolves");
        assert!(!none.reuse_dynamic_textures && !none.reuse_dynamic_low_data_textures);
        assert!(
            TexturesSettings::from_values(Some("true"), Some("False")).expect("spells resolve")
                == settings(true, false)
        );
        assert!(
            TexturesSettings::from_values(Some("tRue"), Some("TRUE")).expect("spells resolve")
                == settings(true, true)
        );
        assert!(
            TexturesSettings::from_values(Some(" true "), Some("\tfalse"))
                .expect("padded values resolve")
                == settings(true, false)
        );
    }

    #[test]
    fn a_value_nini_refuses_is_an_error_naming_key_and_value() {
        // The recording's throwing probes: "yes", "1", "0", "", "garbage",
        // "truefalse", "TrU e". None of them answers a default; Nini throws
        // and this side reports which key holds the value.
        for value in ["yes", "1", "0", "", "garbage", "truefalse", "TrU e"] {
            let error = TexturesSettings::from_values(Some(value), None)
                .expect_err("Nini throws on this spelling");
            assert_eq!(
                error,
                TexturesError::NotABoolean {
                    key: "ReuseDynamicTextures",
                    value: value.to_string(),
                }
            );
            let error = TexturesSettings::from_values(None, Some(value))
                .expect_err("Nini throws on this spelling");
            assert_eq!(
                error,
                TexturesError::NotABoolean {
                    key: "ReuseDynamicLowDataTextures",
                    value: value.to_string(),
                }
            );
        }
    }

    // ------------------------------------------------------------------ keys

    #[test]
    fn the_lookup_key_is_the_raw_concatenation() {
        // 309-312: string.Format("{0}{1}", data, extraParams) — the parameters
        // as written, case and padding intact.
        assert_eq!(
            lookup_key("MoveTo 1,2;", "Width:256"),
            "MoveTo 1,2;Width:256"
        );
        assert_eq!(
            lookup_key("data", " Width:256,height:256 "),
            "data Width:256,height:256 "
        );
    }

    #[test]
    fn the_store_key_normalises_the_parameters_and_the_lookup_key_does_not() {
        // The asymmetry the pin carries: 303-304 Trim+ToLower on the store
        // side only. The two keys agree exactly when the parameters are
        // already trimmed lowercase.
        assert_eq!(
            store_key("MoveTo 1,2;", "Width:256"),
            lookup_key("MoveTo 1,2;", "width:256")
        );
        assert_ne!(
            store_key("data", "Width:256, Height:512 "),
            lookup_key("data", "Width:256, Height:512 ")
        );
        assert_eq!(
            store_key("data", "Width:256, Height:512 "),
            "datawidth:256, height:512"
        );
    }

    // ------------------------------------------------------------ size gate

    #[test]
    fn the_size_threshold_is_the_pins_ceiling_arithmetic() {
        // 155: (int)Math.Ceiling((W >> 2) * (H >> 2) * 0.5). 256x256 is
        // 4096 pixels over the 2048 threshold; 1024x1024 is 65536 over
        // 32768 — the flat-1024 refusal the recording holds; 1x1 is zero
        // pixels, so even empty data is not above the threshold.
        assert_eq!(size_threshold(256, 256), 2048);
        assert_eq!(size_threshold(1024, 1024), 32768);
        assert_eq!(size_threshold(1, 1), 0);
        // The threshold compares strictly: at it the data is not reuseable,
        // one byte past it it is (163: threshold < Data.Length).
        assert!(!is_data_size_reuseable(256, 256, 2048));
        assert!(is_data_size_reuseable(256, 256, 2049));
        assert!(!is_data_size_reuseable(1, 1, 0));
        assert!(is_data_size_reuseable(1, 1, 1));
        // The odd-pixel product rounds the ceiling up: 5x5 is 1 pixel over a
        // 0.5 factor, threshold 1.
        assert_eq!(size_threshold(5, 5), 1);
        assert!(!is_data_size_reuseable(5, 5, 1));
        assert!(is_data_size_reuseable(5, 5, 2));
    }

    // ------------------------------------------------------------------ disp

    #[test]
    fn reuse_drops_the_expire_flag_and_nothing_else() {
        // 243-244: disp &= ~DISP_EXPIRE under reuse. TEMP survives, the
        // expire-only request empties, and reuse off passes everything.
        assert_eq!(disp_for_add(DISP_TEMP | DISP_EXPIRE, true), DISP_TEMP);
        assert_eq!(disp_for_add(DISP_EXPIRE, true), 0);
        assert_eq!(disp_for_add(DISP_TEMP, true), DISP_TEMP);
        assert_eq!(
            disp_for_add(DISP_TEMP | DISP_EXPIRE, false),
            DISP_TEMP | DISP_EXPIRE
        );
    }

    // ---------------------------------------------------------------- cache

    #[test]
    fn a_live_entry_answers_and_one_at_its_expiry_does_not() {
        let mut cache = ReuseCache::new();
        let id = Uuid::new_v4();
        assert_eq!(cache.store("k", id, at(100)), StoreOutcome::Stored);
        // Live strictly before the expiry: 24 hours past the store instant.
        assert_eq!(cache.get("k", at(100 + 24 * 3600 - 1)), Some(id));
        // At or past the expiry the sweep's own test (expires <= now,
        // Cache.cs 503-510) drops it, and the get removes it here.
        assert_eq!(cache.get("k", at(100 + 24 * 3600)), None);
        assert!(cache.is_empty());
        // And the entry is gone, not merely shadowed: a re-store starts a new
        // TTL from the new instant.
        let other = Uuid::new_v4();
        assert_eq!(cache.store("k", other, at(200)), StoreOutcome::Stored);
        assert_eq!(cache.get("k", at(200 + 24 * 3600 - 1)), Some(other));
    }

    #[test]
    fn the_first_value_wins_and_a_second_store_never_refreshes_it() {
        // Cache.cs 449-462: no AllowUpdate flag, so the second Store of a
        // live key does nothing — not the value, not the expiry.
        let mut cache = ReuseCache::new();
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        assert_eq!(cache.store("k", first, at(0)), StoreOutcome::Stored);
        assert_eq!(
            cache.store("k", second, at(1000)),
            StoreOutcome::AlreadyPresent
        );
        assert_eq!(cache.len(), 1);
        // The expiry is still the first store's: one second past it, the
        // entry misses even though the second store asked for 24 hours more.
        assert_eq!(cache.get("k", at(24 * 3600 - 1)), Some(first));
        assert_eq!(cache.get("k", at(24 * 3600)), None);
    }

    #[test]
    fn an_expired_entry_never_blocks_the_store_that_replaces_it() {
        // The self-review's round-two finding: the pin's Store calls Expire
        // before its contains test (Cache.cs 449, 451), but Expire sweeps only
        // when m_nextExpire is due (493–496, the 30-second gap at 215), so
        // inside the window between sweeps an aged entry still blocks a
        // re-store there — and this module has no sweep clock, so the clean
        // rule must hold at the store as well as at the get. A re-store at or
        // past the expiry replaces the aged entry and carries a fresh TTL,
        // with no get in between; one second inside the old expiry still
        // answers first-wins.
        let mut cache = ReuseCache::new();
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        assert_eq!(cache.store("k", first, at(0)), StoreOutcome::Stored);
        assert_eq!(
            cache.store("k", second, at(24 * 3600 - 1)),
            StoreOutcome::AlreadyPresent,
            "one second inside the old expiry, the first value still wins"
        );
        assert_eq!(
            cache.store("k", second, at(24 * 3600)),
            StoreOutcome::Stored,
            "at the expiry the aged entry should have made room, not blocked"
        );
        assert_eq!(cache.len(), 1);
        // The replacement carries its own 24 hours: it answers just inside
        // them and misses at them.
        assert_eq!(cache.get("k", at(2 * 24 * 3600 - 1)), Some(second));
        assert_eq!(cache.get("k", at(2 * 24 * 3600)), None);
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn the_cap_refuses_the_store_past_the_nominal_size() {
        // The pin enforces no count (the recording's 1025-key fact); Ferroan
        // refuses the 1025th live store, keeps 1024, and reports the id.
        let mut cache = ReuseCache::new();
        for index in 0..MAX_CACHE_ENTRIES {
            let id = Uuid::new_v4();
            assert_eq!(
                cache.store(&format!("key-{index}"), id, at(0)),
                StoreOutcome::Stored,
                "entry {index} should store"
            );
        }
        assert_eq!(cache.len(), MAX_CACHE_ENTRIES);
        let refused = cache.store("key-1024", Uuid::new_v4(), at(0));
        assert_eq!(
            refused,
            StoreOutcome::Refused {
                configured: MAX_CACHE_ENTRIES,
                observed: MAX_CACHE_ENTRIES,
            }
        );
        assert_eq!(cache.len(), MAX_CACHE_ENTRIES);
        assert!(
            ferroan_diag::metrics().contains(DYNAMIC_TEXTURE_CACHE_ENTRIES),
            "the refusal left no readout under {DYNAMIC_TEXTURE_CACHE_ENTRIES}"
        );
        // A key already held answers AlreadyPresent even past the cap: the
        // pin's Contains test runs before anything else (449).
        assert_eq!(
            cache.store("key-0", Uuid::new_v4(), at(0)),
            StoreOutcome::AlreadyPresent
        );
    }

    #[test]
    fn expired_entries_make_room_before_the_cap_refuses() {
        // The cap evicts by the same TTL rule the sweep runs, on the store's
        // own clock: a full cache of expired entries takes a new store.
        let mut cache = ReuseCache::new();
        for index in 0..MAX_CACHE_ENTRIES {
            cache.store(&format!("key-{index}"), Uuid::new_v4(), at(0));
        }
        let late = at(24 * 3600);
        assert_eq!(
            cache.store("fresh", Uuid::new_v4(), late),
            StoreOutcome::Stored,
            "the expired entries should have made room"
        );
        assert_eq!(cache.len(), 1);
        // A live entry is never evicted to make room: the pin's Conservative
        // strategy expires by TTL only, and this side's cap keeps that.
        let mut live = ReuseCache::new();
        for index in 0..MAX_CACHE_ENTRIES {
            live.store(&format!("key-{index}"), Uuid::new_v4(), at(0));
        }
        assert_eq!(
            live.store("fresh", Uuid::new_v4(), at(24 * 3600 - 1)),
            StoreOutcome::Refused {
                configured: MAX_CACHE_ENTRIES,
                observed: MAX_CACHE_ENTRIES,
            }
        );
        assert_eq!(live.len(), MAX_CACHE_ENTRIES);
    }

    #[test]
    fn invalidate_drops_the_entry() {
        // Cache.cs 555-563, and the module's metadata check at 266-275.
        let mut cache = ReuseCache::new();
        cache.store("k", Uuid::new_v4(), at(0));
        cache.invalidate("k");
        assert!(cache.is_empty());
        // Invalidating an absent key is the pin's no-op.
        cache.invalidate("absent");
        assert!(cache.is_empty());
    }

    // ----------------------------------------------------------------- plan

    #[test]
    fn reuse_off_never_consults_the_cache() {
        // 262's gate: with reuse off there is no lookup, so a stored entry
        // cannot answer, and 243-244 leaves the caller's flags alone.
        let mut cache = ReuseCache::new();
        let id = Uuid::new_v4();
        cache.store("datawidth:256", id, at(0));
        let plan = plan_add(
            &mut cache,
            &settings(false, false),
            request("data", "width:256"),
            at(1),
            |_| true,
        );
        assert_eq!(
            plan,
            AddPlan::Generate {
                disp: DISP_TEMP | DISP_EXPIRE,
            }
        );
    }

    #[test]
    fn blending_never_consults_the_cache() {
        // 262 and 126: blending rules the request out of the lookup while
        // 243-244 still clears the expire flag under reuse.
        let mut cache = ReuseCache::new();
        cache.store("datawidth:256", Uuid::new_v4(), at(0));
        let mut req = request("data", "width:256");
        req.blending = true;
        let plan = plan_add(&mut cache, &settings(true, false), req, at(1), |_| true);
        assert_eq!(plan, AddPlan::Generate { disp: DISP_TEMP });
        // And the gate declines the store with the blend reason.
        assert_eq!(
            store_gate(&settings(true, false), req, &rendered(Uuid::new_v4(), 9999)),
            StoreGate::Blending
        );
    }

    #[test]
    fn a_live_hit_reuses_and_a_dead_asset_regenerates() {
        // 266-275: the cached id is reused while its metadata is found, and
        // invalidated when it is gone.
        let mut cache = ReuseCache::new();
        let id = Uuid::new_v4();
        cache.store("datawidth:256", id, at(0));
        let plan = plan_add(
            &mut cache,
            &settings(true, false),
            request("data", "width:256"),
            at(1),
            |found| {
                assert_eq!(found, id, "the alive check runs on the cached id");
                true
            },
        );
        assert_eq!(plan, AddPlan::Reuse { id });
        // The asset removed: the entry is invalidated and the request
        // generates, with the expire flag cleared under reuse.
        let plan = plan_add(
            &mut cache,
            &settings(true, false),
            request("data", "width:256"),
            at(1),
            |_| false,
        );
        assert_eq!(plan, AddPlan::Generate { disp: DISP_TEMP });
        assert!(cache.is_empty(), "the dead entry should be invalidated");
        // A second call with the asset gone finds nothing to invalidate.
        let plan = plan_add(
            &mut cache,
            &settings(true, false),
            request("data", "width:256"),
            at(1),
            |_| false,
        );
        assert_eq!(plan, AddPlan::Generate { disp: DISP_TEMP });
    }

    #[test]
    fn a_hit_past_the_ttl_generates_a_new_id() {
        // The row's sentence: the cached id inside 24 hours, a new id after.
        let mut cache = ReuseCache::new();
        let id = Uuid::new_v4();
        cache.store("datawidth:256", id, at(0));
        let req = request("data", "width:256");
        let on = plan_add(
            &mut cache,
            &settings(true, false),
            req,
            at(24 * 3600 - 1),
            |_| true,
        );
        assert_eq!(on, AddPlan::Reuse { id });
        let after = plan_add(
            &mut cache,
            &settings(true, false),
            req,
            at(24 * 3600),
            |_| true,
        );
        assert_eq!(after, AddPlan::Generate { disp: DISP_TEMP });
    }

    // ------------------------------------------------------------- gate/finish

    #[test]
    fn the_gate_declines_in_the_pins_order() {
        // 125-132, evaluated in the pin's order: reuse, blend, reusable,
        // size. Every arm is a distinct recorded case.
        let id = Uuid::new_v4();
        let big = rendered(id, 9999);
        let small = rendered(id, 100);
        assert_eq!(
            store_gate(&settings(true, false), request("d", "p"), &big),
            StoreGate::Open
        );
        assert_eq!(
            store_gate(&settings(false, false), request("d", "p"), &big),
            StoreGate::ReuseOff
        );
        // Reuse off wins over every other arm: it is the first test.
        let mut blending = request("d", "p");
        blending.blending = true;
        assert_eq!(
            store_gate(&settings(false, true), blending, &big),
            StoreGate::ReuseOff
        );
        assert_eq!(
            store_gate(&settings(true, false), blending, &big),
            StoreGate::Blending
        );
        let mut image = rendered(id, 9999);
        image.is_reusable = false;
        assert_eq!(
            store_gate(&settings(true, false), request("d", "p"), &image),
            StoreGate::NotReusable
        );
        // The low-data flag opens the size arm (the recording's
        // reuse-on-low-data-stored case).
        assert_eq!(
            store_gate(&settings(true, true), request("d", "p"), &small),
            StoreGate::Open
        );
        assert_eq!(
            store_gate(&settings(true, false), request("d", "p"), &small),
            StoreGate::DataTooSmall {
                threshold: 2048,
                data_len: 100
            }
        );
    }

    #[test]
    fn a_generated_texture_is_stored_under_the_normalised_key() {
        // The mixed-case asymmetry, end to end: the call stored under the
        // normalised key answers a lowercase lookup and not the mixed-case
        // one, which is why the recording's mixed-case case regenerates.
        let mut cache = ReuseCache::new();
        let id = Uuid::new_v4();
        let req = request("data", "Width:256,height:256");
        assert_eq!(
            finish_generated(
                &mut cache,
                &settings(true, false),
                req,
                &rendered(id, 9999),
                at(0)
            ),
            Finish::Stored
        );
        let lowercase = plan_add(
            &mut cache,
            &settings(true, false),
            request("data", "width:256,height:256"),
            at(1),
            |_| true,
        );
        assert_eq!(lowercase, AddPlan::Reuse { id });
        let mixed = plan_add(&mut cache, &settings(true, false), req, at(1), |_| true);
        assert_eq!(mixed, AddPlan::Generate { disp: DISP_TEMP });
    }

    #[test]
    fn the_two_call_flow_is_the_rows_sentence() {
        // Reuse on, same data and parameters twice: the first call generates
        // and stores, the second reuses the same id inside the TTL; a third
        // past the TTL generates again; different parameters generate at once.
        let mut cache = ReuseCache::new();
        let cfg = settings(true, false);
        let req = request("MoveTo 20,20;", "width:256,height:256");
        let first = plan_add(&mut cache, &cfg, req, at(0), |_| true);
        assert!(matches!(first, AddPlan::Generate { disp: DISP_TEMP }));
        let id1 = Uuid::new_v4();
        assert_eq!(
            finish_generated(&mut cache, &cfg, req, &rendered(id1, 9999), at(0)),
            Finish::Stored
        );
        let second = plan_add(&mut cache, &cfg, req, at(3600), |_| true);
        assert_eq!(second, AddPlan::Reuse { id: id1 });
        // The same request stored again answers first-wins, not a refresh.
        assert_eq!(
            finish_generated(
                &mut cache,
                &cfg,
                req,
                &rendered(Uuid::new_v4(), 9999),
                at(3600)
            ),
            Finish::AlreadyPresent
        );
        let other = plan_add(
            &mut cache,
            &cfg,
            request("MoveTo 30,30;", "width:256,height:256"),
            at(3600),
            |_| true,
        );
        assert!(matches!(other, AddPlan::Generate { .. }));
        // Past the TTL the cached id stops answering.
        let expired = plan_add(&mut cache, &cfg, req, at(24 * 3600 + 1), |_| true);
        assert_eq!(expired, AddPlan::Generate { disp: DISP_TEMP });
    }

    #[test]
    fn a_refusal_never_stops_the_texture() {
        // The cap refuses the store, and the render's id stands: finish
        // answers Refused with the cap's figures and the cache is unchanged.
        let mut cache = ReuseCache::new();
        for index in 0..MAX_CACHE_ENTRIES {
            cache.store(&format!("key-{index}"), Uuid::new_v4(), at(0));
        }
        let finish = finish_generated(
            &mut cache,
            &settings(true, false),
            request("data", "width:256"),
            &rendered(Uuid::new_v4(), 9999),
            at(0),
        );
        assert_eq!(
            finish,
            Finish::Refused {
                configured: MAX_CACHE_ENTRIES,
                observed: MAX_CACHE_ENTRIES,
            }
        );
        assert_eq!(cache.len(), MAX_CACHE_ENTRIES);
    }
}
