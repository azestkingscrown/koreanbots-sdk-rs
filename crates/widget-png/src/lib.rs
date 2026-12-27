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
use std::sync::{Arc, OnceLock};

use koreanbots_core::client::{Clock, HttpClient, KoreanbotsClient, KoreanbotsError, Sleeper};
use koreanbots_core::id::ResourceId;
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

/// Returns the process-wide system font database, loading it only once.
fn system_fonts() -> &'static Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    })
}

/// Rasterizes a Koreanbots SVG widget into PNG bytes scaled by `scale`.
pub fn svg_to_png_with_scale(svg: &str, scale: f32) -> Result<Vec<u8>, RasterError> {
    if !scale.is_finite() || !(MIN_SCALE..=MAX_SCALE).contains(&scale) {
        return Err(RasterError::InvalidSize { scale });
    }

    let options = usvg::Options {
        fontdb: system_fonts().clone(),
        ..usvg::Options::default()
    };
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

/// Fetches a bot widget SVG and rasterizes it to PNG.
///
/// The Koreanbots widget endpoint already applies [`WidgetOptions::scale`] to the SVG it returns,
/// so the SVG is rasterized at its native `1.0` scale to avoid scaling twice.
pub async fn fetch_bot_widget_png<H, S, K>(
    client: &KoreanbotsClient<H, S, K>,
    widget_type: BotWidgetType,
    bot_id: impl Into<ResourceId>,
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
    Ok(svg_to_png(&svg)?)
}

/// Fetches a server widget SVG and rasterizes it to PNG.
///
/// The Koreanbots widget endpoint already applies [`WidgetOptions::scale`] to the SVG it returns,
/// so the SVG is rasterized at its native `1.0` scale to avoid scaling twice.
pub async fn fetch_server_widget_png<H, S, K>(
    client: &KoreanbotsClient<H, S, K>,
    widget_type: ServerWidgetType,
    server_id: impl Into<ResourceId>,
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
    Ok(svg_to_png(&svg)?)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::num::NonZeroU64;
    use std::sync::Mutex;

    use koreanbots_core::client::{HttpHeaders, HttpRequest, HttpResponse};

    use super::*;

    #[derive(Clone, Default)]
    struct MockHttp {
        responses: Arc<Mutex<VecDeque<String>>>,
    }

    impl MockHttp {
        fn with_svg(svg: &str, count: usize) -> Self {
            let responses = (0..count).map(|_| svg.to_owned()).collect();
            Self {
                responses: Arc::new(Mutex::new(responses)),
            }
        }
    }

    impl HttpClient for MockHttp {
        type Error = std::io::Error;

        async fn execute(&self, _request: HttpRequest) -> Result<HttpResponse, Self::Error> {
            let body = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("queued mock response");
            Ok(HttpResponse {
                status: 200,
                headers: HttpHeaders::new(),
                body: body.into_bytes(),
            })
        }
    }

    fn block_on_ready<F: std::future::Future>(fut: F) -> F::Output {
        use std::task::{Context, Poll, Waker};
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        let mut pinned = std::pin::pin!(fut);
        match pinned.as_mut().poll(&mut cx) {
            Poll::Ready(val) => val,
            Poll::Pending => panic!("unexpected Poll::Pending"),
        }
    }

    fn png_dimensions(png: &[u8]) -> (u32, u32) {
        let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
        (width, height)
    }

    const SCALED_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="40"><rect width="200" height="40" fill="#5865f2"/></svg>"##;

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

    #[test]
    fn fetching_a_scaled_widget_does_not_scale_twice() {
        let client = KoreanbotsClient::new(MockHttp::with_svg(SCALED_SVG, 1));
        let options = WidgetOptions::default().scale(2.0).unwrap();
        let png = block_on_ready(fetch_bot_widget_png(
            &client,
            BotWidgetType::Votes,
            "1",
            options,
        ))
        .unwrap();
        assert_eq!(png_dimensions(&png), (200, 40));
    }

    #[test]
    fn widget_fetchers_accept_strings_u64_and_nonzero_ids() {
        let client = KoreanbotsClient::new(MockHttp::with_svg(SCALED_SVG, 3));
        let options = WidgetOptions::default();
        let nz = NonZeroU64::new(42).unwrap();

        let from_str = block_on_ready(fetch_server_widget_png(
            &client,
            ServerWidgetType::Votes,
            "vanity",
            options,
        ))
        .unwrap();
        let from_u64 = block_on_ready(fetch_server_widget_png(
            &client,
            ServerWidgetType::Votes,
            653534001742741552u64,
            options,
        ))
        .unwrap();
        let from_nonzero = block_on_ready(fetch_server_widget_png(
            &client,
            ServerWidgetType::Votes,
            nz,
            options,
        ))
        .unwrap();

        for png in [from_str, from_u64, from_nonzero] {
            assert_eq!(png_dimensions(&png), (200, 40));
        }
    }
}
