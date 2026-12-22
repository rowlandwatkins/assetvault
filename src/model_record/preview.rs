//! Snapshot only the already rendered frame. No remote URLs, original EXIF or other stills.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use image::codecs::jpeg::JpegEncoder;
use std::io::Cursor;

const EDGE: u32 = 1600;
const BAD_IMAGE: &str =
    "Could not encode the selected preview. Save a metadata-only record instead.";

pub(crate) struct SelectedStill {
    pub image: Arc<gpui_kit::RenderImage>,
    pub image_id: Option<u64>,
    pub number: usize,
    pub fields: ai_search::Generation,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Preview {
    pub number: usize,
    pub image_id: Option<u64>,
    pub generation: Vec<(String, String)>,
    jpeg_base64: String,
}
impl Preview {
    pub(super) fn encode(still: SelectedStill) -> Result<Self> {
        let size = still.image.size(0);
        let (w, h) = (u32::from(size.width), u32::from(size.height));
        if w == 0 || h == 0 || w.max(h) > EDGE {
            return Err(BAD_IMAGE);
        }
        let pixels = still.image.as_bytes(0).ok_or(BAD_IMAGE)?;
        let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
        // GPUI uses BGRA. Flatten transparency onto the dark gallery background.
        for pixel in pixels.as_chunks::<4>().0 {
            let alpha = pixel[3] as u32;
            for &channel in pixel[..3].iter().rev() {
                rgb.push(((channel as u32 * alpha + 26 * (255 - alpha) + 127) / 255) as u8);
            }
        }
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 88)
            .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
            .map_err(|_| BAD_IMAGE)?;
        Ok(Self {
            number: still.number,
            image_id: still.image_id,
            generation: still
                .fields
                .into_iter()
                .map(|(key, value)| (key.into(), value))
                .collect(),
            jpeg_base64: STANDARD.encode(jpeg),
        })
    }
    pub(super) fn suffix(&self) -> String {
        match self.image_id {
            Some(id) => format!("-image-{id}"),
            None => format!("-preview-{}", self.number),
        }
    }
    pub(super) fn decode(&self) -> Option<Arc<gpui_kit::RenderImage>> {
        self.render(EDGE)
    }
    pub(super) fn thumbnail(&self) -> Option<Arc<gpui_kit::RenderImage>> {
        self.render(360)
    }
    fn render(&self, edge: u32) -> Option<Arc<gpui_kit::RenderImage>> {
        // Records are untrusted: use only the JPEG decoder, with limits before allocation.
        let bytes = STANDARD.decode(&self.jpeg_base64).ok()?;
        let mut reader =
            image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(EDGE);
        limits.max_image_height = Some(EDGE);
        limits.max_alloc = Some(32 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().ok()?;
        let rgb = if image.width().max(image.height()) > edge {
            image.thumbnail(edge, edge)
        } else {
            image
        }
        .into_rgba8();
        render_image_from_rgba(rgb.width(), rgb.height(), rgb.into_raw())
    }
    pub(super) fn add_rows(&self, rows: &mut Vec<MetaEntry>) {
        use MetaEntry::{Heading, Message, Row};
        rows.push(Heading(format!("Preview {}", self.number)));
        if let Some(id) = self.image_id {
            rows.push(Row("Image ID".into(), id.to_string()));
        }
        if self.generation.is_empty() {
            rows.push(Message(
                "No generation fields were available when saved.".into(),
            ));
        } else {
            rows.push(Heading("Generation".into()));
            rows.extend(
                self.generation
                    .iter()
                    .map(|(key, value)| Row(key.clone(), value.clone())),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_data_and_oversized_images_are_not_rendered() {
        let mut p = Preview {
            number: 1,
            image_id: None,
            generation: vec![],
            jpeg_base64: "not jpeg".into(),
        };
        assert!(p.decode().is_none());
        let mut jpeg = vec![];
        JpegEncoder::new(&mut jpeg)
            .encode(
                &vec![0; 3 * (EDGE as usize + 1)],
                EDGE + 1,
                1,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        p.jpeg_base64 = STANDARD.encode(jpeg);
        assert!(p.decode().is_none());
    }
}
