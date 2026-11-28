//! The one place that names the product.
//!
//! The name is tentative. Read it from here; never hardcode it in UI or code.

/// Name shown to the user (window title, menus, about).
pub const APP_NAME: &str = "Marktr";

/// Version of this build, from the workspace Cargo.toml.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Identifier for folders, URL schemes and bundle ids.
#[allow(dead_code)]
pub const APP_ID: &str = "marktr";
