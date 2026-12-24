//! The photo library: reading pictures, telling photos from papers, dates and places.

use axum::http::StatusCode;
use image::{Rgb, RgbImage};
use serde_json::{json, Value};
use uuid::Uuid;

use readur::ocr::enhanced::EnhancedOcrService;
use readur::photos::exif::samples;

#[path = "support/photo_library.rs"]
mod photo_library;
use photo_library::*;

#[tokio::test]
async fn a_photo_shows_what_the_camera_wrote() {
    let library = Library::new().await;
    let id = library
        .add("IMG_0001.jpg", &samples::iphone_jpeg(&scene(1)))
        .await;
    let waiting = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(waiting["status"], "pending");
    library.read_all().await;

    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(photo["taken_at"], "2024-05-15T14:30:22");
    assert_eq!(photo["taken_from"], "exif");
    assert_eq!(photo["camera"], "Apple iPhone 15 Pro");
    assert_eq!(
        (&photo["width"], &photo["height"]),
        (&json!(640), &json!(480))
    );
    assert_eq!(photo["location_from"], "exif");
    assert_eq!(photo["country"], "VN");
    assert!(
        text(&photo["place"]).ends_with("Hà Nội"),
        "{}",
        photo["place"]
    );
    assert_eq!(
        (&photo["status"], &photo["is_photo"]),
        (&json!("done"), &json!(true))
    );

    for (size, width) in [("thumb", 512), ("large", 640)] {
        let uri = format!("/api/photos/{id}/image?size={size}");
        let (status, kind, data) = library.raw("GET", &uri, Value::Null).await;
        assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/jpeg"));
        assert_eq!(
            image::load_from_memory(&data).unwrap().width(),
            width,
            "{size}"
        );
    }
}

#[tokio::test]
async fn the_name_then_the_file_date_a_photo_without_notes() {
    let library = Library::new().await;
    let named = library
        .add("IMG_20190203_101112.jpg", &jpeg(&scene(1)))
        .await;
    let bare = library.add("beach.jpg", &jpeg(&scene(2))).await;
    library.read_all().await;
    let photo = library.get(&format!("/api/photos/{named}")).await;
    assert_eq!(
        (text(&photo["taken_at"]), text(&photo["taken_from"])),
        ("2019-02-03T10:11:12".into(), "name".into())
    );
    let photo = library.get(&format!("/api/photos/{bare}")).await;
    assert_eq!(photo["taken_from"], "file");
}

#[tokio::test]
async fn papers_are_kept_out_of_the_library() {
    let library = Library::new().await;
    let scene_id = library.add("scene.jpg", &jpeg(&scene(1))).await;
    let page_id = library.add("page.jpg", &jpeg(&page())).await;
    let sign = library.add("sign.jpg", &jpeg(&scene(2))).await;
    library.read_all().await;
    let ids = |page: Value| -> Vec<String> {
        let photos = page["photos"].as_array().unwrap();
        photos.iter().map(|p| text(&p["id"])).collect()
    };
    let papers = ids(library.get("/api/photos?papers=true").await);
    assert_eq!(papers, [page_id.to_string()]);

    // Much text makes a paper of anything; a few words on a sign do not.
    library.set_text(scene_id, 12).await;
    assert_eq!(ids(library.get("/api/photos").await).len(), 2);
    library.set_text(scene_id, 80).await;
    assert_eq!(ids(library.get("/api/photos").await), [sign.to_string()]);

    // What the user says is final.
    let change = json!({ "ids": [page_id, scene_id], "is_photo": true });
    assert_eq!(library.ok("PATCH", "/api/photos", change).await, 2);
    library.set_text(scene_id, 90).await;
    assert_eq!(ids(library.get("/api/photos").await).len(), 3);
    let status = library.get("/api/photos/status").await;
    assert_eq!(
        (&status["photos"], &status["papers"], &status["waiting"]),
        (&json!(3), &json!(0), &json!(0))
    );
}

#[tokio::test]
async fn the_library_is_paged_by_date_and_filtered() {
    let library = Library::new().await;
    let mut ids = Vec::new();
    for (i, name) in [
        "20240105_1200 a.jpg",
        "20240120_1200 b.jpg",
        "20240301_1200 c.jpg",
        "20231231_1200 d.jpg",
    ]
    .iter()
    .enumerate()
    {
        ids.push(library.add(name, &jpeg(&scene(i as u8))).await.to_string());
    }
    library.read_all().await;
    let mut seen = Vec::new();
    let mut uri = "/api/photos?limit=3".to_string();
    loop {
        let page = library.get(&uri).await;
        seen.extend(
            page["photos"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| text(&p["id"])),
        );
        let Some(next) = page["next"].as_str() else {
            break;
        };
        uri = format!("/api/photos?limit=3&cursor={next}");
    }
    assert_eq!(seen, [&ids[2], &ids[1], &ids[0], &ids[3]].map(Clone::clone));

    let months = library.get("/api/photos/months").await;
    let months: Vec<_> = months
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["year"].clone(), m["month"].clone(), m["count"].clone()))
        .collect();
    assert_eq!(
        months,
        [
            (json!(2024), json!(3), json!(1)),
            (json!(2024), json!(1), json!(2)),
            (json!(2023), json!(12), json!(1))
        ]
    );

    let count = |filter: &'static str| {
        let library = &library;
        async move {
            library.get(&format!("/api/photos?{filter}")).await["photos"]
                .as_array()
                .unwrap()
                .len()
        }
    };
    assert_eq!(count("from=2024-01-05&to=2024-01-20").await, 2);
    assert_eq!(count("located=true").await, 0);

    let change = json!({ "ids": [ids[0]], "favorite": true, "position": { "lat": 16.0678, "lon": 108.2208 } });
    library.ok("PATCH", "/api/photos", change).await;
    assert_eq!(count("favorite=true").await, 1);
    assert_eq!(count("bounds=108,15.9,108.4,16.2").await, 1);
    assert_eq!(count("bounds=105,20,106,21").await, 0);
    assert_eq!(
        count("query=da%20nang").await,
        1,
        "by place, without accents"
    );
    assert_eq!(count("query=nothing").await, 0);

    // Reading the file again keeps what the user set.
    library
        .ok(
            "PATCH",
            "/api/photos",
            json!({ "ids": [ids[1]], "taken_at": "1998-02-03T08:00:00" }),
        )
        .await;
    sqlx::query("UPDATE photos SET status = 'pending'")
        .execute(&library.ctx.state().db.pool)
        .await
        .unwrap();
    library.read_all().await;
    let photo = library.get(&format!("/api/photos/{}", ids[0])).await;
    assert_eq!(
        (&photo["lat"], &photo["favorite"], &photo["location_from"]),
        (&json!(16.0678), &json!(true), &json!("user"))
    );
    let photo = library.get(&format!("/api/photos/{}", ids[1])).await;
    assert_eq!(photo["taken_at"], "1998-02-03T08:00:00");
    // Until told to.
    library
        .ok("PATCH", "/api/photos", json!({ "ids": ids, "reset": true }))
        .await;
    library.read_all().await;
    let photo = library.get(&format!("/api/photos/{}", ids[1])).await;
    assert_eq!(photo["taken_at"], "2024-01-20T12:00:00");
    assert_eq!(count("located=true").await, 0);

    for (uri, body) in [
        ("/api/photos", json!({ "ids": [] })),
        (
            "/api/photos",
            json!({ "ids": [ids[0]], "position": { "lat": 91, "lon": 0 } }),
        ),
        (
            "/api/photos",
            json!({ "ids": [ids[0]], "taken_at": "0001-01-01T00:00:00" }),
        ),
    ] {
        assert_eq!(
            library.status_of("PATCH", uri, body).await,
            StatusCode::BAD_REQUEST
        );
    }
    // Albums are the groups documents are in; the favourite is on the cover.
    assert_eq!(library.get("/api/photos/albums").await, json!([]));
    let album = library
        .ok("POST", "/api/groups", json!({ "name": "Tết 2024" }))
        .await;
    let album = text(&album["id"]);
    library
        .ok("POST", "/api/groups", json!({ "name": "Empty" }))
        .await;
    let filed = json!({ "document_ids": [ids[0], ids[1]] });
    library
        .call("POST", &format!("/api/groups/{album}/documents"), filed)
        .await;
    let albums = library.get("/api/photos/albums").await;
    assert_eq!(
        albums,
        json!([{ "id": album, "name": "Tết 2024", "count": 2, "cover_id": ids[0] }])
    );
    let inside = library.get(&format!("/api/photos?album_id={album}")).await;
    assert_eq!(inside["photos"].as_array().unwrap().len(), 2);

    let none = json!({ "ids": [Uuid::new_v4()], "favorite": true });
    assert_eq!(
        library.status_of("PATCH", "/api/photos", none).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        library
            .status_of("GET", "/api/photos?bounds=1,2", Value::Null)
            .await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn a_broken_picture_fails_and_is_not_tried_forever() {
    let library = Library::new().await;
    let id = library
        .add("broken.jpg", b"\xFF\xD8\xFF\xE0 not a picture")
        .await;
    // The tries before the last; see below for the pauses between them.
    sqlx::query("UPDATE photos SET attempts = 3, updated_at = NOW() - INTERVAL '1 hour'")
        .execute(&library.ctx.state().db.pool)
        .await
        .unwrap();
    library.read_all().await;
    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(photo["status"], "failed");
    assert!(photo["error"].is_string());
    assert_eq!(library.get("/api/photos/status").await["failed"], 1);
    let uri = format!("/api/photos/{id}/image");
    assert_eq!(
        library.status_of("GET", &uri, Value::Null).await,
        StatusCode::NOT_FOUND
    );
    // A restart tries once more.
    assert_eq!(
        library.ctx.state().db.retry_failed_photos().await.unwrap(),
        1
    );
}

#[tokio::test]
async fn photos_belong_to_their_owner() {
    let library = Library::new().await;
    let id = library.photo_of(&[face(0, 0)]).await;
    let photo = library.get(&format!("/api/photos/{id}")).await;
    let face_id = text(&photo["faces"][0]["id"]);
    let group = text(&photo["faces"][0]["group_id"]);

    let auth = library.ctx.auth_helper();
    let other = auth.create_test_user().await;
    let token = auth.login_user(&other.username, &other.password).await;
    let other = Library {
        user: other.user_response.id,
        token,
        files: tempfile::tempdir().unwrap(),
        ctx: library.ctx,
    };
    for uri in [
        format!("/api/photos/{id}"),
        format!("/api/photos/{id}/image"),
        format!("/api/faces/{face_id}/image"),
        format!("/api/faces/groups/{group}/faces"),
    ] {
        assert_eq!(
            other.status_of("GET", &uri, Value::Null).await,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    assert_eq!(other.get("/api/photos").await["photos"], json!([]));
    assert!(other.groups().await.is_empty());
    let change = json!({ "ids": [id], "favorite": true });
    assert_eq!(
        other.status_of("PATCH", "/api/photos", change).await,
        StatusCode::NOT_FOUND
    );
    let own = other.photo_of(&[face(0, 1)]).await;
    let own = other.get(&format!("/api/photos/{own}")).await["faces"][0].clone();
    assert_ne!(
        own["group_id"],
        group.as_str(),
        "nobody is recognised by another's photos"
    );
    for (uri, body) in [
        (
            format!("/api/faces/groups/{}/merge", text(&own["group_id"])),
            json!({ "other_id": group }),
        ),
        (
            "/api/faces/move".to_string(),
            json!({ "face_ids": [own["id"]], "group_id": group }),
        ),
        (
            "/api/faces/move".to_string(),
            json!({ "face_ids": [face_id] }),
        ),
    ] {
        assert_eq!(
            other.status_of("POST", &uri, body).await,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
}

#[tokio::test]
async fn a_picture_that_cannot_be_read_waits_longer_each_time() {
    let library = Library::new().await;
    let id = library.add("a.jpg", b"\xff\xd8\xff\xe0 no picture").await;
    let db = &library.ctx.state().db;
    let earlier = |minutes: i32| async move {
        sqlx::query("UPDATE photos SET updated_at = updated_at - make_interval(mins => $1)")
            .bind(minutes)
            .execute(&db.pool)
            .await
            .unwrap();
    };
    for (attempt, wait) in [(1, 1), (2, 4), (3, 9)] {
        let job = db.claim_photos(5, false).await.unwrap().remove(0);
        assert_eq!((job.document_id, job.attempts), (id, attempt));
        db.fail_photo(&job, "unreachable").await.unwrap();
        earlier(wait - 1).await;
        assert!(db.claim_photos(5, false).await.unwrap().is_empty());
        earlier(1).await;
    }
    let job = db.claim_photos(5, false).await.unwrap().remove(0);
    db.fail_photo(&job, "unreachable").await.unwrap();
    assert_eq!(library.get("/api/photos/status").await["failed"], 1);
    assert_eq!(db.retry_failed_photos().await.unwrap(), 1);

    // One that ends the server every time is given up for good.
    for _ in 0..4 {
        assert_eq!(db.claim_photos(5, false).await.unwrap().len(), 1);
        earlier(20).await;
    }
    assert!(db.claim_photos(5, false).await.unwrap().is_empty());
    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(photo["status"], "failed");
    assert_eq!(db.retry_failed_photos().await.unwrap(), 0);
}

#[tokio::test]
async fn a_time_still_to_be_read_is_not_shifted() {
    let library = Library::new().await;
    let id = library.add("20240105_1200 a.jpg", &jpeg(&scene(1))).await;
    let shift = json!({ "ids": [id], "shift_minutes": 60 });
    let status = library
        .status_of("PATCH", "/api/photos", shift.clone())
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    library.read_all().await;
    library.ok("PATCH", "/api/photos", shift).await;
    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(photo["taken_at"], "2024-01-05T13:00:00");

    let body = json!({ "ids": [id], "shift_minutes": i32::MIN });
    let status = library.status_of("PATCH", "/api/photos", body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Whoever says that it is a photo wants the people in it, whatever it looks like.
    let body = json!({ "ids": [id], "is_photo": true });
    library.ok("PATCH", "/api/photos", body).await;
    let jobs = library.ctx.state().db.claim_photos(5, true).await.unwrap();
    assert!(jobs[0].said_photo && jobs[0].wants_faces);
}

#[tokio::test]
async fn cleaning_up_poor_text_leaves_photos_alone() {
    let library = Library::new().await;
    let photo = library.add("scene.jpg", &jpeg(&scene(1))).await;
    let paper = library.add("page.jpg", &jpeg(&page())).await;
    library.read_all().await;
    for id in [photo, paper] {
        sqlx::query("UPDATE documents SET ocr_text = 'x', ocr_confidence = 5, ocr_status = 'completed' WHERE id = $1")
            .bind(id)
            .execute(&library.ctx.state().db.pool)
            .await
            .unwrap();
    }
    let uri = "/api/documents/cleanup/low/confidence";
    let request = |preview: bool| json!({ "max_confidence": 30.0, "preview_only": preview });
    let preview = library.ok("DELETE", uri, request(true)).await;
    assert_eq!(
        (&preview["matched_count"], &preview["document_ids"]),
        (&json!(1), &json!([paper])),
        "{preview}"
    );
    library.ok("DELETE", uri, request(false)).await;
    library.get(&format!("/api/photos/{photo}")).await;
    let gone = library
        .status_of("GET", &format!("/api/documents/{paper}"), Value::Null)
        .await;
    assert_eq!(gone, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_agent_is_told_what_it_got_wrong() {
    let library = Library::new().await;
    let id = library.photo_of(&[]).await;
    let place = json!({ "ids": [id], "latitude": 21.03, "longitude": 105.85 });
    library.ok("PATCH", "/api/photos", place).await;
    let update = |arguments: Value| {
        library
            .ctx
            .mcp_call_tool(&library.token, "update_photos", arguments)
    };
    for (arguments, told) in [
        (json!({ "ids": [id], "favourite": true }), "favourite"),
        (
            json!({ "ids": [id], "taken_at": "last summer" }),
            "last summer",
        ),
    ] {
        let answer = update(arguments).await.to_string();
        assert!(answer.contains(told), "{answer}");
    }
    let taken = json!({ "ids": [id], "taken_at": "1998-02-03", "remove_position": true });
    let answer = update(taken).await;
    assert_eq!(answer["isError"], json!(false), "{answer}");
    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(photo["taken_at"], "1998-02-03T00:00:00");
    assert_eq!(photo["lat"], Value::Null, "{photo}");
}

/// A town at night: rows of lit windows as large as letters.
fn lit_windows(mut seed: u32) -> RgbImage {
    let mut town = RgbImage::from_pixel(800, 1067, Rgb([18, 20, 38]));
    let mut random = |below: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
        (seed >> 8) % below
    };
    for row in 0..14 {
        let mut left = 20 + random(30);
        while left < 760 {
            for _ in 0..5 {
                let (x, y) = (left + random(10), 60 + row * 34 + random(10));
                let (width, height) = (2 + random(10), 2 + random(6));
                for (dx, dy) in (0..width).flat_map(|dx| (0..height).map(move |dy| (dx, dy))) {
                    if x + dx < 800 {
                        town.put_pixel(x + dx, y + dy, Rgb([230, 190, 90]));
                    }
                }
            }
            left += 14 + random(12);
        }
    }
    town
}

/// Reads the text of a document the way the server does.
async fn read_text(library: &Library, id: Uuid) -> (String, i32) {
    let state = library.ctx.state();
    let folder = library.files.path().to_str().unwrap().to_string();
    let ocr = EnhancedOcrService::new(folder, (*state.file_service).clone(), 100, 100, 60);
    let queue = &state.queue_service;
    let queued = queue.enqueue_document(id, 5, 1).await.unwrap();
    assert!(queued.queue_id().is_some());
    let job = queue.dequeue().await.unwrap().expect("a job");
    queue.process_item(job, &ocr).await.unwrap();
    sqlx::query_as("SELECT ocr_text, ocr_word_count FROM documents WHERE id = $1")
        .bind(id)
        .fetch_one(&state.db.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn lights_are_no_letters_and_a_paper_on_a_dark_table_is_read() {
    let library = Library::new().await;
    let town = library.add("town.jpg", &jpeg(&lit_windows(1))).await;
    let other = library.add("other.jpg", &jpeg(&lit_windows(2))).await;
    let mut table = RgbImage::from_pixel(1200, 900, Rgb([40, 34, 30]));
    let slip = image::open("tests/test_images/test1.png")
        .unwrap()
        .to_rgb8();
    image::imageops::overlay(&mut table, &slip, 345, 390);
    let table = library.add("table.jpg", &jpeg(&table)).await;

    // Before and after the pictures were looked at
    assert_eq!(read_text(&library, town).await, (String::new(), 0));
    library.read_all().await;
    assert_eq!(read_text(&library, other).await, (String::new(), 0));
    let (words, _) = read_text(&library, table).await;
    assert!(words.contains("This is some text"), "{words}");
    let kind = |photo: Value| photo["is_photo"].clone();
    assert_eq!(
        kind(library.get(&format!("/api/photos/{town}")).await),
        true
    );
}
