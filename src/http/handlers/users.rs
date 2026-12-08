use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::json;

use crate::http::json::{self, ApiResponse};
use crate::models::User;

#[laravel::query]
pub struct Search {
    #[validate(required, min_length(2), max_length(100))]
    q: String,
}

/// Finds other active users by name, email, or username, to add them to a group...
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(search): Query<Search>,
) -> laravel::Result<ApiResponse> {
    let term = search.q.trim();

    let users = User::query()
        .filter(User::name.contains(term) | User::email.contains(term) | User::username.contains(term))
        .filter(User::is_active.eq(true) & User::id.ne(user.id))
        .order_by(User::name)
        .limit(15)
        .get()
        .await?;

    let data: Vec<_> = users
        .iter()
        .map(|user| {
            json!({
                "id": user.id,
                "name": user.name,
                "email": user.email,
                "username": user.username,
                "avatar": user.avatar,
            })
        })
        .collect();

    Ok(json::data(data))
}
