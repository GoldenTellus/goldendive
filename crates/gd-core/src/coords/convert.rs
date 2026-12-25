//! Coordinate-space conversion at the executor boundary (norm1000 -> frame pixels).
use crate::executor::{CoreError, CoreResult};
use crate::ir::CoordSpace;

use super::FrameDims;

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::new("invalid_args", message)
}

/// Convert one point to frame pixels, validating finiteness and bounds when dimensions are known.
pub fn point_to_px(
    x: f32,
    y: f32,
    space: CoordSpace,
    dims: Option<FrameDims>,
) -> CoreResult<(f32, f32)> {
    if !x.is_finite() || !y.is_finite() {
        return Err(invalid("point coordinates must be finite"));
    }
    let (px, py) = match space {
        CoordSpace::Px => (x, y),
        CoordSpace::Norm1000 => {
            let dims = dims.ok_or_else(|| {
                CoreError::new(
                    "stale_context",
                    "norm1000 target requires frame dimensions; capture/refresh a frame first",
                )
            })?;
            if !(0.0..=1000.0).contains(&x) || !(0.0..=1000.0).contains(&y) {
                return Err(invalid("norm1000 point must be within 0..=1000"));
            }
            (
                x * dims.width as f32 / 1000.0,
                y * dims.height as f32 / 1000.0,
            )
        }
    };
    if px < 0.0 || py < 0.0 {
        return Err(invalid("point coordinates must be non-negative"));
    }
    if let Some(dims) = dims {
        if px > dims.width as f32 || py > dims.height as f32 {
            return Err(invalid(format!(
                "point ({px}, {py}) is outside the {}x{} frame",
                dims.width, dims.height
            )));
        }
    }
    Ok((px, py))
}

/// Convert one region to frame pixels, validating positive size and bounds when dimensions are known.
pub fn region_to_px(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    space: CoordSpace,
    dims: Option<FrameDims>,
) -> CoreResult<(f32, f32, f32, f32)> {
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return Err(invalid(
            "region width and height must be positive finite numbers",
        ));
    }
    let (px, py, pw, ph) = match space {
        CoordSpace::Px => (x, y, w, h),
        CoordSpace::Norm1000 => {
            let dims = dims.ok_or_else(|| {
                CoreError::new(
                    "stale_context",
                    "norm1000 region requires frame dimensions; capture/refresh a frame first",
                )
            })?;
            if !(0.0..=1000.0).contains(&x)
                || !(0.0..=1000.0).contains(&y)
                || w > 1000.0
                || h > 1000.0
            {
                return Err(invalid("norm1000 region must be within 0..=1000"));
            }
            (
                x * dims.width as f32 / 1000.0,
                y * dims.height as f32 / 1000.0,
                w * dims.width as f32 / 1000.0,
                h * dims.height as f32 / 1000.0,
            )
        }
    };
    if px < 0.0 || py < 0.0 {
        return Err(invalid("region origin must be non-negative"));
    }
    if let Some(dims) = dims {
        if px + pw > dims.width as f32 + 0.01 || py + ph > dims.height as f32 + 0.01 {
            return Err(invalid(format!(
                "region ({px}, {py}, {pw}, {ph}) is outside the {}x{} frame",
                dims.width, dims.height
            )));
        }
    }
    Ok((px, py, pw, ph))
}
