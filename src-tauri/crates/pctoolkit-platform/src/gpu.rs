use serde::Serialize;
use std::path::Path;
use std::time::Duration;

use crate::winget::run_hidden;
use crate::{PlatformError, PlatformResult};

/// The tool hangs when the graphics driver does.
const TIME_LIMIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuSample {
    pub name: String,
    pub utilization: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub temperature: f32,
}

pub fn sample_nvidia() -> PlatformResult<GpuSample> {
    let output = run_hidden(
        Path::new("nvidia-smi"),
        &[
            "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu",
            "--format=csv,noheader,nounits",
        ],
        TIME_LIMIT,
        &|| false,
        None,
    )
    .map_err(|failure| PlatformError::OperationFailed(format!("nvidiaSmi:{failure:?}")))?;
    if output.exit_code != Some(0) {
        return Err(PlatformError::OperationFailed("nvidia-smi failed".into()));
    }

    let line = output.stdout.lines().next().unwrap_or("").trim();
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 5 {
        return Err(PlatformError::OperationFailed(
            "unexpected nvidia-smi output".into(),
        ));
    }

    Ok(GpuSample {
        name: parts[0].to_string(),
        utilization: parts[1].parse().unwrap_or(0.0),
        memory_used: parts[2].parse::<u64>().unwrap_or(0) * 1024 * 1024,
        memory_total: parts[3].parse::<u64>().unwrap_or(0) * 1024 * 1024,
        temperature: parts[4].parse().unwrap_or(0.0),
    })
}
