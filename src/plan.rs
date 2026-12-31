//! Tool-agnostic motion plan and result exchanged between `cgsm` and any `motion.film` tool
//! through `cgs::tools::ToolsPort`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::program::ProgramFile;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanMode {
    Check,
    Stills,
    Render,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    Draft,
    Delivery,
}

/// A finding returned by the rendering tool's scene check.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub area: String,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<f64>,
}

/// Self-contained plan serialized as `plan.json` for `cgs<letter>-<tool> build`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionPlan {
    pub mode: PlanMode,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub seconds: f64,
    pub cadence_step: u32,
    pub quality: Quality,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<f64>,
    pub files: BTreeMap<String, ProgramFile>,
    #[serde(default)]
    pub words: Map<String, Value>,
    #[serde(default)]
    pub design: Value,
    #[serde(default)]
    pub design_js: String,
}

/// Descriptor written by the tool as `out/result.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionToolResult {
    #[serde(default)]
    pub page: Vec<Problem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub film_path: Option<String>,
    #[serde(default)]
    pub stills: Vec<String>,
}
