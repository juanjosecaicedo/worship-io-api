mod support;

use app::models::GroupRole;
use laravel::testing::prelude::*;
use serde_json::Value;

fn song_payload() -> Value {
    json!({
        "title": "Way Maker",
        "author": "Sinach",
        "original_key": "E",
        "custom_key": "E",
        "tempo": 68,
        "time_signature": "4/4",
        "tags": ["adoración", "lenta"],
        "sections": [
            { "type": "verse", "label": "Verso 1", "lyrics": "You are here...", "chords": [{ "beat": 1, "chord": "E" }], "order": 0 },
            { "type": "chorus", "label": "Coro", "lyrics": "Way maker...", "order": 1 },
        ],
    })
}

fn included_of(response: &laravel::testing::TestResponse, kind: &str) -> Vec<Value> {
    response.json()["included"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"] == kind)
        .cloned()
        .collect()
}

#[laravel::test]
async fn catalog_songs_are_created_searched_and_owned(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;

    let response = app
        .post("/api/v1/catalog/songs")
        .acting_as(&ana)
        .json(song_payload())
        .await;

    response
        .assert_created()
        .assert_json_path("data.type", "global-songs")
        .assert_json_path("data.attributes.original_key", "E")
        .assert_json_count_at("data.relationships.sections.data", 2);

    assert_eq!(
        included_of(&response, "global-song-sections")[1]["attributes"]["type"],
        "chorus"
    );

    let id = support::id(&response);

    app.get("/api/v1/catalog/songs?search=maker&tag=lenta")
        .acting_as(&luis)
        .await
        .assert_ok()
        .assert_json_path("meta.page.total", 1)
        .assert_json_path("data.0.attributes.sections_count", 2)
        .assert_json_path_where("links.first", |link: String| link.contains("page=1"));

    app.get("/api/v1/catalog/songs?key=C")
        .acting_as(&luis)
        .await
        .assert_json_path("meta.page.total", 0);

    app.patch(format!("/api/v1/catalog/songs/{id}"))
        .acting_as(&luis)
        .json(json!({ "title": "Mine now" }))
        .await
        .assert_forbidden();

    app.post("/api/v1/catalog/songs")
        .acting_as(&ana)
        .json(json!({ "title": "Bad key", "original_key": "H" }))
        .await
        .assert_unprocessable()
        .assert_json_path("errors.0.source.pointer", "/data/attributes/original_key");

    Ok(())
}

#[laravel::test]
async fn groups_copy_catalog_songs_once(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;

    let song = app
        .post("/api/v1/catalog/songs")
        .acting_as(&ana)
        .json(song_payload())
        .await;
    let global_song_id = support::id(&song);

    let copy = app
        .post(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&ana)
        .json(json!({ "global_song_id": global_song_id, "custom_key": "D" }))
        .await;

    copy.assert_created()
        .assert_json_path("data.type", "group-songs")
        .assert_json_path("data.attributes.custom_key", "D")
        .assert_json_path("data.attributes.custom_tempo", 68)
        .assert_json_path("data.attributes.is_forked", true)
        .assert_json_path("data.relationships.global_song.data.id", global_song_id.to_string())
        .assert_json_count_at("data.relationships.sections.data", 2);

    app.post(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&ana)
        .json(json!({ "global_song_id": global_song_id }))
        .await
        .assert_status(409);

    app.post(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&ana)
        .json(json!({ "author": "Sin título" }))
        .await
        .assert_unprocessable()
        .assert_json_path("errors.0.source.pointer", "/data/attributes/title");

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

    let song_id = support::id(&song);
    let section_id: i64 = song.json()["data"]["relationships"]["sections"]["data"][0]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();

    let note = app
        .post(format!("/api/v1/songs/{song_id}/notes"))
        .acting_as(&luis)
        .json(json!({ "type": "verse", "section_id": section_id, "content": "Respirar antes del coro" }))
        .await;
    note.assert_created();

    app.put(format!("/api/v1/songs/{song_id}/my-key"))
        .acting_as(&luis)
        .json(json!({ "preferred_key": "C#", "capo": 1 }))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.preferred_key", "C#");

    let mine = app.get(format!("/api/v1/songs/{song_id}")).acting_as(&luis).await;
    mine.assert_ok()
        .assert_json_path("data.relationships.my_key.data.type", "song-keys");
    assert_eq!(included_of(&mine, "song-notes").len(), 1);

    let theirs = app.get(format!("/api/v1/songs/{song_id}")).acting_as(&ana).await;
    theirs
        .assert_ok()
        .assert_json_path("data.relationships.my_key.data", Value::Null);
    assert!(included_of(&theirs, "song-notes").is_empty(), "notes are private");

    app.patch(format!("/api/v1/notes/{}", support::id(&note)))
        .acting_as(&ana)
        .json(json!({ "type": "verse", "content": "No es mía" }))
        .await
        .assert_not_found();

    app.post(format!("/api/v1/songs/{song_id}/sections"))
        .acting_as(&luis)
        .json(json!({ "type": "bridge", "label": "Puente", "order": 2 }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn interludes_and_instrumentals_are_different_sections(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;

    let song = app
        .post(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&ana)
        .json(song_payload())
        .await;
    let song_id = support::id(&song);

    for kind in ["interlude", "instrumental"] {
        app.post(format!("/api/v1/songs/{song_id}/sections"))
            .acting_as(&ana)
            .json(json!({ "type": kind, "label": kind, "order": 5 }))
            .await
            .assert_created()
            .assert_json_path("data.attributes.type", kind);
    }

    Ok(())
}

#[laravel::test]
async fn sections_are_reordered_as_a_whole(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;

    let song = app
        .post(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&ana)
        .json(song_payload())
        .await;
    let song_id = support::id(&song);
    let sections = song.json()["data"]["relationships"]["sections"]["data"].clone();
    let verse = sections[0]["id"].as_str().unwrap().to_owned();
    let chorus = sections[1]["id"].as_str().unwrap().to_owned();

    app.put(format!("/api/v1/songs/{song_id}/sections/order"))
        .acting_as(&ana)
        .json(json!({ "order": [{ "id": verse.parse::<i64>()?, "position": 5 }, { "id": chorus.parse::<i64>()?, "position": 0 }] }))
        .await
        .assert_ok()
        .assert_json_path("data.0.id", chorus)
        .assert_json_path("data.1.id", verse);

    Ok(())
}

#[laravel::test]
async fn arrangements_reuse_sections_with_repeats(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;

    let song = app
        .post(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&ana)
        .json(song_payload())
        .await;
    let song_id = support::id(&song);
    let sections = song.json()["data"]["relationships"]["sections"]["data"].clone();
    let verse: i64 = sections[0]["id"].as_str().unwrap().parse()?;
    let chorus: i64 = sections[1]["id"].as_str().unwrap().parse()?;

    let arrangement = format!("/api/v1/songs/{song_id}/arrangement");
    let steps = json!({ "items": [
        { "section_id": verse },
        { "section_id": chorus, "repeat": 2 },
        { "section_id": verse },
        { "section_id": chorus, "repeat": 3 },
    ] });

    app.put(&arrangement)
        .acting_as(&luis)
        .json(steps.clone())
        .await
        .assert_forbidden();

    app.put(&arrangement)
        .acting_as(&ana)
        .json(steps)
        .await
        .assert_ok()
        .assert_json_count_at("data", 4)
        .assert_json_path("data.0.type", "arrangement-items")
        .assert_json_path("data.1.attributes.repeat", 2)
        .assert_json_path("data.3.attributes.position", 3)
        .assert_json_path("data.3.relationships.section.data.id", chorus.to_string());

    let shown = app.get(format!("/api/v1/songs/{song_id}")).acting_as(&luis).await;
    shown
        .assert_ok()
        .assert_json_count_at("data.relationships.arrangement.data", 4);
    assert_eq!(
        included_of(&shown, "group-song-sections").len(),
        2,
        "each section is included once"
    );

    let other = app
        .post(format!("/api/v1/groups/{}/songs", group.id))
        .acting_as(&ana)
        .json(json!({ "title": "Otra", "sections": [{ "type": "verse", "label": "Verso", "order": 0 }] }))
        .await;
    let foreign: i64 = other.json()["data"]["relationships"]["sections"]["data"][0]["id"]
        .as_str()
        .unwrap()
        .parse()?;

    app.put(&arrangement)
        .acting_as(&ana)
        .json(json!({ "items": [{ "section_id": foreign }] }))
        .await
        .assert_unprocessable()
        .assert_json_path("errors.0.source.pointer", "/data/attributes/items");

    app.put(&arrangement)
        .acting_as(&ana)
        .json(json!({ "items": [] }))
        .await
        .assert_ok()
        .assert_json_count_at("data", 0);

    Ok(())
}
