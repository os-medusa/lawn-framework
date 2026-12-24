// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

mod account_picture;
mod accounts_manager;
mod user_account;
pub use account_picture::*;
pub use accounts_manager::*;
pub use user_account::*;
pub const SERVICE: &str = "org.freedesktop.Accounts";
pub const PATH: &str = "/org/freedesktop/Accounts";
pub const USER_INTERFACE: &str = "org.freedesktop.Accounts.User";
const PREFIX: &str = "/org/freedesktop/Accounts/User";
