pub mod events;
pub mod members;
pub mod songs;

use laravel::auth::Authenticated;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;

use crate::http::json::{self, ApiResponse};
use crate::models::{Group, GroupMember, GroupPolicy, GroupRole, User};

#[laravel::input(fills = Group)]
#[validate(authenticated)]
pub struct NewGroup {
    #[validate(required, max_length(100))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    #[validate(hex_color)]
    pub color: Sometimes<String>,
    pub avatar: Option<String>,
    #[validate(timezone)]
    pub timezone: Sometimes<String>,
}

#[laravel::input(fills = Group)]
#[validate(authenticated)]
pub struct EditGroup {
    #[validate(required, max_length(100))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    #[validate(required, hex_color)]
    pub color: Sometimes<String>,
    pub avatar: Sometimes<Option<String>>,
    #[validate(required, timezone)]
    pub timezone: Sometimes<String>,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<ApiResponse> {
    let groups = Group::query()
        .filter(Group::is_active.eq(true))
        .has_where(
            Group::members,
            GroupMember::user_id.eq(user.id) & GroupMember::is_active.eq(true),
        )
        .with((Group::creator, Group::active_members.with(GroupMember::user)))
        .with_count(Group::active_members)
        .order_by(Group::name)
        .get()
        .await?;

    Ok(json::data(groups))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewGroup>,
) -> laravel::Result<ApiResponse> {
    let mut group = db::transaction(async |_| {
        let group = create!(Group {
            created_by: user.id,
            ..&input
        })
        .await?;

        create!(GroupMember {
            group_id: group.id,
            user_id: user.id,
            role: GroupRole::Admin,
            joined_at: laravel::time::today(),
        })
        .await?;

        Ok(group)
    })
    .await?;

    group.load(Group::creator).await?;

    Ok(json::created("groups.created_success", group))
}

pub async fn show(Authenticated(user): Authenticated<User>, mut group: Group) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::view, &group).await?;

    group
        .load((Group::creator, Group::active_members.with(GroupMember::user)))
        .await?;
    group.load_count(Group::active_members).await?;

    Ok(json::data(group))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut group: Group,
    Valid(input): Valid<EditGroup>,
) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    update!(group { ..input }).await?;
    group.load(Group::creator).await?;

    Ok(json::saved("groups.updated_success", group))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, mut group: Group) -> laravel::Result<ApiResponse> {
    user.authorize(GroupPolicy::manage, &group).await?;

    update!(group { is_active: false }).await?;

    Ok(json::message("groups.deleted_success"))
}
