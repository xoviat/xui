//! Platform-specific extensions: the deliberate escape hatches
//! that do not belong on the portable API.
//!
//! The rule (REVIEW: a Windows-native extension inspired by
//! native-windows-gui): integrate at small, stable seams —
//! never copy NWG's flags, `NoHandle` state or handle types
//! into the common API, and never pull a competing windowing
//! stack in. Portable code keeps using `Widget`; platform code
//! reaches for the module that matches its target.

#[cfg(target_os = "windows")]
pub mod windows;
