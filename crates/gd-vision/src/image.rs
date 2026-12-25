//! Image format detection, bounds checking and base64 preparation.

use crate::base64::base64_encode;
use crate::provider::MAX_IMAGE_BYTES;
use crate::VisionError;

/// Detect `image/png` or `image/jpeg` from leading magic bytes.
pub fn detect_image_mime(image: &[u8]) -> Option<&'static str> {
    if image.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if image.len() >= 3 && image[0] == 0xFF && image[1] == 0xD8 && image[2] == 0xFF {
        return Some("image/jpeg");
    }
    None
}

pub(crate) struct PreparedImage {
    pub mime: &'static str,
    pub base64: String,
}

/// Validate an image and encode it for a provider request. Runs before any
/// network I/O so oversized or unsupported payloads never leave the process.
pub(crate) fn prepare_image(image: &[u8]) -> Result<PreparedImage, VisionError> {
    if image.is_empty() {
        return Err(VisionError::new("invalid_image", "image is empty"));
    }
    if image.len() > MAX_IMAGE_BYTES {
        return Err(VisionError::new(
            "image_too_large",
            format!("image exceeds {MAX_IMAGE_BYTES} bytes"),
        ));
    }
    let mime = detect_image_mime(image).ok_or_else(|| {
        VisionError::new(
            "unsupported_image",
            "only PNG and JPEG images are supported",
        )
    })?;
    Ok(PreparedImage {
        mime,
        base64: base64_encode(image),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_png_jpeg_and_rejects_others() {
        assert_eq!(
            detect_image_mime(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            Some("image/png")
        );
        assert_eq!(
            detect_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some("image/jpeg")
        );
        assert_eq!(detect_image_mime(b"GIF89a"), None);
        assert_eq!(detect_image_mime(&[0xFF, 0xD8]), None);
    }

    #[test]
    fn prepare_rejects_empty_unsupported_and_oversized() {
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let prepared = prepare_image(&png).unwrap();
        assert_eq!(prepared.mime, "image/png");
        assert_eq!(prepared.base64, "iVBORw0KGgo=");
        assert_eq!(prepare_image(b"").err().unwrap().code, "invalid_image");
        assert_eq!(
            prepare_image(b"hello").err().unwrap().code,
            "unsupported_image"
        );
        let oversized = vec![0u8; MAX_IMAGE_BYTES + 1];
        assert_eq!(
            prepare_image(&oversized).err().unwrap().code,
            "image_too_large"
        );
    }
}
