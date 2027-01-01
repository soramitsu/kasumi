//! The loopback web server.
//!
//! Any page in the operator's browser can send requests to a loopback port, and
//! DNS can point a hostile name at it. So every request must name this server in
//! `Host`, a browser's `Origin` must be this server, and every API request must
//! carry the token printed at start, in a header no other origin can set.

use crate::{
    bridge::{Failure, Operation, Outcome, Target},
    instances::Instances,
};
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::Arc};

pub const TOKEN_HEADER: &str = "x-kasumi-console";
const MAX_BODY_BYTES: usize = 9 << 20;
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
    connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub struct Console {
    pub instances: Instances,
    read_only: bool,
    port: u16,
    token_digest: [u8; 32],
}

impl Console {
    pub fn new(port: u16, read_only: bool, token: &str) -> Self {
        Self {
            instances: Instances::default(),
            read_only,
            port,
            token_digest: Sha256::digest(token).into(),
        }
    }

    /// 244 random bits from the operating system.
    pub fn random_token() -> String {
        let (a, b) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
        hex::encode([a.into_bytes(), b.into_bytes()].concat())
    }

    /// Comparing digests leaves nothing for response timing to reveal.
    fn accepts(&self, headers: &HeaderMap) -> bool {
        headers
            .get(TOKEN_HEADER)
            .is_some_and(|sent| <[u8; 32]>::from(Sha256::digest(sent)) == self.token_digest)
    }

    fn is_own_authority(&self, authority: &str) -> bool {
        ["127.0.0.1", "localhost"]
            .iter()
            .any(|host| authority == format!("{host}:{}", self.port))
    }

    fn is_own_request(&self, headers: &HeaderMap) -> bool {
        let named = headers
            .get(header::HOST)
            .and_then(|host| host.to_str().ok())
            .is_some_and(|host| self.is_own_authority(host));
        named
            && headers.get(header::ORIGIN).is_none_or(|origin| {
                origin
                    .to_str()
                    .ok()
                    .and_then(|origin| origin.strip_prefix("http://"))
                    .is_some_and(|authority| self.is_own_authority(authority))
            })
    }
}

pub fn router(console: Arc<Console>) -> Router {
    let api = Router::new()
        .route("/api/state", get(state))
        .route("/api/instances/add", post(add_instance))
        .route("/api/instances/remove", post(remove_instance))
        .route("/api/call", post(call))
        .layer(middleware::from_fn_with_state(
            console.clone(),
            require_token,
        ))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES));
    Router::new()
        .merge(api)
        .fallback(asset)
        .layer(middleware::from_fn_with_state(console.clone(), guard))
        .with_state(console)
}

async fn guard(State(console): State<Arc<Console>>, request: Request, next: Next) -> Response {
    let mut response = if console.is_own_request(request.headers()) {
        next.run(request).await
    } else {
        refuse(
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            "open the address the console printed",
        )
    };
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

async fn require_token(
    State(console): State<Arc<Console>>,
    request: Request,
    next: Next,
) -> Response {
    if console.accepts(request.headers()) {
        next.run(request).await
    } else {
        refuse(
            StatusCode::UNAUTHORIZED,
            "CONSOLE_TOKEN",
            "this page's access token is missing or from an earlier run. Open the address the console printed",
        )
    }
}

fn refuse(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    failed(status, &Failure::new(code, message))
}

fn failed(status: StatusCode, failure: &Failure) -> Response {
    reply(status, &json!({ "error": failure }))
}

/// `serde_json` prints numbers with their exact text; axum's `Json` would too,
/// but would answer an unprintable value with its error text.
fn reply(status: StatusCode, value: &Value) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response()
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, Failure> {
    serde_json::from_slice(body)
        .map_err(|error| Failure::new("INVALID_ARGUMENT", error.to_string()))
}

async fn state(State(console): State<Arc<Console>>) -> Response {
    reply(
        StatusCode::OK,
        &json!({
            "version": env!("CARGO_PKG_VERSION"),
            "read_only": console.read_only,
            "instances": console.instances.views(),
        }),
    )
}

async fn add_instance(State(console): State<Arc<Console>>, body: Bytes) -> Response {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Input {
        path: PathBuf,
    }
    let input: Input = match parse(&body) {
        Ok(input) => input,
        Err(failure) => return failed(StatusCode::BAD_REQUEST, &failure),
    };
    match console.instances.add(&input.path) {
        Ok(instance) => reply(StatusCode::OK, &json!({ "result": instance.view() })),
        Err(error) => refuse(
            StatusCode::UNPROCESSABLE_ENTITY,
            "INVALID_ARGUMENT",
            format!("{error:#}"),
        ),
    }
}

async fn remove_instance(State(console): State<Arc<Console>>, body: Bytes) -> Response {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Input {
        instance: String,
    }
    match parse::<Input>(&body) {
        Ok(input) => reply(
            StatusCode::OK,
            &json!({ "result": console.instances.remove(&input.instance) }),
        ),
        Err(failure) => failed(StatusCode::BAD_REQUEST, &failure),
    }
}

async fn call(State(console): State<Arc<Console>>, body: Bytes) -> Response {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Call {
        instance: String,
        identity: String,
        node: Option<u64>,
        operation: Operation,
        #[serde(default)]
        input: Value,
    }
    let call: Call = match parse(&body) {
        Ok(call) => call,
        Err(failure) => return failed(StatusCode::BAD_REQUEST, &failure),
    };
    let refused = |code: &str, message: &str| {
        failed(
            StatusCode::UNPROCESSABLE_ENTITY,
            &Failure {
                outcome: call.operation.writes().then_some(Outcome::NotApplied),
                ..Failure::new(code, message)
            },
        )
    };
    if console.read_only && call.operation.writes() {
        return refused("READ_ONLY", "this console was started with --read-only");
    }
    let instance = console.instances.get(&call.instance);
    let Some(identity) = instance.as_ref().and_then(|i| i.identity(&call.identity)) else {
        return refused("NOT_FOUND", "this instance or identity is no longer open");
    };
    let identity = identity.clone();
    let writes = call.operation.writes();
    // A change keeps running when the browser goes away, so closing the tab
    // cannot cut off one that the server has already started.
    let work = tokio::spawn(async move {
        let target = Target {
            identity: &identity,
            node: call.node,
        };
        target.run(call.operation, &call.input).await
    });
    match work.await {
        Ok(Ok(result)) => reply(StatusCode::OK, &json!({ "result": result })),
        Ok(Err(failure)) => failed(StatusCode::UNPROCESSABLE_ENTITY, &failure),
        Err(_) => failed(
            StatusCode::INTERNAL_SERVER_ERROR,
            &Failure {
                outcome: writes.then_some(Outcome::Unknown),
                ..Failure::new("INTERNAL", "the console stopped working on this request")
            },
        ),
    }
}

/// The page: path, content type, file under `ui/`.
macro_rules! assets {
    ($($path:literal => $kind:literal, $file:literal;)*) => {
        const ASSETS: &[(&str, &str, &str, &str)] = &[
            $(($path, $kind, $file, include_str!(concat!("../ui/", $file))),)*
        ];
    };
}
assets! {
    "/" => "text/html; charset=utf-8", "index.html";
    "/console.css" => "text/css; charset=utf-8", "console.css";
    "/icon.svg" => "image/svg+xml", "icon.svg";
    "/app.js" => "text/javascript; charset=utf-8", "app.js";
    "/api.js" => "text/javascript; charset=utf-8", "api.js";
    "/charts.js" => "text/javascript; charset=utf-8", "charts.js";
    "/dom.js" => "text/javascript; charset=utf-8", "dom.js";
    "/drafts.js" => "text/javascript; charset=utf-8", "drafts.js";
    "/filter.js" => "text/javascript; charset=utf-8", "filter.js";
    "/json.js" => "text/javascript; charset=utf-8", "json.js";
    "/leaders.js" => "text/javascript; charset=utf-8", "leaders.js";
    "/review.js" => "text/javascript; charset=utf-8", "review.js";
    "/views.js" => "text/javascript; charset=utf-8", "views.js";
}

async fn asset(request: Request) -> Response {
    let path = request.uri().path();
    let Some((_, kind, file, embedded)) = ASSETS.iter().find(|(name, ..)| *name == path) else {
        return refuse(StatusCode::NOT_FOUND, "NOT_FOUND", "no such page");
    };
    // A debug build serves the working copy, so a page edit needs no rebuild.
    let body = if cfg!(debug_assertions) {
        std::fs::read_to_string(format!("{}/ui/{file}", env!("CARGO_MANIFEST_DIR")))
            .unwrap_or_else(|_| (*embedded).to_owned())
    } else {
        (*embedded).to_owned()
    };
    ([(header::CONTENT_TYPE, *kind)], body).into_response()
}
