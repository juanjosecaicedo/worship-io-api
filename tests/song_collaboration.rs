mod support;

use app::events::SongChanged;
use app::models::GroupRole;
use laravel::broadcast;
use laravel::testing::prelude::*;
use serde_json::Value;

fn with_reverb() -> Application {
    app::testing::configure()
        .with_envs([
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_APP_ID", "worship-io-test"),
            ("REVERB_APP_KEY", "test-key"),
            ("REVERB_APP_SECRET", "test-secret"),
        ])
        .create()
}

/// A song with a verse and a chorus, as `(song id, verse id, chorus id)`.
async fn song(app: &Application, group_id: i64, leader: &app::models::User) -> (i64, i64, i64) {
    let response = app
        .post(format!("/api/v1/groups/{group_id}/songs"))
        .acting_as(leader)
        .json(json!({
            "title": "Gracia sin fin",
            "custom_key": "A",
            "sections": [
                { "type": "verse", "label": "Verso 1", "lyrics": "Tu gracia me encontró", "order": 0 },
                { "type": "chorus", "label": "Coro", "lyrics": "Gracia sin fin", "order": 1 },
            ],
        }))
        .await;
    let sections = response.json()["data"]["relationships"]["sections"]["data"].clone();
    let id = |index: usize| sections[index]["id"].as_str().unwrap().parse::<i64>().unwrap();

    (support::id(&response), id(0), id(1))
}

fn section(label: &str, lyrics: &str, revision: Option<i32>) -> Value {
    json!({ "type": "verse", "label": label, "lyrics": lyrics, "order": 0, "revision": revision })
}

#[laravel::test]
async fn saved_changes_reach_everyone_on_the_song(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let group = support::group_of(&ana).await?;
    let (song_id, verse, chorus) = song(&app, group.id, &ana).await;
    let channel = format!("presence-songs.{song_id}");
    let broadcasts = broadcast::fake();

    app.patch(format!("/api/v1/sections/{verse}"))
        .acting_as(&ana)
        .header("X-Socket-ID", "1234.5678")
        .json(section("Verso 1", "Tu gracia me alcanzó", Some(0)))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.revision", 1);

    broadcasts.assert_broadcasted_where::<SongChanged>(|event| {
        event.name == "song.changed"
            && event.channels == [channel.clone()]
            && event.socket.as_deref() == Some("1234.5678")
            && event.payload["change"] == "section"
            && event.payload["section_id"] == verse.to_string().as_str()
            && event.payload["by"]["name"] == ana.name.as_str()
            && event.payload["data"]["data"]["attributes"]["lyrics"] == "Tu gracia me alcanzó"
            && event.payload["data"]["data"]["attributes"]["revision"] == 1
    });

    app.put(format!("/api/v1/songs/{song_id}/sections/order"))
        .acting_as(&ana)
        .json(json!({ "order": [{ "id": chorus, "position": 0 }, { "id": verse, "position": 1 }] }))
        .await
        .assert_ok();
    app.put(format!("/api/v1/songs/{song_id}/arrangement"))
        .acting_as(&ana)
        .json(json!({ "items": [{ "section_id": verse }, { "section_id": chorus, "repeat": 2 }] }))
        .await
        .assert_ok();
    app.patch(format!("/api/v1/songs/{song_id}"))
        .acting_as(&ana)
        .json(json!({ "custom_key": "B" }))
        .await
        .assert_ok();
    app.delete(format!("/api/v1/sections/{chorus}"))
        .acting_as(&ana)
        .await
        .assert_ok();

    let changes: Vec<String> = broadcasts
        .broadcasted::<SongChanged>()
        .iter()
        .map(|event| event.payload["change"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(
        changes,
        ["section", "sections_order", "arrangement", "song", "section_deleted"]
    );

    Ok(())
}

#[laravel::test]
async fn a_stale_section_save_is_refused(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Leader).await?;
    let (_, verse, _) = song(&app, group.id, &ana).await;
    let path = format!("/api/v1/sections/{verse}");

    app.patch(&path)
        .acting_as(&ana)
        .json(section("Verso 1", "La versión de Ana", Some(0)))
        .await
        .assert_ok();

    app.patch(&path)
        .acting_as(&luis)
        .json(section("Verso 1", "La versión de Luis", Some(0)))
        .await
        .assert_status(409);

    app.patch(&path)
        .acting_as(&luis)
        .json(section("Verso 1", "La versión de Luis", Some(1)))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.revision", 2);

    app.patch(&path)
        .acting_as(&ana)
        .json(section("Verso 1", "Sin revisión gana el último", None))
        .await
        .assert_ok()
        .assert_json_path("data.attributes.revision", 3);

    Ok(())
}

#[laravel::test(app = with_reverb)]
async fn group_members_join_a_song_with_whether_they_can_edit(app: Application) -> laravel::Result<()> {
    let ana = support::user("ana@example.com").await?;
    let luis = support::user("luis@example.com").await?;
    let eva = support::user("eva@example.com").await?;
    let group = support::group_of(&ana).await?;
    support::join(&group, &luis, GroupRole::Vocalist).await?;
    let (song_id, _, _) = song(&app, group.id, &ana).await;
    let auth = json!({ "socket_id": "1234.5678", "channel_name": format!("presence-songs.{song_id}") });

    for (user, can_edit) in [(&ana, true), (&luis, false)] {
        let response = app
            .post("/api/v1/broadcasting/auth")
            .acting_as(user)
            .json(auth.clone())
            .await;
        response.assert_ok();
        let member: Value = serde_json::from_str(response.json()["channel_data"].as_str().unwrap())?;
        assert_eq!(member["user_info"]["name"], user.name.as_str());
        assert_eq!(member["user_info"]["can_edit"], can_edit);
    }

    app.post("/api/v1/broadcasting/auth")
        .acting_as(&eva)
        .json(auth)
        .await
        .assert_forbidden();

    Ok(())
}
