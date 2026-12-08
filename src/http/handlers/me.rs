//! The signed-in user's own account...

use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Rule, Rules, Sometimes, ValidatesRequest};
use serde_json::json;

use crate::http::guards;
use crate::http::json_api::{self, ApiResult, USERS};
use crate::models::{Group, GroupMember, User, UserPreference};

#[laravel::input(fills = User)]
pub struct EditProfile {
    #[validate(required, max_length(100))]
    pub name: Sometimes<String>,
    #[validate(max_length(20))]
    pub phone: Sometimes<Option<String>>,
    #[transform(lowercase)]
    #[validate(required, max_length(100), alpha_dash)]
    pub username: Sometimes<String>,
    #[transform(lowercase)]
    #[validate(required, email, max_length(150))]
    pub email: Sometimes<String>,
    pub avatar: Sometimes<Option<String>>,
}

impl ValidatesRequest for EditProfile {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        request.authenticated().await
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let user: User = request.user().await?.or_abort(401)?;

        Ok(rules
            .field("email", [Rule::unique(User::email).ignore(user.id)])
            .field("username", [Rule::unique(User::username).ignore(user.id)]))
    }
}

/// The user with their vocal profile, plus their groups and preferences in `meta`...
pub async fn show(Authenticated(mut user): Authenticated<User>) -> ApiResult {
    user.load((User::vocal_profile, User::preferences)).await?;

    let memberships = GroupMember::query()
        .filter(GroupMember::user_id.eq(user.id) & GroupMember::is_active.eq(true))
        .has_where(GroupMember::group, Group::is_active.eq(true))
        .with(GroupMember::group)
        .get()
        .await?;

    let groups: Vec<_> = memberships
        .iter()
        .map(|membership| {
            json!({
                "id": membership.group.id.to_string(),
                "name": membership.group.name,
                "color": membership.group.color,
                "avatar": membership.group.avatar,
                "role": membership.role,
                "instrument": membership.instrument,
            })
        })
        .collect();

    let preferences = UserPreference::resolve(&user.preferences);

    Ok(json_api::resource(&USERS, &user)?
        .meta("groups", groups)
        .meta("preferences", preferences))
}

pub async fn update(Authenticated(mut user): Authenticated<User>, Valid(input): Valid<EditProfile>) -> ApiResult {
    update!(user { ..input }).await?;

    Ok(json_api::resource(&USERS, &user)?.message("users.profile_updated"))
}

/// Deactivates the account and signs it out everywhere...
pub async fn destroy(Authenticated(mut user): Authenticated<User>) -> ApiResult {
    update!(user {
        is_active: false,
        fcm_token: None::<String>
    })
    .await?;

    guards::revoke_all(user.id).await?;

    json_api::message("users.account_deactivated")
}
