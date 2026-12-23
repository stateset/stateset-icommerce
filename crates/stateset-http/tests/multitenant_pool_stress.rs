//! Multi-tenant concurrency, cold-start single-flight, LRU eviction/reopen,
//! and concurrent idempotency stress tests for `stateset-http`.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::json;
use stateset_embedded::Commerce;
use stateset_http::{AppState, ServerBuilder};
use tower::ServiceExt;
use uuid::Uuid;

fn temp_tenant_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("stateset-http-stress-{label}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp tenant dir");
    dir
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_cold_start_thundering_herd_initializes_tenant_once() {
    let base = temp_tenant_dir("thundering-herd");
    let state =
        Arc::new(AppState::new(Commerce::in_memory().expect("default")).with_tenant_db_dir(&base));

    let mut handles = Vec::new();
    for _ in 0..16 {
        let state = Arc::clone(&state);
        handles.push(tokio::task::spawn_blocking(move || {
            state.commerce_for_tenant(Some("tenant-herd")).expect("resolve tenant")
        }));
    }

    let mut engines = Vec::with_capacity(16);
    for h in handles {
        engines.push(h.await.expect("join"));
    }

    // Every concurrent caller must receive the exact same Arc<Commerce> instance!
    for engine in &engines[1..] {
        assert!(
            Arc::ptr_eq(&engines[0], engine),
            "single-flight cold-start lock must return one shared Commerce instance"
        );
    }

    let metrics = state.tenant_cache_metrics();
    assert_eq!(metrics.misses, 1, "expected exactly 1 cold-start miss, got {metrics:?}");
    assert_eq!(metrics.hits, 15, "expected 15 hits after single-flight init, got {metrics:?}");
    assert_eq!(metrics.cached_dbs, 1);

    drop(engines);
    drop(state);
    let _ = std::fs::remove_dir_all(&base);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn multi_tenant_concurrent_writes_maintain_zero_cross_tenant_leakage_and_lru_reopen() {
    let base = temp_tenant_dir("isolation-lru");
    let tenant_count = 12usize;
    // Tight cache cap (4) with 12 distinct tenants forces repeated LRU eviction & durable reopen.
    // Every tenant receives its own tenant-bound bearer token (per stateset-http fail-closed auth).
    let commerce = Commerce::in_memory().expect("default");
    let mut builder = ServerBuilder::new(commerce)
        .with_bearer_auth_for_tenant("token-00", "tenant-00")
        .without_background_sweeps()
        .with_tenant_db_dir(&base)
        .with_max_tenant_dbs(4);
    for idx in 1..tenant_count {
        builder = builder
            .add_bearer_auth_for_tenant(format!("token-{idx:02}"), format!("tenant-{idx:02}"));
    }
    let router = builder.build();

    let mut write_tasks = Vec::new();
    for idx in 0..tenant_count {
        let router = router.clone();
        let tenant = format!("tenant-{idx:02}");
        let auth = format!("Bearer token-{idx:02}");
        write_tasks.push(tokio::spawn(async move {
            // Retry briefly if all 4 cache slots are momentarily in-use (429 TooManyRequests)
            for attempt in 0..40 {
                let body = json!({
                    "email": format!("user-{idx}@tenant-{idx}.example.com"),
                    "first_name": format!("First{idx}"),
                    "last_name": "Stress"
                });
                let resp = router
                    .clone()
                    .oneshot(
                        Request::builder()
                            .method("POST")
                            .uri("/api/v1/customers")
                            .header("authorization", &auth)
                            .header("x-tenant-id", &tenant)
                            .header("idempotency-key", format!("stress-cust-{idx}"))
                            .header("content-type", "application/json")
                            .body(Body::from(body.to_string()))
                            .unwrap(),
                    )
                    .await
                    .expect("oneshot");
                let status = resp.status();
                if status == StatusCode::TOO_MANY_REQUESTS && attempt < 39 {
                    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
                    continue;
                }
                if status != StatusCode::CREATED {
                    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
                        .await
                        .unwrap_or_default();
                    let body_text = String::from_utf8_lossy(&bytes);
                    panic!(
                        "tenant {tenant} customer create failed with status {status}: {body_text}"
                    );
                }
                return;
            }
            panic!("tenant {tenant} could not acquire a cache slot after retries");
        }));
    }

    for task in write_tasks {
        task.await.expect("write task join");
    }

    // Cross-tenant bearer token misuse must fail closed with 403 Forbidden.
    let cross_resp = router
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/customers")
                .header("authorization", "Bearer token-00")
                .header("x-tenant-id", "tenant-01")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("cross-tenant oneshot");
    assert_eq!(cross_resp.status(), StatusCode::FORBIDDEN);

    // Re-read every tenant (forcing eviction + reopen) and assert strict isolation!
    for idx in 0..tenant_count {
        let tenant = format!("tenant-{idx:02}");
        let auth = format!("Bearer token-{idx:02}");
        let resp = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/v1/customers")
                    .header("authorization", &auth)
                    .header("x-tenant-id", &tenant)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .expect("oneshot");
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let customers = json["customers"].as_array().expect("customers array");
        assert_eq!(
            customers.len(),
            1,
            "tenant {tenant} must see exactly 1 customer, got {customers:?}"
        );
        assert_eq!(
            customers[0]["email"],
            format!("user-{idx}@tenant-{idx}.example.com"),
            "cross-tenant data leakage detected for {tenant}"
        );
    }

    // Concurrent idempotency replay storm against one tenant must never create duplicates
    let mut storm_tasks = Vec::new();
    for _ in 0..10 {
        let router = router.clone();
        storm_tasks.push(tokio::spawn(async move {
            let body = json!({
                "email": "idempotent-storm@tenant-00.example.com",
                "first_name": "Idem",
                "last_name": "Storm"
            });
            let resp = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri("/api/v1/customers")
                        .header("authorization", "Bearer token-00")
                        .header("x-tenant-id", "tenant-00")
                        .header("idempotency-key", "storm-key-shared-1")
                        .header("content-type", "application/json")
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .expect("storm oneshot");
            resp.status()
        }));
    }

    let mut statuses = Vec::new();
    for task in storm_tasks {
        statuses.push(task.await.expect("storm join"));
    }
    // Every response must be CREATED (original/replayed) or CONFLICT (in-flight lock); never 500!
    assert!(
        statuses
            .iter()
            .all(|s| matches!(*s, StatusCode::CREATED | StatusCode::OK | StatusCode::CONFLICT)),
        "unexpected statuses during idempotency storm: {statuses:?}"
    );

    // Tenant 00 must have at most 2 customers total (original + 1 from storm, never >2!)
    let resp = router
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/customers")
                .header("authorization", "Bearer token-00")
                .header("x-tenant-id", "tenant-00")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("list tenant-00");
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let customers = json["customers"].as_array().expect("customers array");
    assert_eq!(
        customers.len(),
        2,
        "idempotency storm must create exactly one customer: {customers:?}"
    );

    drop(router);
    let _ = std::fs::remove_dir_all(&base);
}
