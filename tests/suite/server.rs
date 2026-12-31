//! What only the server promises. IDs refer to `docs/specs/server-backend.md`.

use crate::kit::*;
use serde_json::{Value, json};
use std::{thread, time::Duration};
use trk::{
    storage::{self, Change, Error, Place},
    tracker::{Copy, Failure},
};

fn open(settings: Value) -> storage::Result<Box<dyn storage::Backend>> {
    let place = Place { tracker: "product".into(), directory: ".".into(), data: ".".into() };
    storage::open(settings.as_object().unwrap(), &place)
}

#[test]
fn sv_02_only_a_current_token_is_accepted() {
    let team = Team::new("server");
    let url = team.settings(0).0["url"].clone();
    let with = |token: &str| open(json!({"backend": "server", "url": url, "token": token})).unwrap();
    let denied = |token: &str| matches!(with(token).sync(None), Err(Error::Denied(_)));
    let old = add_member(&team.root.0.join("server"), "ben");
    assert!(with(&old).sync(None).is_ok());
    assert!(denied("wrong") && denied("trk_") && denied(&old[..old.len() - 1]));
    let new = add_member(&team.root.0.join("server"), "ben");
    assert!(denied(&old));
    let base = with(&new).sync(None).unwrap().revision;
    assert!(matches!(with(&old).commit(&base, &[Change::delete("tracker")], &command("write")), Err(Error::Denied(_))));
    assert!(team.open(0).sync(None).is_ok(), "other members keep their token");
    assert_eq!(team.state().revision().unwrap(), Some(base));
    assert!(matches!(open(json!({"backend": "server", "url": url})), Err(Error::Denied(reason)) if reason.contains("TRK_TOKEN")));
    let stored = std::fs::read_to_string(team.root.0.join("server/members.json")).unwrap();
    assert!(!stored.contains(&new) && !stored.contains(&new[4..]));
}

/// SV-04: a proxy from the environment would read the token of a connection without encryption.
#[test]
fn sv_04_no_proxy_sees_the_token() {
    let team = Team::new("server");
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let address = format!("http://{}", proxy.local_addr().unwrap());
    let mut writer = writer_command(&team, 0, "w", 1, None)
        .envs(["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"].map(|v| (v, &address)))
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while writer.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(20) {
        if proxy.accept().is_ok() {
            writer.kill().unwrap();
            panic!("the proxy was asked");
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(writer.wait().unwrap().success());
}

/// Service managers stop a server with SIGTERM. The tracker file must then be complete by itself, so that it can be copied or replaced.
#[test]
fn a_stopped_server_leaves_one_file_per_tracker() {
    let team = Team::new("server");
    add_issue(&*team.open(0), &mut Copy::in_memory(), "a").unwrap();
    let data = team.root.0.join("server");
    assert!(data.join("product.db-wal").exists());
    let mut server = team.server.lock().unwrap().take().unwrap();
    assert!(std::process::Command::new("kill").arg(server.child.id().to_string()).status().unwrap().success());
    assert!(server.child.wait().unwrap().success());
    assert!(!data.join("product.db-wal").exists());
}

#[test]
fn sv_03_a_killed_server_loses_no_acknowledged_change() {
    let team = Team::new("server");
    let stored: Vec<u64> = thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|w| {
                let backend = team.open(w);
                scope.spawn(move || {
                    let mut copy = Copy::in_memory();
                    let mut numbers = Vec::new();
                    for i in 0..40 {
                        // As a person or agent would, repeat the same command while the server is away.
                        let id = format!("w{w}-{i}");
                        let number = (0..400).find_map(|_| match add_issue(&*backend, &mut copy, &id) {
                            Ok(number) => Some(number),
                            Err(Failure::Refused(reason)) => panic!("{reason}"),
                            Err(_) => {
                                thread::sleep(Duration::from_millis(25));
                                None
                            }
                        });
                        numbers.push(number.expect("the server came back"));
                    }
                    numbers
                })
            })
            .collect();
        for _ in 0..2 {
            thread::sleep(Duration::from_millis(150));
            let mut server = team.server.lock().unwrap();
            let address = server.as_ref().unwrap().address.clone();
            drop(server.take());
            *server = Some(serve(&team.root.0.join("server"), address.strip_prefix("http://").unwrap()));
        }
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let mut sorted = stored.clone();
    sorted.sort();
    assert_eq!(sorted, (1..=80).collect::<Vec<_>>());
    assert_eq!(team.state().records().unwrap().len(), 81);
}

#[test]
fn sv_04_a_token_is_not_sent_unencrypted_to_another_machine() {
    let try_url = |url: &str, allow: bool| open(json!({"backend": "server", "url": url, "token": "t", "allow_http": allow})).map(|_| ());
    for url in [
        "http://10.0.0.5:7340/product",
        "http://localhost.example.invalid/product",
        "http://127.0.0.1@example.invalid/product",
        "ftp://localhost/product",
        "product",
    ] {
        assert!(matches!(try_url(url, false), Err(Error::Denied(_))), "{url}");
    }
    for url in ["https://trk.example.invalid/product", "http://localhost:7340/product", "http://127.0.0.1:7340/product", "http://[::1]:7340/product"] {
        assert_eq!(try_url(url, false), Ok(()), "{url}");
    }
    assert_eq!(try_url("http://10.0.0.5:7340/product", true), Ok(()));
}

#[test]
fn sv_05_tracker_names_cannot_leave_the_data_folder() {
    let team = Team::empty("server");
    let (settings, _) = team.settings(0);
    let base = settings["url"].as_str().unwrap().strip_suffix("/product").unwrap().to_owned();
    for name in ["..%2Fescape", "%2e%2e%2fescape", "Upper", "a.b", "a%00b", "a%20b", &"a".repeat(65)] {
        let backend = open(json!({"backend": "server", "url": format!("{base}/{name}"), "token": settings["token"]})).unwrap();
        assert!(matches!(backend.create(&start(), &command("create")), Err(Error::Denied(_))), "{name}");
    }
    let files: Vec<_> = std::fs::read_dir(team.root.0.join("server")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files, ["members.json"]);
    assert!(!team.root.0.join("escape.db").exists());
}

#[test]
fn an_absent_server_is_temporary() {
    let backend = open(json!({"backend": "server", "url": "http://127.0.0.1:1/product", "token": "t"})).unwrap();
    assert!(matches!(backend.sync(None), Err(Error::Unreachable(_))));
    let base = storage::Revision("1-x".into());
    assert!(matches!(backend.commit(&base, &[], &command("write")), Err(Error::Unreachable(_))));
}

/// A server that accepts connections but never answers, such as one that has been suspended.
#[test]
fn a_silent_server_ends_the_command_within_its_time_limit() {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let settings =
        |seconds: u64| json!({"backend": "server", "url": format!("http://{}/x", silent.local_addr().unwrap()), "token": "t", "timeout_seconds": seconds});
    let place = Place { tracker: "x".into(), directory: ".".into(), data: ".".into() };
    let start = std::time::Instant::now();
    assert!(storage::open(settings(1).as_object().unwrap(), &place).unwrap().sync(None).is_err());
    assert!(start.elapsed() < Duration::from_secs(20), "took {:?}", start.elapsed());
    assert!(matches!(storage::open(settings(0).as_object().unwrap(), &place), Err(Error::Denied(reason)) if reason.contains("1 to 3600")));
}

#[test]
fn sv_06_tr_12_st_14_bu_29_a_server_without_evidence_support_never_confirms_a_gap() {
    // Older servers return 400 on unknown request variants, before storage access.
    let server = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let socket = server.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let url = format!("http://{}/product", socket.local_addr().unwrap());
    server.spawn(async move {
        let routes = axum::Router::new().route("/product", axum::routing::post(|| async { axum::http::StatusCode::BAD_REQUEST }));
        axum::serve(socket, routes).await.unwrap();
    });
    let backend = open(json!({"backend":"server","url":url,"token":"t","timeout_seconds":10})).unwrap();
    let prior = storage::Revision("1-x".into());
    for failure in [backend.removed().unwrap_err(), backend.republish(&prior, &[], &command("upgrade")).unwrap_err()] {
        let Error::Denied(reason) = failure else { panic!("{failure}") };
        assert!(reason.contains("400") && reason.contains("trk serve") && reason.len() <= 128, "{reason}");
    }
}
