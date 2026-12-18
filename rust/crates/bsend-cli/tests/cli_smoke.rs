//! CLI 入口的退出码/错误提示冒烟：不连 qB、不碰真实配置。
//! 目的只是把「命令处理函数拿不到配置时会安静成功」这类回归挡住。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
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
        // 全量 cargo test 并行跑时，子进程启动可能被 CPU 抢占拖到十几秒；
        // 原来的 10 秒会在 bsend 连上来之前先退出，表现为 connection refused。
        // 60 秒只影响失败时的等待上限，不会让正常用例变慢。
        let deadline = Instant::now() + Duration::from_secs(60);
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

/// 肉丝 SPA 演练用的只读接口桩：上传页是 SPA 外壳，会话/权限/分类/facet 都回最小合法 JSON。
/// 返回的请求日志按顺序记录 `方法 路径`，供测试确认没有打到不该走的接口。
type SpaRequests = Arc<Mutex<Vec<String>>>;

fn serve_rousi_spa() -> (
    String,
    Arc<AtomicBool>,
    SpaRequests,
    std::thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock rousi spa");
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let stop_worker = Arc::clone(&stop);
    let requests = Arc::new(Mutex::new(Vec::new()));
    let requests_worker = Arc::clone(&requests);
    let worker = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !stop_worker.load(Ordering::Relaxed) && Instant::now() < deadline {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let request = String::from_utf8_lossy(&buf[..n]);
                    let mut request_line = request.lines().next().unwrap_or("").split_whitespace();
                    let method = request_line.next().unwrap_or("");
                    let path = request_line.next().unwrap_or("/");
                    requests_worker
                        .lock()
                        .unwrap()
                        .push(format!("{method} {path}"));
                    let (status, content_type, body) = if method != "GET" {
                        (
                            "405 Method Not Allowed",
                            "text/plain; charset=utf-8",
                            "read-only",
                        )
                    } else {
                        let (content_type, body) = match path {
                            "/upload.php" => (
                                "text/html; charset=utf-8",
                                r#"<html><head>
<link rel="modulepreload" href="/assets/v2/root-DfDCmhtg.js" />
<script>window.__reactRouterContext={"ssr":false,"isSpaMode":true};</script>
</head><body><main aria-label="加载中">skeleton</main></body></html>"#,
                            ),
                            "/api/v1/session" => (
                                "application/json",
                                r#"{"csrf_token":"drill-csrf","user":{"username":"drill","email_verified":true}}"#,
                            ),
                            "/api/v1/me/capabilities" => (
                                "application/json",
                                r#"{"items":[{"action":"torrent.submit"}]}"#,
                            ),
                            "/api/v1/categories" => (
                                "application/json",
                                r#"{"items":[{"id":"movies","name":"电影"}]}"#,
                            ),
                            "/api/v1/categories/movies/facets" => {
                                ("application/json", r#"{"items":[]}"#)
                            }
                            _ => ("text/plain; charset=utf-8", "not found"),
                        };
                        ("200 OK", content_type, body)
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(response.as_bytes()).unwrap();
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
    (base, stop, requests, worker)
}

/// 空 qB：登录、版本、种子列表都给最小合法回包，用来跑 scan/plan/run/prime。
fn serve_empty_qb() -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock qb");
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        // 同样留足全量测试并行时的子进程启动时间。
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    let mut buf = [0u8; 8192];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let request = String::from_utf8_lossy(&buf[..n]);
                    let path = request
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let body = if path.starts_with("/api/v2/auth/login") {
                        "Ok."
                    } else if path.starts_with("/api/v2/app/version") {
                        "v5.0.0"
                    } else if path.starts_with("/api/v2/torrents/info") {
                        "[]"
                    } else {
                        "{}"
                    };
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(response.as_bytes()).unwrap();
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
fn remaining_commands_reach_their_handlers_and_fail_cleanly() {
    let dir = temp_path("remaining-commands");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("boxsend.json");
    let config_text = serde_json::json!({
        "dataDir": dir.to_string_lossy(),
        "downloader": {"url": "http://127.0.0.1:1", "username": "u", "password": "p"},
        "sourceSites": [{
            "id": "nx",
            "name": "NX",
            "url": "https://nx.example/",
            "framework": "NexusPHP",
            "enabled": true
        }],
        "assist": {"siteIDs": ["nx"]}
    });
    std::fs::write(&config, config_text.to_string()).unwrap();

    let run = |args: &[&str]| {
        bsend()
            .arg("--config")
            .arg(&config)
            .args(args)
            .output()
            .expect("run bsend")
    };

    // 审阅/只读检查不连 qB，空索引直接给“没有可发条目”。
    let reseed = run(&["reseed"]);
    assert!(reseed.status.success(), "{:?}", reseed);
    let text = String::from_utf8_lossy(&reseed.stdout);
    assert!(text.contains("没有可发条目"), "{text}");

    let preflight = run(&["preflight", "--json"]);
    assert!(preflight.status.success(), "{:?}", preflight);
    let text = String::from_utf8_lossy(&preflight.stdout);
    assert!(text.contains(r#""drafts": []"#), "{text}");

    // 这些命令先连下载器；端口 1 必失败，但分派和错误出口都要走到。
    for args in [
        vec![
            "pull",
            "--site",
            "nx",
            "--url",
            "https://nx.example/details.php?id=1",
        ],
        vec!["followup", "--dry-run", "--sites", "nope"],
    ] {
        let out = run(&args);
        assert!(!out.status.success(), "{args:?} 不该成功：{:?}", out);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("连不上下载器"), "{args:?} → {err}");
    }

    // 演练不连下载器，空白名单直接给出“没有转种草稿”。
    let autopost = run(&["autopost", "--dry-run", "--limit", "0", "--sites", "nope"]);
    assert!(autopost.status.success(), "{:?}", autopost);
    let text = String::from_utf8_lossy(&autopost.stdout);
    assert!(text.contains("演练不连下载器"), "{text}");

    // upload-api 在读简介时就该失败，不碰网络。
    let upload_api = run(&[
        "upload-api",
        "--site",
        "nx",
        "--torrent",
        "missing.torrent",
        "--title",
        "t",
        "--subtitle",
        "s",
        "--description-file",
        "missing.txt",
        "--media-info-file",
        "missing.nfo",
    ]);
    assert!(!upload_api.status.success(), "{:?}", upload_api);
    let err = String::from_utf8_lossy(&upload_api.stderr);
    assert!(err.contains("读取简介失败"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cookies_restore_cli_recovers_backup_and_quarantines_corrupt_file() {
    let dir = temp_path("cookies-restore");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("boxsend.json");
    std::fs::write(
        &config,
        serde_json::json!({
            "dataDir": dir.to_string_lossy(),
            "downloader": {"url": "http://127.0.0.1:1"},
            "sourceSites": [{
                "id": "nx",
                "name": "NX",
                "url": "https://nx.example/",
                "framework": "NexusPHP",
                "enabled": true
            }]
        })
        .to_string(),
    )
    .unwrap();
    let cookies = dir.join("cookies.json");
    std::fs::write(&cookies, "{not json").unwrap();
    std::fs::write(
        cookies.with_extension("json.bak"),
        r#"{"nx.example":[{"name":"c_secure_uid","value":"1"}]}"#,
    )
    .unwrap();

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "cookies", "--restore"])
        .output()
        .expect("run bsend cookies --restore");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(stdout.contains("已从 cookies.json.bak 恢复"), "{stdout}");
    assert!(stdout.contains("原来的损坏文件保留为"), "{stdout}");
    let restored = std::fs::read_to_string(&cookies).unwrap();
    assert!(restored.contains("c_secure_uid"), "{restored}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cookiecloud_without_settings_warns_and_falls_back_to_local() {
    let dir = temp_path("cookiecloud-fallback");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("boxsend.json");
    std::fs::write(
        &config,
        serde_json::json!({
            "dataDir": dir.to_string_lossy(),
            "downloader": {"url": "http://127.0.0.1:1"},
            "sourceSites": [{
                "id": "nx",
                "name": "NX",
                "url": "https://nx.example/",
                "framework": "NexusPHP",
                "enabled": true
            }]
        })
        .to_string(),
    )
    .unwrap();

    let out = bsend()
        .args([
            "--config",
            config.to_str().unwrap(),
            "--cookiecloud",
            "stats",
        ])
        .output()
        .expect("run bsend --cookiecloud stats");
    assert!(out.status.success(), "{:?}", out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("CookieCloud 拉取失败"), "{err}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("发种统计"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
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
fn scan_plan_run_and_prime_work_against_empty_qb() {
    let (qb_url, _worker) = serve_empty_qb();
    let dir = temp_path("empty-qb");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("boxsend.json");
    let cfg = serde_json::json!({
        "dataDir": dir.to_string_lossy(),
        "downloader": {"url": qb_url, "username": "u", "password": "p"},
        "sourceSites": [
            {"id": "nx", "name": "NX", "url": "https://nx.example/", "framework": "NexusPHP", "enabled": true}
        ]
    });
    std::fs::write(&cfg_path, cfg.to_string()).unwrap();

    let run = |args: &[&str]| {
        let out = bsend()
            .arg("--config")
            .arg(&cfg_path)
            .args(args)
            .output()
            .expect("run bsend");
        assert!(
            out.status.success(),
            "{args:?} 失败：stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };

    let scan = run(&["scan"]);
    assert!(scan.contains("扫描 0 条种子"), "{scan}");
    assert!(scan.contains("索引：0 段内容"), "{scan}");
    let plan = run(&["plan", "--limit", "0"]);
    assert!(plan.contains("参与站点"), "{plan}");
    assert!(plan.contains("预演模式"), "{plan}");
    let dry_run = run(&["run", "--dry-run", "--limit", "0"]);
    assert!(dry_run.contains("预演模式"), "{dry_run}");
    let prime = run(&["prime"]);
    assert!(prime.contains("本轮汇总"), "{prime}");
    let layout = run(&["layoutcheck", "--limit", "0"]);
    assert!(layout.contains("落盘核对"), "{layout}");
}

#[test]
fn inbox_and_formcheck_fail_fast_on_unknown_site() {
    let dir = temp_path("empty-site-filter");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("boxsend.json");
    let cfg = serde_json::json!({
        "dataDir": dir.to_string_lossy(),
        "downloader": {"url": "http://127.0.0.1:1", "username": "u", "password": "p"},
        "sourceSites": [
            {"id": "nx", "name": "NX", "url": "https://nx.example/", "framework": "NexusPHP", "enabled": true}
        ]
    });
    std::fs::write(&cfg_path, cfg.to_string()).unwrap();

    for args in [
        vec!["inbox", "--sites", "nope"],
        vec!["formcheck", "--sites", "nope"],
    ] {
        let out = bsend()
            .arg("--config")
            .arg(&cfg_path)
            .args(&args)
            .output()
            .expect("run bsend");
        assert!(!out.status.success(), "{args:?} 不该成功：{:?}", out);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("没有可参与的站点"), "{args:?} → {stderr}");
    }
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

    let json_out = bsend()
        .args(["--config", config.to_str().unwrap(), "status", "--json"])
        .output()
        .expect("run bsend status --json");
    let json_stdout = String::from_utf8_lossy(&json_out.stdout);
    assert!(json_out.status.success(), "{:?}\n{json_stdout}", json_out);
    let value: serde_json::Value =
        serde_json::from_str(&json_stdout).expect("status --json 必须输出合法 JSON");
    assert_eq!(value["contents"], 1);
    assert_eq!(value["byStatus"]["candidate_pending"], 1);
    assert_eq!(value["followUpTotal"], 1);
    let follow_item = value["followUp"]["candidate_pending"][0]
        .as_str()
        .expect("待跟进条目必须是字符串");
    assert!(follow_item.contains("Candidate.Test"), "{follow_item}");
    assert!(follow_item.contains("offers.php?id=8"), "{follow_item}");
    assert_eq!(value["pendingByStatus"], serde_json::json!({}));
    assert_eq!(value["sites"][0]["siteId"], "mock");
    assert_eq!(value["draftCountsBySite"]["mock"], 0);
    assert_eq!(value["totals"]["contents"], 1);
    assert!(value["enabledDrafts"].is_array());
    assert!(value["disabledDrafts"].is_array());
    assert!(value["waitSource"].is_array());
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

#[test]
fn formcheck_and_gatecheck_drill_rousi_spa_with_config() {
    let (base, stop, requests, worker) = serve_rousi_spa();
    let dir = temp_path("rousi-spa-drill");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("boxsend.json");
    let config_text = serde_json::json!({
        "dataDir": dir.to_string_lossy(),
        "downloader": {"url": "http://127.0.0.1:1"},
        "sourceSites": [{
            "id": "rousi",
            "name": "肉丝",
            "url": format!("{base}/"),
            "framework": "NexusPHP",
            "enabled": true,
            "overrides": {"apiKeyStyle": "peergo", "usesAPIKey": true}
        }],
        "assist": {"siteIDs": ["rousi"]}
    });
    std::fs::write(&config, config_text.to_string()).unwrap();

    let form = bsend()
        .args([
            "--config",
            config.to_str().unwrap(),
            "formcheck",
            "--sites",
            "rousi",
        ])
        .output()
        .expect("run bsend formcheck");
    let form_stdout = String::from_utf8_lossy(&form.stdout);
    assert!(form.status.success(), "{:?}\n{form_stdout}", form);
    assert!(form_stdout.contains("肉丝接口账号：drill"), "{form_stdout}");
    assert!(!form_stdout.contains("[spa_api]"), "{form_stdout}");
    assert!(
        !form_stdout.contains("当前演练没有配置 apiKeyStyle=peergo"),
        "{form_stdout}"
    );
    let form_saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("formcheck.json")).unwrap())
            .unwrap();
    let form_row = &form_saved["results"][0];
    assert_eq!(form_row["site"], "rousi");
    assert!(form_row["error"].is_null(), "{form_saved}");
    assert!(
        form_row["fields"].as_u64().unwrap_or(0) >= 6,
        "{form_saved}"
    );
    assert_eq!(
        form_row["action"],
        format!("{base}/api/v1/torrents"),
        "{form_saved}"
    );

    let gate = bsend()
        .args([
            "--config",
            config.to_str().unwrap(),
            "gatecheck",
            "--sites",
            "rousi",
            "--json",
        ])
        .output()
        .expect("run bsend gatecheck");
    let gate_stdout = String::from_utf8_lossy(&gate.stdout);
    assert!(gate.status.success(), "{:?}\n{gate_stdout}", gate);
    let rows: serde_json::Value =
        serde_json::from_str(&gate_stdout[gate_stdout.find("[\n").unwrap()..]).unwrap();
    let row = &rows[0];
    assert_eq!(row["site"], "rousi");
    assert_ne!(row["verdict"], "error", "{gate_stdout}");
    let fields = row["fields"].as_array().unwrap();
    assert!(
        fields
            .iter()
            .any(|pair| pair[0] == "type" && pair[1] == "电影"),
        "{gate_stdout}"
    );
    assert!(
        fields
            .iter()
            .any(|pair| pair[0] == "descr" && pair[1].as_str().unwrap_or("").contains("演练样本")),
        "{gate_stdout}"
    );
    assert!(
        !row["note"].as_str().unwrap_or("").contains("[spa_api]"),
        "{gate_stdout}"
    );
    assert!(
        !row["note"]
            .as_str()
            .unwrap_or("")
            .contains("当前演练没有配置 apiKeyStyle=peergo"),
        "{gate_stdout}"
    );
    let seen = requests.lock().unwrap().clone();
    assert!(seen.iter().all(|r| !r.starts_with("POST ")), "{seen:?}");
    for expected in [
        "GET /upload.php",
        "GET /api/v1/session",
        "GET /api/v1/me/capabilities",
        "GET /api/v1/categories",
        "GET /api/v1/categories/movies/facets",
    ] {
        assert!(
            seen.iter().any(|r| r == expected),
            "missing {expected}: {seen:?}"
        );
    }

    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rousi_spa_without_peergo_stays_blocked_without_api_requests() {
    let (base, stop, requests, worker) = serve_rousi_spa();
    let dir = temp_path("rousi-spa-no-peergo");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("boxsend.json");
    let cases = [
        ("missing", None),
        (
            "uses-key-only",
            Some(serde_json::json!({"usesAPIKey": true})),
        ),
        (
            "other-style",
            Some(serde_json::json!({"apiKeyStyle": "legacy", "usesAPIKey": true})),
        ),
    ];
    for (name, overrides) in cases {
        requests.lock().unwrap().clear();
        let mut site = serde_json::json!({
            "id": "rousi",
            "name": "肉丝",
            "url": format!("{base}/"),
            "framework": "NexusPHP",
            "enabled": true
        });
        if let Some(overrides) = overrides {
            site["overrides"] = overrides;
        }
        let config_text = serde_json::json!({
            "dataDir": dir.to_string_lossy(),
            "downloader": {"url": "http://127.0.0.1:1"},
            "sourceSites": [site],
            "assist": {"siteIDs": ["rousi"]}
        });
        std::fs::write(&config, config_text.to_string()).unwrap();

        let form = bsend()
            .args([
                "--config",
                config.to_str().unwrap(),
                "formcheck",
                "--sites",
                "rousi",
            ])
            .output()
            .expect("run bsend formcheck");
        let form_stdout = String::from_utf8_lossy(&form.stdout);
        assert!(form.status.success(), "{name}: {:?}\n{form_stdout}", form);
        assert!(form_stdout.contains("[spa_api]"), "{name}: {form_stdout}");
        assert!(
            form_stdout.contains("当前演练没有配置 apiKeyStyle=peergo"),
            "{name}: {form_stdout}"
        );
        let form_saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("formcheck.json")).unwrap())
                .unwrap();
        let form_row = &form_saved["results"][0];
        assert_eq!(form_row["site"], "rousi", "{name}: {form_saved}");
        assert_eq!(form_row["verdict"], "fail", "{name}: {form_saved}");
        assert_eq!(form_row["errorKind"], "spa_api", "{name}: {form_saved}");
        assert_eq!(form_row["fields"], 0, "{name}: {form_saved}");
        assert!(
            form_row["error"]
                .as_str()
                .unwrap_or("")
                .contains("[spa_api]"),
            "{name}: {form_saved}"
        );

        let gate = bsend()
            .args([
                "--config",
                config.to_str().unwrap(),
                "gatecheck",
                "--sites",
                "rousi",
                "--json",
            ])
            .output()
            .expect("run bsend gatecheck");
        let gate_stdout = String::from_utf8_lossy(&gate.stdout);
        assert!(gate.status.success(), "{name}: {:?}\n{gate_stdout}", gate);
        let rows: serde_json::Value =
            serde_json::from_str(&gate_stdout[gate_stdout.find("[\n").unwrap()..]).unwrap();
        let row = &rows[0];
        assert_eq!(row["site"], "rousi", "{name}: {gate_stdout}");
        assert_eq!(row["verdict"], "error", "{name}: {gate_stdout}");
        assert!(
            row["note"].as_str().unwrap_or("").contains("[spa_api]"),
            "{name}: {gate_stdout}"
        );
        assert!(
            row["note"]
                .as_str()
                .unwrap_or("")
                .contains("当前演练没有配置 apiKeyStyle=peergo"),
            "{name}: {gate_stdout}"
        );
        assert_eq!(
            row["fields"].as_array().map(Vec::len),
            Some(0),
            "{name}: {gate_stdout}"
        );

        let seen = requests.lock().unwrap().clone();
        assert_eq!(seen.len(), 2, "{name}: {seen:?}");
        assert!(
            seen.iter().all(|r| r == "GET /upload.php"),
            "{name}: unexpected requests {seen:?}"
        );
    }

    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sites_renders_json_markdown_and_human_tables() {
    let dir = temp_path("sites-render");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let config = dir.join("boxsend.json");
    let config_text = serde_json::json!({
        "dataDir": dir.to_string_lossy(),
        "downloader": {"url": "http://127.0.0.1:1"},
        "sourceSites": [
            {
                "id": "alpha",
                "name": "Alpha",
                "url": "https://alpha.example/",
                "framework": "NexusPHP",
                "enabled": true,
                "statusNote": "备注|竖线"
            },
            {
                "id": "beta",
                "name": "Beta",
                "url": "https://beta.example/",
                "framework": "NexusPHP",
                "enabled": false
            }
        ],
        "assist": {
            "siteIDs": ["alpha", "beta"],
            "pausedSites": ["beta"],
            "reseedPausedSites": ["beta"]
        }
    });
    std::fs::write(&config, config_text.to_string()).unwrap();
    std::fs::write(
        dir.join("formcheck.json"),
        serde_json::json!({
            "results": [
                {"site": "alpha", "verdict": "fail", "error": "上传页打不开 | 超时"},
                {"site": "beta", "verdict": "ok"}
            ]
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.join("pieces-cache.json"),
        serde_json::json!({"capabilities": {"alpha": "ok", "beta": "fail"}}).to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.join("cookies.json"),
        serde_json::json!({
            "alpha.example": [{
                "name": "c_secure_uid",
                "value": "1",
                "domain": "alpha.example",
                "expirationDate": now + 86400.0
            }]
        })
        .to_string(),
    )
    .unwrap();

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "sites", "--json"])
        .output()
        .expect("run bsend sites --json");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    let rows: serde_json::Value = serde_json::from_str(&stdout).expect("sites --json 必须是 JSON");
    let rows = rows.as_array().expect("sites --json 顶层是数组");
    let alpha = rows
        .iter()
        .find(|r| r["site"] == "alpha")
        .expect("alpha 行");
    assert_eq!(alpha["enabled"], true);
    assert_eq!(alpha["paused"], false);
    assert_eq!(alpha["drill"], "fail");
    assert_eq!(alpha["drillReason"], "上传页打不开 | 超时");
    assert_eq!(alpha["pieces"], "ok");
    assert_eq!(alpha["cookies"], 1);
    assert_eq!(alpha["note"], "备注|竖线");
    let beta = rows.iter().find(|r| r["site"] == "beta").expect("beta 行");
    assert_eq!(beta["enabled"], false);
    assert_eq!(beta["paused"], true);
    assert_eq!(beta["reseedPaused"], true);
    assert_eq!(beta["pieces"], "fail");

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "sites", "--md"])
        .output()
        .expect("run bsend sites --md");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(
        stdout.contains("| 站点 | 名称 | 域名 | 框架 | 启用 | 全停 | 停转种 | 实测 | 实测原因 | pieces | cookie | 备注 |"),
        "{stdout}"
    );
    assert!(
        stdout.contains("备注/竖线"),
        "Markdown 里必须把竖线转义：{stdout}"
    );
    assert!(stdout.contains("上传页打不开 / 超时"), "{stdout}");

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "sites"])
        .output()
        .expect("run bsend sites");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(stdout.contains("站点档案（2 个）"), "{stdout}");
    assert!(stdout.contains("alpha"), "{stdout}");
    assert!(stdout.contains("Alpha"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stats_excludes_candidate_pending_from_formal_posts() {
    let dir = temp_path("stats-candidate");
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
        }],
        "assist": {"siteIDs": ["mock"]}
    });
    std::fs::write(&config, config_text.to_string()).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let audit = [
        format!(
            r#"{{"at":{},"site":"mock","key":"m:formal","result":"posted","url":"https://mock.example/details.php?id=10"}}"#,
            now - 20
        ),
        format!(
            r#"{{"at":{},"site":"mock","key":"m:cand","result":"posted_unresolved","url":"https://mock.example/details.php?id=11"}}"#,
            now - 10
        ),
        format!(
            r#"{{"at":{},"site":"mock","key":"m:cand","result":"candidate_pending","url":"https://mock.example/offers.php?id=11"}}"#,
            now
        ),
    ]
    .join("\n");
    std::fs::write(dir.join("auto-audit.jsonl"), audit).unwrap();

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "stats"])
        .output()
        .expect("run bsend stats");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(stdout.contains("1 个站点、去重后 1 条"), "{stdout}");
    assert!(stdout.contains("details.php?id=10"), "{stdout}");
    assert!(
        !stdout.contains("offers.php?id=11"),
        "候选不能算正式发种：{stdout}"
    );

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "stats", "--json"])
        .output()
        .expect("run bsend stats --json");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    let rows: serde_json::Value = serde_json::from_str(&stdout).expect("stats --json 必须是 JSON");
    let rows = rows.as_array().expect("stats --json 顶层是数组");
    assert_eq!(rows.len(), 1, "{stdout}");
    assert_eq!(rows[0]["site"], "mock");
    assert_eq!(rows[0]["posted"], 1);
    assert_eq!(rows[0]["lastUrl"], "https://mock.example/details.php?id=10");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn report_renders_one_index_entry_and_writes_json() {
    let dir = temp_path("report-index");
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
        }],
        "assist": {"siteIDs": ["mock"]}
    });
    std::fs::write(&config, config_text.to_string()).unwrap();
    let empty = bsend()
        .args(["--config", config.to_str().unwrap(), "report"])
        .output()
        .expect("run bsend report on empty index");
    let empty_stdout = String::from_utf8_lossy(&empty.stdout);
    assert!(empty.status.success(), "{:?}\n{empty_stdout}", empty);
    assert!(empty_stdout.contains("索引是空的"), "{empty_stdout}");
    assert!(empty_stdout.contains("bsend scan"), "{empty_stdout}");

    let index = serde_json::json!({
        "contents": {
            "m:report": {
                "name": "Report.Test",
                "totalSize": 123,
                "fileCount": 1,
                "manifestDigest": "",
                "torrents": {},
                "trackerHosts": [],
                "firstSeen": 0,
                "goneSince": null,
                "coverage": {
                    "mock": {
                        "status": "seeding",
                        "at": 0,
                        "url": "https://mock.example/details.php?id=20",
                        "note": ""
                    }
                },
                "source": null,
                "forbidReseed": false
            }
        }
    });
    std::fs::write(dir.join("coverage.json"), index.to_string()).unwrap();
    let json_path = dir.join("report.json");

    let out = bsend()
        .args([
            "--config",
            config.to_str().unwrap(),
            "report",
            "--top",
            "5",
            "--json",
            json_path.to_str().unwrap(),
        ])
        .output()
        .expect("run bsend report");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(stdout.contains("覆盖报告"), "{stdout}");
    assert!(stdout.contains("mock"), "{stdout}");
    assert!(stdout.contains("qB覆盖率"), "{stdout}");
    let saved = std::fs::read_to_string(&json_path).expect("report 必须写 JSON");
    assert!(saved.contains(r#""siteId": "mock""#), "{saved}");
    assert!(saved.contains(r#""contents": 1"#), "{saved}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cookies_reports_auth_expiry_and_missing_site() {
    let dir = temp_path("cookies-report");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let config = dir.join("boxsend.json");
    let config_text = serde_json::json!({
        "dataDir": dir.to_string_lossy(),
        "downloader": {"url": "http://127.0.0.1:1"},
        "sourceSites": [
            {
                "id": "alpha",
                "name": "Alpha",
                "url": "https://alpha.example/",
                "framework": "NexusPHP",
                "enabled": true
            },
            {
                "id": "beta",
                "name": "Beta",
                "url": "https://beta.example/",
                "framework": "NexusPHP",
                "enabled": true
            }
        ],
        "assist": {"siteIDs": ["alpha", "beta"]}
    });
    std::fs::write(&config, config_text.to_string()).unwrap();
    std::fs::write(
        dir.join("cookies.json"),
        serde_json::json!({
            "alpha.example": [
                {
                    "name": "c_secure_uid",
                    "value": "1",
                    "domain": "alpha.example",
                    "expirationDate": now + 86400.0
                },
                {
                    "name": "c_secure_pass",
                    "value": "x",
                    "domain": "alpha.example",
                    "expirationDate": now - 86400.0
                }
            ],
            "extra.example": [{
                "name": "token",
                "value": "t",
                "domain": "extra.example"
            }]
        })
        .to_string(),
    )
    .unwrap();

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "cookies"])
        .output()
        .expect("run bsend cookies");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(stdout.contains("alpha.example"), "{stdout}");
    assert!(stdout.contains("有"), "{stdout}");
    assert!(stdout.contains("已过期"), "{stdout}");
    assert!(stdout.contains("beta.example"), "{stdout}");
    assert!(
        stdout.contains("参与站点 2 个，有 cookie 的 1 个"),
        "{stdout}"
    );
    assert!(stdout.contains("这些站没有 cookie"), "{stdout}");

    let out = bsend()
        .args(["--config", config.to_str().unwrap(), "cookies", "--all"])
        .output()
        .expect("run bsend cookies --all");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}", out);
    assert!(stdout.contains("alpha.example"), "{stdout}");
    assert!(stdout.contains("extra.example"), "{stdout}");
    assert!(stdout.contains("会话级"), "{stdout}");
    assert!(stdout.contains("--all：共 2 个域名"), "{stdout}");

    let out = bsend()
        .args([
            "--config",
            config.to_str().unwrap(),
            "cookies",
            "--from",
            "nope",
        ])
        .output()
        .expect("run bsend cookies --from nope");
    assert!(!out.status.success(), "非法 --from 必须失败：{:?}", out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--from 只支持"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
