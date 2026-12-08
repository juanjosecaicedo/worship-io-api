#![allow(dead_code)]

use app::models::{Group, GroupMember, GroupRole, User};
use laravel::model::create;

pub async fn user(email: &str) -> laravel::Result<User> {
    let username = email.split('@').next().unwrap_or(email).to_owned();

    create!(User::factory() { email, username }).await
}

/// A group whose creator is its admin...
pub async fn group_of(admin: &User) -> laravel::Result<Group> {
    let group = create!(Group {
        name: "Alabanza Central",
        created_by: admin.id,
        timezone: "America/Bogota"
    })
    .await?;

    join(&group, admin, GroupRole::Admin).await?;

    Ok(group)
}

pub async fn join(group: &Group, user: &User, role: GroupRole) -> laravel::Result<GroupMember> {
    create!(GroupMember {
        group_id: group.id,
        user_id: user.id,
        role,
        joined_at: laravel::time::today(),
    })
    .await
}

/// The primary resource's ID in a JSON:API response...
pub fn id(response: &laravel::testing::TestResponse) -> i64 {
    response.json()["data"]["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("a resource ID")
}
