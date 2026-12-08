//! JSON:API documents (https://jsonapi.org): every resource is `{ type, id, attributes, relationships }`,
//! related resources travel once in the top-level `included`, and messages and counts go in `meta`...

use std::collections::HashSet;

use laravel::errors::Errors;
use laravel::http::{IntoResponse, Response};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::lang;

pub const MEDIA_TYPE: &str = "application/vnd.api+json";

/// A resource type and the loaded relationships that become `relationships` instead of attributes...
pub struct Kind {
    pub name: &'static str,
    /// `(field in the serialized model, relationship name, related kind)`...
    pub relations: &'static [(&'static str, &'static str, &'static Kind)],
}

pub static USERS: Kind = Kind {
    name: "users",
    relations: &[("vocal_profile", "vocal_profile", &VOCAL_PROFILES)],
};
pub static VOCAL_PROFILES: Kind = Kind {
    name: "vocal-profiles",
    relations: &[],
};
pub static PREFERENCES: Kind = Kind {
    name: "preferences",
    relations: &[],
};
pub static GROUPS: Kind = Kind {
    name: "groups",
    relations: &[
        ("creator", "creator", &USERS),
        ("active_members", "members", &GROUP_MEMBERS),
    ],
};
pub static GROUP_MEMBERS: Kind = Kind {
    name: "group-members",
    relations: &[("user", "user", &USERS), ("group", "group", &GROUPS)],
};
pub static GLOBAL_SONGS: Kind = Kind {
    name: "global-songs",
    relations: &[
        ("creator", "creator", &USERS),
        ("sections", "sections", &GLOBAL_SONG_SECTIONS),
    ],
};
pub static GLOBAL_SONG_SECTIONS: Kind = Kind {
    name: "global-song-sections",
    relations: &[],
};
pub static GROUP_SONGS: Kind = Kind {
    name: "group-songs",
    relations: &[
        ("creator", "creator", &USERS),
        ("global_song", "global_song", &GLOBAL_SONGS),
        ("sections", "sections", &GROUP_SONG_SECTIONS),
        ("arrangement", "arrangement", &ARRANGEMENT_ITEMS),
        ("my_key", "my_key", &SONG_KEYS),
    ],
};
pub static GROUP_SONG_SECTIONS: Kind = Kind {
    name: "group-song-sections",
    relations: &[("notes", "notes", &SONG_NOTES)],
};
pub static ARRANGEMENT_ITEMS: Kind = Kind {
    name: "arrangement-items",
    relations: &[("section", "section", &GROUP_SONG_SECTIONS)],
};
pub static SONG_NOTES: Kind = Kind {
    name: "song-notes",
    relations: &[("section", "section", &GROUP_SONG_SECTIONS)],
};
pub static SONG_KEYS: Kind = Kind {
    name: "song-keys",
    relations: &[],
};
pub static EVENTS: Kind = Kind {
    name: "events",
    relations: &[
        ("creator", "creator", &USERS),
        ("roles", "roles", &EVENT_ROLES),
        ("attendees", "attendees", &EVENT_ATTENDEES),
        ("setlists", "setlists", &SETLISTS),
        ("recurrence", "recurrence", &EVENT_RECURRENCES),
    ],
};
pub static EVENT_RECURRENCES: Kind = Kind {
    name: "event-recurrences",
    relations: &[],
};
pub static EVENT_ROLES: Kind = Kind {
    name: "event-roles",
    relations: &[("user", "user", &USERS)],
};
pub static EVENT_ATTENDEES: Kind = Kind {
    name: "event-attendees",
    relations: &[("user", "user", &USERS)],
};
pub static REMINDERS: Kind = Kind {
    name: "reminders",
    relations: &[],
};
pub static SETLISTS: Kind = Kind {
    name: "setlists",
    relations: &[("creator", "creator", &USERS), ("songs", "songs", &SETLIST_SONGS)],
};
pub static SETLIST_SONGS: Kind = Kind {
    name: "setlist-songs",
    relations: &[
        ("group_song", "group_song", &GROUP_SONGS),
        ("vocalists", "vocalists", &SETLIST_VOCALISTS),
    ],
};
pub static SETLIST_VOCALISTS: Kind = Kind {
    name: "setlist-vocalists",
    relations: &[("user", "user", &USERS)],
};
pub static CONVERSATIONS: Kind = Kind {
    name: "conversations",
    relations: &[("event", "event", &EVENTS)],
};
pub static MESSAGES: Kind = Kind {
    name: "messages",
    relations: &[("user", "user", &USERS)],
};
pub static NOTIFICATIONS: Kind = Kind {
    name: "notifications",
    relations: &[],
};
pub static PLANS: Kind = Kind {
    name: "subscription-plans",
    relations: &[],
};
pub static SUBSCRIPTIONS: Kind = Kind {
    name: "subscriptions",
    relations: &[("plan", "plan", &PLANS)],
};
pub static INVOICES: Kind = Kind {
    name: "invoices",
    relations: &[],
};

/// A response document under construction...
pub struct Document {
    status: StatusCode,
    data: Option<Value>,
    included: Vec<Value>,
    seen: HashSet<(String, String)>,
    meta: Map<String, Value>,
    links: Map<String, Value>,
}

pub type ApiResult = laravel::Result<Document>;

/// A document with one resource, or `null`, as its primary data...
pub fn resource(kind: &'static Kind, value: impl Serialize) -> ApiResult {
    let value = serde_json::to_value(value)?;
    let mut document = Document::new();

    let data = if value.is_null() {
        Value::Null
    } else {
        document.mark_seen(kind, &value);
        document.encode(value, kind)
    };

    document.data = Some(data);

    Ok(document)
}

/// A document with a list of resources as its primary data...
pub fn collection(kind: &'static Kind, values: impl Serialize) -> ApiResult {
    let Value::Array(values) = serde_json::to_value(values)? else {
        return Err(laravel::Error::msg("a JSON:API collection needs a list"));
    };

    let mut document = Document::new();

    for value in &values {
        document.mark_seen(kind, value);
    }

    let data = values.into_iter().map(|value| document.encode(value, kind)).collect();
    document.data = Some(Value::Array(data));

    Ok(document)
}

/// A page of resources, with the page in `meta.page` and navigation in `links`...
pub fn page<T: Serialize>(kind: &'static Kind, page: Paginator<T>) -> ApiResult {
    let mut document = collection(kind, page.items())?;

    document.meta.insert(
        "page".to_owned(),
        json!({
            "current_page": page.current_page(),
            "last_page": page.last_page(),
            "per_page": page.per_page(),
            "total": page.total(),
        }),
    );

    document.links.insert("first".to_owned(), json!(page.url(1)));
    document
        .links
        .insert("last".to_owned(), json!(page.url(page.last_page().max(1))));
    document
        .links
        .insert("prev".to_owned(), json!(page.previous_page_url()));
    document.links.insert("next".to_owned(), json!(page.next_page_url()));

    Ok(document)
}

/// A document with only `meta`, such as a confirmation...
pub fn message(key: &str) -> ApiResult {
    Ok(Document::new().message(key))
}

impl Document {
    fn new() -> Self {
        Self {
            status: StatusCode::OK,
            data: None,
            included: Vec::new(),
            seen: HashSet::new(),
            meta: Map::new(),
            links: Map::new(),
        }
    }

    /// Adds a translated `meta.message`...
    pub fn message(self, key: &str) -> Self {
        self.meta("message", lang::t(key))
    }

    pub fn meta(mut self, key: &str, value: impl Serialize) -> Self {
        self.meta
            .insert(key.to_owned(), serde_json::to_value(value).unwrap_or_default());
        self
    }

    /// Responds `201 Created`...
    pub fn created(mut self) -> Self {
        self.status = StatusCode::CREATED;
        self
    }

    fn mark_seen(&mut self, kind: &Kind, value: &Value) {
        if let Some(id) = id_of(value) {
            self.seen.insert((kind.name.to_owned(), id));
        }
    }

    fn encode(&mut self, value: Value, kind: &'static Kind) -> Value {
        let Value::Object(mut attributes) = value else {
            return value;
        };

        let id = attributes.remove("id").map(|id| id_text(&id)).unwrap_or_default();
        let mut relationships = Map::new();

        for (field, name, related) in kind.relations {
            let Some(loaded) = attributes.remove(*field) else {
                continue;
            };

            let data = match loaded {
                Value::Null => Value::Null,
                Value::Array(items) => {
                    Value::Array(items.into_iter().map(|item| self.include(item, related)).collect())
                }
                item => self.include(item, related),
            };

            relationships.insert((*name).to_owned(), json!({ "data": data }));
        }

        let mut object = json!({ "type": kind.name, "id": id, "attributes": attributes });

        if !relationships.is_empty() {
            object["relationships"] = Value::Object(relationships);
        }

        object
    }

    /// Adds a related resource to `included` once, returning its identifier...
    fn include(&mut self, value: Value, kind: &'static Kind) -> Value {
        let id = id_of(&value).unwrap_or_default();
        let identifier = json!({ "type": kind.name, "id": id });

        let resource = self.encode(value, kind);

        if self.seen.insert((kind.name.to_owned(), id)) {
            self.included.push(resource);
        }

        identifier
    }
}

impl Document {
    /// The document as JSON, without its status: what a broadcast carries.
    pub fn into_value(self) -> Value {
        self.into_parts().1
    }

    fn into_parts(self) -> (StatusCode, Value) {
        let mut body = Map::new();

        if let Some(data) = self.data {
            body.insert("data".to_owned(), data);
        }

        if !self.included.is_empty() {
            body.insert("included".to_owned(), Value::Array(self.included));
        }

        if !self.meta.is_empty() {
            body.insert("meta".to_owned(), Value::Object(self.meta));
        }

        if !self.links.is_empty() {
            body.insert("links".to_owned(), Value::Object(self.links));
        }

        (self.status, Value::Object(body))
    }
}

impl IntoResponse for Document {
    fn into_response(self) -> Response {
        let (status, body) = self.into_parts();

        (status, Json(body))
            .into_response()
            .with_header("content-type", MEDIA_TYPE)
    }
}

/// Stops the request with a translated message and the given status...
pub fn abort(status: u16, key: &str) -> laravel::Error {
    laravel::abort_with(status, lang::t(key))
}

/// Renders every error under `/api` as a JSON:API `errors` document, pointing validation errors at their attribute...
pub fn render_errors(errors: &mut Errors) {
    errors.respond(|response, error, request| {
        if !request.path().starts_with("/api/") {
            return response;
        }

        let status = error.status();
        let title = status.canonical_reason().unwrap_or("Error");

        let list: Vec<Value> = match error.downcast_ref::<InvalidInput>() {
            Some(invalid) => invalid
                .errors()
                .iter()
                .flat_map(|(field, messages)| {
                    let pointer = format!("/data/attributes/{}", field.replace('.', "/"));

                    messages.iter().map(move |message| {
                        json!({
                            "status": status.as_str(),
                            "title": title,
                            "detail": message,
                            "source": { "pointer": pointer },
                        })
                    })
                })
                .collect(),
            None => {
                let detail = if status.is_server_error() && !laravel::config().app.debug {
                    title.to_owned()
                } else {
                    error.to_string()
                };

                vec![json!({ "status": status.as_str(), "title": title, "detail": detail })]
            }
        };

        let mut rendered = (status, Json(json!({ "errors": list }))).into_response();

        for (name, value) in response.headers() {
            if name.as_str().starts_with("x-ratelimit") || name.as_str() == "retry-after" {
                rendered = rendered.with_header(name.clone(), value.clone());
            }
        }

        rendered.with_header("content-type", MEDIA_TYPE)
    });
}

fn id_of(value: &Value) -> Option<String> {
    value.get("id").map(id_text)
}

fn id_text(id: &Value) -> String {
    match id {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}
