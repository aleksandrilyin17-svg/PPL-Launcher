//! Shared native Rust core library for PPL Launcher.
//!
//! - Default features (`default = []`): 100% `std`-only zero-crate kernels used by `ppl_core_dll` (`ppl_core.dll`).
//! - `launcher` feature: Full in-process launcher backend (DPAPI multi-account OAuth, WinHTTP, `.mrpack`,
//!   Java 25/MC 26.3 runtime provisioner, GameLauncher, cosmetics/advent, `.bbmodel`, auto-updater,
//!   PC optimizer, Discord RPC, and headless 11/11 self-test suite).

pub mod config_tune;
pub mod crypto;
pub mod discord_ipc;
pub mod fireworks;
pub mod fs_scan;
pub mod mc_accel;
pub mod physics;
pub mod ringbuf;
pub mod slp;
pub mod sysinfo;
pub mod uuid_util;
pub mod voxel;
pub mod vulkan_probe;

#[cfg(feature = "launcher")]
pub mod lang;
#[cfg(feature = "launcher")]
pub mod win32_util;
#[cfg(feature = "launcher")]
pub mod winhttp;
#[cfg(feature = "launcher")]
pub mod holiday;
#[cfg(feature = "launcher")]
pub mod config;
#[cfg(feature = "launcher")]
pub mod bootstrap;
#[cfg(feature = "launcher")]
pub mod auth;
#[cfg(feature = "launcher")]
pub mod pepeland;
#[cfg(feature = "launcher")]
pub mod pack;
#[cfg(feature = "launcher")]
pub mod runtime;
#[cfg(feature = "launcher")]
pub mod launcher;
#[cfg(feature = "launcher")]
pub mod cosmetics;
#[cfg(feature = "launcher")]
pub mod screenshots;
#[cfg(feature = "launcher")]
pub mod schematics;
#[cfg(feature = "launcher")]
pub mod bbmodel;
#[cfg(feature = "launcher")]
pub mod updater;
#[cfg(feature = "launcher")]
pub mod optimizer;
#[cfg(feature = "launcher")]
pub mod discord_rpc;
#[cfg(feature = "launcher")]
pub mod selftest;
