//! The loopback server's gates, over its real router.

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
    response::Response,
};
use http_body_util::BodyExt;
use kasumi_console::http::{Console, TOKEN_HEADER, router};
use std::sync::Arc;
use tower::ServiceExt;

const PORT: u16 = 9460;
const HOST: &str = "127.0.0.1:9460";
const TOKEN: &str = "correct";

fn request(method: &str, path: &str) -> axum::http::request::Builder {
    Request::builder().method(method).uri(path)
}

async fn send(read_only: bool, request: Request<Body>) -> Response {
    router(Arc::new(Console::new(PORT, read_only, TOKEN)))
        .oneshot(request)
        .await
        .unwrap()
}

async fn body(response: Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[tokio::test]
async fn only_this_address_is_served() {
    for host in [
        "evil.example",
        "evil.example:9460",
        "127.0.0.1",
        "127.0.0.1:9461",
    ] {
        let request = request("GET", "/").header(header::HOST, host);
        let response = send(false, request.body(Body::empty()).unwrap()).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{host}");
    }
    let unnamed = send(false, request("GET", "/").body(Body::empty()).unwrap()).await;
    assert_eq!(unnamed.status(), StatusCode::FORBIDDEN);
    for host in [HOST, "localhost:9460"] {
        let request = request("GET", "/").header(header::HOST, host);
        let response = send(false, request.body(Body::empty()).unwrap()).await;
        assert_eq!(response.status(), StatusCode::OK);
        let policy = &response.headers()[header::CONTENT_SECURITY_POLICY];
        assert!(policy.to_str().unwrap().contains("script-src 'self'"));
        assert!(!policy.to_str().unwrap().contains("unsafe"));
    }
}

#[tokio::test]
async fn another_origin_is_refused_even_with_the_token() {
    for (origin, expected) in [
        ("http://evil.example", StatusCode::FORBIDDEN),
        ("https://127.0.0.1:9460", StatusCode::FORBIDDEN),
        ("null", StatusCode::FORBIDDEN),
        ("http://127.0.0.1:9460", StatusCode::OK),
    ] {
        let request = request("GET", "/api/state")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, origin)
            .header(TOKEN_HEADER, TOKEN);
        let response = send(false, request.body(Body::empty()).unwrap()).await;
        assert_eq!(response.status(), expected, "{origin}");
    }
}

#[tokio::test]
async fn every_api_route_needs_the_token() {
    for (method, path) in [
        ("GET", "/api/state"),
        ("POST", "/api/call"),
        ("POST", "/api/instances/add"),
        ("POST", "/api/instances/remove"),
    ] {
        for token in [None, Some(""), Some("wrong")] {
            let mut request = request(method, path).header(header::HOST, HOST);
            if let Some(token) = token {
                request = request.header(TOKEN_HEADER, token);
            }
            let response = send(false, request.body(Body::from("{}")).unwrap()).await;
            assert_eq!(
                response.status(),
                StatusCode::UNAUTHORIZED,
                "{method} {path}"
            );
        }
    }
}

async fn call(read_only: bool, operation: &str) -> (StatusCode, String) {
    let request = request("POST", "/api/call")
        .header(header::HOST, HOST)
        .header(TOKEN_HEADER, TOKEN)
        .body(Body::from(format!(
            r#"{{"instance":"i","identity":"x","node":null,"operation":"{operation}","input":null}}"#
        )))
        .unwrap();
    let response = send(read_only, request).await;
    (response.status(), body(response).await)
}

#[tokio::test]
async fn a_read_only_console_refuses_changes_before_anything_else() {
    let (status, body) = call(true, "set_suspended").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body.contains("READ_ONLY") && body.contains("not_applied"),
        "{body}"
    );
    // A read passes the gate and then finds no such instance.
    let (_, body) = call(true, "read_schema").await;
    assert!(body.contains("NOT_FOUND"), "{body}");
    let (_, body) = call(false, "set_suspended").await;
    assert!(body.contains("NOT_FOUND"), "{body}");
    let (status, _) = call(false, "drop_everything").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn every_module_the_page_imports_is_served() {
    let mut wanted = vec!["/app.js".to_owned()];
    let mut seen = 0;
    while seen < wanted.len() {
        let path = wanted[seen].clone();
        seen += 1;
        let request = request("GET", &path).header(header::HOST, HOST);
        let response = send(false, request.body(Body::empty()).unwrap()).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        for line in body(response).await.lines() {
            if let Some((_, module)) = line.split_once(" from \"./") {
                let module = format!("/{}", module.trim_end_matches("\";"));
                if !wanted.contains(&module) {
                    wanted.push(module);
                }
            }
        }
    }
    assert!(wanted.contains(&"/leaders.js".to_owned()), "{wanted:?}");
}
