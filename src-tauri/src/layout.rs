use crate::models::PhotoMeta;
use std::collections::HashMap;

const TILE_SIZE: f32 = 264.0; // 256 + 8 gap

pub fn compute_color_layout(photos: &[PhotoMeta]) -> HashMap<i64, (f32, f32)> {
    let mut positions = HashMap::with_capacity(photos.len());
    if photos.is_empty() {
        return positions;
    }

    let mut ordered: Vec<&PhotoMeta> = photos.iter().collect();
    ordered.sort_by(|left, right| {
        let left_lab = left.dominant_color_lab.unwrap_or([f32::MAX; 3]);
        let right_lab = right.dominant_color_lab.unwrap_or([f32::MAX; 3]);
        left_lab[0]
            .total_cmp(&right_lab[0])
            .then(left_lab[1].total_cmp(&right_lab[1]))
            .then(left_lab[2].total_cmp(&right_lab[2]))
            .then(left.id.cmp(&right.id))
    });

    let columns = (ordered.len() as f32).sqrt().ceil() as usize;
    for (index, photo) in ordered.into_iter().enumerate() {
        let x = (index % columns) as f32 * TILE_SIZE;
        let y = (index / columns) as f32 * TILE_SIZE;
        positions.insert(photo.id, (x, y));
    }

    positions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(id: i64, lab: Option<[f32; 3]>) -> PhotoMeta {
        PhotoMeta {
            id,
            current_path: format!("/tmp/{id}.jpg"),
            file_name: format!("{id}.jpg"),
            dominant_color_lab: lab,
            width: None,
            height: None,
            taken_at: None,
            folder_id: None,
            file_size: 0,
            rating: 0,
        }
    }

    #[test]
    fn lays_out_every_photo_without_panicking() {
        let photos: Vec<PhotoMeta> = (0..100)
            .map(|id| photo(id, Some([id as f32, 0.0, 0.0])))
            .collect();

        let positions = compute_color_layout(&photos);

        assert_eq!(positions.len(), photos.len());
        assert!(photos.iter().all(|photo| positions.contains_key(&photo.id)));
    }
}
