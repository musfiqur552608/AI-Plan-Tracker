use crate::net::{Adapter, parse_adapter};
use crate::db::SpeedResult;
use crate::speedtest::{OVH, Server, Stage, UPLOAD_BYTES, fallback_note, jitter, median, near_link_limit, nearest, prefer_ipv4, request_url, round_trip, steady_mbps, upload_once, within_link};
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

#[test]
fn speed_ignores_the_slow_start() {
    // 2 s of ramp-up at 1 MB/s, then 12.5 MB/s, which is 100 Mbps.
    let samples = [(0.0, 0), (2.0, 2_000_000), (4.0, 27_000_000), (6.0, 52_000_000)];
    assert_eq!(steady_mbps(&samples, 2.0).map(f64::round), Some(100.0));
}

#[test]
fn speed_is_unknown_when_nothing_was_measured_after_warmup() {
    assert_eq!(steady_mbps(&[(0.0, 0), (1.0, 5_000_000)], 2.0), None);
    assert_eq!(steady_mbps(&[], 2.0), None);
}

#[test]
fn median_ignores_one_slow_ping() {
    assert_eq!(median(&[14.0, 900.0, 15.0]), Some(15.0));
    assert_eq!(median(&[10.0, 20.0]), Some(15.0));
    assert_eq!(median(&[]), None);
}

#[test]
fn jitter_is_the_average_change_between_pings() {
    assert_eq!(jitter(&[10.0, 14.0, 12.0]), 3.0);
    assert_eq!(jitter(&[10.0]), 0.0);
}

#[test]
fn a_result_close_to_the_cable_speed_is_flagged() {
    assert!(near_link_limit(93.0, 20.0, Some(100.0)));
    assert!(near_link_limit(59.0, 94.3, Some(100.0)), "upload can hit the ceiling too");
    assert!(!near_link_limit(60.0, 42.0, Some(100.0)));
    assert!(!near_link_limit(93.0, 93.0, None));
}

#[test]
fn adapter_details_come_from_windows() {
    let json = r#"{"Name":"Ethernet","Speed":100000000,"Medium":"802.3"}"#;
    assert_eq!(parse_adapter(json), Some(Adapter { name: "Ethernet".into(), link_mbps: Some(100.0), wifi: false }));
    let wifi = r#"{"Name":"Wi-Fi","Speed":433300000,"Medium":"Native 802.11"}"#;
    assert!(parse_adapter(wifi).unwrap().wifi);
    assert_eq!(parse_adapter(""), None);
}

#[tokio::test]
async fn a_ping_is_the_time_to_open_a_connection() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let ms = round_trip(address).await.unwrap();
    assert!(ms > 0.0 && ms < 250.0, "{ms}");

    drop(listener);
    assert!(round_trip(address).await.is_err(), "nobody is listening any more");
}

#[test]
fn a_speed_is_never_shown_above_what_the_cable_carries() {
    assert_eq!(within_link(105.0, Some(100.0)), 100.0);
    assert_eq!(within_link(44.7, Some(100.0)), 44.7);
    assert_eq!(within_link(940.0, None), 940.0);
}

#[test]
fn every_ovh_server_proof_ovh_net_lists_is_a_candidate() {
    for city in ["bom1-ynm1", "sin1-sgp", "syd1-sy2", "lil1-rbx", "was1-vin"] {
        assert!(OVH.contains(&format!("{city}.speedtest.network.ovh.net").as_str()), "{city}");
    }
}

#[test]
fn the_nearest_server_answers_first() {
    let times = [("far".to_string(), Some(190.0)), ("near".to_string(), Some(42.0)), ("down".to_string(), None)];
    assert_eq!(nearest(&times), Some("near".to_string()));
    assert_eq!(nearest(&[("down".to_string(), None)]), None, "nobody answered: Cloudflare alone");
}

#[test]
fn each_connection_asks_the_server_for_its_test_file() {
    let ovh = Server::Ovh("bom1-ynm1.speedtest.network.ovh.net".into());
    assert_eq!(request_url(&ovh, Stage::Download), "https://bom1-ynm1.speedtest.network.ovh.net/files/1Gb.dat");
    assert_eq!(request_url(&ovh, Stage::Upload), "https://bom1-ynm1.speedtest.network.ovh.net/speedtest/upload");
    assert_eq!(request_url(&Server::Cloudflare, Stage::AiDownload), "https://speed.cloudflare.com/__down?bytes=25000000");
    assert_eq!(request_url(&Server::Cloudflare, Stage::AiUpload), "https://speed.cloudflare.com/__up");
}

/// This PC has no IPv6 route, and OVH's names have both kinds of address.
#[test]
fn the_ping_takes_the_ipv4_address() {
    let v6: std::net::SocketAddr = "[2402:1f00:8300:121::]:443".parse().unwrap();
    let v4: std::net::SocketAddr = "148.113.1.33:443".parse().unwrap();
    assert_eq!(prefer_ipv4([v6, v4]), Some(v4));
    assert_eq!(prefer_ipv4([v6]), Some(v6), "IPv6 alone is still worth a try");
    assert_eq!(prefer_ipv4([]), None);
}

#[test]
fn the_page_listens_for_each_stage_by_name() {
    let names: Vec<String> = [Stage::Ping, Stage::Download, Stage::Upload, Stage::AiDownload, Stage::AiUpload].iter().map(|s| serde_json::to_string(s).unwrap()).collect();
    assert_eq!(names, ["\"ping\"", "\"download\"", "\"upload\"", "\"ai_download\"", "\"ai_upload\""]);
}

/// Some test servers turn down an upload of unknown size, sent in pieces (fast.com's answered 406).
#[tokio::test]
async fn an_upload_says_its_size_up_front() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/speedtest/range/0-{UPLOAD_BYTES}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut seen = Vec::new();
        let mut buffer = vec![0; 1 << 16];
        while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = socket.read(&mut buffer).await.unwrap();
            seen.extend_from_slice(&buffer[..n]);
        }
        let head_end = seen.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        let head = String::from_utf8_lossy(&seen[..head_end]).to_lowercase();
        let mut body = (seen.len() - head_end) as u64;
        // A body in pieces carries their sizes too, so it runs past the bytes sent.
        while body < UPLOAD_BYTES as u64 {
            let n = socket.read(&mut buffer).await.unwrap();
            if n == 0 { break; }
            body += n as u64;
        }
        socket.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n").await.unwrap();
        (head, body)
    });
    let counted = Arc::new(AtomicU64::new(0));
    upload_once(&reqwest::Client::new(), &url, &counted).await.unwrap();
    let (head, body) = server.await.unwrap();
    assert!(head.contains(&format!("content-length: {UPLOAD_BYTES}\r\n")), "{head}");
    assert!(!head.contains("transfer-encoding"), "{head}");
    assert_eq!(body, UPLOAD_BYTES as u64);
    assert_eq!(counted.load(Ordering::Relaxed), UPLOAD_BYTES as u64);
}

fn result(line: bool) -> SpeedResult {
    SpeedResult {
        taken_at: "2026-12-18T12:00:00Z".parse().unwrap(),
        down_mbps: 92.0,
        up_mbps: 80.0,
        ping_ms: 2.1,
        jitter_ms: 0.4,
        adapter: "Ethernet".into(),
        link_mbps: Some(100.0),
        line,
        ai_down_mbps: line.then_some(58.4),
        ai_up_mbps: line.then_some(94.2),
    }
}

#[test]
fn the_way_claude_comes_is_cloudflare_either_way() {
    assert_eq!(result(true).ai_down(), Some(58.4));
    // Measured on Cloudflare alone: the big number is that way already.
    assert_eq!(result(false).ai_down(), Some(92.0));
}

#[test]
fn a_test_that_fell_back_to_cloudflare_says_so() {
    assert_eq!(fallback_note(&result(true)), None);
    let note = fallback_note(&result(false)).unwrap();
    assert!(note.contains("OVH") && note.contains("Cloudflare"), "{note}");
}
