mod support;

use app::models::{Event, EventStatus, EventType, GroupRole, GroupSong, MusicalKey, UserSongKey};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn setlists_carry_songs_keys_and_vocalists(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let day = laravel::time::today().checked_add(5.days())?;
    let event = create!(Event {
        group_id: group.id,
        title: "Servicio",
        kind: EventType::Service,
        start_datetime: day.at(10, 0, 0, 0),
        end_datetime: day.at(12, 0, 0, 0),
        status: EventStatus::Scheduled,
    })
    .await?;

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

    let base = format!("/api/v1/groups/{}/events/{}/setlists", group.id, event.id);

    let setlist = app
        .post(&base)
        .acting_as(&ana)
        .json(json!({ "name": "Tiempo de adoración" }))
        .await;
    setlist.assert_created();
    let setlist_id = setlist.json()["data"]["id"].as_i64().unwrap();

    let added = app
        .post(format!("{base}/{setlist_id}/songs"))
        .acting_as(&ana)
        .json(json!({ "group_song_id": song.id, "order": 0 }))
        .await;
    added.assert_created().assert_json_path("data.effective_key", "D");
    let setlist_song_id = added.json()["data"]["id"].as_i64().unwrap();

    app.post(format!("{base}/{setlist_id}/songs"))
        .acting_as(&ana)
        .json(json!({ "group_song_id": song.id, "order": 1 }))
        .await
        .assert_status(409);

    app.post(format!("{base}/{setlist_id}/songs/{setlist_song_id}/vocalists"))
        .acting_as(&ana)
        .json(json!({ "user_id": luis.id, "vocal_role": "lead" }))
        .await
        .assert_created()
        .assert_json_path("data.key_override", "Bb");

    app.get(format!("{base}/{setlist_id}"))
        .acting_as(&luis)
        .await
        .assert_ok()
        .assert_json_path("data.total_duration", 540)
        .assert_json_path("data.songs.0.group_song.title", "Oceans")
        .assert_json_path("data.songs.0.vocalists.lead.0.user.id", luis.id);

    app.get(&base)
        .acting_as(&luis)
        .await
        .assert_ok()
        .assert_json_path("data.0.songs_count", 1);

    Ok(())
}

#[laravel::test]
async fn setlists_only_take_the_groups_own_songs(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    let other = support::group_of(&luis).await?;

    let day = laravel::time::today().checked_add(5.days())?;
    let event = create!(Event {
        group_id: group.id,
        title: "Servicio",
        kind: EventType::Service,
        start_datetime: day.at(10, 0, 0, 0),
        end_datetime: day.at(12, 0, 0, 0),
        status: EventStatus::Scheduled,
    })
    .await?;
    let foreign_song = create!(GroupSong {
        group_id: other.id,
        title: "Ajena"
    })
    .await?;

    let base = format!("/api/v1/groups/{}/events/{}/setlists", group.id, event.id);
    let setlist = app.post(&base).acting_as(&ana).json(json!({ "name": "Set" })).await;
    let setlist_id = setlist.json()["data"]["id"].as_i64().unwrap();

    app.post(format!("{base}/{setlist_id}/songs"))
        .acting_as(&ana)
        .json(json!({ "group_song_id": foreign_song.id, "order": 0 }))
        .await
        .assert_invalid(&["group_song_id"]);

    Ok(())
}
