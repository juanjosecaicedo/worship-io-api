mod inspire;

use laravel::schedule::{self, Schedule};

use crate::actions::{chat, reminders};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule
        .call(reminders::dispatch_due)
        .name("dispatch-due-reminders")
        .every_minute()
        .without_overlapping()
        .on_one_runner();

    schedule
        .call(chat::prune_history)
        .name("prune-chat-history")
        .daily_at("03:30")
        .without_overlapping()
        .on_one_runner();
}
