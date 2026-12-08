use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

/// Google Sign-In: every OAuth client ID (Android, iOS, web) whose ID tokens we accept...
#[derive(Debug, Clone, Section)]
pub struct Google {
    #[env("GOOGLE_CLIENT_IDS", separator = ",")]
    pub client_ids: Vec<String>,
}

/// Firebase Cloud Messaging (HTTP v1) through a service account...
#[derive(Debug, Clone, Section)]
pub struct Fcm {
    #[env("FCM_PROJECT_ID")]
    pub project_id: Option<String>,
    #[env("FCM_CLIENT_EMAIL")]
    pub client_email: Option<String>,
    #[env("FCM_PRIVATE_KEY")]
    pub private_key: Option<String>,
}

impl Fcm {
    pub fn is_configured(&self) -> bool {
        self.project_id.is_some() && self.client_email.is_some() && self.private_key.is_some()
    }
}

/// API tokens issued to the mobile app...
#[derive(Debug, Clone, Section)]
pub struct Tokens {
    #[env("API_TOKEN_DAYS", default = 90)]
    pub lifetime_days: i64,
}

/// Payment gateways' webhook secrets...
#[derive(Debug, Clone, Section)]
pub struct Payments {
    #[env("STRIPE_WEBHOOK_SECRET")]
    pub stripe_webhook_secret: Option<String>,
}
