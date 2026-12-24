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
