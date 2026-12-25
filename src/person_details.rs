//! Profile-image normalization and human-readable person lifespan formatting.
use crate::vault::format::PersonDetails;
use chrono::{Datelike as _, Local, NaiveDate};
use image::imageops::FilterType;
use std::io::Cursor;

pub(crate) const MAX_PROFILE_INPUT_BYTES: usize = 20 * 1024 * 1024;
const PROFILE_SIZE: u32 = 256;

pub(crate) fn normalize_profile_image(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.is_empty() {
        return Err("Choose an image to use as the profile image.".into());
    }
    if bytes.len() > MAX_PROFILE_INPUT_BYTES {
        return Err("Profile images must be smaller than 20 MiB.".into());
    }
    let image = image::load_from_memory(bytes)
        .map_err(|_| "The selected profile image could not be decoded.".to_string())?;
    let (width, height) = (image.width(), image.height());
    let side = width.min(height);
    if side == 0 {
        return Err("The selected profile image is empty.".into());
    }
    let x = (width - side) / 2;
    let y = (height - side) / 2;
    let square = image.crop_imm(x, y, side, side).resize_exact(
        PROFILE_SIZE,
        PROFILE_SIZE,
        FilterType::Lanczos3,
    );
    let mut bytes = Cursor::new(Vec::new());
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85);
    square
        .write_with_encoder(encoder)
        .map_err(|_| "The profile image could not be encoded as a JPEG.".to_string())?;
    Ok(bytes.into_inner())
}

fn parse_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

fn display_date(value: &str) -> String {
    let Some(date) = parse_date(value) else {
        return value.to_string();
    };
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{} {} {}",
        date.day(),
        MONTHS[date.month0() as usize],
        date.year()
    )
}

pub(crate) fn age_years(details: &PersonDetails, today: NaiveDate) -> Option<u32> {
    let birth = parse_date(details.birth_date.as_deref()?)?;
    let end = details
        .death_date
        .as_deref()
        .and_then(parse_date)
        .unwrap_or(today);
    if end < birth {
        return None;
    }
    let mut years = end.year() - birth.year();
    if (end.month(), end.day()) < (birth.month(), birth.day()) {
        years -= 1;
    }
    Some(years.max(0) as u32)
}

pub(crate) fn lifespan_label(details: &PersonDetails, today: NaiveDate) -> Option<String> {
    let birth = details.birth_date.as_deref();
    let death = details.death_date.as_deref();
    if birth.is_none() && death.is_none() {
        return None;
    }
    let mut label = match (birth, death) {
        (Some(birth), Some(death)) => format!("{} – {}", display_date(birth), display_date(death)),
        (Some(birth), None) => format!("Born {}", display_date(birth)),
        (None, Some(death)) => format!("Died {}", display_date(death)),
        (None, None) => return None,
    };
    if let Some(age) = age_years(details, today) {
        label.push_str(&format!(
            " · {age} {}",
            if age == 1 { "year" } else { "years" }
        ));
    }
    Some(label)
}

pub(crate) fn today() -> NaiveDate {
    Local::now().date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    #[test]
    fn profile_images_are_center_cropped_and_encoded_as_jpeg() {
        let image = RgbaImage::from_pixel(640, 480, Rgba([20, 40, 60, 255]));
        let mut png = Cursor::new(Vec::new());
        image.write_to(&mut png, ImageFormat::Png).unwrap();
        let normalized = normalize_profile_image(&png.into_inner()).unwrap();
        assert_eq!(&normalized[..2], &[0xff, 0xd8]);
        let decoded = image::load_from_memory(&normalized).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (256, 256));
        assert!(normalize_profile_image(b"not an image").is_err());
    }

    #[test]
    fn lifespan_labels_include_human_dates_and_correct_ages() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        let details = PersonDetails {
            birth_date: Some("1990-01-02".into()),
            death_date: Some("2020-03-04".into()),
            profile_image: None,
        };
        assert_eq!(age_years(&details, today), Some(30));
        let label = lifespan_label(&details, today).unwrap();
        assert!(label.contains("2 Jan 1990"), "{label}");
        assert!(label.contains("4 Mar 2020"), "{label}");
        assert!(label.contains("30 years"), "{label}");

        let birthday_tomorrow = PersonDetails {
            birth_date: Some("2000-12-25".into()),
            ..PersonDetails::default()
        };
        assert_eq!(age_years(&birthday_tomorrow, today), Some(25));
        assert!(
            lifespan_label(&birthday_tomorrow, today)
                .unwrap()
                .contains("25 years")
        );
        assert_eq!(lifespan_label(&PersonDetails::default(), today), None);
    }
}
