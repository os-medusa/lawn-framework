// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Linux file operations; paths retain their native Unix bytes.
#![cfg(target_os = "linux")]
mod linux;
pub mod listing;
pub mod operations;
pub mod trash;
pub mod url;
pub use url::{FilePath, FileSystemUrl, Url};

pub mod applications_folder;
pub mod mime;
pub mod model;
pub mod task;
pub mod thumbnails;
pub mod trash_monitor;
pub mod volume;
