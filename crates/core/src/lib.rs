//! Core logic for Kitbag. No UI code lives here, so the GUI and CLI
//! (and any future frontend) share exactly the same tools.

pub mod disk;
pub mod files;
pub mod media;
pub mod net;
pub mod password;
pub mod platform;
pub mod report;
pub mod smart;
pub mod subnet;
pub mod system;
pub mod trace;
