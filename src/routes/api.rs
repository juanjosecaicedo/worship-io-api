//! Every route here answers under `/api/v1`. Collections and creation live under their parent
//! (`/groups/{group}/events`); an existing resource is reached by its own ID (`/events/{event}`)...

use laravel::auth::Authenticate;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::guards::ApiTokens;
use crate::http::handlers::{
    attendance, attendees, catalog_section_order, catalog_sections, catalog_songs, conversation_membership,
    conversation_reads, conversations, device, events, google_sessions, groups, invoices, me, members, messages, notes,
    notifications, occurrences, password_reset_verifications, password_resets, plans, preferences, reactions,
    read_notifications, recurring_events, registrations, reminders, roles, sessions, setlist_song_order, setlist_songs,
    setlists, song_arrangement, song_keys, song_section_order, song_sections, songs, subscription, users,
    vocal_profile, vocalists, webhooks,
};

pub fn routes(route: &mut Router) {
    route
        .middleware(Throttle::per_minute(10).bucket("auth"))
        .group(|route| {
            route.post("/auth/register", registrations::store);
            route.post("/auth/login", sessions::store);
            route.post("/auth/google", google_sessions::store);
            route.post("/auth/password-resets", password_resets::store);
            route.post(
                "/auth/password-resets/verification",
                password_reset_verifications::store,
            );
            route.put("/auth/password-resets", password_resets::update);
        });

    route.get("/plans", plans::index);
    route.get("/plans/{subscription_plan:slug}", plans::show);

    route.post("/webhooks/stripe", webhooks::stripe);
    route.post("/webhooks/mercadopago", webhooks::mercadopago);
    route.post("/webhooks/paypal", webhooks::paypal);

    route
        .middleware(Authenticate::via::<ApiTokens>())
        .middleware(Throttle::per_minute(120))
        .scope_bindings()
        .group(|route| {
            account(route);
            group_routes(route);
            catalog(route);
            repertoire(route);
            calendar(route);
            setlist_routes(route);
            chat_routes(route);
        });

    route.fallback(async || laravel::abort(404));
}

fn account(route: &mut Router) {
    route.delete("/auth/session", sessions::destroy);

    route.get("/me", me::show);
    route.patch("/me", me::update);
    route.delete("/me", me::destroy);
    route.put("/me/vocal-profile", vocal_profile::update);
    route.put("/me/device", device::update);

    route.get("/me/preferences", preferences::show);
    route.patch("/me/preferences", preferences::update);
    route.delete("/me/preferences", preferences::destroy_all);
    route.delete("/me/preferences/{key}", preferences::destroy);

    route.get("/me/subscription", subscription::show);
    route.post("/me/subscription", subscription::store);
    route.patch("/me/subscription", subscription::update);
    route.delete("/me/subscription", subscription::destroy);

    route.get("/me/invoices", invoices::index);
    route.get("/me/invoices/{subscription_invoice}", invoices::show);

    route.get("/notifications", notifications::index);
    route.put("/notifications/read", read_notifications::update);
    route.delete("/notifications/read", read_notifications::destroy);
    route.patch("/notifications/{notification}", notifications::update);
    route.delete("/notifications/{notification}", notifications::destroy);

    route.get("/users", users::index);
}

fn group_routes(route: &mut Router) {
    route.get("/groups", groups::index);
    route.post("/groups", groups::store);
    route.get("/groups/{group}", groups::show);
    route.patch("/groups/{group}", groups::update);
    route.delete("/groups/{group}", groups::destroy);

    route.get("/groups/{group}/members", members::index);
    route.post("/groups/{group}/members", members::store);
    route.patch("/members/{group_member}", members::update);
    route.delete("/members/{group_member}", members::destroy);
}

fn catalog(route: &mut Router) {
    route.get("/catalog/songs", catalog_songs::index);
    route.post("/catalog/songs", catalog_songs::store);
    route.get("/catalog/songs/{global_song}", catalog_songs::show);
    route.patch("/catalog/songs/{global_song}", catalog_songs::update);
    route.delete("/catalog/songs/{global_song}", catalog_songs::destroy);

    route.post("/catalog/songs/{global_song}/sections", catalog_sections::store);
    route.put(
        "/catalog/songs/{global_song}/sections/order",
        catalog_section_order::update,
    );
    route.patch("/catalog/sections/{global_song_section}", catalog_sections::update);
    route.delete("/catalog/sections/{global_song_section}", catalog_sections::destroy);
}

fn repertoire(route: &mut Router) {
    route.get("/groups/{group}/songs", songs::index);
    route.post("/groups/{group}/songs", songs::store);
    route.get("/songs/{group_song}", songs::show);
    route.patch("/songs/{group_song}", songs::update);
    route.delete("/songs/{group_song}", songs::destroy);

    route.post("/songs/{group_song}/sections", song_sections::store);
    route.put("/songs/{group_song}/sections/order", song_section_order::update);
    route.get("/songs/{group_song}/arrangement", song_arrangement::show);
    route.put("/songs/{group_song}/arrangement", song_arrangement::update);
    route.patch("/sections/{group_song_section}", song_sections::update);
    route.delete("/sections/{group_song_section}", song_sections::destroy);

    route.get("/songs/{group_song}/notes", notes::index);
    route.post("/songs/{group_song}/notes", notes::store);
    route.patch("/notes/{song_note}", notes::update);
    route.delete("/notes/{song_note}", notes::destroy);

    route.get("/songs/{group_song}/my-key", song_keys::show);
    route.put("/songs/{group_song}/my-key", song_keys::update);
    route.delete("/songs/{group_song}/my-key", song_keys::destroy);
}

fn calendar(route: &mut Router) {
    route.get("/groups/{group}/events", events::index);
    route.post("/groups/{group}/events", events::store);
    route.post("/groups/{group}/recurring-events", recurring_events::store);
    route.get("/events/{event}", events::show);
    route.patch("/events/{event}", events::update);
    route.delete("/events/{event}", events::destroy);

    route.post("/recurrences/{event_recurrence}/occurrences/{date}", occurrences::store);
    route.patch(
        "/recurrences/{event_recurrence}/occurrences/{date}",
        occurrences::update,
    );

    route.post("/events/{event}/roles", roles::store);
    route.patch("/roles/{event_role}", roles::update);
    route.delete("/roles/{event_role}", roles::destroy);

    route.get("/events/{event}/attendees", attendees::index);
    route.put("/events/{event}/attendees", attendees::update);
    route.get("/events/{event}/attendance", attendance::show);
    route.put("/events/{event}/attendance", attendance::update);

    route.get("/events/{event}/reminders", reminders::index);
    route.post("/events/{event}/reminders", reminders::store);
    route.delete("/reminders/{reminder}", reminders::destroy);
}

fn chat_routes(route: &mut Router) {
    route.post("/broadcasting/auth", crate::routes::channels::channels());

    route.get("/groups/{group}/conversations", conversations::index);
    route.get("/events/{event}/conversation", conversations::of_event);
    route.get("/conversations/{conversation}", conversations::show);
    route.put("/conversations/{conversation}/read", conversation_reads::update);
    route.patch(
        "/conversations/{conversation}/membership",
        conversation_membership::update,
    );

    route.get("/conversations/{conversation}/messages", messages::index);
    route
        .middleware(Throttle::per_minute(30).bucket("chat-messages"))
        .group(|route| {
            route.post("/conversations/{conversation}/messages", messages::store);
        });
    route.patch("/messages/{message}", messages::update);
    route.delete("/messages/{message}", messages::destroy);

    route.post("/messages/{message}/reactions", reactions::store);
    route.delete("/messages/{message}/reactions/{emoji}", reactions::destroy);
}

fn setlist_routes(route: &mut Router) {
    route.get("/events/{event}/setlists", setlists::index);
    route.post("/events/{event}/setlists", setlists::store);
    route.get("/setlists/{setlist}", setlists::show);
    route.patch("/setlists/{setlist}", setlists::update);
    route.delete("/setlists/{setlist}", setlists::destroy);

    route.post("/setlists/{setlist}/songs", setlist_songs::store);
    route.put("/setlists/{setlist}/songs/order", setlist_song_order::update);
    route.patch("/setlist-songs/{setlist_song}", setlist_songs::update);
    route.delete("/setlist-songs/{setlist_song}", setlist_songs::destroy);

    route.post("/setlist-songs/{setlist_song}/vocalists", vocalists::store);
    route.patch("/vocalists/{setlist_song_vocalist}", vocalists::update);
    route.delete("/vocalists/{setlist_song_vocalist}", vocalists::destroy);
}
