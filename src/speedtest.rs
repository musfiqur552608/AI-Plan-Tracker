//! Internet speed, two ways: the line itself on OVH's nearest public test server, the one
//! proof.ovh.net picks, and the way Claude and ChatGPT come on Cloudflare's measurement servers.

use crate::{db::SpeedResult, net};
use futures_util::StreamExt;
use jiff::Timestamp;
use reqwest::{Body, Client, StatusCode, header::{CONTENT_LENGTH, CONTENT_TYPE}};
use serde::Serialize;
use std::{
    net::{SocketAddr, TcpStream},
    sync::{Arc, atomic::{AtomicU64, Ordering}},
    time::{Duration, Instant},
};
use tokio::{net::lookup_host, sync::mpsc, task::{JoinSet, spawn_blocking}};

const CLOUDFLARE: &str = "speed.cloudflare.com";
const HTTPS: u16 = 443;
const DOWN: &str = "https://speed.cloudflare.com/__down";
const UP: &str = "https://speed.cloudflare.com/__up";
/// The servers proof.ovh.net lists. Each offers test files to download and takes uploads it throws away.
pub const OVH: [&str; 13] = [
    "bom1-ynm1.speedtest.network.ovh.net",
    "sin1-sgp.speedtest.network.ovh.net",
    "syd1-sy2.speedtest.network.ovh.net",
    "lil1-rbx.speedtest.network.ovh.net",
    "lil2-gra.speedtest.network.ovh.net",
    "sxb1-sbg.speedtest.network.ovh.net",
    "lon1-eri.speedtest.network.ovh.net",
    "par3-cch.speedtest.network.ovh.net",
    "par3-ieb.speedtest.network.ovh.net",
    "par3-mr9.speedtest.network.ovh.net",
    "ymq1-bhs.speedtest.network.ovh.net",
    "pdx1-hil.speedtest.network.ovh.net",
    "was1-vin.speedtest.network.ovh.net",
];
/// A server that has not answered three times in this long is too far to matter.
const PROBE_LIMIT: Duration = Duration::from_secs(2);
const CONNECTIONS: usize = 6;
const PINGS: usize = 20;
const PING_GAP: Duration = Duration::from_millis(100);
const GIVE_UP: Duration = Duration::from_secs(8);
const PHASE: Duration = Duration::from_secs(10);
const WARMUP: f64 = 2.0;
const SAMPLE: Duration = Duration::from_millis(200);
const REQUEST_BYTES: usize = 25_000_000;
const CHUNK: &[u8] = &[0x5a; 64 * 1024];
/// Whole chunks, so the size sent up front is exactly what follows.
pub const UPLOAD_BYTES: usize = REQUEST_BYTES / CHUNK.len() * CHUNK.len();
/// Four parts of ten seconds at 100 Mbps, rounded up.
pub const MB_PER_RUN: u32 = 500;
/// The progress bar: the ping, then four equal parts, OVH both ways and Cloudflare both ways.
const PING_SHARE: f64 = 0.08;
const PART: f64 = 0.23;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Ping,
    Download,
    Upload,
    /// Cloudflare, beside a test on OVH.
    AiDownload,
    AiUpload,
}

impl Stage {
    fn upload(self) -> bool {
        matches!(self, Stage::Upload | Stage::AiUpload)
    }
}

pub enum Server {
    /// One of `OVH`.
    Ovh(String),
    Cloudflare,
}

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub stage: Stage,
    pub value: f64,
    /// 0 to 1 across the whole test.
    pub done: f64,
}

/// OVH's 1 GiB file outlasts a phase; Cloudflare sends what it is asked for.
pub fn request_url(server: &Server, stage: Stage) -> String {
    match server {
        Server::Ovh(host) if stage.upload() => format!("https://{host}/speedtest/upload"),
        Server::Ovh(host) => format!("https://{host}/files/1Gb.dat"),
        Server::Cloudflare if stage.upload() => UP.into(),
        Server::Cloudflare => format!("{DOWN}?bytes={REQUEST_BYTES}"),
    }
}

/// The quickest to answer, as proof.ovh.net picks; none when nobody answered.
pub fn nearest(times: &[(String, Option<f64>)]) -> Option<String> {
    times.iter().filter_map(|(host, ms)| Some((host, (*ms)?))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(host, _)| host.clone())
}

/// Names with both kinds of address come back IPv6 first, and this PC may have no IPv6 route.
pub fn prefer_ipv4(addresses: impl IntoIterator<Item = SocketAddr>) -> Option<SocketAddr> {
    let all: Vec<SocketAddr> = addresses.into_iter().collect();
    all.iter().find(|a| a.is_ipv4()).or(all.first()).copied()
}

/// Said beside a test that could not reach OVH.
pub fn fallback_note(result: &SpeedResult) -> Option<&'static str> {
    (!result.line).then_some("OVH-এর সার্ভারে মাপা যায়নি, তাই Cloudflare-এর ফল দেখাচ্ছে। একটু পরে আবার মেপে দেখো।")
}

/// Average speed after the warm-up, from (seconds, total bytes) samples.
pub fn steady_mbps(samples: &[(f64, u64)], warmup: f64) -> Option<f64> {
    let (t0, b0) = *samples.iter().find(|(t, _)| *t >= warmup)?;
    let (t1, b1) = *samples.last()?;
    (t1 > t0).then(|| (b1 - b0) as f64 * 8.0 / 1e6 / (t1 - t0))
}

pub fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    match sorted.len() {
        0 => None,
        n if n % 2 == 1 => Some(sorted[mid]),
        _ => Some((sorted[mid - 1] + sorted[mid]) / 2.0),
    }
}

pub fn jitter(values: &[f64]) -> f64 {
    let changes: Vec<f64> = values.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    if changes.is_empty() { 0.0 } else { changes.iter().sum::<f64>() / changes.len() as f64 }
}

/// Protocol overhead takes about 5%, so 85% and up means the cable is the ceiling.
pub fn near_link_limit(down: f64, up: f64, link_mbps: Option<f64>) -> bool {
    link_mbps.is_some_and(|link| down.max(up) >= link * 0.85)
}

/// Bytes are counted when they reach the send buffer, so a burst can look faster than the cable.
pub fn within_link(mbps: f64, link_mbps: Option<f64>) -> f64 {
    link_mbps.map_or(mbps, |link| mbps.min(link))
}

pub async fn run(progress: mpsc::Sender<Progress>) -> Result<SpeedResult, String> {
    let client = Client::builder().connect_timeout(GIVE_UP).build().map_err(|e| e.to_string())?;
    let adapter = net::active_adapter().await;
    let link_mbps = adapter.as_ref().and_then(|a| a.link_mbps);
    let ovh = nearest_ovh().await;
    let pings = ping(ovh.as_deref().unwrap_or(CLOUDFLARE), &progress).await?;

    let measure = |server: Server, stage: Stage, part: usize| {
        let (client, progress) = (client.clone(), progress.clone());
        async move { transfer(&client, &server, stage, link_mbps, &progress, part).await }
    };
    let line_speed = match ovh {
        Some(host) => {
            let down = measure(Server::Ovh(host.clone()), Stage::Download, 0).await;
            let up = measure(Server::Ovh(host), Stage::Upload, 1).await;
            down.ok().zip(up.ok())
        }
        None => None,
    };
    // Cloudflare is the way Claude and ChatGPT come; without OVH it is the test itself.
    let (down_mbps, up_mbps, ai_down_mbps, ai_up_mbps) = match line_speed {
        Some((down, up)) => {
            let ai_down = measure(Server::Cloudflare, Stage::AiDownload, 2).await.ok();
            let ai_up = measure(Server::Cloudflare, Stage::AiUpload, 3).await.ok();
            (down, up, ai_down, ai_up)
        }
        None => {
            let down = measure(Server::Cloudflare, Stage::Download, 2).await?;
            let up = measure(Server::Cloudflare, Stage::Upload, 3).await?;
            (down, up, None, None)
        }
    };
    Ok(SpeedResult {
        taken_at: Timestamp::now(),
        down_mbps,
        up_mbps,
        ping_ms: median(&pings).unwrap_or_default(),
        jitter_ms: jitter(&pings),
        link_mbps,
        adapter: adapter.map_or_else(|| "অজানা সংযোগ".into(), |a| a.name),
        line: line_speed.is_some(),
        ai_down_mbps,
        ai_up_mbps,
    })
}

/// Three connections to every server at once; the quickest answer wins.
async fn nearest_ovh() -> Option<String> {
    let mut probes = JoinSet::new();
    for host in OVH {
        probes.spawn(async move {
            let quickest = async {
                let address = address_of(host).await.ok()?;
                let mut best: Option<f64> = None;
                for _ in 0..3 {
                    if let Ok(ms) = round_trip(address).await {
                        best = Some(best.map_or(ms, |b| b.min(ms)));
                    }
                }
                best
            };
            (host.to_string(), tokio::time::timeout(PROBE_LIMIT, quickest).await.ok().flatten())
        });
    }
    nearest(&probes.join_all().await)
}

async fn address_of(host: &str) -> Result<SocketAddr, String> {
    prefer_ipv4(lookup_host((host, HTTPS)).await.map_err(explain)?).ok_or_else(|| explain("no address"))
}

async fn ping(host: &str, progress: &mpsc::Sender<Progress>) -> Result<Vec<f64>, String> {
    let address = address_of(host).await?;
    let mut times = Vec::new();
    for i in 1..=PINGS {
        times.push(round_trip(address).await?);
        let value = median(&times).unwrap_or_default();
        progress.send(Progress { stage: Stage::Ping, value, done: PING_SHARE * i as f64 / PINGS as f64 }).await.ok();
        tokio::time::sleep(PING_GAP).await;
    }
    Ok(times)
}

/// Opening a TCP connection takes exactly one round trip. An HTTP request would also count the
/// time the server spends on it, which was about 20 ms here against a real ping of 3 ms.
/// Blocking on its own thread, because an async wait can end on the 16 ms Windows timer tick.
pub async fn round_trip(address: SocketAddr) -> Result<f64, String> {
    let connect = move || {
        let start = Instant::now();
        TcpStream::connect_timeout(&address, GIVE_UP).map(|_| start.elapsed().as_secs_f64() * 1e3)
    };
    spawn_blocking(connect).await.map_err(explain)?.map_err(explain)
}

async fn transfer(client: &Client, server: &Server, stage: Stage, link_mbps: Option<f64>, progress: &mpsc::Sender<Progress>, part: usize) -> Result<f64, String> {
    let bytes = Arc::new(AtomicU64::new(0));
    // Dropping the set at the end of this function stops every connection.
    let mut workers = JoinSet::new();
    for _ in 0..CONNECTIONS {
        let (client, bytes, url) = (client.clone(), bytes.clone(), request_url(server, stage));
        workers.spawn(async move {
            loop {
                if stage.upload() {
                    upload_once(&client, &url, &bytes).await?;
                } else {
                    download_once(&client, &url, &bytes).await?;
                }
            }
            #[allow(unreachable_code)]
            Ok::<(), String>(())
        });
    }

    let offset = PING_SHARE + PART * part as f64;
    let start = Instant::now();
    let mut samples = vec![(0.0, 0)];
    let mut tick = tokio::time::interval(SAMPLE);
    while start.elapsed() < PHASE {
        tick.tick().await;
        let t = start.elapsed().as_secs_f64();
        samples.push((t, bytes.load(Ordering::Relaxed)));
        // One failed connection is fine; with all of them gone there is nothing to measure.
        let mut last_error = None;
        while let Some(Ok(Err(e))) = workers.try_join_next() {
            last_error = Some(e);
        }
        if let (true, Some(e)) = (workers.is_empty(), last_error) {
            return Err(e);
        }
        let recent = &samples[samples.len().saturating_sub(6)..];
        let value = within_link(steady_mbps(recent, 0.0).unwrap_or_default(), link_mbps);
        let done = offset + PART * (t / PHASE.as_secs_f64()).min(1.0);
        progress.send(Progress { stage, value, done }).await.ok();
    }
    let average = steady_mbps(&samples, WARMUP).filter(|v| *v > 0.0);
    average.map(|v| within_link(v, link_mbps)).ok_or_else(|| "কোনো ডেটা আসেনি। ইন্টারনেট সংযোগ দেখে আবার চেষ্টা করো।".into())
}

async fn download_once(client: &Client, url: &str, bytes: &AtomicU64) -> Result<(), String> {
    let response = client.get(url).send().await.map_err(explain)?;
    refuse_unless_ok(response.status())?;
    let mut body = response.bytes_stream();
    while let Some(chunk) = body.next().await {
        bytes.fetch_add(chunk.map_err(explain)?.len() as u64, Ordering::Relaxed);
    }
    Ok(())
}

/// fast.com's servers turn down an upload of unknown size, in pieces, with 406.
pub async fn upload_once(client: &Client, url: &str, bytes: &Arc<AtomicU64>) -> Result<(), String> {
    let counted = bytes.clone();
    let chunks = futures_util::stream::iter(0..UPLOAD_BYTES / CHUNK.len()).map(move |_| {
        counted.fetch_add(CHUNK.len() as u64, Ordering::Relaxed);
        Ok::<_, std::io::Error>(CHUNK)
    });
    let request = client.post(url).header(CONTENT_LENGTH, UPLOAD_BYTES).header(CONTENT_TYPE, "application/octet-stream");
    let response = request.body(Body::wrap_stream(chunks)).send().await.map_err(explain)?;
    refuse_unless_ok(response.status())
}

fn refuse_unless_ok(status: StatusCode) -> Result<(), String> {
    match status {
        s if s.is_success() => Ok(()),
        StatusCode::TOO_MANY_REQUESTS | StatusCode::FORBIDDEN => {
            Err("স্পিড সার্ভার আপাতত আর মাপতে দিচ্ছে না। কয়েক মিনিট পরে আবার চেষ্টা করো।".into())
        }
        s => Err(format!("স্পিড সার্ভার {s} দিয়েছে। একটু পরে আবার চেষ্টা করো।")),
    }
}

fn explain<E>(_: E) -> String {
    "স্পিড সার্ভারে পৌঁছানো যায়নি। ইন্টারনেট সংযোগ দেখে আবার চেষ্টা করো।".into()
}
