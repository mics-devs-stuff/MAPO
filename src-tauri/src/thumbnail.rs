use image::{imageops::FilterType, ImageReader};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const THUMB_SIZE: u32 = 256;
const VIEWER_SIZE: u32 = 3840;

static GENERATING_CACHE_FILES: OnceLock<Mutex<HashMap<PathBuf, usize>>> = OnceLock::new();

fn generating_cache_files() -> &'static Mutex<HashMap<PathBuf, usize>> {
    GENERATING_CACHE_FILES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub struct CacheGenerationGuard(PathBuf);

impl CacheGenerationGuard {
    pub fn new(path: &Path) -> Self {
        let path = path.to_path_buf();
        let mut generating = generating_cache_files()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *generating.entry(path.clone()).or_default() += 1;
        Self(path)
    }
}

impl Drop for CacheGenerationGuard {
    fn drop(&mut self) {
        let mut generating = generating_cache_files()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(count) = generating.get_mut(&self.0) {
            *count -= 1;
            if *count == 0 {
                generating.remove(&self.0);
            }
        }
    }
}

pub fn photo_cache_is_generating(paths: &[PathBuf]) -> bool {
    let generating = generating_cache_files()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    paths.iter().any(|path| generating.contains_key(path))
}

pub fn remove_photo_cache_files_if_idle(paths: &[PathBuf]) -> Result<Option<u64>, String> {
    let generating = generating_cache_files()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if paths.iter().any(|path| generating.contains_key(path)) {
        return Ok(None);
    }

    let mut removed_bytes = 0u64;
    for path in paths {
        let Some(parent) = path.parent() else {
            continue;
        };
        match std::fs::symlink_metadata(parent) {
            Ok(metadata) if metadata.file_type().is_dir() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!(
                    "cannot inspect cache directory {}: {error}",
                    parent.display()
                ));
            }
        }
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_file() => {
                std::fs::remove_file(path).map_err(|error| {
                    format!("cannot remove cached image {}: {error}", path.display())
                })?;
                removed_bytes = removed_bytes.saturating_add(metadata.len());
            }
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!(
                    "cannot inspect cached image {}: {error}",
                    path.display()
                ));
            }
        }
    }
    drop(generating);
    Ok(Some(removed_bytes))
}

pub fn generate_thumbnail(
    source: &Path,
    cache_dir: &Path,
    photo_id: i64,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    let thumb_path = cache_dir.join(format!("{}.jpg", photo_id));
    let _generation = CacheGenerationGuard::new(&thumb_path);

    if is_cache_current(source, &thumb_path) {
        return Ok(thumb_path);
    }

    let img = ImageReader::open(source)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;

    let thumb = img
        .resize(THUMB_SIZE, THUMB_SIZE, FilterType::Triangle)
        .to_rgb8();
    thumb.save(&thumb_path).map_err(|e| e.to_string())?;

    Ok(thumb_path)
}

pub fn generate_viewer_image(
    source: &Path,
    cache_dir: &Path,
    photo_id: i64,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    let image_path = cache_dir.join(format!("{}.jpg", photo_id));
    let _generation = CacheGenerationGuard::new(&image_path);

    if is_cache_current(source, &image_path) {
        return Ok(image_path);
    }

    let image = ImageReader::open(source)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;

    let image = if image.width() > VIEWER_SIZE || image.height() > VIEWER_SIZE {
        image.resize(VIEWER_SIZE, VIEWER_SIZE, FilterType::Lanczos3)
    } else {
        image
    }
    .to_rgb8();

    image.save(&image_path).map_err(|e| e.to_string())?;

    Ok(image_path)
}

pub fn is_cache_current(source: &Path, thumbnail: &Path) -> bool {
    let Ok(source_modified) = source.metadata().and_then(|metadata| metadata.modified()) else {
        return false;
    };
    let Ok(thumbnail_metadata) = thumbnail.metadata() else {
        return false;
    };
    let Ok(thumbnail_modified) = thumbnail_metadata.modified() else {
        return false;
    };
    if thumbnail_modified < source_modified {
        return false;
    }

    let Ok(reader) = ImageReader::open(thumbnail) else {
        return false;
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return false;
    };
    reader.decode().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ColorType, GenericImageView, ImageBuffer, Rgb, Rgba};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_dir() -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("mappo-thumbnail-{suffix}"))
    }

    #[test]
    fn creates_a_bounded_aspect_preserving_thumbnail() {
        let root = test_dir();
        let cache = root.join("cache");
        fs::create_dir_all(&root).expect("create test directory");
        let source = root.join("wide.png");
        ImageBuffer::<Rgb<u8>, Vec<u8>>::from_pixel(800, 400, Rgb([10, 20, 30]))
            .save(&source)
            .expect("save source image");

        let thumbnail = generate_thumbnail(&source, &cache, 7).expect("generate thumbnail");
        let dimensions = ImageReader::open(&thumbnail)
            .expect("open thumbnail")
            .decode()
            .expect("decode thumbnail")
            .dimensions();

        assert_eq!(dimensions, (256, 128));

        fs::write(&thumbnail, b"corrupt thumbnail").expect("corrupt cached thumbnail");
        let repaired = generate_thumbnail(&source, &cache, 7).expect("repair thumbnail");
        let repaired_dimensions = ImageReader::open(repaired)
            .expect("open repaired thumbnail")
            .decode()
            .expect("decode repaired thumbnail")
            .dimensions();
        assert_eq!(repaired_dimensions, (256, 128));

        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn encodes_rgba_sources_as_rgb_jpegs() {
        let root = test_dir();
        let cache = root.join("cache");
        fs::create_dir_all(&root).expect("create test directory");
        let source = root.join("transparent.png");
        ImageBuffer::<Rgba<u8>, Vec<u8>>::from_pixel(320, 240, Rgba([10, 20, 30, 128]))
            .save(&source)
            .expect("save RGBA source image");

        let thumbnail = generate_thumbnail(&source, &cache, 8).expect("generate JPEG thumbnail");
        let decoded = ImageReader::open(&thumbnail)
            .expect("open thumbnail")
            .decode()
            .expect("decode JPEG thumbnail");

        assert_eq!(decoded.color(), ColorType::Rgb8);
        assert_eq!(decoded.dimensions(), (256, 192));
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn creates_a_large_aspect_preserving_viewer_image() {
        let root = test_dir();
        let cache = root.join("viewer-cache");
        fs::create_dir_all(&root).expect("create test directory");
        let source = root.join("wide.png");
        ImageBuffer::<Rgb<u8>, Vec<u8>>::from_pixel(800, 400, Rgb([10, 20, 30]))
            .save(&source)
            .expect("save source image");

        let viewer_image =
            generate_viewer_image(&source, &cache, 7).expect("generate viewer image");
        let dimensions = ImageReader::open(&viewer_image)
            .expect("open viewer image")
            .decode()
            .expect("decode viewer image")
            .dimensions();

        assert_eq!(dimensions, (800, 400));
        fs::remove_dir_all(root).expect("remove test directory");
    }
}
