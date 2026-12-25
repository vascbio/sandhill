//! The display dimensions belong to the output. Only the image and its
//! intrinsic dimensions are shared by outputs that use the same bytes.

use nsh_core::{element::ImageSrc, geometry::size, image::Natural, prelude::*};
use sandhill_daemon::outputs::ImageDisplaySize;
use sandhill_proto::PIXELS_KEY;
use serde_json::Value;

use crate::notebook::multiline;

/// Read dimensions without decoding pixels. Most plots are PNGs, so only
/// decode the start of their base64, or of a GIF's, to read the header.
pub(crate) fn intrinsic_size(mime: &str, data: &str) -> Option<Size<Points>> {
    let natural = match mime {
        "image/svg+xml" => Natural::of(data.as_bytes()),
        "image/png" | "image/gif" => {
            let header: String = data
                .chars()
                .filter(|c| !c.is_whitespace())
                .take(64)
                .collect();
            let bytes = sandhill_proto::decode_base64(&header).ok()?;
            Natural::of(&bytes)
        }
        _ => Natural::of(&sandhill_proto::decode_base64(data).ok()?),
    }?;
    Some(natural.points(1.0))
}

/// How tall an output's picture will be drawn, before it is there: `value`
/// is the picture, or what stands for one the daemon keeps, which says its
/// size in pixels.
pub(crate) fn height(mime: &str, value: &Value, display: ImageDisplaySize) -> f32 {
    let kept = value.get(PIXELS_KEY).and_then(|pixels| {
        let number = |at: usize| pixels[at].as_u64().filter(|n| *n > 0);
        Some(size(px(number(0)? as f32), px(number(1)? as f32)))
    });
    let intrinsic = kept.or_else(|| intrinsic_size(mime, &multiline(value)));
    let display = display_size(display, intrinsic);
    let width = display.width.0.min(crate::look::PLOT_MAX_WIDTH);
    width * display.height.0 / display.width.0
}

fn display_size(display: ImageDisplaySize, intrinsic: Option<Size<Points>>) -> Size<Points> {
    let natural = intrinsic.unwrap_or_else(|| size(px(600.0), px(400.0)));
    let ratio = natural.width / natural.height;
    let (width, height) = match (display.width, display.height) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w / ratio),
        (None, Some(h)) => (h * ratio, h),
        (None, None) => return natural,
    };
    if (width / height).is_normal() {
        size(px(width), px(height))
    } else {
        natural
    }
}

pub(crate) fn render(
    url: String,
    display: ImageDisplaySize,
    intrinsic: Option<Size<Points>>,
    max_height: Option<f32>,
) -> View {
    let display = display_size(display, intrinsic);
    let ratio = display.width / display.height;
    let mut max_width = display.width.0.min(crate::look::PLOT_MAX_WIDTH);
    if let Some(height) = max_height {
        max_width = max_width.min(height * ratio);
    }
    // Clamp the parent first, so the image gets its height from the width
    // it actually has. Clamping the image itself can leave its old height.
    view().w_full().max_w(px(max_width)).child(
        image(ImageSrc::from(url).size(display))
            .w_full()
            .aspect_ratio(ratio)
            .object_fit(ResizeMode::Contain)
            .test_id("plot"),
    )
}
