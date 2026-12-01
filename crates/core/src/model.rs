//! Typed models, bitflags, and enums for Koreanbots API v2.

use std::ops::{BitAnd, BitOr, BitOrAssign};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// Base URL of the Koreanbots website (bot/server/user pages).
pub const KOREANBOTS_SITE_BASE: &str = "https://koreanbots.dev";
/// Base URL of the Koreanbots asset CDN (avatars and server icons).
///
/// Verified against the official website: bot/user avatars are served from
/// `avatars/{id}/{hash}.webp` and server icons from `icons/{id}/{hash}.webp`, including
/// animated (`a_...`) hashes. The CDN redirects to Discord's CDN while keeping the extension.
pub const KOREANBOTS_CDN_BASE: &str = "https://cdn.koreanbots.dev";
/// Koreanbots vote cooldown in milliseconds (12 hours).
pub const VOTE_COOLDOWN_MS: i64 = 12 * 60 * 60 * 1_000;

fn cdn_asset_url(kind: &str, id: &str, hash: &str, size: Option<u16>) -> String {
    let mut url = format!("{KOREANBOTS_CDN_BASE}/{kind}/{id}/{hash}.webp");
    if let Some(size) = size {
        url.push_str(&format!("?size={size}"));
    }
    url
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.filter(|s| !s.is_empty())
}

fn discord_invite(code: &str) -> String {
    if code.starts_with("https://") || code.starts_with("http://") {
        code.to_owned()
    } else {
        format!("https://discord.com/invite/{code}")
    }
}

macro_rules! define_flags {
    ($name:ident, $doc:expr, $($(#[$meta:meta])* $flag:ident = $val:expr),+ $(,)?) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
        pub struct $name(pub u64);

        impl $name {
            $($(#[$meta])* pub const $flag: Self = Self($val);)+

            pub const fn empty() -> Self {
                Self(0)
            }

            pub const fn from_bits(bits: u64) -> Self {
                Self(bits)
            }

            pub const fn bits(self) -> u64 {
                self.0
            }

            pub const fn contains(self, other: Self) -> bool {
                (self.0 & other.0) == other.0
            }

            pub const fn is_empty(self) -> bool {
                self.0 == 0
            }
        }

        impl BitOr for $name {
            type Output = Self;
            fn bitor(self, rhs: Self) -> Self::Output {
                Self(self.0 | rhs.0)
            }
        }

        impl BitOrAssign for $name {
            fn bitor_assign(&mut self, rhs: Self) {
                self.0 |= rhs.0;
            }
        }

        impl BitAnd for $name {
            type Output = Self;
            fn bitand(self, rhs: Self) -> Self::Output {
                Self(self.0 & rhs.0)
            }
        }

        impl From<u64> for $name {
            fn from(value: u64) -> Self {
                Self(value)
            }
        }

        impl From<$name> for u64 {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_u64(self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Ok(Self(u64::deserialize(deserializer)?))
            }
        }
    };
}

define_flags!(
    UserFlags,
    "Koreanbots user badge flags.",
    GENERAL = 0,
    STAFF = 1 << 0,
    BUG_HUNTER = 1 << 1,
    BOT_REVIEWER = 1 << 2,
    PREMIUM = 1 << 3,
);

define_flags!(
    BotFlags,
    "Koreanbots bot badge flags.",
    GENERAL = 0,
    OFFICIAL = 1 << 0,
    /// Reserved bit not listed in the public Koreanbots API documentation (internal use).
    RESERVED = 1 << 1,
    TRUSTED = 1 << 2,
    PARTNERED = 1 << 3,
    VERIFIED = 1 << 4,
    PREMIUM = 1 << 5,
    HACKATHON = 1 << 6,
    /// Private bot bit not listed in the public API documentation (internal use).
    PRIVATE = 1 << 7,
);

define_flags!(
    ServerFlags,
    "Koreanbots server badge flags.",
    GENERAL = 0,
    OFFICIAL = 1 << 0,
    /// Reserved bit not listed in the public Koreanbots API documentation (internal use).
    RESERVED = 1 << 1,
    TRUSTED = 1 << 2,
    PARTNERED = 1 << 3,
    VERIFIED = 1 << 4,
    DISCORD_PARTNERED = 1 << 5,
);

fn default_none<T>() -> Option<T> {
    None
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// Standard Koreanbots API v2 JSON response wrapper.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ApiResponse<T> {
    pub code: u16,
    #[serde(default)]
    pub version: Option<u16>,
    #[serde(default = "default_none")]
    pub data: Option<T>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub errors: Option<Vec<String>>,
}

/// Paginated list returned by search and ranking endpoints.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PaginatedList<T> {
    #[serde(rename = "type")]
    pub kind: ListType,
    pub data: Vec<T>,
    #[serde(rename = "currentPage")]
    pub current_page: u32,
    #[serde(rename = "totalPage")]
    pub total_page: u32,
}

/// Classification of a [`PaginatedList`] response.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ListType {
    Vote,
    Trusted,
    New,
    Partnered,
    Category,
    Search,
    Unknown(String),
}

impl ListType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Vote => "VOTE",
            Self::Trusted => "TRUSTED",
            Self::New => "NEW",
            Self::Partnered => "PARTNERED",
            Self::Category => "CATEGORY",
            Self::Search => "SEARCH",
            Self::Unknown(s) => s,
        }
    }
}

impl Serialize for ListType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ListType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(match s.as_str() {
            "VOTE" => Self::Vote,
            "TRUSTED" => Self::Trusted,
            "NEW" => Self::New,
            "PARTNERED" => Self::Partnered,
            "CATEGORY" => Self::Category,
            "SEARCH" => Self::Search,
            _ => Self::Unknown(s),
        })
    }
}

/// Presence status of a Discord bot listed on Koreanbots.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BotStatus {
    Online,
    Idle,
    Dnd,
    Streaming,
    Offline,
    Unknown(String),
}

impl BotStatus {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Online => "online",
            Self::Idle => "idle",
            Self::Dnd => "dnd",
            Self::Streaming => "streaming",
            Self::Offline => "offline",
            Self::Unknown(s) => s,
        }
    }
}

impl Serialize for BotStatus {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for BotStatus {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(match s.as_str() {
            "online" => Self::Online,
            "idle" => Self::Idle,
            "dnd" => Self::Dnd,
            "streaming" => Self::Streaming,
            "offline" => Self::Offline,
            _ => Self::Unknown(s),
        })
    }
}

/// Moderation/listing state of a bot on Koreanbots.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BotState {
    Ok,
    Reported,
    Blocked,
    Archived,
    Private,
    Unknown(String),
}

impl BotState {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Ok => "ok",
            Self::Reported => "reported",
            Self::Blocked => "blocked",
            Self::Archived => "archived",
            Self::Private => "private",
            Self::Unknown(s) => s,
        }
    }
}

impl Serialize for BotState {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for BotState {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(match s.as_str() {
            "ok" => Self::Ok,
            "reported" => Self::Reported,
            "blocked" => Self::Blocked,
            "archived" => Self::Archived,
            "private" => Self::Private,
            _ => Self::Unknown(s),
        })
    }
}

/// Moderation/listing state of a Discord server on Koreanbots.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ServerState {
    Ok,
    Reported,
    Blocked,
    Unreachable,
    Unknown(String),
}

impl ServerState {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Ok => "ok",
            Self::Reported => "reported",
            Self::Blocked => "blocked",
            Self::Unreachable => "unreachable",
            Self::Unknown(s) => s,
        }
    }
}

impl Serialize for ServerState {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ServerState {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(match s.as_str() {
            "ok" => Self::Ok,
            "reported" => Self::Reported,
            "blocked" => Self::Blocked,
            "unreachable" => Self::Unreachable,
            _ => Self::Unknown(s),
        })
    }
}

/// Bot category tag on Koreanbots (with forward-compatible `Other` variant).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BotCategory {
    Management,
    Music,
    Stats,
    Game,
    Gambling,
    Logging,
    SlashCommands,
    WebDashboard,
    Meme,
    Leveling,
    Utility,
    Chat,
    Nsfw,
    Search,
    School,
    Covid19,
    Translation,
    Overwatch,
    LeagueOfLegends,
    Pubg,
    Minecraft,
    Other(String),
}

impl BotCategory {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Management => "관리",
            Self::Music => "뮤직",
            Self::Stats => "전적",
            Self::Game => "게임",
            Self::Gambling => "도박",
            Self::Logging => "로깅",
            Self::SlashCommands => "빗금 명령어",
            Self::WebDashboard => "웹 대시보드",
            Self::Meme => "밈",
            Self::Leveling => "레벨링",
            Self::Utility => "유틸리티",
            Self::Chat => "대화",
            Self::Nsfw => "NSFW",
            Self::Search => "검색",
            Self::School => "학교",
            Self::Covid19 => "코로나19",
            Self::Translation => "번역",
            Self::Overwatch => "오버워치",
            Self::LeagueOfLegends => "리그 오브 레전드",
            Self::Pubg => "배틀그라운드",
            Self::Minecraft => "마인크래프트",
            Self::Other(s) => s,
        }
    }
}

impl Serialize for BotCategory {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for BotCategory {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(match s.as_str() {
            "관리" => Self::Management,
            "뮤직" => Self::Music,
            "전적" => Self::Stats,
            "게임" => Self::Game,
            "도박" => Self::Gambling,
            "로깅" => Self::Logging,
            "빗금 명령어" => Self::SlashCommands,
            "웹 대시보드" => Self::WebDashboard,
            "밈" => Self::Meme,
            "레벨링" => Self::Leveling,
            "유틸리티" => Self::Utility,
            "대화" => Self::Chat,
            "NSFW" => Self::Nsfw,
            "검색" => Self::Search,
            "학교" => Self::School,
            "코로나19" => Self::Covid19,
            "번역" => Self::Translation,
            "오버워치" => Self::Overwatch,
            "리그 오브 레전드" => Self::LeagueOfLegends,
            "배틀그라운드" => Self::Pubg,
            "마인크래프트" => Self::Minecraft,
            _ => Self::Other(s),
        })
    }
}

/// Server category tag on Koreanbots (with forward-compatible `Other` variant).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ServerCategory {
    Community,
    ItAndScience,
    Bot,
    Social,
    Music,
    Education,
    Romance,
    Game,
    Overwatch,
    LeagueOfLegends,
    Pubg,
    Minecraft,
    Other(String),
}

impl ServerCategory {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Community => "커뮤니티",
            Self::ItAndScience => "IT & 과학",
            Self::Bot => "봇",
            Self::Social => "친목",
            Self::Music => "음악",
            Self::Education => "교육",
            Self::Romance => "연애",
            Self::Game => "게임",
            Self::Overwatch => "오버워치",
            Self::LeagueOfLegends => "리그 오브 레전드",
            Self::Pubg => "배틀그라운드",
            Self::Minecraft => "마인크래프트",
            Self::Other(s) => s,
        }
    }
}

impl Serialize for ServerCategory {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ServerCategory {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(match s.as_str() {
            "커뮤니티" => Self::Community,
            "IT & 과학" => Self::ItAndScience,
            "봇" => Self::Bot,
            "친목" => Self::Social,
            "음악" => Self::Music,
            "교육" => Self::Education,
            "연애" => Self::Romance,
            "게임" => Self::Game,
            "오버워치" => Self::Overwatch,
            "리그 오브 레전드" => Self::LeagueOfLegends,
            "배틀그라운드" => Self::Pubg,
            "마인크래프트" => Self::Minecraft,
            _ => Self::Other(s),
        })
    }
}

/// An owner entry that may be deserialized either as a Snowflake ID string or an expanded [`User`].
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum OwnerRef {
    Id(String),
    User(Box<User>),
}

impl OwnerRef {
    pub fn id(&self) -> &str {
        match self {
            Self::Id(id) => id,
            Self::User(u) => &u.id,
        }
    }
}

/// A bot entry that may be deserialized either as a Snowflake ID string or an expanded [`Bot`].
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum BotRef {
    Id(String),
    Bot(Box<Bot>),
}

impl BotRef {
    pub fn id(&self) -> &str {
        match self {
            Self::Id(id) => id,
            Self::Bot(b) => &b.id,
        }
    }
}

/// A server entry that may be deserialized either as a Snowflake ID string or an expanded [`Server`].
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ServerRef {
    Id(String),
    Server(Box<Server>),
}

impl ServerRef {
    pub fn id(&self) -> &str {
        match self {
            Self::Id(id) => id,
            Self::Server(s) => &s.id,
        }
    }
}

/// A Discord bot listed on Koreanbots.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Bot {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub owners: Vec<OwnerRef>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub flags: BotFlags,
    #[serde(default)]
    pub lib: Option<String>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub votes: u64,
    #[serde(default)]
    pub servers: Option<u64>,
    #[serde(default)]
    pub shards: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub intro: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub desc: String,
    #[serde(default)]
    pub web: Option<String>,
    #[serde(default)]
    pub git: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub discord: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub category: Vec<BotCategory>,
    #[serde(default)]
    pub vanity: Option<String>,
    #[serde(default)]
    pub bg: Option<String>,
    #[serde(default)]
    pub banner: Option<String>,
    #[serde(default)]
    pub status: Option<BotStatus>,
    #[serde(default)]
    pub state: Option<BotState>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub enforcements: Vec<String>,
    /// Forward-compatible catch-all for extra undocumented fields.
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

impl Bot {
    /// Returns the Koreanbots bot page URL, preferring the `vanity` slug when present.
    pub fn page_url(&self) -> String {
        let slug = non_empty(self.vanity.as_deref()).unwrap_or(&self.id);
        format!("{KOREANBOTS_SITE_BASE}/bots/{slug}")
    }

    /// Returns the bot avatar URL served from the Koreanbots CDN, if an avatar hash is present.
    ///
    /// Animated (`a_...`) and static hashes are both served as `.webp` by the CDN.
    pub fn avatar_url(&self) -> Option<String> {
        self.avatar
            .as_deref()
            .filter(|hash| !hash.is_empty())
            .map(|hash| cdn_asset_url("avatars", &self.id, hash, None))
    }

    /// Returns the bot avatar URL at a requested CDN size (e.g. `256`), if present.
    pub fn avatar_url_with_size(&self, size: u16) -> Option<String> {
        self.avatar
            .as_deref()
            .filter(|hash| !hash.is_empty())
            .map(|hash| cdn_asset_url("avatars", &self.id, hash, Some(size)))
    }

    /// Returns the Discord invite URL for the bot, if the API exposes an invite code.
    pub fn discord_invite_url(&self) -> Option<String> {
        non_empty(self.discord.as_deref()).map(discord_invite)
    }

    /// Returns the bot's website URL, if present.
    pub fn website_url(&self) -> Option<&str> {
        non_empty(self.web.as_deref())
    }

    /// Returns the bot's GitHub repository URL, if present.
    pub fn github_repository_url(&self) -> Option<&str> {
        non_empty(self.git.as_deref())
    }
}

/// A custom emoji belonging to a Discord server listed on Koreanbots.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ServerEmoji {
    pub id: String,
    pub name: String,
    pub url: String,
}

/// A Discord server listed on Koreanbots.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// Server owner — expanded [`User`] in `GET /v2/servers/{id}` or Snowflake string ID when
    /// nested inside `GET /v2/users/{id}`.
    #[serde(default)]
    pub owner: Option<OwnerRef>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub flags: ServerFlags,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub votes: u64,
    #[serde(default)]
    pub members: Option<u64>,
    #[serde(rename = "boostTier", default)]
    pub boost_tier: Option<u8>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub intro: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub desc: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub category: Vec<ServerCategory>,
    #[serde(default)]
    pub invite: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub emojis: Vec<ServerEmoji>,
    #[serde(default)]
    pub vanity: Option<String>,
    #[serde(default)]
    pub bg: Option<String>,
    #[serde(default)]
    pub banner: Option<String>,
    #[serde(default)]
    pub state: Option<ServerState>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub bots: Vec<BotRef>,
    /// Forward-compatible catch-all for extra undocumented fields.
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

impl Server {
    /// Returns the Koreanbots server page URL, preferring the `vanity` slug when present.
    pub fn page_url(&self) -> String {
        let slug = non_empty(self.vanity.as_deref()).unwrap_or(&self.id);
        format!("{KOREANBOTS_SITE_BASE}/servers/{slug}")
    }

    /// Returns the server icon URL served from the Koreanbots CDN, if an icon hash is present.
    ///
    /// Animated (`a_...`) and static hashes are both served as `.webp` by the CDN.
    pub fn icon_url(&self) -> Option<String> {
        self.icon
            .as_deref()
            .filter(|hash| !hash.is_empty())
            .map(|hash| cdn_asset_url("icons", &self.id, hash, None))
    }

    /// Returns the server icon URL at a requested CDN size (e.g. `256`), if present.
    pub fn icon_url_with_size(&self, size: u16) -> Option<String> {
        self.icon
            .as_deref()
            .filter(|hash| !hash.is_empty())
            .map(|hash| cdn_asset_url("icons", &self.id, hash, Some(size)))
    }

    /// Returns the Discord invite URL for the server (`invite` first, then `vanity`).
    pub fn invite_url(&self) -> Option<String> {
        non_empty(self.invite.as_deref())
            .or_else(|| non_empty(self.vanity.as_deref()))
            .map(discord_invite)
    }
}

/// A Koreanbots user profile.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct User {
    pub id: String,
    pub username: String,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(rename = "globalName", default)]
    pub global_name: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub github: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub flags: UserFlags,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub bots: Vec<BotRef>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub servers: Vec<ServerRef>,
    /// Forward-compatible catch-all for extra undocumented fields.
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

impl User {
    /// Returns the Koreanbots user page URL.
    pub fn page_url(&self) -> String {
        format!("{KOREANBOTS_SITE_BASE}/users/{}", self.id)
    }

    /// Returns the user avatar URL served from the Koreanbots CDN, if an avatar hash is present.
    ///
    /// Animated (`a_...`) and static hashes are both served as `.webp` by the CDN.
    pub fn avatar_url(&self) -> Option<String> {
        self.avatar
            .as_deref()
            .filter(|hash| !hash.is_empty())
            .map(|hash| cdn_asset_url("avatars", &self.id, hash, None))
    }

    /// Returns the user avatar URL at a requested CDN size (e.g. `256`), if present.
    pub fn avatar_url_with_size(&self, size: u16) -> Option<String> {
        self.avatar
            .as_deref()
            .filter(|hash| !hash.is_empty())
            .map(|hash| cdn_asset_url("avatars", &self.id, hash, Some(size)))
    }

    /// Returns the user's GitHub profile URL, if present.
    pub fn github_url(&self) -> Option<String> {
        non_empty(self.github.as_deref()).map(|name| format!("https://github.com/{name}"))
    }
}

/// Response returned by `GET /bots/{id}/vote` or `GET /servers/{id}/vote`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct VoteCheck {
    /// Whether the user has voted within the last 12 hours.
    pub voted: bool,
    /// UNIX epoch timestamp (milliseconds or 0 if never voted) of the last recorded vote.
    #[serde(rename = "lastVote", default)]
    pub last_vote: Option<i64>,
}

impl VoteCheck {
    /// Returns the UNIX-millisecond timestamp when the next vote becomes available.
    ///
    /// Returns `None` when the user has not voted in the current cooldown window (a vote is
    /// available immediately).
    pub fn next_vote_at_ms(&self) -> Option<i64> {
        if !self.voted {
            return None;
        }
        self.last_vote
            .filter(|last| *last > 0)
            .map(|last| last.saturating_add(VOTE_COOLDOWN_MS))
    }
}

/// Payload for `POST /v2/bots/{id}/stats`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub struct BotStatsUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub servers: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shards: Option<u64>,
}

impl BotStatsUpdate {
    /// Creates a stats update payload with server count only.
    pub fn servers(servers: u64) -> Self {
        Self {
            servers: Some(servers),
            shards: None,
        }
    }

    /// Creates a stats update payload with both server count and shard count.
    pub fn with_shards(servers: u64, shards: u64) -> Self {
        Self {
            servers: Some(servers),
            shards: Some(shards),
        }
    }

    /// Sets the shard count.
    pub fn shards(mut self, shards: u64) -> Self {
        self.shards = Some(shards);
        self
    }
}
