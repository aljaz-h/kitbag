//! Core logic for Kitbag. No UI code lives here, so the GUI and CLI
//! (and any future frontend) share exactly the same tools.

pub mod battery;
pub mod crash;
pub mod disk;
pub mod eventlog;
pub mod files;
pub mod hardware;
pub mod media;
pub mod listen;
pub mod net;
pub mod password;
pub mod platform;
pub mod publicip;
pub mod repair;
pub mod report;
pub mod services;
pub mod smart;
pub mod startup;
pub mod subnet;
pub mod system;
pub mod temps;
pub mod trace;
pub mod wifi;
pub mod accounts;
pub mod devices;
pub mod ping;
pub mod printers;
pub mod security;
pub mod software;
pub mod timefmt;
pub mod export;
pub mod hosts;
pub mod lan;
pub mod tasks;
pub mod healthreport;
pub mod settings;
