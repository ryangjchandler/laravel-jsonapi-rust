//! How [`JsonApi`](crate::JsonApi) responses are shaped and encoded.
//!
//! Every response starts from the default [`Format`], which is plain JSON:API until you change
//! it. Set it once when the application starts, with [`Api::format`](crate::Api::format) or
//! [`set_default`], and override it per response with [`JsonApi::format`](crate::JsonApi::format)
//! or one of its shortcuts, such as [`JsonApi::included_last`](crate::JsonApi::included_last).
//!
//! ```no_run
//! use laravel_jsonapi::Format;
//!
//! // Answer byte for byte like a Laravel PHP API built with timacdonald/json-api.
//! laravel_jsonapi::format::set_default(Format::php());
//! ```

use std::sync::atomic::{AtomicU8, Ordering};

use crate::encoding::Encoding;

/// How a response is shaped and encoded.
///
/// [`Format::new`] is the JSON:API specification's shape with `serde_json`'s encoding.
/// [`Format::php`] matches a Laravel PHP API built with timacdonald/json-api. Each setting can be
/// turned on or off from either:
///
/// ```
/// use laravel_jsonapi::Format;
///
/// let format = Format::php().sparse_fields_attributes_only(false);
/// # assert!(format != Format::php());
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[must_use]
pub struct Format {
    pub(crate) encoding: Encoding,
    pub(crate) id_before_type: bool,
    pub(crate) included_last: bool,
    pub(crate) empty_links_as_array: bool,
    pub(crate) sparse_fields_attributes_only: bool,
}

impl Format {
    /// The JSON:API specification's shape, written by `serde_json`.
    pub const fn new() -> Self {
        Self {
            encoding: Encoding::Standard,
            id_before_type: false,
            included_last: false,
            empty_links_as_array: false,
            sparse_fields_attributes_only: false,
        }
    }

    /// The output of a Laravel PHP API built with timacdonald/json-api: PHP's encoding, and every
    /// setting below turned on.
    pub const fn php() -> Self {
        Self {
            encoding: Encoding::Php,
            id_before_type: true,
            included_last: true,
            empty_links_as_array: true,
            sparse_fields_attributes_only: true,
        }
    }

    /// How the JSON is written.
    pub const fn encoding(mut self, encoding: Encoding) -> Self {
        self.encoding = encoding;
        self
    }

    /// Writes each resource object's `id` before its `type`, in `data` and `included`.
    pub const fn id_before_type(mut self, on: bool) -> Self {
        self.id_before_type = on;
        self
    }

    /// Writes `included` after `links` and `meta` instead of right after `data`.
    pub const fn included_last(mut self, on: bool) -> Self {
        self.included_last = on;
        self
    }

    /// Writes empty top-level `links` that a document keeps, such as a `CursorPage`'s without
    /// cursors, as `[]` instead of `{}`, as PHP encodes an empty array. The OpenAPI document still
    /// describes `links` as an object.
    pub const fn empty_links_as_array(mut self, on: bool) -> Self {
        self.empty_links_as_array = on;
        self
    }

    /// Applies `fields[type]` to attributes only, so every relationship stays in the resource
    /// object. Without it, as the JSON:API specification says, `fields[type]` also leaves out the
    /// relationships it doesn't list.
    pub const fn sparse_fields_attributes_only(mut self, on: bool) -> Self {
        self.sparse_fields_attributes_only = on;
        self
    }

    const fn to_bits(self) -> u8 {
        (matches!(self.encoding, Encoding::Php) as u8)
            | (self.id_before_type as u8) << 1
            | (self.included_last as u8) << 2
            | (self.empty_links_as_array as u8) << 3
            | (self.sparse_fields_attributes_only as u8) << 4
    }

    const fn from_bits(bits: u8) -> Self {
        Self {
            encoding: if bits & 1 == 0 {
                Encoding::Standard
            } else {
                Encoding::Php
            },
            id_before_type: bits & 1 << 1 != 0,
            included_last: bits & 1 << 2 != 0,
            empty_links_as_array: bits & 1 << 3 != 0,
            sparse_fields_attributes_only: bits & 1 << 4 != 0,
        }
    }
}

static DEFAULT: AtomicU8 = AtomicU8::new(Format::new().to_bits());

/// Sets the format every response starts from. Call it once when the application starts, or use
/// [`Api::format`](crate::Api::format), which calls it when the provider registers.
pub fn set_default(format: Format) {
    DEFAULT.store(format.to_bits(), Ordering::Relaxed);
}

/// The format every response starts from.
pub fn default() -> Format {
    Format::from_bits(DEFAULT.load(Ordering::Relaxed))
}

/// Sets only the default's encoding, for [`encoding::set_default`](crate::encoding::set_default).
pub(crate) fn set_default_encoding(encoding: Encoding) {
    match encoding {
        Encoding::Php => DEFAULT.fetch_or(1, Ordering::Relaxed),
        Encoding::Standard => DEFAULT.fetch_and(!1, Ordering::Relaxed),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_survives_the_default() {
        let formats = [
            Format::new(),
            Format::php(),
            Format::new().encoding(Encoding::Php),
            Format::new().id_before_type(true),
            Format::new().included_last(true),
            Format::new().empty_links_as_array(true),
            Format::new().sparse_fields_attributes_only(true),
            Format::php().included_last(false),
        ];
        for format in formats {
            assert_eq!(Format::from_bits(format.to_bits()), format);
        }
    }
}
