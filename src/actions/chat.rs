//! What happens around a chat message besides the request: the push to whoever wasn't looking, and the nightly
//! cleanup of old history in groups on the free plan.

use std::collections::{BTreeMap, BTreeSet};

use laravel::prelude::*;

use crate::jobs::SendPushNotification;
use crate::lang;
use crate::models::{
    AttachmentType, Conversation, ConversationMember, EventAttendee, EventRole, Message, PlanFeature, Subscription,
    SubscriptionGroup, SubscriptionPlan, SubscriptionStatus, User, UserPreference,
};

/// How long a group without a paid plan keeps its chat history.
pub const FREE_HISTORY_MONTHS: u64 = 12;

/// Pushes the message to its chat's audience, except the author, whoever muted the chat or turned chat
/// notifications off, and devices without a token.
pub async fn notify(message: &Message) -> laravel::Result<()> {
    let Some(author_id) = message.user_id else {
        return Ok(());
    };

    if message.is_deleted() {
        return Ok(());
    }

    let conversation = message.parent().await?;
    let group = conversation.owner().await?;
    let author = User::find_or_fail(author_id).await?;

    let muted: BTreeSet<i64> = ConversationMember::query()
        .filter(ConversationMember::conversation_id.eq(conversation.id))
        .filter(ConversationMember::muted_until.gt(laravel::now().timestamp()))
        .pluck(ConversationMember::user_id)
        .await?
        .into_iter()
        .collect();

    let recipients = User::query()
        .filter(User::id.is_in(audience(&conversation).await?))
        .filter(User::id.ne(author_id))
        .get()
        .await?;

    let title = match conversation.event_id {
        Some(_) => conversation.title.clone().unwrap_or_else(|| group.name.clone()),
        None => group.name.clone(),
    };
    let body = format!("{}: {}", author.name, preview(message));
    let data = BTreeMap::from([
        ("type".to_owned(), "chat_message".to_owned()),
        ("conversation_id".to_owned(), conversation.id.to_string()),
        ("message_id".to_owned(), message.id.to_string()),
        ("group_id".to_owned(), group.id.to_string()),
    ]);

    for user in recipients {
        if muted.contains(&user.id)
            || user.fcm_token.is_none()
            || !UserPreference::is_enabled(user.id, "notifications_push").await?
            || !UserPreference::is_enabled(user.id, "notifications_chat").await?
        {
            continue;
        }

        SendPushNotification {
            user_id: user.id,
            title: title.clone(),
            body: body.clone(),
            data: data.clone(),
        }
        .dispatch()
        .await?;
    }

    Ok(())
}

/// The general chat notifies the whole group. An event chat is open to the whole group too, but only notifies
/// the people called to the event and whoever has already written there.
async fn audience(conversation: &Conversation) -> laravel::Result<Vec<i64>> {
    let members = conversation.owner().await?.active_member_ids().await?;

    let Some(event_id) = conversation.event_id else {
        return Ok(members);
    };

    let mut involved: BTreeSet<i64> = BTreeSet::new();
    involved.extend(
        EventRole::query()
            .filter(EventRole::event_id.eq(event_id))
            .pluck(EventRole::user_id)
            .await?,
    );
    involved.extend(
        EventAttendee::query()
            .filter(EventAttendee::event_id.eq(event_id))
            .pluck(EventAttendee::user_id)
            .await?,
    );
    involved.extend(
        Message::query()
            .filter(Message::conversation_id.eq(conversation.id))
            .pluck(Message::user_id)
            .await?
            .into_iter()
            .flatten(),
    );

    Ok(members.into_iter().filter(|id| involved.contains(id)).collect())
}

fn preview(message: &Message) -> String {
    match (&message.body, message.attachment_type) {
        (Some(body), _) => body.chars().take(140).collect(),
        (None, Some(AttachmentType::Song)) => lang::t("chat.shared_song"),
        (None, Some(AttachmentType::Setlist)) => lang::t("chat.shared_setlist"),
        (None, Some(AttachmentType::Event)) => lang::t("chat.shared_event"),
        (None, None) => String::new(),
    }
}

/// Months of chat history the group keeps, or `None` for forever: what its live plan says, and
/// [`FREE_HISTORY_MONTHS`] when no paid plan covers it.
pub async fn history_months(group_id: i64) -> laravel::Result<Option<u64>> {
    let coverage = SubscriptionGroup::query()
        .filter(SubscriptionGroup::group_id.eq(group_id))
        .with(SubscriptionGroup::subscription.with(Subscription::plan.with(SubscriptionPlan::features)))
        .get()
        .await?;

    let mut months = Some(FREE_HISTORY_MONTHS);

    for covered in coverage {
        let subscription = &covered.subscription;

        if !keeps_access(subscription) {
            continue;
        }

        let plan = &subscription.plan;
        let kept = match plan.feature(PlanFeature::ChatHistoryMonths) {
            Some("unlimited") => None,
            Some(value) => Some(value.parse().unwrap_or(FREE_HISTORY_MONTHS)),
            None if plan.is_free() => Some(FREE_HISTORY_MONTHS),
            None => None,
        };

        months = match (months, kept) {
            (_, None) | (None, _) => None,
            (Some(current), Some(kept)) => Some(current.max(kept)),
        };
    }

    Ok(months)
}

/// A cancelled subscription keeps its plan until the end of the paid period.
fn keeps_access(subscription: &Subscription) -> bool {
    subscription.is_active()
        || (subscription.status == SubscriptionStatus::Cancelled
            && subscription.ends_at.is_some_and(|ends| ends.is_future()))
}

/// Deletes messages older than each group's history allows. Runs every night.
pub async fn prune_history() -> laravel::Result<()> {
    let mut group_ids = Conversation::query().pluck(Conversation::group_id).await?;
    group_ids.sort_unstable();
    group_ids.dedup();

    for group_id in group_ids {
        let Some(months) = history_months(group_id).await? else {
            continue;
        };

        let conversations = Conversation::query()
            .filter(Conversation::group_id.eq(group_id))
            .pluck(Conversation::id)
            .await?;
        let cutoff = laravel::now().minus(i64::try_from(months)?.months()).timestamp();

        Message::query()
            .filter(Message::conversation_id.is_in(conversations))
            .filter(Message::created_at.lt(cutoff))
            .delete()
            .await?;
    }

    Ok(())
}
