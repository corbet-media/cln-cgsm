//! `cgsm`, media motion: a film made by code from a scene program through `ToolsPort`.
//!
//! An agent writes the scene (HTML, CSS, JavaScript); the rest is code here: planning ([`plan`]),
//! the sound ([`sound`]), measuring ([`measure`]), and quality checks ([`checks`]). No model is
//! called.

#![forbid(unsafe_code)]

pub mod cage;
pub mod checks;
pub mod commands;
pub mod generator;
pub mod measure;
pub mod plan;
pub mod process;
pub mod program;
pub mod rules;
pub mod sound;
pub mod style;
pub mod usual;

pub use cgs::{Refusal, Result};
