//! Ergonomic Snowflake / resource identifier accepted by the Koreanbots client.
//!
//! [`ResourceId`] lets callers pass `&str`, `String`, `u64`, or `NonZeroU64` (as used by
//! `serenity`/`twilight`) to every client method without manual `.to_string()` conversions.

use std::fmt;
use std::num::NonZeroU64;
use std::ops::Deref;

/// A Koreanbots resource identifier (Discord Snowflake or vanity slug) in string form.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ResourceId(String);

impl ResourceId {
    /// Wraps any string-like value as a [`ResourceId`].
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Borrows the identifier as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the identifier and returns the owned string.
    pub fn into_string(self) -> String {
        self.0
    }
}

impl Deref for ResourceId {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<str> for ResourceId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for ResourceId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for ResourceId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&String> for ResourceId {
    fn from(value: &String) -> Self {
        Self(value.clone())
    }
}

impl From<u64> for ResourceId {
    fn from(value: u64) -> Self {
        Self(value.to_string())
    }
}

impl From<NonZeroU64> for ResourceId {
    fn from(value: NonZeroU64) -> Self {
        Self(value.get().to_string())
    }
}

impl From<&ResourceId> for ResourceId {
    fn from(value: &ResourceId) -> Self {
        value.clone()
    }
}

impl From<ResourceId> for String {
    fn from(value: ResourceId) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_strings_and_snowflakes() {
        assert_eq!(ResourceId::from("abc").as_str(), "abc");
        assert_eq!(ResourceId::from(String::from("abc")).as_str(), "abc");
        assert_eq!(ResourceId::from(&String::from("abc")).as_str(), "abc");
        assert_eq!(
            ResourceId::from(653534001742741552u64).as_str(),
            "653534001742741552"
        );
        let nz = NonZeroU64::new(42).unwrap();
        assert_eq!(ResourceId::from(nz).as_str(), "42");
        assert_eq!(ResourceId::from("abc").to_string(), "abc");
    }
}
