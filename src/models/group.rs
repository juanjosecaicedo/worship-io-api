use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

use crate::models::{Event, GroupSong, User};

#[model]
pub struct Group {
    pub id: i64,
    pub created_by: i64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub color: String,
    pub avatar: Option<String>,
    #[default]
    pub timezone: String,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
    #[has_many]
    pub members: HasMany<GroupMember>,
    #[has_many(filter = GroupMember::is_active.eq(true))]
    pub active_members: HasMany<GroupMember>,
    #[has_many]
    pub songs: HasMany<GroupSong>,
    #[has_many]
    pub events: HasMany<Event>,
}

impl Group {
    pub async fn membership_of(&self, user_id: i64) -> laravel::Result<Option<GroupMember>> {
        GroupMember::query()
            .filter(GroupMember::group_id.eq(self.id))
            .filter(GroupMember::user_id.eq(user_id))
            .filter(GroupMember::is_active.eq(true))
            .first()
            .await
    }

    pub async fn has_member(&self, user_id: i64) -> laravel::Result<bool> {
        Ok(self.membership_of(user_id).await?.is_some())
    }

    pub async fn active_member_ids(&self) -> laravel::Result<Vec<i64>> {
        GroupMember::query()
            .filter(GroupMember::group_id.eq(self.id))
            .filter(GroupMember::is_active.eq(true))
            .pluck(GroupMember::user_id)
            .await
    }
}

/// Only active members can see a group; admins and leaders manage it...
pub struct GroupPolicy;

#[policy]
impl GroupPolicy {
    pub async fn view(user: &User, group: &Group) -> laravel::Result<Access> {
        if group.is_active && group.has_member(user.id).await? {
            return Ok(Access::allow());
        }

        Ok(Access::deny_as_not_found())
    }

    pub async fn manage(user: &User, group: &Group) -> laravel::Result<Access> {
        let Some(membership) = group.membership_of(user.id).await? else {
            return Ok(Access::deny_as_not_found());
        };

        if !group.is_active {
            return Ok(Access::deny_as_not_found());
        }

        if membership.role.can_manage() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(crate::lang::t("groups.only_leaders")))
        }
    }
}

#[factory(Group)]
pub struct GroupFactory;

impl GroupFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Group> {
        create!(Group {
            name: fake.words(2),
            creator: User::factory(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GroupRole {
    Admin,
    Leader,
    Vocalist,
    Musician,
    Choir,
    Instrument,
    Technician,
}

impl GroupRole {
    pub fn can_manage(self) -> bool {
        matches!(self, Self::Admin | Self::Leader)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Leader => "leader",
            Self::Vocalist => "vocalist",
            Self::Musician => "musician",
            Self::Choir => "choir",
            Self::Instrument => "instrument",
            Self::Technician => "technician",
        }
    }
}

#[model]
pub struct GroupMember {
    pub id: i64,
    pub group_id: i64,
    pub user_id: i64,
    pub role: GroupRole,
    pub instrument: Option<String>,
    pub joined_at: Option<Date>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub group: BelongsTo<Group>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl GroupMember {
    pub async fn owner(&self) -> laravel::Result<Group> {
        Group::find_or_fail(self.group_id).await
    }
}
