use image::{imageops::FilterType, ImageReader};
use std::path::{Path, PathBuf};

const THUMB_SIZE: u32 = 256;
const VIEWER_SIZE: u32 = 3840;

pub fn generate_thumbnail(
    source: &Path,
    cache_dir: &Path,
    photo_id: i64,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    let thumb_path = cache_dir.join(format!("{}.jpg", photo_id));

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
