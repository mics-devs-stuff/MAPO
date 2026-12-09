use image::GenericImageView;
use mappo_lib::{db, scanner, thumbnail};
use rusqlite::Connection;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
#[ignore = "set MAPO_TEST_DATASET to a directory containing downloaded photos"]
fn scans_and_thumbnails_a_downloaded_photo_dataset() {
    let dataset = std::env::var("MAPO_TEST_DATASET")
        .map(PathBuf::from)
        .expect("MAPO_TEST_DATASET must point to a photo directory");
    let conn = Connection::open_in_memory().expect("open in-memory database");
    conn.execute_batch(
        "CREATE TABLE photos (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            current_path TEXT NOT NULL UNIQUE,
            original_path TEXT NOT NULL,
            file_name TEXT NOT NULL,
            dominant_color_lab TEXT,
            width INTEGER,
            height INTEGER,
            taken_at TEXT,
            folder_id INTEGER,
            file_size INTEGER NOT NULL DEFAULT 0
        );",
    )
    .expect("create photos table");

    let result = scanner::scan_roots(
        vec![dataset.to_string_lossy().into_owned()],
        &conn,
        |_, _, _| {},
    )
    .expect("scan downloaded dataset");
    assert!(
        result.total_files > 0,
        "dataset did not contain supported photos"
    );
    assert_eq!(result.errors, Vec::<String>::new());

    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after Unix epoch")
        .as_nanos();
    let cache = std::env::temp_dir().join(format!("mappo-dataset-thumbnails-{suffix}"));
    for photo in db::fetch_all_photos(&conn).expect("read scanned photos") {
        let path = thumbnail::generate_thumbnail(
            PathBuf::from(&photo.current_path).as_path(),
            &cache,
            photo.id,
        )
        .expect("generate thumbnail");
        let (width, height) = image::open(path)
            .expect("open generated thumbnail")
            .dimensions();
        assert!(width <= 256 && height <= 256);
    }
    std::fs::remove_dir_all(cache).expect("remove thumbnail cache");
}
