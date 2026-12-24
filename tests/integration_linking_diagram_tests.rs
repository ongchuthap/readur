//! What the diagrams are drawn from: who is around whom, the family, and what is left out.

use axum::http::StatusCode;
use serde_json::{json, Value};
use uuid::Uuid;

use readur::test_utils::TestContext;

#[path = "support/linking_session.rs"]
mod linking_session;
use linking_session::{names, Session};

#[tokio::test]
async fn the_diagram_keeps_secrets_from_both_ends() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let parish = me
        .party("organization", "Giáo xứ Thạch Bích", json!([]))
        .await;
    let friend = me.party("person", "Đinh Công Tráng", json!([])).await;
    let an = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([
                { "field": "congregation", "related_party_id": parish },
                { "field": "rel.friend", "related_party_id": friend },
            ]),
        )
        .await;
    for (center, other) in [(&an, 1), (&parish, 0)] {
        let around = me.around(center, "").await;
        assert_eq!(around["nodes"].as_array().unwrap().len(), other, "{around}");
        assert_eq!(around["secret"], 1, "{around}");
        let around = me.around(center, "reveal=true").await;
        assert_eq!(around["nodes"].as_array().unwrap().len(), other + 1);
    }
    let uri = format!("/api/parties/evidence?a={parish}&b={an}");
    let hidden = me.get(&uri).await;
    assert_eq!(
        (&hidden["facts"], &hidden["secret"]),
        (&json!([]), &json!(1))
    );
    let open = me.get(&format!("{uri}&reveal=true")).await;
    assert_eq!(open["facts"][0]["field"], "congregation");
    let way = format!("/api/parties/connection?from={parish}&to={friend}");
    assert_eq!(me.get(&way).await["ways"], json!([]));
    let open = me.get(&format!("{way}&reveal=true")).await;
    assert_eq!(open["ways"][0]["steps"].as_array().unwrap().len(), 3);
    let groups = me.get("/api/parties/clusters").await;
    assert!(!groups["node_links"].to_string().contains("congregation"));
}

#[tokio::test]
async fn my_own_record_is_no_bridge_between_others() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let wife = me.party("person", "Trần Thị Bích", json!([])).await;
    let firm = me
        .party("organization", "Công ty Hoà Phát Long", json!([]))
        .await;
    let own = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([
                { "field": "rel.spouse", "related_party_id": wife },
                { "field": "employment.org", "related_party_id": firm, "note": "Kỹ sư" },
            ]),
        )
        .await;
    let me_ref = &me;
    let marks = |id: &str| {
        let uri = format!("/api/parties/{id}");
        async move {
            let record = me_ref.get(&uri).await;
            (record["is_self"].clone(), record["off_diagram"].clone())
        }
    };
    let way = format!("/api/parties/connection?from={wife}&to={firm}");
    let found = me.get(&way).await;
    let steps = found["ways"][0]["steps"].as_array().unwrap();
    assert_eq!(
        names(&json!(steps)),
        ["Trần Thị Bích", "Nguyễn Văn An", "Công ty Hoà Phát Long"]
    );
    let work = &steps[2]["link"]["relations"][0];
    assert_eq!(
        (&work["field"], &work["note"]),
        (&json!("employment.org"), &json!("Kỹ sư"))
    );

    let set = me
        .ok("PUT", "/api/parties/self", json!({ "party_id": own }))
        .await;
    assert_eq!(set["party"]["name"], "Nguyễn Văn An");
    assert_eq!(marks(&own).await, (json!(true), json!(false)));
    assert_eq!(marks(&wife).await, (json!(false), json!(false)));
    let (status, _) = me
        .call("PUT", "/api/parties/self", json!({ "party_id": firm }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let found = me.get(&way).await;
    assert_eq!(found["ways"], json!([]));
    assert_eq!(found["left_out"][0]["why"], "myself");
    assert_eq!(found["left_out"][0]["party"]["id"], json!(own));
    let found = me.get(&format!("{way}&include=myself")).await;
    assert_eq!(found["ways"].as_array().unwrap().len(), 1);
    let groups = me.get("/api/parties/clusters").await;
    assert!(
        !names(&groups["nodes"]).contains(&"Nguyễn Văn An"),
        "{groups}"
    );

    // Left out of the diagram for good, until put back.
    let uri = format!("/api/parties/{wife}/diagram");
    me.ok("PUT", &uri, json!({ "off_diagram": true })).await;
    assert_eq!(marks(&wife).await, (json!(false), json!(true)));
    assert_eq!(
        names(&me.around(&own, "").await["nodes"]),
        ["Công ty Hoà Phát Long"]
    );
    me.ok("PUT", &uri, json!({ "off_diagram": false })).await;
    assert_eq!(
        me.around(&own, "").await["nodes"].as_array().unwrap().len(),
        2
    );
}

#[tokio::test]
async fn copies_are_one_occasion_and_so_are_the_photos_of_a_day() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let pool = &ctx.state().db.pool;
    let a = me.party("person", "Đinh Công Tráng", json!([])).await;
    let b = me.party("person", "Phạm Bá Khiêm", json!([])).await;
    let link = |document: Uuid, party: String| {
        let me = &me;
        async move {
            let uri = format!("/api/parties/documents/{document}/{party}");
            me.ok("PUT", &uri, json!({ "roles": ["mentioned"] })).await;
        }
    };
    let together = || async {
        let around = me.around(&a, "once=true").await;
        around["nodes"][0]["shared"].clone()
    };
    // A paper, scanned twice.
    for name in ["bb.pdf", "bb-scan2.pdf"] {
        let text = "BIÊN BẢN LÀM VIỆC\nSố: 17/BB-SX\nNgày 03 tháng 02 năm 2020";
        let paper = me.document(name, text).await;
        link(paper, a.clone()).await;
        link(paper, b.clone()).await;
    }
    let shared = together().await;
    assert_eq!(
        (&shared["papers"], &shared["last"]),
        (&json!(1), &json!("2020-02-03"))
    );
    let around = me.around(&a, "").await;
    assert_eq!((&around["nodes"], &around["once"]), (&json!([]), &json!(1)));

    // Five photos of one afternoon, one of the next day; the two never on the same picture.
    for (at, who) in [
        ("2021-05-01 14:00", &a),
        ("2021-05-01 14:05", &b),
        ("2021-05-01 18:00", &a),
        ("2021-05-02 09:00", &a),
        ("2021-05-02 09:30", &b),
    ] {
        let photo = me.document("IMG.jpg", "").await;
        sqlx::query(
            "INSERT INTO photos (document_id, user_id, is_photo, taken_at) VALUES ($1, $2, TRUE, $3::text::timestamp)
             ON CONFLICT (document_id) DO UPDATE SET is_photo = TRUE, taken_at = EXCLUDED.taken_at",
        )
        .bind(photo)
        .bind(me.user)
        .bind(at)
        .execute(pool)
        .await
        .unwrap();
        link(photo, who.clone()).await;
    }
    let shared = together().await;
    assert_eq!(shared["papers"], 1);
    assert_eq!(shared["photo_sessions"], 2, "{shared}");
    assert_eq!(shared["last"], "2021-05-02");
    assert_eq!(shared["strength"], 3.0);

    // A list of forty names says nothing about any two of them.
    let given = ["An", "Bảo", "Cảnh", "Dân", "Giang", "Hải", "Khang", "Lộc"];
    let family = ["Nguyễn", "Trần", "Lê", "Phạm", "Vũ"];
    let names: Vec<String> = (0..40)
        .map(|i| format!("{}. {} Văn {}", i + 1, family[i / 8], given[i % 8]))
        .collect();
    let list = me
        .document("ds.pdf", &format!("DANH SÁCH\n{}", names.join("\n")))
        .await;
    link(list, a.clone()).await;
    link(list, b.clone()).await;
    assert_eq!(together().await["papers"], 1);
}

#[tokio::test]
async fn a_family_is_read_from_its_papers_and_drawn_in_order() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    me.document(
        "khai-sinh-em.pdf",
        "GIẤY KHAI SINH\nHọ và tên: LÊ KHÁNH AN\nNgày sinh: 08/09/2012\n\
         Họ và tên người mẹ: ĐỖ MAI PHƯƠNG\nNăm sinh: 1979\n\
         Họ và tên người cha: LÊ QUANG HƯNG\nNăm sinh: 1976",
    )
    .await;
    me.document(
        "khai-sinh-anh.pdf",
        "GIẤY KHAI SINH\nHọ và tên: LÊ GIA BÁCH\nNgày sinh: 17/05/2008\n\
         Họ và tên người mẹ: ĐỖ MAI PHƯƠNG\nHọ và tên người cha: LÊ QUANG HƯNG",
    )
    .await;
    me.document(
        "ho-khau.pdf",
        "SỔ HỘ KHẨU\nHọ và tên chủ hộ: LÊ QUANG THỊNH\n\
         1. Họ và tên: LÊ QUANG HƯNG\nQuan hệ với chủ hộ: Con\n\
         2. Họ và tên: ĐỖ MAI PHƯƠNG\nQuan hệ với chủ hộ: Con dâu",
    )
    .await;
    me.document(
        "ket-hon.pdf",
        "GIẤY CHỨNG NHẬN KẾT HÔN\nHọ và tên vợ: ĐỔ MAI PHƯƠNG\nHọ và tên chồng: LÊ QUANG HƯNG",
    )
    .await;

    let paper = me.document("thu.pdf", "Kính gửi ông Lê Quang Hưng").await;
    let names = format!("/api/parties/documents/{paper}/names");
    let father = me.get(&names).await["names"][0]["tentative_id"].clone();
    let father = father.as_str().unwrap();
    let family = me.get(&format!("/api/parties/{father}/family")).await;
    let row = |row: i64| -> Vec<(String, Value, Value)> {
        let rows = family["rows"].as_array().unwrap();
        let row = rows.iter().find(|r| r["row"] == row).unwrap();
        let people = row["people"].as_array().unwrap().iter();
        people
            .map(|p| {
                let name = p["party"]["name"].as_str().unwrap().to_string();
                (name, p["born"].clone(), p["female"].clone())
            })
            .collect()
    };
    let one = |name: &str, born: Value, female: Value| (name.to_string(), born, female);
    assert_eq!(row(-1), [one("Lê Quang Thịnh", Value::Null, Value::Null)]);
    // The certificate of marriage lost an accent of hers; two papers have it.
    assert_eq!(
        row(0),
        [
            one("Lê Quang Hưng", json!("1976"), json!(false)),
            one("Đỗ Mai Phương", json!("1979"), json!(true)),
        ]
    );
    assert_eq!(
        row(1),
        [
            one("Lê Gia Bách", json!("2008-05-17"), Value::Null),
            one("Lê Khánh An", json!("2012-09-08"), Value::Null),
        ]
    );
    assert_eq!(family["couples"].as_array().unwrap().len(), 1);

    // A record says no less than a name did.
    me.settle("person", "Lê Quang Hưng", "create", None).await;
    let family = me.get(&format!("/api/parties/{father}/family")).await;
    let own = &family["rows"][1]["people"][0];
    assert_eq!(own["party"]["tentative"], false);
    assert_eq!(own["born"], "1976");
}

#[tokio::test]
async fn a_change_that_was_not_yet_saved_is_on_the_next_diagram() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    me.document("a.pdf", "Kính gửi ông Đoàn Minh Khải").await;
    me.settle("person", "Đoàn Minh Khải", "create", None).await;
    let db = &ctx.state().db;
    let names = async || {
        let network = db.load_network(me.user).await.unwrap();
        let names = network.nodes.iter().map(|n| n.name.clone());
        names.collect::<Vec<_>>()
    };
    assert_eq!(names().await, ["Đoàn Minh Khải"]);

    let mut change = db.pool.begin().await.unwrap();
    sqlx::query("UPDATE parties SET name = 'Đoàn Khải' WHERE user_id = $1")
        .bind(me.user)
        .execute(&mut *change)
        .await
        .unwrap();
    // Somebody looks while the change is under way.
    assert_eq!(names().await, ["Đoàn Minh Khải"]);
    change.commit().await.unwrap();
    assert_eq!(names().await, ["Đoàn Khải"]);
}
