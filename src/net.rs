//! Which network connection this PC is using, according to Windows.

use crate::providers::process;
use serde::Deserialize;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Adapter {
    pub name: String,
    pub link_mbps: Option<f64>,
    pub wifi: bool,
}

// The connected adapter with the cheapest route to the internet.
const SCRIPT: &str = "Get-NetRoute -DestinationPrefix '0.0.0.0/0' | \
    Sort-Object { $_.RouteMetric + $_.InterfaceMetric } | \
    ForEach-Object { Get-NetAdapter -InterfaceIndex $_.InterfaceIndex -ErrorAction SilentlyContinue } | \
    Where-Object Status -eq 'Up' | Select-Object -First 1 Name,Speed,@{n='Medium';e={$_.PhysicalMediaType}} | \
    ConvertTo-Json -Compress";

pub async fn active_adapter() -> Option<Adapter> {
    let powershell = process::on_path("powershell.exe")?;
    let out = process::run(&powershell, &["-NoProfile", "-Command", SCRIPT], &[], Duration::from_secs(20)).await.ok()?;
    parse_adapter(&out.stdout)
}

pub fn parse_adapter(json: &str) -> Option<Adapter> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Raw {
        name: String,
        speed: Option<f64>,
        medium: Option<String>,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    Some(Adapter {
        wifi: raw.medium.is_some_and(|m| m.contains("802.11")),
        link_mbps: raw.speed.map(|bits| bits / 1e6),
        name: raw.name,
    })
}
