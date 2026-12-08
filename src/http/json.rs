//! The response envelope the mobile app reads: `{ message?, data?, meta? }`...

use laravel::pagination::Paginator;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::lang;

pub type ApiResponse = (StatusCode, Json<Value>);

pub fn data(data: impl Serialize) -> ApiResponse {
    (StatusCode::OK, Json(json!({ "data": data })))
}

pub fn message(key: &str) -> ApiResponse {
    (StatusCode::OK, Json(json!({ "message": lang::t(key) })))
}

pub fn saved(key: &str, data: impl Serialize) -> ApiResponse {
    (StatusCode::OK, Json(json!({ "message": lang::t(key), "data": data })))
}

pub fn created(key: &str, data: impl Serialize) -> ApiResponse {
    (
        StatusCode::CREATED,
        Json(json!({ "message": lang::t(key), "data": data })),
    )
}

pub fn paginated<T: Serialize>(page: Paginator<T>) -> ApiResponse {
    paginated_with(page, json!({}))
}

/// A page of results, with extra values merged into `meta`...
pub fn paginated_with<T: Serialize>(page: Paginator<T>, extra: Value) -> ApiResponse {
    let mut meta = json!({
        "current_page": page.current_page(),
        "last_page": page.last_page(),
        "per_page": page.per_page(),
        "total": page.total(),
    });

    if let (Some(meta), Value::Object(extra)) = (meta.as_object_mut(), extra) {
        meta.extend(extra);
    }

    (StatusCode::OK, Json(json!({ "data": page.items(), "meta": meta })))
}

/// Stops the request with a translated message and the given status...
pub fn abort(status: u16, key: &str) -> laravel::Error {
    laravel::abort_with(status, lang::t(key))
}
