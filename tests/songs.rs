mod support;

use app::models::GroupRole;
use laravel::testing::prelude::*;

fn song_payload() -> serde_json::Value {
    json!({
        "title": "Way Maker",
        "author": "Sinach",
        "original_key": "E",
        "tempo": 68,
        "time_signature": "4/4",
        "tags": ["adoración", "lenta"],
        "sections": [
            { "type": "verse", "label": "Verso 1", "lyrics": "You are here...", "chords": [{ "beat": 1, "chord": "E" }], "order": 0 },
            { "type": "chorus", "label": "Coro", "lyrics": "Way maker...", "order": 1 },
        ],
    })
}

#[laravel::test]
async fn global_songs_are_created_searched_and_owned(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;

    let response = app
        .post("/api/v1/songs/global")
        .acting_as(&ana)
        .json(song_payload())
        .await;

    response
        .assert_created()
        .assert_json_path("data.original_key", "E")
        .assert_json_path("data.sections.1.type", "chorus")
        .assert_json_count_at("data.sections", 2);

    let id = response.json()["data"]["id"].as_i64().unwrap();

    app.get("/api/v1/songs/global?search=maker&tag=lenta")
        .acting_as(&luis)
        .await
        .assert_ok()
        .assert_json_path("meta.total", 1)
        .assert_json_path("data.0.sections_count", 2);

    app.get("/api/v1/songs/global?key=C")
        .acting_as(&luis)
        .await
        .assert_json_path("meta.total", 0);

    app.patch(format!("/api/v1/songs/global/{id}"))
        .acting_as(&luis)
        .json(json!({ "title": "Mine now" }))
        .await
        .assert_forbidden();

    app.post("/api/v1/songs/global")
        .acting_as(&ana)
        .json(json!({ "title": "Bad key", "original_key": "H" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["original_key"]);

    Ok(())
}

#[laravel::test]
async fn groups_fork_global_songs_once(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;

    let song = app
        .post("/api/v1/songs/global")
        .acting_as(&ana)
        .json(song_payload())
        .await;
    let song_id = song.json()["data"]["id"].as_i64().unwrap();

    let fork = app
        .post(format!("/api/v1/groups/{}/songs/fork/{song_id}", group.id))
        .acting_as(&ana)
        .json(json!({ "custom_key": "D" }))
        .await;

    fork.assert_created()
        .assert_json_path("data.custom_key", "D")
        .assert_json_path("data.custom_tempo", 68)
        .assert_json_path("data.is_forked", true)
        .assert_json_count_at("data.sections", 2);

    app.post(format!("/api/v1/groups/{}/songs/fork/{song_id}", group.id))
        .acting_as(&ana)
        .json(json!({}))
        .await
        .assert_status(409);

    Ok(())
}

#[laravel::test]
async fn members_keep_private_notes_and_their_own_key(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let song = app
        .post(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&ana)
        .json(song_payload())
        .await;
    song.assert_created();

    let song_id = song.json()["data"]["id"].as_i64().unwrap();
    let section_id = song.json()["data"]["sections"][0]["id"].as_i64().unwrap();
    let base = format!("/api/v1/groups/{}/songs/{song_id}", group.id);

    app.post(format!("{base}/notes"))
        .acting_as(&luis)
        .json(json!({ "type": "verse", "section_id": section_id, "content": "Respirar antes del coro" }))
        .await
        .assert_created();

    app.post(format!("{base}/my-key"))
        .acting_as(&luis)
        .json(json!({ "preferred_key": "C#", "capo": 1 }))
        .await
        .assert_ok()
        .assert_json_path("data.preferred_key", "C#");

    app.get(&base)
        .acting_as(&luis)
        .await
        .assert_ok()
        .assert_json_path("data.my_key.preferred_key", "C#")
        .assert_json_count_at("data.sections.0.notes", 1);

    app.get(&base)
        .acting_as(&ana)
        .await
        .assert_ok()
        .assert_json_path("data.my_key", serde_json::Value::Null)
        .assert_json_count_at("data.sections.0.notes", 0);

    app.post(format!("{base}/sections"))
        .acting_as(&luis)
        .json(json!({ "type": "bridge", "label": "Puente", "order": 2 }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn sections_reorder_within_their_song(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;

    let song = app
        .post(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&ana)
        .json(song_payload())
        .await;
    let song_id = song.json()["data"]["id"].as_i64().unwrap();
    let verse = song.json()["data"]["sections"][0]["id"].as_i64().unwrap();
    let chorus = song.json()["data"]["sections"][1]["id"].as_i64().unwrap();

    app.post(format!("/api/v1/groups/{}/songs/{song_id}/sections/reorder", group.id))
        .acting_as(&ana)
        .json(json!({ "sections": [{ "id": verse, "order": 5 }, { "id": chorus, "order": 0 }] }))
        .await
        .assert_ok()
        .assert_json_path("data.0.id", chorus)
        .assert_json_path("data.1.id", verse);

    Ok(())
}
