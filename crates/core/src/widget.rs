//! SVG widget URL builders for Koreanbots.
//!
//! CDN avatar/icon helpers live on the models instead: [`crate::model::Bot::avatar_url`],
//! [`crate::model::Server::icon_url`], and [`crate::model::User::avatar_url`].

use std::fmt::Write as _;

/// Available SVG widget types for a Discord bot on Koreanbots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BotWidgetType {
    Votes,
    Servers,
    Status,
}

impl BotWidgetType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Votes => "votes",
            Self::Servers => "servers",
            Self::Status => "status",
        }
    }
}

/// Available SVG widget types for a Discord server on Koreanbots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServerWidgetType {
    Votes,
    Members,
    Boost,
}

impl ServerWidgetType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Votes => "votes",
            Self::Members => "members",
            Self::Boost => "boost",
        }
    }
}

/// Rendering style of a Koreanbots SVG badge widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WidgetStyle {
    #[default]
    Flat,
    Classic,
}

impl WidgetStyle {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Classic => "classic",
        }
    }
}

/// Error returned when widget options or IDs are invalid.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WidgetError {
    #[error("invalid snowflake or resource id for widget URL")]
    InvalidId,
    #[error("widget scale must be finite and within 0.5..=3.0 (got {0})")]
    InvalidScale(f32),
}

/// Query options for Koreanbots SVG widgets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WidgetOptions {
    pub style: WidgetStyle,
    pub scale: f32,
    pub icon: bool,
}

impl Default for WidgetOptions {
    fn default() -> Self {
        Self {
            style: WidgetStyle::Flat,
            scale: 1.0,
            icon: true,
        }
    }
}

impl WidgetOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn style(mut self, style: WidgetStyle) -> Self {
        self.style = style;
        self
    }

    pub fn scale(mut self, scale: f32) -> Result<Self, WidgetError> {
        if !scale.is_finite() || !(0.5..=3.0).contains(&scale) {
            return Err(WidgetError::InvalidScale(scale));
        }
        self.scale = scale;
        Ok(self)
    }

    pub fn icon(mut self, icon: bool) -> Self {
        self.icon = icon;
        self
    }

    pub fn validate(&self) -> Result<(), WidgetError> {
        if !self.scale.is_finite() || !(0.5..=3.0).contains(&self.scale) {
            return Err(WidgetError::InvalidScale(self.scale));
        }
        Ok(())
    }
}

fn validate_id(id: &str) -> Result<(), WidgetError> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(WidgetError::InvalidId);
    }
    Ok(())
}

/// Builds a bot SVG widget URL (e.g., `https://koreanbots.dev/api/widget/bots/votes/{id}.svg`).
pub fn bot_widget_url(
    base_api_url: &str,
    widget_type: BotWidgetType,
    bot_id: &str,
    options: WidgetOptions,
) -> Result<String, WidgetError> {
    validate_id(bot_id)?;
    options.validate()?;
    let base = base_api_url.trim_end_matches('/');
    let mut out = format!("{base}/widget/bots/{}/{bot_id}.svg", widget_type.as_str());
    append_widget_query(&mut out, options);
    Ok(out)
}

/// Builds a server SVG widget URL (e.g., `https://koreanbots.dev/api/widget/servers/votes/{id}.svg`).
pub fn server_widget_url(
    base_api_url: &str,
    widget_type: ServerWidgetType,
    server_id: &str,
    options: WidgetOptions,
) -> Result<String, WidgetError> {
    validate_id(server_id)?;
    options.validate()?;
    let base = base_api_url.trim_end_matches('/');
    let mut out = format!(
        "{base}/widget/servers/{}/{server_id}.svg",
        widget_type.as_str()
    );
    append_widget_query(&mut out, options);
    Ok(out)
}

fn append_widget_query(url: &mut String, options: WidgetOptions) {
    let _ = write!(
        url,
        "?style={}&scale={}&icon={}",
        options.style.as_str(),
        options.scale,
        options.icon
    );
}
