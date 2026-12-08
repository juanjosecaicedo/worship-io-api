//! A group's members: listed and added under `/groups/{group}`, edited by their own ID...

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::Sometimes;

use crate::http::json_api::{self, ApiResult, GROUP_MEMBERS};
use crate::models::{Group, GroupMember, GroupPolicy, GroupRole, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewMember {
    #[validate(required, exists(User::id, filter = User::is_active.eq(true)))]
    pub user_id: i64,
    pub role: GroupRole,
    #[validate(max_length(50))]
    pub instrument: Option<String>,
    pub joined_at: Option<Date>,
}

#[laravel::input(fills = GroupMember)]
#[validate(authenticated)]
pub struct EditMember {
    pub role: Sometimes<GroupRole>,
    #[validate(max_length(50))]
    pub instrument: Sometimes<Option<String>>,
    pub joined_at: Sometimes<Option<Date>>,
    pub is_active: Sometimes<bool>,
}

pub async fn index(Authenticated(user): Authenticated<User>, group: Group) -> ApiResult {
    user.authorize(GroupPolicy::view, &group).await?;

    let members = GroupMember::query()
        .filter(GroupMember::group_id.eq(group.id) & GroupMember::is_active.eq(true))
        .in_order_of(
            GroupMember::role,
            [
                GroupRole::Admin,
                GroupRole::Leader,
                GroupRole::Vocalist,
                GroupRole::Musician,
            ],
        )
        .order_by(GroupMember::id)
        .with(GroupMember::user)
        .get()
        .await?;

    json_api::collection(&GROUP_MEMBERS, members)
}

/// Adds a user to the group, or brings back one who had left...
pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    Valid(input): Valid<NewMember>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &group).await?;

    let existing = GroupMember::query()
        .filter(GroupMember::group_id.eq(group.id) & GroupMember::user_id.eq(input.user_id))
        .first()
        .await?;

    let joined_at = input.joined_at.unwrap_or(laravel::time::today());

    if let Some(mut member) = existing {
        if member.is_active {
            return Err(json_api::abort(409, "groups.member_already_active"));
        }

        update!(member {
            role: input.role,
            instrument: input.instrument,
            joined_at,
            is_active: true
        })
        .await?;
        member.load(GroupMember::user).await?;

        return Ok(json_api::resource(&GROUP_MEMBERS, member)?.message("groups.member_reactivated"));
    }

    let mut member = create!(GroupMember {
        group_id: group.id,
        user_id: input.user_id,
        role: input.role,
        instrument: input.instrument,
        joined_at,
    })
    .await?;
    member.load(GroupMember::user).await?;

    Ok(json_api::resource(&GROUP_MEMBERS, member)?
        .created()
        .message("groups.member_added_success"))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut group_member: GroupMember,
    Valid(input): Valid<EditMember>,
) -> ApiResult {
    let group = group_member.owner().await?;
    user.authorize(GroupPolicy::manage, &group).await?;

    let demotes_creator = group_member.user_id == group.created_by
        && (input.is_active.present() == Some(&false)
            || input.role.present().is_some_and(|role| *role != GroupRole::Admin));

    if demotes_creator {
        return Err(json_api::abort(403, "groups.cannot_delete_creator"));
    }

    update!(group_member { ..input }).await?;
    group_member.load(GroupMember::user).await?;

    Ok(json_api::resource(&GROUP_MEMBERS, group_member)?.message("groups.member_updated_success"))
}

/// Removes the member, keeping their history...
pub async fn destroy(Authenticated(user): Authenticated<User>, mut group_member: GroupMember) -> ApiResult {
    let group = group_member.owner().await?;
    user.authorize(GroupPolicy::manage, &group).await?;

    if group_member.user_id == group.created_by {
        return Err(json_api::abort(403, "groups.cannot_delete_creator"));
    }

    update!(group_member { is_active: false }).await?;

    json_api::message("groups.member_deleted_success")
}
