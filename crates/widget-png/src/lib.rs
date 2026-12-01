//! Opt-in SVG -> PNG rasterization for Koreanbots bot and server widgets.
//!
//! Discord embeds and attachments cannot render SVG directly, so fetching a widget as a PNG is
//! frequently required. This crate is intentionally separate from `koreanbots-core` so the pure,
//! runtime-independent, WASM-ready core keeps its tiny dependency footprint.
//!
//! ```no_run
//! let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"></svg>"#;
//! let png = koreanbots_widget_png::svg_to_png(svg).unwrap();
//! # let _ = png;
//! ```

#![forbid(unsafe_code)]

use std::fmt;

use koreanbots_core::client::{Clock, HttpClient, KoreanbotsClient, KoreanbotsError, Sleeper};
use koreanbots_core::widget::{BotWidgetType, ServerWidgetType, WidgetOptions};
use resvg::tiny_skia;
use resvg::usvg;

/// Minimum/maximum raster scale accepted by this crate (matches [`WidgetOptions`]).
pub const MIN_SCALE: f32 = 0.5;
/// Maximum raster scale accepted by this crate (matches [`WidgetOptions`]).
pub const MAX_SCALE: f32 = 3.0;

/// Errors produced while rasterizing an SVG widget.
#[derive(Debug, thiserror::Error)]
pub enum RasterError {
    #[error("failed to parse SVG widget: {0}")]
    Svg(String),
    #[error("widget size at scale {scale} is invalid or too large")]
    InvalidSize { scale: f32 },
    #[error("failed to encode PNG: {0}")]
    Encode(String),
}

/// Errors returned by the async widget fetchers.
#[derive(Debug, thiserror::Error)]
pub enum WidgetPngError<E: fmt::Display> {
    #[error(transparent)]
    Api(#[from] KoreanbotsError<E>),
    #[error(transparent)]
    Raster(#[from] RasterError),
}

/// Rasterizes a Koreanbots SVG widget into PNG bytes at the widget's native size.
pub fn svg_to_png(svg: &str) -> Result<Vec<u8>, RasterError> {
    svg_to_png_with_scale(svg, 1.0)
}

/// Rasterizes a Koreanbots SVG widget into PNG bytes scaled by `scale`.
pub fn svg_to_png_with_scale(svg: &str, scale: f32) -> Result<Vec<u8>, RasterError> {
    if !scale.is_finite() || !(MIN_SCALE..=MAX_SCALE).contains(&scale) {
        return Err(RasterError::InvalidSize { scale });
    }

    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    let tree =
        usvg::Tree::from_str(svg, &options).map_err(|err| RasterError::Svg(err.to_string()))?;

    let size = tree.size();
    let width = (size.width() * scale).ceil().max(1.0) as u32;
    let height = (size.height() * scale).ceil().max(1.0) as u32;

    let mut pixmap =
        tiny_skia::Pixmap::new(width, height).ok_or(RasterError::InvalidSize { scale })?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|err| RasterError::Encode(err.to_string()))
}

/// Fetches a bot widget SVG and rasterizes it to PNG using the widget's scale.
pub async fn fetch_bot_widget_png<H, S, K>(
    client: &KoreanbotsClient<H, S, K>,
    widget_type: BotWidgetType,
    bot_id: &str,
    options: WidgetOptions,
) -> Result<Vec<u8>, WidgetPngError<H::Error>>
where
    H: HttpClient,
    S: Sleeper,
    K: Clock,
{
    let svg = client
        .fetch_bot_widget_svg(widget_type, bot_id, options)
        .await?;
    Ok(svg_to_png_with_scale(&svg, options.scale)?)
}

/// Fetches a server widget SVG and rasterizes it to PNG using the widget's scale.
pub async fn fetch_server_widget_png<H, S, K>(
    client: &KoreanbotsClient<H, S, K>,
    widget_type: ServerWidgetType,
    server_id: &str,
    options: WidgetOptions,
) -> Result<Vec<u8>, WidgetPngError<H::Error>>
where
    H: HttpClient,
    S: Sleeper,
    K: Clock,
{
    let svg = client
        .fetch_server_widget_svg(widget_type, server_id, options)
        .await?;
    Ok(svg_to_png_with_scale(&svg, options.scale)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasterizes_a_simple_svg_to_png() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><rect width="32" height="16" fill="#ff0000"/></svg>"##;
        let png = svg_to_png(svg).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn invalid_scale_and_svg_are_rejected() {
        assert!(matches!(
            svg_to_png_with_scale("<svg/>", 0.1),
            Err(RasterError::InvalidSize { .. })
        ));
        assert!(matches!(svg_to_png("not an svg"), Err(RasterError::Svg(_))));
    }
}
