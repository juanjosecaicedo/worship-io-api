mod inspire;

use laravel::schedule::{self, Schedule};

use crate::actions::reminders;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule
        .call(reminders::dispatch_due)
        .name("dispatch-due-reminders")
        .every_minute()
        .without_overlapping()
        .on_one_runner();
}
