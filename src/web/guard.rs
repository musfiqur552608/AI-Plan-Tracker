//! Keeps other websites open in the same browser from reading or changing this one.

use axum::{
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

pub async fn guard(State(port): State<u16>, request: Request, next: Next) -> Response {
    let ok = {
        let header = |name| request.headers().get(name).and_then(|v| v.to_str().ok());
        allowed(request.method().is_safe(), header(header::HOST), header(header::ORIGIN), port)
    };
    if ok {
        next.run(request).await
    } else {
        (StatusCode::FORBIDDEN, "এই ঠিকানা থেকে ঢোকা যাবে না").into_response()
    }
}

/// The host check stops foreign names that resolve to this PC; the origin check stops foreign forms.
pub fn allowed(safe: bool, host: Option<&str>, origin: Option<&str>, port: u16) -> bool {
    let Some(host) = host else { return false };
    if ![format!("127.0.0.1:{port}"), format!("localhost:{port}")].iter().any(|own| own == host) {
        return false;
    }
    safe || origin.is_some_and(|o| o.strip_prefix("http://") == Some(host))
}
