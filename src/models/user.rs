use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{BelongsTo, Faker, HasMany, HasOne, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{GroupMember, MusicalKey, Subscription};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub username: String,
    #[serde(skip)]
    pub google_id: Option<String>,
    pub avatar: Option<String>,
    pub phone: Option<String>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[default]
    pub has_password: bool,
    #[serde(skip)]
    pub fcm_token: Option<String>,
    pub email_verified_at: Option<Timestamp>,
    #[default]
    pub is_active: bool,
    pub last_login_at: Option<Timestamp>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_one]
    pub vocal_profile: HasOne<Option<UserVocalProfile>>,
    #[has_many]
    pub preferences: HasMany<UserPreference>,
    #[has_many]
    pub memberships: HasMany<GroupMember>,
    #[has_many]
    pub subscriptions: HasMany<Subscription>,
}

impl User {
    /// A free username derived from the email's local part (`ana.gomez@..` becomes `anagomez`)...
    pub async fn available_username(email: &str) -> laravel::Result<String> {
        let local = email.split('@').next().unwrap_or(email);

        let mut base: String = local
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .take(90)
            .collect::<String>()
            .to_lowercase();

        if base.is_empty() {
            base = "user".to_owned();
        }

        let mut candidate = base.clone();

        while User::query().filter(User::username.eq(&candidate)).exists().await? {
            candidate = format!("{base}{}", laravel::str::random(4).to_lowercase());
        }

        Ok(candidate)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            username: fake.unique().user_name(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|user, _| user.is_active(false))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VoiceType {
    Soprano,
    MezzoSoprano,
    Alto,
    Contralto,
    Tenor,
    Baritone,
    Bass,
}

#[model]
pub struct UserVocalProfile {
    pub id: i64,
    #[serde(skip)]
    pub user_id: i64,
    pub voice_type: Option<VoiceType>,
    pub comfortable_key: Option<MusicalKey>,
    pub range_min: Option<String>,
    pub range_max: Option<String>,
    #[default]
    pub can_lead: bool,
    #[default]
    pub can_harmony: bool,
    pub notes: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[model]
pub struct UserPreference {
    #[serde(skip)]
    pub id: i64,
    #[serde(skip)]
    pub user_id: i64,
    pub key: String,
    pub value: String,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,
}

impl UserPreference {
    pub const DEFAULTS: [(&'static str, &'static str); 16] = [
        ("notifications_push", "true"),
        ("notifications_email", "false"),
        ("notifications_event_created", "true"),
        ("notifications_event_updated", "true"),
        ("notifications_event_cancelled", "true"),
        ("notifications_role_assigned", "true"),
        ("notifications_member_added", "true"),
        ("notifications_setlist_updated", "true"),
        ("notifications_chat", "true"),
        ("theme", "system"),
        ("language", "es"),
        ("calendar_sync", "false"),
        ("calendar_default_reminder", "60"),
        ("setlist_show_chords", "true"),
        ("setlist_auto_transpose", "true"),
        ("setlist_font_size", "medium"),
    ];

    pub fn default_for(key: &str) -> Option<&'static str> {
        Self::DEFAULTS
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| *value)
    }

    pub fn defaults() -> serde_json::Map<String, serde_json::Value> {
        Self::DEFAULTS
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).into()))
            .collect()
    }

    /// The user's saved preferences over the defaults, grouped the way the app's settings screen shows them...
    pub fn resolve(saved: &[UserPreference]) -> serde_json::Value {
        let value = |key: &str| {
            saved
                .iter()
                .find(|preference| preference.key == key)
                .map(|preference| preference.value.clone())
                .or_else(|| Self::default_for(key).map(str::to_owned))
        };

        serde_json::json!({
            "notifications": {
                "push": value("notifications_push"),
                "email": value("notifications_email"),
                "event_created": value("notifications_event_created"),
                "event_updated": value("notifications_event_updated"),
                "event_cancelled": value("notifications_event_cancelled"),
                "role_assigned": value("notifications_role_assigned"),
                "member_added": value("notifications_member_added"),
                "setlist_updated": value("notifications_setlist_updated"),
                "chat": value("notifications_chat"),
            },
            "appearance": {
                "theme": value("theme"),
                "language": value("language"),
            },
            "calendar": {
                "sync": value("calendar_sync"),
                "default_reminder": value("calendar_default_reminder"),
            },
            "setlist": {
                "show_chords": value("setlist_show_chords"),
                "auto_transpose": value("setlist_auto_transpose"),
                "font_size": value("setlist_font_size"),
            },
        })
    }

    /// Whether a `true`/`false` preference is on for the user, using its default when they haven't set it...
    pub async fn is_enabled(user_id: i64, key: &str) -> laravel::Result<bool> {
        let saved = UserPreference::query()
            .filter(UserPreference::user_id.eq(user_id) & UserPreference::key.eq(key))
            .value(UserPreference::value)
            .await?;

        Ok(saved.as_deref().or(Self::default_for(key)) != Some("false"))
    }
}

#[model]
pub struct PersonalAccessToken {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    #[serde(skip)]
    pub token: String,
    pub last_used_at: Option<Timestamp>,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
