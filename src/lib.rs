pub mod cli;
pub mod commands;
pub mod diff_util;
pub mod error;
pub mod i18n;
pub mod ignore_walk;
pub mod model;
pub mod remote;
pub mod storage;

/// Default SBORKA platform URL used by `login`, `doctor`, and `open`.
pub const DEFAULT_SERVER_URL: &str = "https://sborka-iota.vercel.app";
