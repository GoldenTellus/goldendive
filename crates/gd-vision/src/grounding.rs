use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Convention {
    Norm1000,
    Norm1000Yx,
    Norm1,
    Pixels,
}

impl Convention {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "norm1000" => Some(Self::Norm1000),
            "norm1000yx" => Some(Self::Norm1000Yx),
            "norm1" => Some(Self::Norm1),
            "pixels" | "px" => Some(Self::Pixels),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Norm1000 => "norm1000",
            Self::Norm1000Yx => "norm1000yx",
            Self::Norm1 => "norm1",
            Self::Pixels => "pixels",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageSize {
    pub width: u32,
    pub height: u32,
}

/// Convert a model coordinate to frame pixels; out-of-frame points return None.
pub fn to_pixels(x: f64, y: f64, size: ImageSize, convention: Convention) -> Option<PixelPoint> {
    let w = f64::from(size.width);
    let h = f64::from(size.height);
    let (px, py) = match convention {
        Convention::Pixels => (x, y),
        Convention::Norm1000 => (x / 1000.0 * w, y / 1000.0 * h),
        Convention::Norm1000Yx => (y / 1000.0 * w, x / 1000.0 * h),
        Convention::Norm1 => (x * w, y * h),
    };
    if px.is_finite() && py.is_finite() && px >= 0.0 && py >= 0.0 && px <= w && py <= h {
        Some(PixelPoint { x: px, y: py })
    } else {
        None
    }
}

fn numbers(text: &str) -> Vec<f64> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        if bytes[i] == b'-' || bytes[i] == b'+' || bytes[i].is_ascii_digit() || bytes[i] == b'.' {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if let Ok(v) = text[start..i].parse::<f64>() {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn pair_from_value(value: &Value) -> Option<(f64, f64)> {
    match value {
        Value::Object(map) => {
            let x = map.get("x").and_then(Value::as_f64)?;
            let y = map.get("y").and_then(Value::as_f64)?;
            Some((x, y))
        }
        Value::Array(items) if items.len() == 2 => Some((items[0].as_f64()?, items[1].as_f64()?)),
        _ => None,
    }
}

/// Parse a coordinate answer from labelled JSON, x/y fields or the first two numbers.
pub fn parse_pair(text: &str, size: ImageSize, convention: Convention) -> Option<PixelPoint> {
    let trimmed = text.trim();
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        if let Some((x, y)) = pair_from_value(&value) {
            return to_pixels(x, y, size, convention);
        }
    }
    let nums = numbers(trimmed);
    if nums.len() >= 2 {
        to_pixels(nums[0], nums[1], size, convention)
    } else {
        None
    }
}

/// Parse multiple points from a JSON array or newline/semicolon separated pairs.
pub fn parse_pairs(text: &str, size: ImageSize, convention: Convention) -> Vec<PixelPoint> {
    let trimmed = text.trim();
    if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(trimmed) {
        return items
            .iter()
            .filter_map(pair_from_value)
            .filter_map(|(x, y)| to_pixels(x, y, size, convention))
            .collect();
    }
    text.split(['\n', ';'])
        .filter_map(|part| parse_pair(part, size, convention))
        .collect()
}

/// Parse a yes/no vision answer.
pub fn parse_yes(text: &str) -> Option<bool> {
    let n = text.trim().to_ascii_lowercase();
    let first = n
        .split(|c: char| !c.is_alphanumeric())
        .find(|s| !s.is_empty())
        .unwrap_or("");
    match first {
        "yes" | "true" | "y" | "1" | "是" | "对" | "可以" | "有" => Some(true),
        "no" | "false" | "n" | "0" | "否" | "不是" | "没有" | "无" => Some(false),
        _ => None,
    }
}

/// Extract PNG/JPEG image dimensions from headers.
pub fn image_size(bytes: &[u8]) -> Option<ImageSize> {
    if bytes.len() >= 24 && bytes[0..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        return Some(ImageSize { width, height });
    }
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2;
        while i + 3 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            i += 2;
            if marker == 0xD8 || marker == 0xD9 || marker == 0x01 || (0xD0..=0xD7).contains(&marker)
            {
                continue;
            }
            if marker == 0xDA {
                break;
            }
            if i + 2 > bytes.len() {
                break;
            }
            let len = usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
            if (0xC0..=0xCF).contains(&marker) && marker != 0xC4 && marker != 0xC8 && marker != 0xCC
            {
                if len >= 7 && i + 7 <= bytes.len() {
                    let height = u32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
                    let width = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                    return Some(ImageSize { width, height });
                }
                return None;
            }
            i += len;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: ImageSize = ImageSize {
        width: 1280,
        height: 800,
    };

    #[test]
    fn conventions_convert_and_reject_out_of_bounds() {
        assert_eq!(
            to_pixels(500.0, 500.0, SIZE, Convention::Norm1000),
            Some(PixelPoint { x: 640.0, y: 400.0 })
        );
        assert_eq!(
            to_pixels(250.0, 500.0, SIZE, Convention::Norm1000Yx),
            Some(PixelPoint { x: 640.0, y: 200.0 })
        );
        assert_eq!(
            to_pixels(0.5, 0.25, SIZE, Convention::Norm1),
            Some(PixelPoint { x: 640.0, y: 200.0 })
        );
        assert_eq!(
            to_pixels(10.0, 20.0, SIZE, Convention::Pixels),
            Some(PixelPoint { x: 10.0, y: 20.0 })
        );
        assert_eq!(to_pixels(2000.0, 2000.0, SIZE, Convention::Norm1000), None);
        assert_eq!(to_pixels(2000.0, 2000.0, SIZE, Convention::Pixels), None);
        assert_eq!(to_pixels(-1.0, 0.0, SIZE, Convention::Norm1), None);
    }

    #[test]
    fn parses_json_labelled_bare_and_multiple() {
        assert_eq!(
            parse_pair(r#"{"x":250,"y":500}"#, SIZE, Convention::Norm1000),
            Some(PixelPoint { x: 320.0, y: 400.0 })
        );
        assert_eq!(
            parse_pair("x=250, y=500", SIZE, Convention::Norm1000),
            Some(PixelPoint { x: 320.0, y: 400.0 })
        );
        assert_eq!(parse_pair("no point", SIZE, Convention::Norm1000), None);
        let many = parse_pairs(
            r#"[{"x":0,"y":0},{"x":1000,"y":1000}]"#,
            SIZE,
            Convention::Norm1000,
        );
        assert_eq!(
            many,
            vec![
                PixelPoint { x: 0.0, y: 0.0 },
                PixelPoint {
                    x: 1280.0,
                    y: 800.0
                }
            ]
        );
        let lines = parse_pairs("100 200\nnot a point\n300 400", SIZE, Convention::Pixels);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn yes_no_and_convention_names() {
        assert_eq!(parse_yes("Yes, the button is visible"), Some(true));
        assert_eq!(parse_yes("no"), Some(false));
        assert_eq!(parse_yes("是"), Some(true));
        assert_eq!(parse_yes("maybe"), None);
        assert_eq!(
            Convention::parse("Norm1000YX"),
            Some(Convention::Norm1000Yx)
        );
        assert_eq!(Convention::parse("bogus"), None);
    }

    #[test]
    fn image_size_png_and_jpeg() {
        let mut png = vec![0u8; 24];
        png[0..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        png[16..20].copy_from_slice(&1280u32.to_be_bytes());
        png[20..24].copy_from_slice(&800u32.to_be_bytes());
        assert_eq!(image_size(&png), Some(SIZE));
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x03, 0x20, 0x05, 0x00, 0xFF, 0xD9,
        ];
        assert_eq!(
            image_size(&jpeg),
            Some(ImageSize {
                width: 1280,
                height: 800
            })
        );
        assert_eq!(image_size(b"not an image"), None);
    }
}
