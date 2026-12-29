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
//   Source/OpenSim.Services.MapImageService/MapImageService.cs
//     (constants and statics 48–60, WaterJPEG getter 62–65, constructor
//     initialization 70–86, AddMapTile 97–152, RemoveMapTile 154–176,
//     GetMapTile 178–210, GetScopeFolder 221–224, CreateScopeFolder
//     231–236, GetTileFileName 246–249 and 259–262, IsJpegMaptile
//     273–292)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The map image service: the stored tile, the water tile and the two the
//! pin's `GetMapTile` answers with.
//!
//! The pin writes every accepted upload as a re-encoded 256x256 JPEG at
//! quality 80 named `map-1-<x>-<y>-objects.jpg` under the scope's folder,
//! deletes the level-1 file on a remove, and serves a stored file only when
//! its header says it is a 256x256 JPEG; everything else — a missing name, a
//! non-JPEG, a read failure — answers the water tile with format ".jpg".
//! The port keeps those shapes and reason strings, and adds the bounds the
//! brief asks for: the upload's pixel span (`mapimage.image-size`), the
//! served file's size (`mapimage.tile-file-bytes`), and a path check the pin
//! does not make (`mapimage.get-file-name` — its `Path.Combine` takes an
//! absolute name as-is and walks ".." upward). The JPEG byte difference
//! against the pin's Skia pipeline is measured and bounded in
//! `docs/decisions/D-Q30-mapimage-jpeg-pixel-tolerance.md`.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageDecoder, RgbaImage};
use uuid::Uuid;

use ferroan_diag::{
    Kind, MAPIMAGE_GET_FILE_NAME, MAPIMAGE_IMAGE_SIZE, MAPIMAGE_MARKER_SEGMENTS,
    MAPIMAGE_TILE_FILE_BYTES,
};

use super::zoom::{ZoomQueue, ZoomState};

/// The pin's two failure shapes (`IMapImageService`'s `out string reason`
/// and the exceptions its callers catch): a reason that travels back to the
/// caller verbatim, and an unexpected failure the connector's catch turns
/// into "Unexpected server error".
#[derive(Debug)]
pub enum ServiceError {
    Reason(String),
    Unexpected(String),
}

pub struct MapImageService {
    tiles_path: PathBuf,
    file_lock: Arc<Mutex<()>>,
    zoom: ZoomQueue,
}

impl MapImageService {
    /// `MapImageService.cs` 51–53: the zoom levels, the tile edge and the
    /// encode quality.
    pub const ZOOM_LEVELS: u32 = 8;
    pub const IMAGE_WIDTH: u32 = 256;
    pub const JPEG_QUALITY: u8 = 80;
    /// `m_Watercolor` (MapImageService.cs 59): the canvas clear colour, as
    /// the pin's `SKColor(29, 72, 96)` with its opaque alpha.
    pub const WATER_COLOR: [u8; 4] = [29, 72, 96, 255];

    /// The pin's constructor encodes a 256x256 bitmap erased to
    /// `m_Watercolor` at quality 80 and serves those bytes; the recording's
    /// water reply is that encode, so the port serves the recorded bytes
    /// instead of re-encoding a constant (D-Q30).
    pub const WATER: &'static [u8] = include_bytes!("../../../../fixtures/mapimage/water.jpg");

    /// `mapimage.image-size`: the header probe's pixel cap, 4096x4096. The
    /// pin has no cap — it decodes whatever Skia accepts — so an upload past
    /// it is refused through this readout and answered on the pin's
    /// exception path (`docs/found/Q30.md`).
    pub const MAX_IMAGE_PIXELS: u64 = 16_777_216;
    /// `mapimage.tile-file-bytes`: a served or read-back tile file's size
    /// cap. The pin reads any size; a file past the cap is refused and
    /// answers the water or missing-tile fallback.
    pub const MAX_TILE_FILE_BYTES: u64 = 8_000_000;

    /// Builds the service and starts its one zoom worker. The worker holds
    /// the send side's receiver and exits when the last sender drops with
    /// the service, so the background work ends with the process (checklist
    /// 4). Call inside a tokio runtime.
    pub fn new(tiles_path: PathBuf, zoom_fuse: Duration) -> Arc<Self> {
        let file_lock = Arc::new(Mutex::new(()));
        let state = Arc::new(ZoomState {
            tiles_path: tiles_path.clone(),
            file_lock: Arc::clone(&file_lock),
        });
        let zoom = ZoomQueue::spawn(state, zoom_fuse);
        Arc::new(Self {
            tiles_path,
            file_lock,
            zoom,
        })
    }

    /// The pin's `WaterJPEG` getter: a copy, so a caller cannot modify the
    /// static bytes.
    pub fn water(&self) -> Vec<u8> {
        Self::WATER.to_vec()
    }

    /// `AddMapTile` (MapImageService.cs 97–152). The pin decodes first and
    /// its size check reads the decoded bitmap; the port probes the header
    /// first so an over-cap image never allocates pixels
    /// (`mapimage.image-size`), then keeps the pin's order, its reason
    /// strings and its logs. A decode the pin's `TryDecodeFromBytes` throws
    /// on surfaces as the connector's "Unexpected server error" — the
    /// "not an image file" reason is unreachable over the wire at the pin,
    /// and so here (`docs/found/Q30.md`).
    pub fn add_map_tile(
        &self,
        x: i32,
        y: i32,
        data: &[u8],
        scope: Uuid,
    ) -> Result<(), ServiceError> {
        // The header probe runs before any pixel allocation: guess the
        // format, take the decoder, and read the dimensions from its header.
        // Data no enabled codec recognises — the recorded j2k step — fails
        // here the way the pin's Skia fails to load it.
        let (width, height) = match image::ImageReader::new(std::io::Cursor::new(data))
            .with_guessed_format()
            .map_err(image::ImageError::IoError)
            .and_then(|reader| reader.into_decoder())
            .map(|decoder| decoder.dimensions())
        {
            Ok(dimensions) => dimensions,
            Err(error) => {
                return Err(ServiceError::Unexpected(format!(
                    "the submitted data is not an image the port can read the header of: {error}"
                )));
            }
        };
        let pixels = u64::from(width) * u64::from(height);
        if pixels > Self::MAX_IMAGE_PIXELS {
            ferroan_diag::refuse(
                MAPIMAGE_IMAGE_SIZE,
                Kind::Hard,
                Self::MAX_IMAGE_PIXELS,
                pixels,
                "mapimage.add",
            );
            return Err(ServiceError::Unexpected(format!(
                "the submitted image is {width}x{height}, past the {}-pixel cap",
                Self::MAX_IMAGE_PIXELS
            )));
        }
        let decoded = match image::load_from_memory(data) {
            Ok(decoded) => decoded.to_rgba8(),
            Err(error) => {
                return Err(ServiceError::Unexpected(format!(
                    "the submitted data did not decode: {error}"
                )));
            }
        };
        if decoded.width() != Self::IMAGE_WIDTH || decoded.height() != Self::IMAGE_WIDTH {
            let reason = format!(
                "The image is not 256x256. It is {}x{}",
                decoded.width(),
                decoded.height()
            );
            tracing::warn!("mapimage: Add map tile at {x},{y} failed: {reason}");
            return Err(ServiceError::Reason(reason));
        }
        let jpeg = match encode_q80(&decoded) {
            Ok(jpeg) => jpeg,
            Err(error) => {
                let reason = "Failed to re-encode the submitted data as JPEG.";
                tracing::warn!("mapimage: Add map tile at {x},{y} failed: {reason} {error}");
                return Err(ServiceError::Reason(reason.to_string()));
            }
        };
        let scope_folder = self.scope_folder(scope);
        let file_name = scope_folder.join(format!("map-1-{x}-{y}-objects.jpg"));
        {
            let _guard = lock(&self.file_lock);
            let saved =
                fs::create_dir_all(&scope_folder).and_then(|()| fs::write(&file_name, &jpeg));
            if let Err(error) = saved {
                let reason = error.to_string();
                tracing::warn!(
                    "mapimage: Unable to save incoming image to {}. Message: {reason}",
                    file_name.display()
                );
                return Err(ServiceError::Reason(reason));
            }
        }
        // "If the write succeeded, we can queue this tile up for producing
        // the relevant zoomed map tiles."
        self.zoom.enqueue(scope, x, y);
        Ok(())
    }

    /// `RemoveMapTile` (MapImageService.cs 154–176): the pin's `File.Delete`
    /// is a no-op on a missing file, so only a real failure carries a
    /// reason. The deletion queues like an add does.
    pub fn remove_map_tile(&self, x: i32, y: i32, scope: Uuid) -> Result<(), ServiceError> {
        let file_name = self.tile_file_name(1, x, y, scope);
        {
            let _guard = lock(&self.file_lock);
            match fs::remove_file(&file_name) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    let reason = error.to_string();
                    tracing::warn!(
                        "mapimage: Unable to delete file {}. Reason: {reason}",
                        file_name.display()
                    );
                    return Err(ServiceError::Reason(reason));
                }
            }
        }
        self.zoom.enqueue(scope, x, y);
        Ok(())
    }

    /// `GetMapTile` (MapImageService.cs 178–210): the stored file's bytes
    /// and extension when the name resolves inside the tiles root to a
    /// 256x256-JPEG-header file, and the water tile with format ".jpg"
    /// otherwise. The pin's read has an intentionally empty catch — a file
    /// that exists but cannot be read answers the water tile — and so does
    /// this. The containment the pin lacks lives in [`Self::contained_path`].
    pub fn get_map_tile(&self, file_name: &str, scope: Uuid) -> (Vec<u8>, String) {
        let Some(full_name) = self.contained_path(file_name, scope) else {
            return (self.water(), ".jpg".to_string());
        };
        if !full_name.is_file() {
            return (self.water(), ".jpg".to_string());
        }
        let format = get_extension(&full_name);
        {
            let _guard = lock(&self.file_lock);
            let served = match fs::metadata(&full_name) {
                Ok(meta) if meta.len() > Self::MAX_TILE_FILE_BYTES => {
                    ferroan_diag::refuse(
                        MAPIMAGE_TILE_FILE_BYTES,
                        Kind::Hard,
                        Self::MAX_TILE_FILE_BYTES,
                        meta.len(),
                        "mapimage.get",
                    );
                    None
                }
                Ok(_) => {
                    // A file that is not a 256x256 JPEG answers the water
                    // tile, as at the pin.
                    if !is_jpeg_maptile(&full_name) {
                        None
                    } else {
                        // A read failure answers the water tile, through the
                        // pin's empty catch.
                        fs::read(&full_name).ok()
                    }
                }
                Err(_) => None,
            };
            if let Some(bytes) = served {
                return (bytes, format);
            }
        }
        (self.water(), ".jpg".to_string())
    }

    /// The pin's `GetScopeFolder` (MapImageService.cs 221–224): the tiles
    /// root joined with the scope's canonical lowercase hyphenated text.
    /// The scope always reaches this as a parsed [`Uuid`], never as caller
    /// text, so the folder half of every path is safe by construction.
    fn scope_folder(&self, scope: Uuid) -> PathBuf {
        self.tiles_path.join(scope.to_string())
    }

    fn tile_file_name(&self, zoom_level: u32, x: i32, y: i32, scope: Uuid) -> PathBuf {
        self.scope_folder(scope)
            .join(format!("map-{zoom_level}-{x}-{y}-objects.jpg"))
    }

    /// The path check the pin does not make. The pin combines the scope
    /// folder with the caller's file name through `Path.Combine` and touches
    /// the result: an absolute name replaces the folder, ".." walks upward,
    /// and a symlink inside the root can leave it. The port refuses an
    /// absolute name, any `..`, `.` or empty segment, a backslash or a NUL,
    /// and any existing path that does not canonicalise inside the tiles
    /// root — each refusal reporting `mapimage.get-file-name` — and serves
    /// the water tile. A name that simply does not exist is not a refusal:
    /// the pin answers it water silently, and so does this.
    fn contained_path(&self, file_name: &str, scope: Uuid) -> Option<PathBuf> {
        let folder = self.scope_folder(scope);
        if file_name.is_empty() {
            // The pin combines to the folder itself; a folder is not a file
            // and the water tile answers either way.
            return Some(folder);
        }
        if Path::new(file_name).is_absolute() {
            return self.refuse_name(file_name);
        }
        for segment in file_name.split('/') {
            if segment == ".."
                || segment == "."
                || segment.is_empty()
                || segment.contains('\\')
                || segment.contains('\0')
            {
                return self.refuse_name(file_name);
            }
        }
        let joined = folder.join(file_name);
        if !joined.exists() {
            return Some(joined);
        }
        match (joined.canonicalize(), self.tiles_path.canonicalize()) {
            (Ok(canon), Ok(root)) => {
                if canon.starts_with(&root) {
                    Some(canon)
                } else {
                    self.refuse_name(file_name)
                }
            }
            _ => self.refuse_name(file_name),
        }
    }

    fn refuse_name(&self, file_name: &str) -> Option<PathBuf> {
        tracing::warn!("mapimage: refusing the map tile name {file_name:?} as a path");
        // A rule bound: the readout charges the one name checked against
        // the one that broke the rule.
        ferroan_diag::refuse(MAPIMAGE_GET_FILE_NAME, Kind::Hard, 1, 1, "mapimage.get");
        None
    }
}

/// The pin's `m_FileAccessLock`: one lock around every file touch. A panic
/// elsewhere in the process leaves it poisoned; the port rides through the
/// poison rather than turn a file error into a second failure.
pub(crate) fn lock(guard: &Mutex<()>) -> MutexGuard<'_, ()> {
    guard.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The q80 encode both the upload path and the zoom walk use: the RGB
/// channels of an opaque image into a JPEG at [`MapImageService::JPEG_QUALITY`],
/// the measurement-backed counterpart of the pin's `Encode(Jpeg, 80)`
/// (D-Q30).
pub(crate) fn encode_q80(img: &RgbaImage) -> image::ImageResult<Vec<u8>> {
    let (width, height) = img.dimensions();
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for px in img.pixels() {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, MapImageService::JPEG_QUALITY).encode(
        &rgb,
        width,
        height,
        ExtendedColorType::Rgb8,
    )?;
    Ok(out)
}

/// The marker walk's iteration cap, `mapimage.marker-segments`: every marker
/// costs at least one byte of the file, so a malformed file cannot spin the
/// walk, and the walk that reaches the cap reports through that id rather
/// than answering silently.
const MAX_MARKER_SEGMENTS: u32 = 4096;

/// The pin's `IsJpegMaptile` (MapImageService.cs 273–292): the first three
/// bytes are the `FF D8 FF` signature, and a frame-header segment — SOF0
/// through SOF15 without the tables (C4), JPEG extension (C8) and
/// arithmetic-coding (CC) markers — reads 256x256. Like the pin's
/// `DecodeBounds`, it reads the header only and does not guarantee a
/// well-formed JPEG; a file that reaches the end of the walk, a standalone
/// end-of-image marker or a malformed length answers false, as the pin's
/// decode answering no bounds does. A file whose walk passes
/// [`MAX_MARKER_SEGMENTS`] answers the same false and carries the
/// `mapimage.marker-segments` readout, so the diagnostics tell that fallback
/// apart from a file that simply is not a maptile. The pin sets no iteration
/// bound of its own here — its `DecodeBounds` call does the rest — so the cap
/// is this side's cost bound and the readout is the only thing that reports it.
pub(crate) fn is_jpeg_maptile(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut signature = [0_u8; 3];
    if file.read_exact(&mut signature).is_err() || signature != [0xFF, 0xD8, 0xFF] {
        return false;
    }
    // The signature's last FF opens the first marker; from here the walk is
    // marker, optional length, optional payload. Fill bytes (run-of-FF) may
    // precede a marker.
    for _ in 0..MAX_MARKER_SEGMENTS {
        let marker = match read_past_fill(&mut file) {
            Some(marker) => marker,
            None => return false,
        };
        if marker == 0xD9 {
            // End of image: the walk ends without a frame header.
            return false;
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) || marker == 0xD8 {
            // Standalone markers carry no length.
            continue;
        }
        let mut length = [0_u8; 2];
        if file.read_exact(&mut length).is_err() {
            return false;
        }
        let length = u16::from_be_bytes(length);
        if length < 2 {
            return false;
        }
        let is_frame = (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_frame {
            // Precision, then height and width, two bytes each.
            let mut frame = [0_u8; 5];
            if file.read_exact(&mut frame).is_err() {
                return false;
            }
            let height = u16::from_be_bytes([frame[1], frame[2]]);
            let width = u16::from_be_bytes([frame[3], frame[4]]);
            return width == MapImageService::IMAGE_WIDTH as u16
                && height == MapImageService::IMAGE_WIDTH as u16;
        }
        if file.seek(SeekFrom::Current(i64::from(length) - 2)).is_err() {
            return false;
        }
    }
    // Only the cap ends the walk here: every other exit above returns. The
    // answer stays the pin's — a header the port will not read answers the
    // water or missing-tile fallback — and the readout is what tells that
    // fallback apart from a header that carries no frame at all. The observed
    // value is the cap plus one, because the walk stops here and the file's
    // true marker count is unknown past it.
    ferroan_diag::refuse(
        MAPIMAGE_MARKER_SEGMENTS,
        Kind::Hard,
        u64::from(MAX_MARKER_SEGMENTS),
        u64::from(MAX_MARKER_SEGMENTS) + 1,
        "mapimage",
    );
    false
}

/// Reads bytes until one is not an FF fill byte.
fn read_past_fill(file: &mut fs::File) -> Option<u8> {
    let mut byte = [0_u8; 1];
    loop {
        if file.read_exact(&mut byte).is_err() {
            return None;
        }
        if byte[0] != 0xFF {
            return Some(byte[0]);
        }
    }
}

/// The pin's `Path.GetExtension(fullName).ToLower()` (MapImageService.cs
/// 184): the text from the last `.` in the file-name portion, lower-cased,
/// and empty when the portion carries no dot.
fn get_extension(full_name: &Path) -> String {
    let name = full_name
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    match name.rfind('.') {
        Some(dot) => name[dot..].to_lowercase(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;

    /// A PNG of `width` x `height` filled with a coordinate pattern, the
    /// bytes an upload carries.
    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let rgb: Vec<u8> = (0..u64::from(width) * u64::from(height))
            .flat_map(|i| {
                [
                    (i % 251) as u8,
                    ((i / 7) % 251) as u8,
                    ((i / 13) % 251) as u8,
                ]
            })
            .collect();
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out)
            .write_image(&rgb, width, height, ExtendedColorType::Rgb8)
            .expect("a PNG encode of a synthetic image cannot fail");
        out
    }

    fn service() -> (Arc<MapImageService>, ferroan_testkit::TempDir) {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-service");
        (
            MapImageService::new(dir.path().to_path_buf(), Duration::from_millis(50)),
            dir,
        )
    }

    #[test]
    fn the_extension_is_the_name_portion_after_the_last_dot() {
        assert_eq!(get_extension(Path::new("planted")), "");
        assert_eq!(get_extension(Path::new("planted.png")), ".png");
        assert_eq!(get_extension(Path::new("planted.jpg")), ".jpg");
        assert_eq!(get_extension(Path::new("map-1-0-0-objects.jpg")), ".jpg");
        assert_eq!(get_extension(Path::new("foo.")), ".");
        assert_eq!(get_extension(Path::new("sub/dir.C")), ".c");
        // A name with no portion answers empty rather than panicking.
        assert_eq!(get_extension(Path::new("/")), "");
    }

    #[test]
    fn the_recorded_water_file_is_a_256_jpeg_maptile() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-water");
        let path = dir.path().join("water.jpg");
        fs::write(&path, MapImageService::WATER).expect("write");
        assert!(is_jpeg_maptile(&path));
    }

    #[test]
    fn a_non_jpeg_and_a_short_file_are_not_maptiles() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-maptile");
        let png = dir.path().join("planted.png");
        // The PNG signature the recording's planted-style files carry.
        fs::write(&png, [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]).expect("write");
        assert!(!is_jpeg_maptile(&png));
        let short = dir.path().join("trunc.jpg");
        fs::write(&short, [0xFF, 0xD8]).expect("write");
        assert!(!is_jpeg_maptile(&short));
        // The recording's trunc.jpg is a JPEG's first 128 bytes, and the
        // recorded water file's frame header sits at byte 158: the head
        // holds no frame header, so the walk ends without one.
        let head = &MapImageService::WATER[..128];
        let partial = dir.path().join("head.jpg");
        fs::write(&partial, head).expect("write");
        assert!(!is_jpeg_maptile(&partial));
        // The same file with its frame header intact is a maptile even
        // though the body is cut: the pin's DecodeBounds reads the header
        // only.
        let sofar = &MapImageService::WATER[..200];
        let intact = dir.path().join("intact.jpg");
        fs::write(&intact, sofar).expect("write");
        assert!(is_jpeg_maptile(&intact));
    }

    #[test]
    fn a_walking_file_answers_false_not_a_spin() {
        // FF D8 FF then a marker segment whose length runs past the end.
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-walk");
        let path = dir.path().join("walk.jpg");
        fs::write(&path, [0xFF, 0xD8, 0xFF, 0xE0, 0xFF, 0xFF]).expect("write");
        assert!(!is_jpeg_maptile(&path));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn an_absolute_or_escaping_name_is_refused_and_answers_water() {
        let (service, _dir) = service();
        let water = service.water();
        for name in [
            "/etc/passwd",
            "../../etc/passwd",
            "../escape.jpg",
            "a/../../b.jpg",
            "./dot.jpg",
            "a//b.jpg",
            "back\\slash.jpg",
        ] {
            let (bytes, format) = service.get_map_tile(name, Uuid::nil());
            assert_eq!(bytes, water, "{name} must answer the water tile");
            assert_eq!(format, ".jpg", "{name} must answer format .jpg");
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_missing_name_answers_water_and_writes_nothing() {
        let (service, dir) = service();
        let (bytes, format) = service.get_map_tile("missing.jpg", Uuid::nil());
        assert_eq!(bytes, service.water());
        assert_eq!(format, ".jpg");
        assert_eq!(fs::read_dir(dir.path()).expect("read dir").count(), 0);
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn a_symlink_escaping_the_root_is_refused() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-symlink");
        let root = dir.path().join("tiles");
        fs::create_dir(&root).expect("root");
        let outside = dir.path().join("outside.jpg");
        fs::write(&outside, MapImageService::WATER).expect("write outside");
        let link = root.join(Uuid::nil().to_string());
        fs::create_dir(&link).expect("scope folder");
        std::os::unix::fs::symlink(&outside, link.join("escape.jpg")).expect("symlink");
        let service = MapImageService::new(root, Duration::from_millis(50));
        let (bytes, format) = service.get_map_tile("escape.jpg", Uuid::nil());
        assert_eq!(bytes, service.water());
        assert_eq!(format, ".jpg");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_stored_256_jpeg_serves_its_bytes_and_the_water_otherwise() {
        let dir = ferroan_testkit::TempDir::new("ferroan-q30-stored");
        let root = dir.path().join("tiles");
        let scope = Uuid::parse_str("11111111-2222-3333-4444-555555555555").expect("uuid");
        let folder = root.join(scope.to_string());
        fs::create_dir_all(&folder).expect("folder");
        // A real 256x256 JPEG written by the service's own encoder.
        let canvas = image::RgbaImage::from_pixel(256, 256, image::Rgba([1, 2, 3, 255]));
        let jpeg = encode_q80(&canvas).expect("encode");
        fs::write(folder.join("map-1-3-4-objects.jpg"), &jpeg).expect("write");
        // The recorded water bytes are a 256x256 JPEG too, and serve raw
        // under an extensionless name with the empty format.
        fs::write(folder.join("planted"), MapImageService::WATER).expect("write");
        // A PNG-content file under a .jpg name does not serve.
        fs::write(
            folder.join("planted.jpg"),
            [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
        )
        .expect("write");

        let service = MapImageService::new(root, Duration::from_millis(50));
        let (bytes, format) = service.get_map_tile("map-1-3-4-objects.jpg", scope);
        assert_eq!(bytes, jpeg);
        assert_eq!(format, ".jpg");
        let (bytes, format) = service.get_map_tile("planted", scope);
        assert_eq!(bytes, MapImageService::WATER.to_vec());
        assert_eq!(format, "");
        let (bytes, format) = service.get_map_tile("planted.jpg", scope);
        assert_eq!(bytes, service.water());
        assert_eq!(format, ".jpg");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn an_add_writes_the_level_one_file_and_a_remove_deletes_it() {
        let (service, dir) = service();
        let scope = Uuid::nil();
        service
            .add_map_tile(3, 4, &png_bytes(256, 256), scope)
            .expect("add");
        let stored = dir
            .path()
            .join(scope.to_string())
            .join("map-1-3-4-objects.jpg");
        assert!(stored.is_file());
        let (bytes, format) = service.get_map_tile("map-1-3-4-objects.jpg", scope);
        assert_eq!(format, ".jpg");
        assert_eq!(bytes, fs::read(&stored).expect("read"));
        assert_ne!(bytes, service.water());

        // A non-256 upload carries the pin's size reason, verbatim.
        let err = service
            .add_map_tile(5, 6, &png_bytes(100, 100), scope)
            .expect_err("a 100x100 upload is refused");
        match err {
            ServiceError::Reason(reason) => {
                assert_eq!(reason, "The image is not 256x256. It is 100x100");
            }
            other => panic!("expected a reason, got {other:?}"),
        }
        assert!(
            !dir.path()
                .join(scope.to_string())
                .join("map-1-5-6-objects.jpg")
                .exists()
        );

        service.remove_map_tile(3, 4, scope).expect("remove");
        assert!(!stored.exists());
        // The pin's delete of a missing file is a no-op success.
        service.remove_map_tile(3, 4, scope).expect("remove again");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_garbage_upload_is_the_unexpected_shape() {
        let (service, _dir) = service();
        let err = service
            .add_map_tile(0, 0, b"not an image at all!!", Uuid::nil())
            .expect_err("garbage is refused");
        assert!(matches!(err, ServiceError::Unexpected(_)));
    }
}
