mod support;

use app::models::{Event, EventStatus, EventType, Group, GroupRole, GroupSong, MusicalKey, UserSongKey};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

async fn event_of(group: &Group) -> laravel::Result<Event> {
    let day = laravel::time::today().checked_add(5.days())?;

    create!(Event {
        group_id: group.id,
        title: "Servicio",
        kind: EventType::Service,
        start_datetime: day.at(10, 0, 0, 0),
        end_datetime: day.at(12, 0, 0, 0),
        status: EventStatus::Scheduled,
    })
    .await
}

#[laravel::test]
async fn setlists_carry_songs_keys_and_vocalists(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let event = event_of(&group).await?;
    let song = create!(GroupSong {
        group_id: group.id,
        title: "Oceans",
        custom_key: MusicalKey::D,
        duration_seconds: 540
    })
    .await?;
    create!(UserSongKey {
        user_id: luis.id,
        group_song_id: song.id,
        preferred_key: MusicalKey::Bb
    })
    .await?;

    let setlist = app
        .post(format!("/api/v1/events/{}/setlists", event.id))
        .acting_as(&ana)
        .json(json!({ "name": "Tiempo de adoración" }))
        .await;
    setlist.assert_created().assert_json_path("data.type", "setlists");
    let setlist_id = support::id(&setlist);

    let added = app
        .post(format!("/api/v1/setlists/{setlist_id}/songs"))
        .acting_as(&ana)
        .json(json!({ "group_song_id": song.id, "order": 0 }))
        .await;
    added
        .assert_created()
        .assert_json_path("data.attributes.effective_key", "D");
    let setlist_song_id = support::id(&added);

    app.post(format!("/api/v1/setlists/{setlist_id}/songs"))
        .acting_as(&ana)
        .json(json!({ "group_song_id": song.id, "order": 1 }))
        .await
        .assert_status(409);

    app.post(format!("/api/v1/setlist-songs/{setlist_song_id}/vocalists"))
        .acting_as(&ana)
        .json(json!({ "user_id": luis.id, "vocal_role": "lead" }))
        .await
        .assert_created()
        .assert_json_path("data.attributes.key_override", "Bb");

    let shown = app.get(format!("/api/v1/setlists/{setlist_id}")).acting_as(&luis).await;

    shown
        .assert_ok()
        .assert_json_path("data.attributes.total_duration", 540)
        .assert_json_path("data.relationships.songs.data.0.type", "setlist-songs");

    let included = shown.json()["included"].as_array().cloned().unwrap_or_default();
    let kinds: Vec<&str> = included.iter().filter_map(|item| item["type"].as_str()).collect();

    for kind in ["setlist-songs", "group-songs", "setlist-vocalists", "users"] {
        assert!(kinds.contains(&kind), "{kind} is included");
    }

    let vocalist = included
        .iter()
        .find(|item| item["type"] == "setlist-vocalists")
        .unwrap();
    assert_eq!(
        vocalist["relationships"]["user"]["data"]["id"],
        Value::String(luis.id.to_string())
    );

    app.get(format!("/api/v1/events/{}/setlists", event.id))
        .acting_as(&luis)
        .await
        .assert_ok()
        .assert_json_path("data.0.attributes.songs_count", 1);

    Ok(())
}

#[laravel::test]
async fn setlist_songs_are_reordered_and_scoped_to_the_group(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    let other = support::group_of(&luis).await?;

    let event = event_of(&group).await?;
    let first = create!(GroupSong {
        group_id: group.id,
        title: "Primera"
    })
    .await?;
    let second = create!(GroupSong {
        group_id: group.id,
        title: "Segunda"
    })
    .await?;
    let foreign = create!(GroupSong {
        group_id: other.id,
        title: "Ajena"
    })
    .await?;

    let setlist = app
        .post(format!("/api/v1/events/{}/setlists", event.id))
        .acting_as(&ana)
        .json(json!({ "name": "Set" }))
        .await;
    let setlist_id = support::id(&setlist);

    app.post(format!("/api/v1/setlists/{setlist_id}/songs"))
        .acting_as(&ana)
        .json(json!({ "group_song_id": foreign.id, "order": 0 }))
        .await
        .assert_json_path("errors.0.source.pointer", "/data/attributes/group_song_id");

    let a = app
        .post(format!("/api/v1/setlists/{setlist_id}/songs"))
        .acting_as(&ana)
        .json(json!({ "group_song_id": first.id, "order": 0 }))
        .await;
    let b = app
        .post(format!("/api/v1/setlists/{setlist_id}/songs"))
        .acting_as(&ana)
        .json(json!({ "group_song_id": second.id, "order": 1 }))
        .await;

    app.put(format!("/api/v1/setlists/{setlist_id}/songs/order"))
        .acting_as(&ana)
        .json(json!({ "order": [{ "id": support::id(&a), "position": 1 }, { "id": support::id(&b), "position": 0 }] }))
        .await
        .assert_ok()
        .assert_json_path("data.0.id", support::id(&b).to_string());

    app.delete(format!("/api/v1/setlist-songs/{}", support::id(&a)))
        .acting_as(&luis)
        .await
        .assert_not_found();

    Ok(())
}
