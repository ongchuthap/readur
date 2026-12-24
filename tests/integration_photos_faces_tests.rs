//! The people in photos: groups of faces, the records they belong to, and what the user decides.

use axum::http::StatusCode;
use serde_json::{json, Value};
use uuid::Uuid;

#[path = "support/photo_library.rs"]
mod photo_library;
use photo_library::*;

#[tokio::test]
async fn faces_of_one_person_become_one_group_and_a_record() {
    let library = Library::new().await;
    let both = library.photo_of(&[face(0, 0), face(1, 0)]).await;
    let first = library.photo_of(&[face(0, 1)]).await;
    library.photo_of(&[face(0, 2)]).await;
    let groups = library.groups().await;
    assert_eq!(groups.len(), 2);
    assert_eq!(
        (&groups[0]["photo_count"], &groups[1]["photo_count"]),
        (&json!(3), &json!(1))
    );

    // A name makes a record, and the photos are linked to it.
    let uri = format!("/api/faces/groups/{}", text(&groups[0]["id"]));
    let named = library
        .ok("PATCH", &uri, json!({ "name": "Nguyễn Thị Mai" }))
        .await;
    assert_eq!(named["person"]["name"], "Nguyễn Thị Mai");
    let link = ("Nguyễn Thị Mai".to_string(), "face".to_string());
    assert_eq!(library.people_in(first).await, [link.clone()]);
    // The next photo of her is hers by itself.
    let next = library.photo_of(&[face(0, 3)]).await;
    assert_eq!(library.people_in(next).await, [link]);
    let party = text(&named["person"]["id"]);
    let hers = library.get(&format!("/api/photos?party_id={party}")).await;
    assert_eq!(hers["photos"].as_array().unwrap().len(), 4);
    let photo = library.get(&format!("/api/photos/{both}")).await;
    assert_eq!(photo["faces"][0]["person"]["id"], party.as_str());
    assert_eq!(photo["faces"][1]["person"], Value::Null);
    let documents = library
        .get(&format!("/api/parties/{party}/documents"))
        .await;
    assert_eq!(documents["total"], 4);

    // The same name again is the same person: the groups become one, though they share a photo.
    let other = text(&groups[1]["id"]);
    library
        .ok(
            "PATCH",
            &format!("/api/faces/groups/{other}"),
            json!({ "party_id": party }),
        )
        .await;
    assert_eq!(library.groups().await.len(), 1);

    // Taking the name back takes the links with it.
    let id = text(&library.groups().await[0]["id"]);
    library
        .ok(
            "PATCH",
            &format!("/api/faces/groups/{id}"),
            json!({ "remove_name": true }),
        )
        .await;
    assert!(library.people_in(first).await.is_empty());
}

#[tokio::test]
async fn the_user_corrects_who_is_who() {
    let library = Library::new().await;
    let kept = library.photo_of(&[face(0, 0)]).await;
    let wrong = library.photo_of(&[face(0, 1)]).await;
    library.photo_of(&[face(0, 2)]).await;
    let group = text(&library.groups().await[0]["id"]);
    library
        .ok(
            "PATCH",
            &format!("/api/faces/groups/{group}"),
            json!({ "name": "Lan" }),
        )
        .await;

    // Not her, but her sister.
    let faces = library
        .get(&format!("/api/faces/groups/{group}/faces"))
        .await;
    let faces = faces.as_array().unwrap();
    let moved = faces
        .iter()
        .find(|f| f["photo_id"] == json!(wrong))
        .unwrap();
    let body = json!({ "face_ids": [moved["id"]], "name": "Liên" });
    assert_eq!(library.ok("POST", "/api/faces/move", body).await, 1);
    let of = |name: &str| vec![(name.to_string(), "face".to_string())];
    assert_eq!(library.people_in(kept).await, of("Lan"));
    assert_eq!(library.people_in(wrong).await, of("Liên"));
    assert_eq!(library.groups().await.len(), 2);

    // Nobody in particular.
    let body = json!({ "face_ids": [moved["id"]] });
    library.ok("POST", "/api/faces/move", body).await;
    assert!(library.people_in(wrong).await.is_empty());
    let groups = library.groups().await;
    assert_eq!(groups.len(), 2, "{groups:?}");

    // One she was unlinked from by hand stays so.
    let party = text(&groups[0]["person"]["id"]);
    library
        .ok(
            "DELETE",
            &format!("/api/parties/documents/{kept}/{party}"),
            Value::Null,
        )
        .await;
    library.find_faces(kept, &[face(0, 0)]).await;
    assert!(library.people_in(kept).await.is_empty());

    let body = json!({ "face_ids": [Uuid::new_v4()], "name": "Nobody" });
    assert_eq!(
        library.status_of("POST", "/api/faces/move", body).await,
        StatusCode::NOT_FOUND
    );
    let organisation = library
        .ok(
            "POST",
            "/api/parties",
            json!({ "kind": "organization", "name": "ACB" }),
        )
        .await;
    let body = json!({ "party_id": organisation["id"] });
    let uri = format!("/api/faces/groups/{group}");
    assert_eq!(
        library.status_of("PATCH", &uri, body).await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn uncertain_likeness_is_asked_about_once() {
    let library = Library::new().await;
    library.photo_of(&[like(0, 1.0, 9)]).await;
    library.photo_of(&[like(0, 0.46, 10)]).await;
    library.photo_of(&[like(0, 0.30, 11)]).await;
    assert_eq!(library.groups().await.len(), 3);
    let questions = library.get("/api/faces/questions").await;
    assert_eq!(questions.as_array().unwrap().len(), 1, "{questions}");
    let (a, b) = (
        text(&questions[0]["first"]["id"]),
        text(&questions[0]["second"]["id"]),
    );
    library
        .ok(
            "POST",
            &format!("/api/faces/groups/{a}/distinct"),
            json!({ "other_id": b }),
        )
        .await;
    assert_eq!(library.get("/api/faces/questions").await, json!([]));
    // Someone may say otherwise later.
    let merged = library
        .ok(
            "POST",
            &format!("/api/faces/groups/{a}/merge"),
            json!({ "other_id": b }),
        )
        .await;
    assert_eq!(merged["photo_count"], 2);
    let itself = json!({ "other_id": a });
    assert_eq!(
        library
            .status_of("POST", &format!("/api/faces/groups/{a}/merge"), itself)
            .await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn two_faces_in_one_photo_are_two_people() {
    let library = Library::new().await;
    library.photo_of(&[face(0, 0), face(0, 1)]).await;
    assert_eq!(library.groups().await.len(), 2);
    assert_eq!(library.get("/api/faces/questions").await, json!([]));
}

#[tokio::test]
async fn faces_can_be_hidden_turned_off_and_forgotten() {
    let library = Library::new().await;
    let id = library.photo_of(&[face(0, 0)]).await;
    let group = text(&library.groups().await[0]["id"]);
    let uri = format!("/api/faces/groups/{group}");
    library.ok("PATCH", &uri, json!({ "hidden": true })).await;
    assert!(library.groups().await.is_empty());
    assert_eq!(
        library.get("/api/faces/groups?hidden=true").await["total"],
        1
    );
    library
        .ok("PATCH", &uri, json!({ "hidden": false, "name": "Mai" }))
        .await;

    // A face can be shown by itself.
    let shown = library.get(&format!("/api/photos/{id}")).await["faces"][0]["id"].clone();
    let uri = format!("/api/faces/{}/image", text(&shown));
    let (status, kind, _) = library.raw("GET", &uri, Value::Null).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/jpeg"));

    assert_eq!(library.ok("DELETE", "/api/faces", Value::Null).await, 1);
    assert!(library.groups().await.is_empty());
    assert!(
        library.people_in(id).await.is_empty(),
        "the link came from the face"
    );
    let status = library.get("/api/photos/status").await;
    assert_eq!(
        (&status["faces"], &status["faces_enabled"]),
        (&json!(0), &json!(false))
    );
    let db = &library.ctx.state().db;
    db.claim_photos(10, true).await.unwrap();
    assert!(
        db.claim_photos(10, true).await.unwrap().is_empty(),
        "turned off"
    );
    let status = library
        .ok("PUT", "/api/faces/settings", json!({ "enabled": true }))
        .await;
    assert_eq!(status["faces_enabled"], true);

    // The record of the person is the user's, and stays.
    let people = library.get("/api/parties?kind=person").await;
    assert_eq!(people["total"], 1);
}

#[tokio::test]
async fn a_photo_that_turns_out_to_be_a_paper_has_no_faces() {
    let library = Library::new().await;
    let id = library.photo_of(&[face(0, 0)]).await;
    library.set_text(id, 60).await;
    assert!(library.groups().await.is_empty());
    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(
        (&photo["is_photo"], &photo["faces_read"]),
        (&json!(false), &json!(false))
    );
}

/// The people list, hidden or not, as (name, photos).
async fn people(library: &Library, hidden: bool) -> Vec<(String, i64)> {
    let page = library
        .get(&format!("/api/faces/groups?hidden={hidden}"))
        .await;
    let groups = page["groups"].as_array().unwrap().iter();
    groups
        .map(|g| {
            (
                text(&g["person"]["name"]),
                g["photo_count"].as_i64().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn records_joined_or_taken_apart_take_their_photos_along() {
    let library = Library::new().await;
    let named = |name: &'static str, who: usize| {
        let library = &library;
        async move {
            let photo = library.photo_of(&[face(who, 0)]).await;
            let shown = library.get(&format!("/api/photos/{photo}")).await;
            let group = text(&shown["faces"][0]["group_id"]);
            let uri = format!("/api/faces/groups/{group}");
            let group = library.ok("PATCH", &uri, json!({ "name": name })).await;
            (photo, text(&group["id"]), text(&group["person"]["id"]))
        }
    };
    let (_, group, mai) = named("Mai", 0).await;
    let (_, _, lan) = named("Lan", 1).await;
    let body = json!({ "party_id": lan });
    library
        .ok("POST", &format!("/api/parties/{mai}/merge"), body)
        .await;
    assert_eq!(people(&library, false).await, [("Mai".to_string(), 2)]);

    // Hiding, and showing again, is for the whole person.
    let uri = format!("/api/faces/groups/{group}");
    library.ok("PATCH", &uri, json!({ "hidden": true })).await;
    assert!(people(&library, false).await.is_empty());
    assert_eq!(people(&library, true).await, [("Mai".to_string(), 2)]);
    library.ok("PATCH", &uri, json!({ "hidden": false })).await;

    // A photo of Lan's face, taken while the two were one, is Lan's when they are two again.
    let later = library.photo_of(&[face(1, 1)]).await;
    assert_eq!(library.people_in(later).await[0].0, "Mai");
    library
        .ok("POST", &format!("/api/parties/{lan}/separate"), Value::Null)
        .await;
    assert_eq!(library.people_in(later).await[0].0, "Lan");
    assert_eq!(
        people(&library, false).await,
        [("Lan".to_string(), 2), ("Mai".to_string(), 1)]
    );

    // Someone taken out of a photo stays out after the records are joined.
    let uri = format!("/api/parties/documents/{later}/{lan}");
    library.ok("DELETE", &uri, Value::Null).await;
    let body = json!({ "party_id": lan });
    library
        .ok("POST", &format!("/api/parties/{mai}/merge"), body)
        .await;
    let uri = format!("/api/faces/groups/{group}");
    let group = library.ok("PATCH", &uri, json!({ "party_id": mai })).await;
    assert!(library.people_in(later).await.is_empty());

    // Without a name they are one person nobody knows.
    let uri = format!("/api/faces/groups/{}", text(&group["id"]));
    library
        .ok("PATCH", &uri, json!({ "remove_name": true }))
        .await;
    let groups = library.groups().await;
    assert_eq!((groups.len(), &groups[0]["photo_count"]), (1, &json!(3)));
}

#[tokio::test]
async fn someone_hidden_stays_hidden_when_more_faces_join() {
    let library = Library::new().await;
    library.photo_of(&[like(0, 1.0, 9)]).await;
    let hidden = text(&library.groups().await[0]["id"]);
    let uri = format!("/api/faces/groups/{hidden}");
    library.ok("PATCH", &uri, json!({ "hidden": true })).await;
    // Too different at first, so somebody new; the next one lies between the two.
    library.photo_of(&[like(0, 0.45, 9)]).await;
    assert_eq!(library.groups().await.len(), 1);
    library.photo_of(&[like(0, 0.85, 9)]).await;
    library.photo_of(&[like(0, 0.8, 9)]).await;
    assert!(
        library.groups().await.is_empty(),
        "joined, and still hidden"
    );
}

#[tokio::test]
async fn faces_deleted_while_a_photo_is_read_do_not_come_back() {
    let library = Library::new().await;
    let id = library.add("a.jpg", &jpeg(&scene(1))).await;
    library.ok("DELETE", "/api/faces", Value::Null).await;
    library.find_faces(id, &[face(0, 0)]).await;
    let status = library.get("/api/photos/status").await;
    assert_eq!(
        (&status["faces"], &status["waiting"]),
        (&json!(0), &json!(0))
    );

    // A worker that was thought gone does not undo what the user did meanwhile.
    let body = json!({ "enabled": true });
    library.ok("PUT", "/api/faces/settings", body).await;
    let id = library.photo_of(&[face(0, 0)]).await;
    let shown = library.get(&format!("/api/photos/{id}")).await;
    let body = json!({ "face_ids": [shown["faces"][0]["id"]], "name": "Mai" });
    library.ok("POST", "/api/faces/move", body).await;
    library.find_faces(id, &[face(0, 0), face(1, 0)]).await;
    let shown = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(shown["faces"].as_array().unwrap().len(), 1);
    assert_eq!(shown["faces"][0]["person"]["name"], "Mai");
}

#[tokio::test]
async fn a_photo_someone_cared_about_stays_one_however_much_it_says() {
    let library = Library::new().await;
    let named = library.photo_of(&[face(0, 0)]).await;
    let moved = library.photo_of(&[face(1, 0)]).await;
    let liked = library.photo_of(&[]).await;
    let plain = library.photo_of(&[]).await;
    let groups = library.groups().await;
    let faces = |of: &Value| format!("/api/faces/groups/{}", text(&of["id"]));
    let mut of_moved = String::new();
    for group in &groups {
        let found = library.get(&format!("{}/faces", faces(group))).await;
        if found[0]["photo_id"] == json!(moved) {
            of_moved = text(&found[0]["id"]);
        } else {
            let name = json!({ "name": "Lan" });
            library.ok("PATCH", &faces(group), name).await;
        }
    }
    let body = json!({ "face_ids": [of_moved], "name": "Liên" });
    library.ok("POST", "/api/faces/move", body).await;
    let body = json!({ "ids": [liked], "favorite": true });
    library.ok("PATCH", "/api/photos", body).await;

    for id in [named, moved, liked, plain] {
        library.set_text(id, 90).await;
    }
    let page = library.get("/api/photos").await;
    let kept: Vec<String> = page["photos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| text(&p["id"]))
        .collect();
    assert_eq!(kept.len(), 3, "{page}");
    assert!(!kept.contains(&plain.to_string()));
}
