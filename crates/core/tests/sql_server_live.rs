#![cfg(feature = "sql-server")]
//! Live checks against a disposable SQL Server (Kbach Studio's A01-A07, A09).
//! They run only when KBACH_TEST_HOST, _PORT, _USER and _PASSWORD are set, and
//! never print the settings.

use chain_core::sql_server::{ConnectionSettings, QueryEvent, QueryEventKind, QueryOptions, SqlServer, TlsSettings};
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use tokio::sync::mpsc;

fn settings(trust: bool) -> Option<ConnectionSettings> {
    Some(ConnectionSettings {
        host: std::env::var("KBACH_TEST_HOST").ok()?,
        port: std::env::var("KBACH_TEST_PORT").ok()?.parse().ok(),
        instance: None,
        database: None,
        user: std::env::var("KBACH_TEST_USER").ok()?,
        password: std::env::var("KBACH_TEST_PASSWORD").ok()?,
        tls: TlsSettings { encrypt: None, trust_unverified_certificate: Some(trust) },
        connect_timeout_ms: Some(10_000),
    })
}

async fn session(server: &SqlServer) -> Option<String> {
    let (connection, _) = server.open_connection(settings(true)?, "test").await.expect("open connection");
    Some(server.open_session(&connection).await.expect("open session").0)
}

fn is_terminal(kind: &QueryEventKind) -> bool {
    matches!(kind, QueryEventKind::Completed { .. } | QueryEventKind::Cancelled { .. } | QueryEventKind::Failed { .. })
}

async fn run(server: &SqlServer, session: &str, id: &str, sql: &str, options: QueryOptions) -> Vec<QueryEvent> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    server
        .start_query(session, id, sql.to_string(), options, Arc::new(move |event| drop(tx.send(event))))
        .expect("start");
    collect(server, id, &mut rx).await
}

async fn collect(server: &SqlServer, id: &str, rx: &mut mpsc::UnboundedReceiver<QueryEvent>) -> Vec<QueryEvent> {
    let mut events = Vec::new();
    loop {
        let event = tokio::time::timeout(Duration::from_secs(60), rx.recv()).await.expect("event in time").expect("terminal event first");
        if matches!(event.kind, QueryEventKind::RowBatch { .. }) {
            server.acknowledge(id);
        }
        let done = is_terminal(&event.kind);
        events.push(event);
        if done {
            return events;
        }
    }
}

fn kinds(events: &[QueryEvent]) -> Vec<Value> {
    events.iter().map(|e| serde_json::to_value(&e.kind).unwrap()).collect()
}

fn rows(events: &[QueryEvent]) -> Vec<Vec<Value>> {
    kinds(events)
        .into_iter()
        .filter(|k| k["kind"] == "rowBatch")
        .flat_map(|k| k["rows"].as_array().unwrap().clone())
        .map(|r| r.as_array().unwrap().clone())
        .collect()
}

fn assert_sequence_strictly_increases(events: &[QueryEvent]) {
    for (i, event) in events.iter().enumerate() {
        assert_eq!(event.sequence, i as u64 + 1);
    }
}

#[tokio::test]
async fn a01_login_and_reachability_errors_are_structured_and_bounded() {
    let Some(good) = settings(true) else { return };
    let server = SqlServer::default();

    let mut bad_password = good.clone();
    bad_password.password = "definitely-not-the-password".into();
    let error = server.test(bad_password).await.unwrap_err();
    assert_eq!((error.code, error.reason), ("PERMISSION_DENIED", Some("LOGIN_FAILED")));
    assert_eq!(error.server.as_ref().map(|s| s.number), Some(18456));
    assert!(!error.message.contains("definitely-not-the-password"));

    let mut unreachable = good.clone();
    unreachable.host = "127.0.0.1".into();
    unreachable.port = Some(1);
    let started = std::time::Instant::now();
    let error = server.test(unreachable).await.unwrap_err();
    assert_eq!((error.code, error.reason), ("UNAVAILABLE", Some("HOST_UNREACHABLE")));
    assert!(started.elapsed() < Duration::from_secs(11));
}

#[tokio::test]
async fn a02_untrusted_certificate_is_its_own_error_unless_trusted() {
    let Some(untrusted) = settings(false) else { return };
    let server = SqlServer::default();
    let error = server.test(untrusted.clone()).await.unwrap_err();
    assert_eq!(error.reason, Some("CERTIFICATE_UNTRUSTED"), "got {error:?}");

    let mut trusted = untrusted;
    trusted.tls.trust_unverified_certificate = Some(true);
    let info = server.test(trusted).await.expect("trusted connection");
    assert!(info.encrypted);
    assert!(info.server_version.starts_with("16."));
}

#[tokio::test]
async fn a03_values_survive_exactly() {
    let Some(_) = settings(true) else { return };
    let server = SqlServer::default();
    let session = session(&server).await.unwrap();
    let sql = "SELECT CAST(9223372036854775807 AS bigint), CAST(-9223372036854775808 AS bigint), \
        CAST(12345678901234567890.1234567890 AS decimal(30,10)), CAST(NULL AS int), N'', CAST(0 AS int), \
        N'សួស្តី ខ្មែរ 🙂', CAST(922337203685477.5807 AS money), CAST(-0.0001 AS smallmoney), \
        CAST('2026-11-26 13:45:01.1234567 +07:00' AS datetimeoffset(7)), CAST('2026-11-26T13:45:01.123' AS datetime), \
        CAST(0xDEADBEEF AS varbinary(4)), CAST('6F9619FF-8B86-D011-B42D-00C04FC964FF' AS uniqueidentifier), \
        CAST(1.1 AS real), CAST(NULL AS decimal(5,2)), CAST('2026-11-26' AS date), CAST('13:45:01.12' AS time(2)), \
        CAST(1 AS bit), CAST(CAST(-5 AS decimal(10,4)) AS decimal(10,4))";
    let events = run(&server, &session, "a03", sql, QueryOptions::default()).await;
    assert_sequence_strictly_increases(&events);
    let row = rows(&events).remove(0);
    let tagged = |t: &str, v: &str| json!({"type": t, "value": v});
    assert_eq!(row[0], tagged("bigint", "9223372036854775807"));
    assert_eq!(row[1], tagged("bigint", "-9223372036854775808"));
    assert_eq!(row[2], tagged("decimal", "12345678901234567890.1234567890"));
    assert_eq!(row[3], Value::Null);
    assert_eq!(row[4], json!(""));
    assert_eq!(row[5], json!(0.0));
    assert_eq!(row[6], json!("សួស្តី ខ្មែរ 🙂"));
    assert_eq!(row[7], tagged("money", "922337203685477.5807"));
    assert_eq!(row[8], tagged("money", "-0.0001"));
    assert_eq!(row[9], tagged("datetimeoffset", "2026-11-26T13:45:01.1234567+07:00"));
    assert_eq!(row[10], tagged("datetime", "2026-11-26T13:45:01.123"));
    assert_eq!(row[11], tagged("binary", "deadbeef"));
    assert_eq!(row[12], tagged("uniqueidentifier", "6F9619FF-8B86-D011-B42D-00C04FC964FF"));
    assert_eq!(row[13], json!(1.1));
    assert_eq!(row[14], Value::Null);
    assert_eq!(row[15], tagged("date", "2026-11-26"));
    assert_eq!(row[16], tagged("time", "13:45:01.12"));
    assert_eq!(row[17], json!(true));
    assert_eq!(row[18], tagged("decimal", "-5.0000"));
}

#[tokio::test]
async fn a04_duplicate_columns_result_sets_and_print_keep_wire_order() {
    let Some(_) = settings(true) else { return };
    let server = SqlServer::default();
    let session = session(&server).await.unwrap();
    let events = run(&server, &session, "a04", "SELECT 1 AS a, 2 AS a, 3; PRINT N'hello ខ្មែរ'; SELECT 'x' AS b;", QueryOptions::default()).await;
    assert_sequence_strictly_increases(&events);
    let order: Vec<String> = kinds(&events).iter().map(|k| k["kind"].as_str().unwrap().to_string()).collect();
    assert_eq!(
        order,
        ["started", "resultSetStarted", "rowBatch", "resultSetEnded", "message", "resultSetStarted", "rowBatch", "resultSetEnded", "completed"]
    );
    let k = kinds(&events);
    let names: Vec<&str> = k[1]["columns"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["a", "a", ""]);
    assert_eq!(k[4]["text"], "hello ខ្មែរ");
    assert_eq!(k[4]["severity"], 0);
}

#[tokio::test]
async fn a05_syntax_error_permission_failure_and_dml_counts() {
    let Some(admin) = settings(true) else { return };
    let server = SqlServer::default();
    let sa = session(&server).await.unwrap();

    let events = run(&server, &sa, "syntax", "SELECT 1 +", QueryOptions::default()).await;
    let k = kinds(&events);
    assert_eq!(k[1]["kind"], "error");
    assert_eq!(k[1]["error"]["reason"], "SQL_ERROR");
    assert_eq!(k[1]["error"]["server"]["number"], 102);
    assert_eq!(k[1]["error"]["server"]["severity"], 15);
    assert_eq!(k.last().unwrap(), &json!({"kind": "completed", "truncated": false}));

    let events = run(&server, &sa, "dml", "CREATE TABLE #d(x int); INSERT #d VALUES (1),(2),(3); UPDATE #d SET x = 9 WHERE x > 1; DELETE #d;", QueryOptions::default()).await;
    let counts: Vec<u64> = kinds(&events).iter().filter(|e| e["kind"] == "affectedRows").map(|e| e["count"].as_u64().unwrap()).collect();
    assert_eq!(counts, [3, 2, 3]);

    let login = "chain_probe_a05";
    let password = "Pr0be-Only-Pw-9f3a!";
    run(&server, &sa, "mk", &format!("IF SUSER_ID('{login}') IS NOT NULL DROP LOGIN {login}; CREATE LOGIN {login} WITH PASSWORD = '{password}', CHECK_POLICY = OFF;"), QueryOptions::default()).await;
    let mut limited = admin;
    limited.user = login.into();
    limited.password = password.into();
    let (connection, _) = server.open_connection(limited, "test").await.unwrap();
    let (denied, _) = server.open_session(&connection).await.unwrap();
    let events = run(&server, &denied, "deny", "CREATE DATABASE chain_denied_a05", QueryOptions::default()).await;
    let k = kinds(&events);
    let error = k.iter().find(|e| e["kind"] == "error").expect("a permission error");
    assert_eq!(error["error"]["server"]["number"], 262);
    server.close_connection(&connection).await.unwrap();
    run(&server, &sa, "rm", &format!("DROP LOGIN {login}"), QueryOptions::default()).await;
}

#[tokio::test]
async fn a06_cancel_stops_the_request_on_the_server_and_the_session_survives() {
    let Some(_) = settings(true) else { return };
    let server = SqlServer::default();
    let (connection, _) = server.open_connection(settings(true).unwrap(), "test").await.unwrap();
    let (long, _) = server.open_session(&connection).await.unwrap();
    let (watcher, _) = server.open_session(&connection).await.unwrap();

    let spid = rows(&run(&server, &long, "spid", "SELECT @@SPID", QueryOptions::default()).await)[0][0].as_f64().unwrap() as i64;

    let (tx, mut rx) = mpsc::unbounded_channel();
    server.start_query(&long, "wait", "WAITFOR DELAY '00:00:30'".into(), QueryOptions::default(), Arc::new(move |e| drop(tx.send(e)))).unwrap();

    let probe = format!("SELECT COUNT(*) FROM sys.dm_exec_requests WHERE session_id = {spid} AND command LIKE 'WAITFOR%'");
    let mut seen = 0.0;
    for n in 0..20 {
        seen = rows(&run(&server, &watcher, &format!("p{n}"), &probe, QueryOptions::default()).await)[0][0].as_f64().unwrap();
        if seen == 1.0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(seen, 1.0, "the request must be visible on the server before cancelling");

    let started = std::time::Instant::now();
    server.cancel_query("wait").unwrap();
    let events = collect(&server, "wait", &mut rx).await;
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(kinds(&events).last().unwrap(), &json!({"kind": "cancelled", "sessionUsable": true}));

    let gone = rows(&run(&server, &watcher, "after", &probe, QueryOptions::default()).await)[0][0].as_f64().unwrap();
    assert_eq!(gone, 0.0, "the request must be gone on the server");

    let again = run(&server, &long, "again", "SELECT 42", QueryOptions::default()).await;
    assert_eq!(rows(&again)[0][0], json!(42.0));
}

#[tokio::test]
async fn a07_temp_tables_and_transactions_persist_cancel_leaves_them_open_sessions_are_isolated() {
    let Some(_) = settings(true) else { return };
    let server = SqlServer::default();
    let (connection, _) = server.open_connection(settings(true).unwrap(), "test").await.unwrap();
    let (a, _) = server.open_session(&connection).await.unwrap();
    let (b, _) = server.open_session(&connection).await.unwrap();

    run(&server, &a, "1", "CREATE TABLE #t(x int); BEGIN TRAN; INSERT #t VALUES (1);", QueryOptions::default()).await;
    let state = run(&server, &a, "2", "SELECT @@TRANCOUNT, (SELECT COUNT(*) FROM #t)", QueryOptions::default()).await;
    assert_eq!(rows(&state)[0], vec![json!(1.0), json!(1.0)]);

    let (tx, mut rx) = mpsc::unbounded_channel();
    server.start_query(&a, "3", "WAITFOR DELAY '00:00:30'".into(), QueryOptions::default(), Arc::new(move |e| drop(tx.send(e)))).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    server.cancel_query("3").unwrap();
    collect(&server, "3", &mut rx).await;

    let after = run(&server, &a, "4", "SELECT @@TRANCOUNT, (SELECT COUNT(*) FROM #t)", QueryOptions::default()).await;
    assert_eq!(rows(&after)[0], vec![json!(1.0), json!(1.0)], "cancel must leave the transaction and temp table alone");

    let other = run(&server, &b, "5", "SELECT OBJECT_ID('tempdb..#t'), @@TRANCOUNT", QueryOptions::default()).await;
    assert_eq!(rows(&other)[0], vec![Value::Null, json!(0.0)]);
}

#[tokio::test]
async fn row_cap_truncates_and_stops_the_request() {
    let Some(_) = settings(true) else { return };
    let server = SqlServer::default();
    let session = session(&server).await.unwrap();
    let sql = "SELECT TOP (100000) n FROM (SELECT ROW_NUMBER() OVER (ORDER BY (SELECT 1)) n FROM sys.all_objects a CROSS JOIN sys.all_objects b) t";
    let events = run(&server, &session, "cap", sql, QueryOptions { max_rows: Some(2500), timeout_ms: None }).await;
    assert_eq!(rows(&events).len(), 2500);
    let k = kinds(&events);
    assert!(k.iter().any(|e| e["kind"] == "resultSetEnded" && e["truncated"] == true && e["rowCount"] == 2500));
    assert_eq!(k.last().unwrap(), &json!({"kind": "completed", "truncated": true}));
    let again = run(&server, &session, "after", "SELECT 1", QueryOptions::default()).await;
    assert_eq!(rows(&again)[0][0], json!(1.0));
}

#[tokio::test]
async fn sql_variant_is_unsupported_and_clr_types_arrive_named_as_hex_without_breaking_the_stream() {
    let Some(_) = settings(true) else { return };
    let server = SqlServer::default();
    let session = session(&server).await.unwrap();
    let sql = "SELECT CAST(1 AS sql_variant), hierarchyid::Parse('/1/'), geography::Point(1, 2, 4326), geometry::Point(1, 2, 0), 5, CAST(NULL AS sql_variant)";
    let events = run(&server, &session, "u", sql, QueryOptions::default()).await;
    let row = rows(&events).remove(0);
    let k = kinds(&events);
    let types: Vec<&str> = k.iter().find(|e| e["kind"] == "resultSetStarted").unwrap()["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["sqlType"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["sql_variant", "hierarchyid", "geography", "geometry", "int", "sql_variant"]);
    assert_eq!(row[0], json!({"type": "unsupported", "value": "sql_variant"}));
    // CLR values arrive as hex of their serialized bytes, tagged binary.
    for clr in &row[1..4] {
        assert_eq!(clr["type"], "binary");
        let hex = clr["value"].as_str().unwrap();
        assert!(!hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }
    assert_eq!(row[1]["value"], "58"); // hierarchyid '/1/' serializes to 0x58
    assert_eq!(row[4], json!(5.0));
    assert_eq!(row[5], Value::Null);
    let again = run(&server, &session, "after", "SELECT 7", QueryOptions::default()).await;
    assert_eq!(rows(&again)[0][0], json!(7.0));
}

const MILLION_ROWS: &str = "SELECT TOP (1000000) CAST(ROW_NUMBER() OVER (ORDER BY (SELECT 1)) AS int) n FROM sys.all_objects a CROSS JOIN sys.all_objects b";

#[tokio::test]
async fn a09_the_producer_waits_for_acknowledgements_and_a_full_window_can_still_be_cancelled() {
    let Some(_) = settings(true) else { return };
    let server = SqlServer::default();
    let session = session(&server).await.unwrap();

    let (tx, mut rx) = mpsc::unbounded_channel();
    server.start_query(&session, "slow", MILLION_ROWS.into(), QueryOptions::default(), Arc::new(move |e| drop(tx.send(e)))).unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    let mut batches = 0;
    let mut terminal_seen = false;
    while let Ok(event) = rx.try_recv() {
        batches += usize::from(matches!(event.kind, QueryEventKind::RowBatch { .. }));
        terminal_seen |= is_terminal(&event.kind);
    }
    assert_eq!(batches, 4, "without acknowledgements exactly the window of 4 batches may be in flight");
    assert!(!terminal_seen);

    let started = std::time::Instant::now();
    server.cancel_query("slow").unwrap();
    let events = collect(&server, "slow", &mut rx).await;
    assert!(started.elapsed() < Duration::from_secs(8));
    assert_eq!(kinds(&events).last().unwrap(), &json!({"kind": "cancelled", "sessionUsable": true}));

    let events = run(&server, &session, "all", MILLION_ROWS, QueryOptions::default()).await;
    assert_eq!(rows(&events).len(), 1_000_000);
    assert_eq!(kinds(&events).last().unwrap(), &json!({"kind": "completed", "truncated": false}));
}

/// A TCP relay whose connections can be cut on demand, to stand in for a dropped network.
struct Relay {
    port: u16,
    cut: Arc<tokio::sync::Notify>,
}

async fn relay(to: String) -> Relay {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let cut = Arc::new(tokio::sync::Notify::new());
    let cut_for_task = cut.clone();
    tokio::spawn(async move {
        while let Ok((mut inbound, _)) = listener.accept().await {
            let to = to.clone();
            let cut = cut_for_task.clone();
            tokio::spawn(async move {
                let Ok(mut outbound) = tokio::net::TcpStream::connect(to).await else { return };
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound) => {}
                    _ = cut.notified() => {}
                }
            });
        }
    });
    Relay { port, cut }
}

#[tokio::test]
async fn a09_a_dropped_connection_fails_the_execution_and_nothing_is_replayed() {
    let Some(direct) = settings(true) else { return };
    let server = SqlServer::default();
    let watcher = session(&server).await.unwrap();
    run(&server, &watcher, "mk", "CREATE TABLE ##a09(x int)", QueryOptions::default()).await;

    let relay = relay(format!("{}:{}", direct.host, direct.port.unwrap())).await;
    let mut through_relay = direct.clone();
    through_relay.host = "127.0.0.1".into();
    through_relay.port = Some(relay.port);
    let (connection, _) = server.open_connection(through_relay, "test").await.unwrap();
    let (victim, _) = server.open_session(&connection).await.unwrap();

    let (tx, mut rx) = mpsc::unbounded_channel();
    server.start_query(&victim, "write", "WAITFOR DELAY '00:00:04'; INSERT ##a09 VALUES (1);".into(), QueryOptions::default(), Arc::new(move |e| drop(tx.send(e)))).unwrap();
    tokio::time::sleep(Duration::from_millis(700)).await;
    relay.cut.notify_waiters();

    let events = collect(&server, "write", &mut rx).await;
    let last = kinds(&events).pop().unwrap();
    assert_eq!(last["kind"], "failed", "got {last}");

    let error = server.start_query(&victim, "again", "SELECT 1".into(), QueryOptions::default(), Arc::new(|_| {})).unwrap_err();
    assert_eq!(error.reason, Some("SESSION_LOST"));

    tokio::time::sleep(Duration::from_secs(6)).await;
    let count = rows(&run(&server, &watcher, "count", "SELECT COUNT(*) FROM ##a09", QueryOptions::default()).await)[0][0].as_f64().unwrap();
    assert_eq!(count, 0.0, "the write must neither commit nor be replayed");
}
