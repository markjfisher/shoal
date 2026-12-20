#![forbid(unsafe_code)]
//! Offline processing core. Independent of the GUI, IPC and PipeWire.
pub mod dsp;
pub mod network;
pub mod plugins;
