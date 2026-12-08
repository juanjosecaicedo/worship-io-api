use std::collections::HashMap;
use std::sync::LazyLock;

use laravel::context;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

type Catalog = HashMap<String, HashMap<String, String>>;

static SPANISH: LazyLock<Catalog> = LazyLock::new(|| parse(include_str!("../lang/es.json")));
static ENGLISH: LazyLock<Catalog> = LazyLock::new(|| parse(include_str!("../lang/en.json")));

const FALLBACK: &str = "es";

/// Reads the client's language from `Accept-Language` so messages answer in Spanish or English...
#[middleware]
pub async fn set_locale(request: Request, next: Next) -> Response {
    let locale = request
        .header("accept-language")
        .and_then(|value| value.get(..2))
        .map(str::to_ascii_lowercase)
        .filter(|lang| lang == "en" || lang == "es");

    if let Some(locale) = locale {
        context::add_hidden("locale", locale);
    }

    next.run(request).await
}

pub fn locale() -> String {
    context::get_hidden::<String>("locale").unwrap_or_else(|| FALLBACK.to_owned())
}

/// Translates a `group.key` message, falling back to Spanish and then to the key itself...
pub fn t(key: &str) -> String {
    lookup(&locale(), key)
        .or_else(|| lookup(FALLBACK, key))
        .unwrap_or_else(|| key.to_owned())
}

/// Translates a message and fills in its `:placeholder` values...
pub fn t_with(key: &str, replacements: &[(&str, &str)]) -> String {
    let mut message = t(key);

    for (name, value) in replacements {
        message = message.replace(&format!(":{name}"), value);
    }

    message
}

fn lookup(locale: &str, key: &str) -> Option<String> {
    let catalog = if locale == "en" { &*ENGLISH } else { &*SPANISH };
    let (group, name) = key.split_once('.')?;

    catalog.get(group)?.get(name).cloned()
}

fn parse(source: &str) -> Catalog {
    serde_json::from_str(source).expect("the language files are valid JSON")
}
