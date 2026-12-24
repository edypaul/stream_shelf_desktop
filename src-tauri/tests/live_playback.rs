//! 010: live transport-stream and radio playback through the stream gateway, against the
//! endless local server (`common::live_server`) and generated streams (`common::ts`).
//! Local data and local servers only.

mod common;

use std::io::{Read, Write};
use std::time::Duration;

use common::live_server::{Ending, LiveConfig, LiveServer};

/// T003: the server streams without end, counts what it sent, and notices the client leaving.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_server_streams_until_the_client_leaves() {
    let server = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let addr = server.addr;
    let got = tokio::task::spawn_blocking(move || {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(b"GET /live HTTP/1.1\r\nhost: a.test\r\n\r\n")
            .unwrap();
        let mut buf = vec![0u8; 64 * 1024];
        let mut got = Vec::new();
        while got.len() < 100_000 {
            let n = s.read(&mut buf).unwrap();
            assert!(n > 0, "the stream must not end");
            got.extend_from_slice(&buf[..n]);
        }
        got
    })
    .await
    .unwrap();
    let text = String::from_utf8_lossy(&got[..200]);
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(text.contains("content-type: video/mp2t"));
    let body = got.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    assert_eq!(got[body], 0x47);
    assert!(server.wait_closed(Duration::from_secs(2)).await);
    assert_eq!(server.stats.connections(), 1);
    assert!(server.stats.bytes_sent() >= 100_000 - body as u64);
    assert!(server.stats.requests()[0].starts_with("GET /live HTTP/1.1"));
}

/// T003: a stalled stream stops sending but keeps the connection; a closing one ends it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_server_can_stall_or_close() {
    let stalled =
        LiveServer::start(LiveConfig::ts("video/mp2t").with_ending(Ending::StallAfter(10_000)))
            .await;
    let closing =
        LiveServer::start(LiveConfig::ts("video/mp2t").with_ending(Ending::CloseAfter(10_000)))
            .await;
    let (a, b) = (stalled.addr, closing.addr);
    tokio::task::spawn_blocking(move || {
        let mut s = std::net::TcpStream::connect(a).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(1_500)))
            .unwrap();
        s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0;
        let timed_out = loop {
            match s.read(&mut buf) {
                Ok(0) => break false,
                Ok(n) => total += n,
                Err(_) => break true,
            }
        };
        assert!(timed_out, "a stall keeps the connection open");
        assert!(total > 10_000 && total < 11_000);

        let mut s = std::net::TcpStream::connect(b).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        assert!(all.len() > 10_000 && all.len() < 11_000);
    })
    .await
    .unwrap();
    assert_eq!(stalled.stats.bytes_sent(), 10_000);
    assert_eq!(closing.stats.bytes_sent(), 10_000);
}

/// T003: redirects answer 302 with the location and no body.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_server_redirects() {
    let server = LiveServer::start(LiveConfig::redirect("http://private.test/live")).await;
    let addr = server.addr;
    let all = tokio::task::spawn_blocking(move || {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        String::from_utf8(all).unwrap()
    })
    .await
    .unwrap();
    assert!(all.starts_with("HTTP/1.1 302 Found\r\n"));
    assert!(all.contains("location: http://private.test/live\r\n"));
    assert!(all.ends_with("\r\n\r\n"));
}
