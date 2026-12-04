//! CLI 入口的退出码/错误提示冒烟：不连 qB、不碰真实配置。
//! 目的只是把「命令处理函数拿不到配置时会安静成功」这类回归挡住。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::time::{Duration, Instant};

fn bsend() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bsend"))
}

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("bsend-cli-{}-{name}", std::process::id()))
}

/// 只回一次上传页的本地站点；用来跑完整 `gatecheck`，不碰外网、不写真实配置。
fn serve_upload_page(body: &'static str) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock upload page");
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(response.as_bytes()).unwrap();
                    return;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return,
            }
        }
    });
    (base, worker)
}

#[test]
fn version_prints_and_exits_zero() {
    let out = bsend().arg("--version").output().expect("run bsend");
    assert!(out.status.success(), "{:?}", out);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("bsend"), "{text}");
}

#[test]
fn status_with_missing_config_exits_nonzero() {
    let path = temp_path("missing.json");
    let _ = std::fs::remove_file(&path);
    let out = bsend()
        .args(["--config", path.to_str().unwrap(), "status"])
        .output()
        .expect("run bsend");
    assert!(!out.status.success(), "缺配置不能当成功：{:?}", out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("配置") || err.contains("boxsend"), "{err}");
}

#[test]
fn status_with_bad_config_json_exits_nonzero() {
    let path = temp_path("bad.json");
    std::fs::write(&path, "{not json").unwrap();
    let out = bsend()
        .args(["--config", path.to_str().unwrap(), "status"])
        .output()
        .expect("run bsend");
    assert!(!out.status.success(), "坏配置不能当成功：{:?}", out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("解析") || err.contains("JSON"), "{err}");
    let _ = std::fs::remove_file(path);
}

#[test]
fn stats_with_missing_config_exits_nonzero() {
    let path = temp_path("stats-missing.json");
    let _ = std::fs::remove_file(&path);
    let out = bsend()
        .args(["--config", path.to_str().unwrap(), "stats"])
        .output()
        .expect("run bsend");
    assert!(!out.status.success(), "缺配置不能当成功：{:?}", out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("配置") || err.contains("boxsend"), "{err}");
}

#[test]
fn preflight_with_missing_config_exits_nonzero() {
    let path = temp_path("preflight-missing.json");
    let _ = std::fs::remove_file(&path);
    let out = bsend()
        .args([
            "--config",
            path.to_str().unwrap(),
            "preflight",
            "--site",
            "luckpt",
            "--draft",
            "1",
        ])
        .output()
        .expect("run bsend");
    assert!(!out.status.success(), "缺配置不能当成功：{:?}", out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("配置") || err.contains("boxsend"), "{err}");
}

#[test]
fn reseed_candidate_requires_yes_at_cli_entry() {
    let out = bsend()
        .args(["reseed", "--draft", "1", "--candidate"])
        .output()
        .expect("run bsend");
    assert!(
        !out.status.success(),
        "单独 --candidate 必须被拒：{:?}",
        out
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--yes"), "{err}");
}

#[test]
fn reseed_candidate_reaches_config_load_after_yes() {
    let path = temp_path("candidate-missing.json");
    let _ = std::fs::remove_file(&path);
    let out = bsend()
        .args([
            "--config",
            path.to_str().unwrap(),
            "reseed",
            "--draft",
            "1",
            "--yes",
            "--candidate",
        ])
        .output()
        .expect("run bsend");
    assert!(!out.status.success(), "缺配置不能当成功：{:?}", out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("配置") || err.contains("boxsend"), "{err}");
}

#[test]
fn status_lists_candidate_pending_as_follow_up() {
    let dir = temp_path("candidate-status");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("boxsend.json");
    let config_text = serde_json::json!({
        "dataDir": dir.to_string_lossy(),
        "downloader": {"url": "http://127.0.0.1:1"},
        "sourceSites": [{
            "id": "mock",
            "name": "Mock",
            "url": "https://mock.example/",
            "framework": "NexusPHP",
            "enabled": true
        }]
    });
    std::fs::write(&config, config_text.to_string()).unwrap();
    let index = serde_json::json!({
        "contents": {
            "m:candidate": {
                "name": "Candidate.Test",
                "totalSize": 1,
                "fileCount": 1,
                "manifestDigest": "",
                "torrents": {},
                "trackerHosts": [],
                "firstSeen": 0,
                "goneSince": null,
                "coverage": {
                    "mock": {
                        "status": "candidate_pending",
                        "at": 0,
                        "url": "https://mock.example/offers.php?id=8",
                        "note": "候选已提交，等站点审核"
                    }
                },
                "source": null,
                "forbidReseed": false
            }
        }
    });
    std::fs::write(dir.join("coverage.json"), index.to_string()).unwrap();

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "status"])
        .output()
        .expect("run bsend status");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(stdout.contains("候选待审"), "{stdout}");
    assert!(stdout.contains("候选已提交"), "{stdout}");
    assert!(stdout.contains("offers.php?id=8"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn audit_shows_candidate_and_hides_corrected_unresolved() {
    let dir = temp_path("audit-candidate");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("boxsend.json");
    let config_text = serde_json::json!({
        "dataDir": dir.to_string_lossy(),
        "downloader": {"url": "http://127.0.0.1:1"},
        "sourceSites": [{
            "id": "mock",
            "name": "Mock",
            "url": "https://mock.example/",
            "framework": "NexusPHP",
            "enabled": true
        }]
    });
    std::fs::write(&config, config_text.to_string()).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let audit = [
        format!(
            r#"{{"at":{},"site":"mock","key":"m:cand","result":"posted_unresolved","url":"https://mock.example/details.php?id=1"}}"#,
            now - 10
        ),
        format!(
            r#"{{"at":{},"site":"mock","key":"m:cand","result":"candidate_pending","url":"https://mock.example/details.php?id=1"}}"#,
            now
        ),
    ]
    .join("\n");
    std::fs::write(dir.join("auto-audit.jsonl"), audit).unwrap();

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "audit", "--days", "7"])
        .output()
        .expect("run bsend audit");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(stdout.contains("候选待审 1"), "{stdout}");
    assert!(stdout.contains("站上已发未挂回 0"), "{stdout}");
    assert!(!stdout.contains("站上已发未挂回 1"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gatecheck_runs_full_cli_against_a_fake_upload_page() {
    let page = r#"<html><body>
<p>您的等级还不支持直接发布，本次发种会进入候选区等待审核。</p>
<form id="compose" action="takeupload.php" method="post" enctype="multipart/form-data">
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
<select name="type"><option value="401">电影 (Movie)</option></select>
<input type="file" name="file">
<button type="submit">发布</button>
</form>
</body></html>"#;
    let (base, worker) = serve_upload_page(page);
    let dir = temp_path("gatecheck-site");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("boxsend.json");
    let config_text = serde_json::json!({
        "dataDir": dir.to_string_lossy(),
        "downloader": {"url": "http://127.0.0.1:1"},
        "sourceSites": [{
            "id": "mock",
            "name": "Mock",
            "url": format!("{base}/"),
            "framework": "NexusPHP",
            "enabled": true
        }],
        "assist": {"siteIDs": ["mock"]}
    });
    std::fs::write(&config, config_text.to_string()).unwrap();

    let out = bsend()
        .args([
            "--config",
            config.to_str().unwrap(),
            "gatecheck",
            "--sites",
            "mock",
            "--json",
        ])
        .output()
        .expect("run bsend gatecheck");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(stdout.contains(r#""site": "mock""#), "{stdout}");
    assert!(stdout.contains(r#""verdict": "block""#), "{stdout}");
    assert!(stdout.contains(r#""G1 发布入口""#), "{stdout}");
    assert!(stdout.contains("候选区"), "{stdout}");
    worker.join().unwrap();
    let saved = std::fs::read_to_string(dir.join("gatecheck.json")).unwrap();
    assert!(saved.contains(r#""site": "mock""#), "{saved}");
    assert!(saved.contains(r#""G1 发布入口""#), "{saved}");
    let _ = std::fs::remove_dir_all(&dir);
}
