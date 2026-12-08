use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::time::civil::{Date, Time};
use laravel::validation::{Sometimes, invalid};

use super::events::attributes;
use crate::actions::recurrences::{self, Rule, Template};
use crate::http::json_api::{self, ApiResult, EVENTS};
use crate::lang;
use crate::models::{EventType, Frequency, Group, GroupPolicy, User};

#[laravel::input]
pub struct RecurrenceInput {
    pub frequency: Frequency,
    #[serde(default = "every_period")]
    #[validate(min_value(1), max_value(12))]
    pub interval: i16,
    #[serde(default)]
    #[validate(
        required_if(frequency, "weekly"),
        distinct,
        max_items(7),
        each(min_value(0), max_value(6))
    )]
    pub days_of_week: Vec<i16>,
    #[validate(required_if(frequency, "monthly"), min_value(1), max_value(28))]
    pub day_of_month: Option<i16>,
    #[validate(required, today_or_after)]
    pub starts_at: Date,
    #[validate(after(starts_at))]
    pub ends_at: Option<Date>,
    #[validate(min_value(1), max_value(365))]
    pub occurrences_limit: Option<i16>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewRecurringEvent {
    #[validate(required, max_length(150))]
    pub title: String,
    #[serde(rename = "type")]
    pub kind: EventType,
    pub description: Option<String>,
    #[validate(max_length(200))]
    pub location: Option<String>,
    #[validate(required, date_format("%H:%M"))]
    pub start_time: String,
    #[validate(required, date_format("%H:%M"))]
    pub end_time: String,
    #[validate(hex_color)]
    pub color: Sometimes<String>,
    pub recurrence: RecurrenceInput,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    group: Group,
    Valid(input): Valid<NewRecurringEvent>,
) -> ApiResult {
    user.authorize(GroupPolicy::manage, &group).await?;

    let start_time = parse_time(&input.start_time)?;
    let end_time = parse_time(&input.end_time)?;

    if end_time <= start_time {
        invalid!(end_time => lang::t("events.end_time_after"));
    }

    let rule = input.recurrence;

    let event = recurrences::create(
        Template {
            group_id: group.id,
            created_by: Some(user.id),
            title: input.title,
            kind: input.kind,
            description: input.description,
            location: input.location,
            color: input.color.present().cloned(),
            start_time,
            end_time,
        },
        Rule {
            frequency: rule.frequency,
            interval: rule.interval,
            days_of_week: rule.days_of_week,
            day_of_month: rule.day_of_month,
            starts_at: rule.starts_at,
            ends_at: rule.ends_at,
            occurrences_limit: rule.occurrences_limit,
        },
    )
    .await?;

    Ok(json_api::resource(&EVENTS, attributes(&event))?
        .created()
        .message("events.recurring_created_success"))
}

fn every_period() -> i16 {
    1
}

pub fn parse_time(value: &str) -> laravel::Result<Time> {
    Ok(Time::strptime("%H:%M", value)?)
}
