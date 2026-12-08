use laravel::auth::Authenticate;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::guards::ApiTokens;
use crate::http::handlers::groups::events::setlists::{self, songs as setlist_songs};
use crate::http::handlers::groups::events::{self as events, attendees, occurrences, recurring, reminders, roles};
use crate::http::handlers::groups::songs::{self as songs, forks, keys, notes, sections as song_sections};
use crate::http::handlers::groups::{self, members};
use crate::http::handlers::{
    account, auth, global_songs, notifications, password_resets, preferences, subscriptions, users, webhooks,
};

/// Every route here answers under `/api/v1`...
pub fn routes(route: &mut Router) {
    route
        .middleware(Throttle::per_minute(10).bucket("auth"))
        .group(|route| {
            route.post("/auth/register", auth::register);
            route.post("/auth/login", auth::login);
            route.post("/auth/google", auth::google);
            route.post("/auth/forgot-password", password_resets::store);
            route.post("/auth/verify-code", password_resets::check);
            route.post("/auth/reset-password", password_resets::update);
        });

    route.get("/plans", subscriptions::plans);

    route.post("/webhooks/stripe", webhooks::stripe);
    route.post("/webhooks/mercadopago", webhooks::mercadopago);
    route.post("/webhooks/paypal", webhooks::paypal);

    route
        .middleware(Authenticate::via::<ApiTokens>())
        .middleware(Throttle::per_minute(120))
        .scope_bindings()
        .group(|route| {
            account_routes(route);
            group_routes(route);
            song_routes(route);
            event_routes(route);
            subscription_routes(route);
        });

    route.fallback(async || laravel::abort(404));
}

fn account_routes(route: &mut Router) {
    route.post("/auth/logout", auth::logout);
    route.get("/auth/me", auth::me);

    route.get("/users/search", users::index);
    route.patch("/user/profile", account::update);
    route.patch("/user/vocal-profile", account::update_vocal_profile);
    route.put("/user/device", account::update_device);
    route.delete("/user", account::destroy);

    route.get("/user/preferences", preferences::index);
    route.get("/user/preferences/defaults", preferences::defaults);
    route.patch("/user/preferences", preferences::update);
    route.patch("/user/preferences/bulk", preferences::bulk_update);
    route.delete("/user/preferences/reset-all", preferences::reset);
    route.delete("/user/preferences/{key}", preferences::destroy);

    route.get("/notifications", notifications::index);
    route.post("/notifications/mark-all-read", notifications::read_all);
    route.delete("/notifications/read", notifications::destroy_read);
    route.patch("/notifications/{notification}/read", notifications::read);
    route.delete("/notifications/{notification}", notifications::destroy);
}

fn group_routes(route: &mut Router) {
    route.get("/groups", groups::index);
    route.post("/groups", groups::store);
    route.get("/groups/{group}", groups::show);
    route.patch("/groups/{group}", groups::update);
    route.delete("/groups/{group}", groups::destroy);

    route.get("/groups/{group}/members", members::index);
    route.post("/groups/{group}/members", members::store);
    route.patch("/groups/{group}/members/{group_member}", members::update);
    route.delete("/groups/{group}/members/{group_member}", members::destroy);
}

fn song_routes(route: &mut Router) {
    route.get("/songs/global", global_songs::index);
    route.post("/songs/global", global_songs::store);
    route.get("/songs/global/{global_song}", global_songs::show);
    route.patch("/songs/global/{global_song}", global_songs::update);
    route.delete("/songs/global/{global_song}", global_songs::destroy);
    route.post("/songs/global/{global_song}/sections", global_songs::sections::store);
    route.post(
        "/songs/global/{global_song}/sections/reorder",
        global_songs::sections::reorder,
    );
    route.patch(
        "/songs/global/{global_song}/sections/{global_song_section}",
        global_songs::sections::update,
    );
    route.delete(
        "/songs/global/{global_song}/sections/{global_song_section}",
        global_songs::sections::destroy,
    );

    route.get("/groups/{group}/songs", songs::index);
    route.post("/groups/{group}/songs", songs::store);
    route
        .post("/groups/{group}/songs/fork/{global_song}", forks::store)
        .without_scoped_bindings();
    route.get("/groups/{group}/songs/{group_song}", songs::show);
    route.patch("/groups/{group}/songs/{group_song}", songs::update);
    route.delete("/groups/{group}/songs/{group_song}", songs::destroy);

    route.post("/groups/{group}/songs/{group_song}/sections", song_sections::store);
    route.post(
        "/groups/{group}/songs/{group_song}/sections/reorder",
        song_sections::reorder,
    );
    route.patch(
        "/groups/{group}/songs/{group_song}/sections/{group_song_section}",
        song_sections::update,
    );
    route.delete(
        "/groups/{group}/songs/{group_song}/sections/{group_song_section}",
        song_sections::destroy,
    );

    route.get("/groups/{group}/songs/{group_song}/notes", notes::index);
    route.post("/groups/{group}/songs/{group_song}/notes", notes::store);
    route.patch("/groups/{group}/songs/{group_song}/notes/{song_note}", notes::update);
    route.delete("/groups/{group}/songs/{group_song}/notes/{song_note}", notes::destroy);

    route.get("/groups/{group}/songs/{group_song}/my-key", keys::show);
    route.post("/groups/{group}/songs/{group_song}/my-key", keys::store);
    route.delete("/groups/{group}/songs/{group_song}/my-key", keys::destroy);
}

fn event_routes(route: &mut Router) {
    route.get("/groups/{group}/events", events::index);
    route.post("/groups/{group}/events", events::store);
    route.post("/groups/{group}/events/recurring", recurring::store);
    route.get("/groups/{group}/events/{event}", events::show);
    route.patch("/groups/{group}/events/{event}", events::update);
    route.delete("/groups/{group}/events/{event}", events::destroy);

    route
        .prefix("/groups/{group}/events/recurrences/{event_recurrence}/occurrences/{date}")
        .without_scoped_bindings()
        .group(|route| {
            route.post("/", occurrences::store);
            route.patch("/", occurrences::update);
        });

    route.post("/groups/{group}/events/{event}/roles", roles::store);
    route.patch("/groups/{group}/events/{event}/roles/{event_role}", roles::update);
    route.delete("/groups/{group}/events/{event}/roles/{event_role}", roles::destroy);

    route.get("/groups/{group}/events/{event}/attendees", attendees::index);
    route.post("/groups/{group}/events/{event}/attendees/respond", attendees::respond);
    route.post("/groups/{group}/events/{event}/attendees/mark", attendees::mark);

    route.get("/groups/{group}/events/{event}/reminders", reminders::index);
    route.post("/groups/{group}/events/{event}/reminders", reminders::store);
    route.delete(
        "/groups/{group}/events/{event}/reminders/{reminder}",
        reminders::destroy,
    );

    route.prefix("/groups/{group}/events/{event}/setlists").group(|route| {
        route.get("/", setlists::index);
        route.post("/", setlists::store);
        route.get("/{setlist}", setlists::show);
        route.patch("/{setlist}", setlists::update);
        route.delete("/{setlist}", setlists::destroy);

        route.post("/{setlist}/songs", setlist_songs::store);
        route.post("/{setlist}/songs/reorder", setlist_songs::reorder);
        route.patch("/{setlist}/songs/{setlist_song}", setlist_songs::update);
        route.delete("/{setlist}/songs/{setlist_song}", setlist_songs::destroy);

        route.post(
            "/{setlist}/songs/{setlist_song}/vocalists",
            setlist_songs::vocalists::store,
        );
        route.patch(
            "/{setlist}/songs/{setlist_song}/vocalists/{setlist_song_vocalist}",
            setlist_songs::vocalists::update,
        );
        route.delete(
            "/{setlist}/songs/{setlist_song}/vocalists/{setlist_song_vocalist}",
            setlist_songs::vocalists::destroy,
        );
    });
}

fn subscription_routes(route: &mut Router) {
    route.get("/subscription", subscriptions::show);
    route.post("/subscription", subscriptions::store);
    route.patch("/subscription/change-plan", subscriptions::change_plan);
    route.delete("/subscription/cancel", subscriptions::cancel);

    route.get("/invoices", subscriptions::invoices);
    route.get("/invoices/{subscription_invoice}", subscriptions::invoice);
}
