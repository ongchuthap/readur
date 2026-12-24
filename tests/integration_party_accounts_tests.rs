//! Accounts of people and organisations: recording them, hiding them, the documents that mention
//! them, address books, and what is refused.

use axum::http::StatusCode;
use serde_json::{json, Value};
use uuid::Uuid;
use wiremock::MockServer;

use readur::parties::vietqr;
use readur::test_utils::TestContext;

#[path = "support/parties.rs"]
mod support;
use support::*;

/// The text of a payment code for Vietcombank.
fn payment_code(account: &str) -> String {
    let field = |tag: &str, value: &str| format!("{tag}{:02}{value}", value.len());
    let bank = field("00", "970436") + &field("01", account);
    let transfer = field("00", "A000000727") + &field("01", &bank) + &field("02", "QRIBFTTA");
    let text = field("00", "01")
        + &field("01", "11")
        + &field("38", &transfer)
        + &field("53", "704")
        + &field("58", "VN")
        + "6304";
    let mut sum = 0xffff_u16;
    for byte in text.bytes() {
        sum ^= u16::from(byte) << 8;
        for _ in 0..8 {
            let carry = sum & 0x8000 != 0;
            sum <<= 1;
            if carry {
                sum ^= 0x1021;
            }
        }
    }
    let text = format!("{text}{sum:04X}");
    assert!(vietqr::parse(&text).is_some());
    text
}

impl Session<'_> {
    async fn add(&self, party: &str, fact: Value) -> Value {
        self.ok("POST", &format!("/api/parties/{party}/facts"), fact)
            .await
    }

    /// The status and code of a fact that is refused.
    async fn refused(&self, party: &str, fact: Value) -> (StatusCode, String) {
        let uri = format!("/api/parties/{party}/facts");
        let (status, answer) = self.call("POST", &uri, fact).await;
        (status, answer["code"].as_str().unwrap_or_default().into())
    }

    async fn show(&self, party: &str, reveal: bool) -> Value {
        self.get(&format!("/api/parties/{party}?reveal={reveal}"))
            .await
    }

    /// A person with one account.
    async fn holder(&self, name: &str, service: &str, value: &str) -> String {
        let fact = json!([{ "field": "account", "service": service, "value": value }]);
        self.party("person", name, fact).await
    }

    /// Names of the records linked to a new document, and of those only suggested for it.
    async fn concerned(&self, text: &str) -> (Vec<String>, Vec<String>) {
        let document = self.document("van-ban.pdf", text).await;
        let db = &self.ctx.state().db;
        db.settle_document_parties(document).await.unwrap();
        let found = self
            .get(&format!("/api/parties/documents/{document}"))
            .await;
        let names = |list: &str| {
            let parties = found[list].as_array().unwrap().iter();
            parties
                .map(|p| p["party"]["name"].as_str().unwrap().to_string())
                .collect()
        };
        (names("parties"), names("suggested"))
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[tokio::test]
async fn an_account_is_read_from_a_link_a_line_or_a_payment_code() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let an = me.party("person", "Nguyễn Văn An", json!([])).await;

    let link = "https://www.facebook.com/an.nguyen?mibextid=abc";
    let record = me
        .add(&an, json!({ "field": "social_profile", "value": link }))
        .await;
    let facebook = fact(&record, "social_profile");
    assert_eq!(facebook["value"], link, "the value stays as it was pasted");
    assert_eq!(facebook["service"], "facebook");
    assert_eq!(facebook["identifier"], "an.nguyen");
    assert_eq!(facebook["url"], "https://www.facebook.com/an.nguyen");

    // The service decides the field.
    let zalo = json!({ "field": "account", "service": "Zalo", "value": "+84 900 000 001",
                       "details": { "display_name": "An Bình", "state": "active" } });
    let record = me.add(&an, zalo).await;
    let zalo = fact(&record, "messaging");
    assert_eq!(
        (&zalo["service"], &zalo["identifier"], &zalo["url"]),
        (
            &json!("zalo"),
            &json!("0900000001"),
            &json!("https://zalo.me/0900000001")
        )
    );
    assert_eq!(
        zalo["details"],
        json!({ "display_name": "An Bình", "state": "active" })
    );

    let code = json!({ "field": "account", "value": payment_code("0011000012345") });
    me.add(&an, code).await;
    let record = me.show(&an, true).await;
    let bank = fact(&record, "bank_account");
    assert_eq!(
        (&bank["service"], &bank["identifier"]),
        (&json!("vietcombank"), &json!("0011000012345"))
    );

    // The same account again, written another way; the same number at another bank is another.
    let again =
        json!({ "field": "messaging", "service": "zalo", "value": "https://zalo.me/0900000001" });
    assert_eq!(me.refused(&an, again).await.0, StatusCode::CONFLICT);
    let other = json!({ "field": "bank_account", "service": "bidv", "value": "0011000012345" });
    me.add(&an, other).await;

    // Unknown services keep their name; links of another service are refused.
    let forum =
        json!({ "field": "account", "issuer": "Diễn đàn làng Vạn Hoa", "value": "an_vanhoa" });
    let record = me.add(&an, forum).await;
    assert_eq!(fact(&record, "account")["service"], Value::Null);
    let wrong = json!({ "field": "account", "service": "tiktok", "value": link });
    assert_eq!(me.refused(&an, wrong).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn links_open_only_web_pages() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let an = me.party("person", "Nguyễn Văn An", json!([])).await;
    let forum = |value: &str| json!({ "field": "account", "issuer": "Diễn đàn", "value": value });
    for value in [
        "javascript:alert(1)",
        "data:text/html,x",
        "http://user:x@example.com/",
    ] {
        let uri = format!("/api/parties/{an}/facts");
        let (_, record) = me.call("POST", &uri, forum(value)).await;
        assert_eq!(fact(&record, "account")["url"], Value::Null, "{value}");
        let id = id(fact(&record, "account"));
        me.call("DELETE", &format!("/api/parties/facts/{id}"), Value::Null)
            .await;
    }
    let record = me.add(&an, forum("https://example.com/u/an")).await;
    assert_eq!(fact(&record, "account")["url"], "https://example.com/u/an");
}

#[tokio::test]
async fn a_change_keeps_the_rest_and_logins_are_ones_own() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let an = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([{ "field": "phone", "value": "0900 000 001" }, { "field": "email", "value": "an.nguyen@gmail.com" }]),
        )
        .await;
    let record = me.show(&an, false).await;
    let (phone, email) = (id(fact(&record, "phone")), id(fact(&record, "email")));
    let account = json!({ "field": "account", "service": "facebook", "value": "an.nguyen",
        "details": { "holder": "Nguyễn Văn An", "vault_ref": "KeePass, Gia đình" },
        "logins": [{ "fact_id": phone, "role": "login" }, { "fact_id": email, "role": "recovery" }] });
    let record = me.add(&an, account).await;
    let facebook = fact(&record, "social_profile");
    let logins = facebook["logins"].as_array().unwrap();
    assert_eq!(logins.len(), 2);
    assert_eq!(logins[0]["value"], "0900 000 001");

    let uri = format!("/api/parties/facts/{}", id(facebook));
    let change = json!({ "details": { "state": "locked", "vault_ref": null } });
    let record = me.ok("PATCH", &uri, change).await;
    let facebook = fact(&record, "social_profile");
    assert_eq!(
        facebook["details"],
        json!({ "holder": "Nguyễn Văn An", "state": "locked" })
    );
    assert_eq!(facebook["logins"].as_array().unwrap().len(), 2);
    let record = me.ok("PATCH", &uri, json!({ "logins": [] })).await;
    assert_eq!(fact(&record, "social_profile")["logins"], json!([]));

    // Only recorded phone numbers and emails of the same user, and only for accounts.
    let someone = Session::new(&ctx).await;
    let binh = someone
        .party(
            "person",
            "Trần Văn Bình",
            json!([{ "field": "phone", "value": "0900000009" }]),
        )
        .await;
    let theirs = id(fact(&someone.show(&binh, false).await, "phone"));
    for stranger in [theirs, Uuid::new_v4().to_string(), id(facebook)] {
        let change = json!({ "logins": [{ "fact_id": stranger, "role": "login" }] });
        assert_eq!(
            me.call("PATCH", &uri, change).await.0,
            StatusCode::BAD_REQUEST
        );
    }
    let note =
        json!({ "field": "note", "value": "x", "logins": [{ "fact_id": phone, "role": "login" }] });
    assert_eq!(me.refused(&an, note).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn secrets_are_refused_wherever_they_are_put() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let an = me.holder("Nguyễn Văn An", "zalo", "0900000001").await;
    let refused = (StatusCode::BAD_REQUEST, "SECRET_REFUSED".to_string());
    let base = json!({ "field": "account", "service": "facebook", "value": "an.nguyen" });
    for secret in [
        json!({ "note": "mật khẩu: Abc@12345" }),
        json!({ "note": "mã PIN là 482913" }),
        json!({ "number": "4111 1111 1111 1111" }),
        json!({ "details": { "recovery_hint": "password: hoahong2019" } }),
        json!({ "details": { "vault_ref": "otpauth://totp/An?secret=JBSWY3DPEHPK3PXP" } }),
        json!({ "value": "an.nguyen / mk Abc@12345" }),
        json!({ "note": "legal winner thank year wave sausage worth useful legal winner thank yellow" }),
    ] {
        let mut fact = base.clone();
        let members = secret.as_object().unwrap().clone();
        fact.as_object_mut().unwrap().extend(members);
        assert_eq!(me.refused(&an, fact).await, refused, "{secret}");
    }
    let (_, answer) = me
        .call(
            "POST",
            "/api/parties/recognise",
            json!({ "text": "zalo 0900000001 pass Abc@12345" }),
        )
        .await;
    assert_eq!(answer["code"], "SECRET_REFUSED", "{answer}");
    // A change is checked like a new fact, and what speaks of a password is no password.
    let record = me.show(&an, false).await;
    let uri = format!("/api/parties/facts/{}", id(fact(&record, "messaging")));
    let change = json!({ "note": "pass Abc@12345" });
    let (status, answer) = me.call("PATCH", &uri, change).await;
    assert_eq!(
        (status, answer["code"].as_str().unwrap().to_string()),
        refused
    );
    let change = json!({ "note": "Quên mật khẩu thì hỏi con trai", "details": { "vault_ref": "KeePass, Gia đình" } });
    me.ok("PATCH", &uri, change).await;
}

#[tokio::test]
async fn money_and_health_are_hidden_and_a_shop_is_not() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let facts = json!([
        { "field": "account", "service": "vietcombank", "value": "0011000012345", "note": "lương",
          "details": { "holder": "NGUYEN VAN AN", "state": "active" } },
        { "field": "account", "service": "strava", "value": "an.nguyen" },
        { "field": "account", "service": "zalo", "value": "0900000001" },
    ]);
    let an = me.party("person", "Nguyễn Văn An", facts.clone()).await;
    let record = me.show(&an, false).await;
    let bank = fact(&record, "bank_account");
    assert_eq!(bank["masked"], true);
    assert_eq!(
        (&bank["value"], &bank["identifier"], &bank["service"]),
        (&json!("••••345"), &json!("••••345"), &json!("vietcombank"))
    );
    assert_eq!(
        (&bank["note"], &bank["details"]),
        (&Value::Null, &json!({ "state": "active" }))
    );
    let health = fact(&record, "account");
    assert_eq!(
        (&health["service"], &health["url"], &health["value"]),
        (&Value::Null, &Value::Null, &json!("••••yen"))
    );
    assert_eq!(fact(&record, "messaging")["masked"], false);
    assert!(!record.to_string().contains("0011000012345"));
    let record = me.show(&an, true).await;
    assert_eq!(
        fact(&record, "bank_account")["details"]["holder"],
        "NGUYEN VAN AN"
    );
    assert_eq!(fact(&record, "account")["service"], "strava");

    let shop = me.party("organization", "Tiệm bánh Sao Mai", facts).await;
    let record = me.show(&shop, false).await;
    assert_eq!(fact(&record, "bank_account")["value"], "0011000012345");
}

#[tokio::test]
async fn a_pagoda_does_not_tell_whose_faith_it_is() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let pagoda = me.party("organization", "Chùa Vạn Hoa", json!([])).await;
    let facts = json!([
        { "field": "congregation", "related_party_id": pagoda },
        { "field": "employment.org", "related_party_id": pagoda },
    ]);
    me.party("person", "Nguyễn Văn An", facts).await;
    let record = me.show(&pagoda, false).await;
    let fields = |record: &Value| -> Vec<String> {
        let incoming = record["incoming"].as_array().unwrap().iter();
        incoming
            .map(|i| i["field"].as_str().unwrap().into())
            .collect()
    };
    assert_eq!(fields(&record), ["employment.org"]);
    assert_eq!(record["hidden_incoming"], 1);
    let told = ctx
        .mcp_call_tool(&me.token, "get_party", json!({ "id": pagoda }))
        .await
        .to_string();
    assert!(
        told.contains("1 more are hidden") && !told.contains("congregation"),
        "{told}"
    );
    let record = me.show(&pagoda, true).await;
    assert_eq!(record["incoming"].as_array().unwrap().len(), 2);
    assert_eq!(record["hidden_incoming"], 0);
}

#[tokio::test]
async fn the_same_number_at_two_banks_is_two_accounts() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    me.holder("Nguyễn Văn An", "vietcombank", "0011000012345")
        .await;
    me.holder("Trần Thị Bình", "bidv", "0011000012345").await;
    let text = "Chuyển khoản: 0011000012345 tại Ngân hàng BIDV chi nhánh Hà Nội";
    let (linked, _) = me.concerned(text).await;
    assert_eq!(linked, names(&["Trần Thị Bình"]));
    let review = me.get("/api/parties/review").await;
    assert_eq!(review["duplicates"], json!([]), "they share no account");
}

#[tokio::test]
async fn a_phone_number_alone_does_not_link_the_account_with_its_digits() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    me.holder("Nguyễn Văn An", "mb_bank", "0900000001").await;
    let (linked, suggested) = me.concerned("Thợ điện, gọi 0900 000 001").await;
    assert_eq!((linked, suggested), (vec![], names(&["Nguyễn Văn An"])));
    let (linked, _) = me.concerned("STK 0900000001 MB Bank").await;
    assert_eq!(linked, names(&["Nguyễn Văn An"]));
}

#[tokio::test]
async fn a_customer_number_inside_a_longer_one_says_nothing() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    me.holder("Nguyễn Văn An", "momo", "0900000001").await;
    let (linked, suggested) = me.concerned("Số hoá đơn 00900000001234").await;
    assert_eq!((linked, suggested), (vec![], vec![]));
}

#[tokio::test]
async fn how_sure_an_account_is_decides_what_happens() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    me.holder("Nguyễn Văn An", "zalo", "0900000001").await;
    me.holder("Trần Thị Bình", "evn_hanoi", "PD10AA0431952")
        .await;
    me.holder("Lê Văn Cường", "netflix", "cuong@example.com")
        .await;
    let nobody: Vec<String> = Vec::new();

    // A phone number needs its holder's name, a household's number is only offered, and a login
    // says nothing.
    let bare = "Liên hệ Zalo 0900 000 001 để đặt hàng";
    assert_eq!(
        me.concerned(bare).await,
        (nobody.clone(), names(&["Nguyễn Văn An"]))
    );
    let named = "Người bán: Nguyễn Văn An, Zalo 0900 000 001";
    assert_eq!(
        me.concerned(named).await,
        (names(&["Nguyễn Văn An"]), nobody.clone())
    );
    let bill = "Trần Thị Bình. Mã khách hàng PD10AA0431952 EVN Hà Nội";
    assert_eq!(
        me.concerned(bill).await,
        (nobody.clone(), names(&["Trần Thị Bình"]))
    );
    let mail = "Lê Văn Cường, Netflix: cuong@example.com";
    assert_eq!(me.concerned(mail).await, (nobody.clone(), nobody.clone()));

    // What two people hold is never linked by itself.
    me.holder("Nguyễn Thị Hoa", "vietcombank", "0021000054321")
        .await;
    let transfer = "STK 0021000054321 Vietcombank";
    assert_eq!(me.concerned(transfer).await.0, names(&["Nguyễn Thị Hoa"]));
    me.holder("Phạm Văn Hùng", "vietcombank", "0021000054321")
        .await;
    let (linked, mut suggested) = me.concerned(transfer).await;
    suggested.sort();
    assert_eq!(linked, nobody);
    assert_eq!(suggested, names(&["Nguyễn Thị Hoa", "Phạm Văn Hùng"]));
    // The reason for a link does not give a hidden number away.
    let hoa = me.get("/api/parties?query=Hoa").await["parties"][0]["id"].clone();
    let uri = format!("/api/parties/{}/documents", hoa.as_str().unwrap());
    let documents = me.get(&uri).await;
    assert!(
        !documents.to_string().contains("0021000054321"),
        "{documents}"
    );
    let review = me.get("/api/parties/review").await;
    assert_eq!(review["duplicates"][0]["reason"], "••••321");
}

#[tokio::test]
async fn an_account_given_up_before_a_document_was_written_is_somebody_elses() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let fact = json!([{ "field": "account", "service": "vietcombank", "value": "0011000012345", "end": "2015" }]);
    me.party("person", "Nguyễn Văn An", fact).await;
    let document = me
        .document("moi.pdf", "STK 0011000012345 Vietcombank")
        .await;
    let db = &ctx.state().db;
    let dated = |date: &'static str| async move {
        sqlx::query(
            "INSERT INTO document_profiles (document_id, document_date) VALUES ($1, $2::date)
             ON CONFLICT (document_id) DO UPDATE SET document_date = EXCLUDED.document_date",
        )
        .bind(document)
        .bind(date)
        .execute(&db.pool)
        .await
        .unwrap();
        db.settle_document_parties(document).await.unwrap();
    };
    dated("2014-05-01").await;
    assert_eq!(me.parties_of(document).await.len(), 1);
    dated("2024-05-01").await;
    assert!(me.parties_of(document).await.is_empty());
}

#[tokio::test]
async fn a_phone_number_knows_the_accounts_that_hang_on_it() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let an = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([{ "field": "phone", "value": "0900 000 001" }]),
        )
        .await;
    let phone = id(fact(&me.show(&an, false).await, "phone"));
    let login = json!([{ "fact_id": phone, "role": "second_factor" }]);
    for account in [
        json!({ "field": "account", "service": "zalo", "value": "0900000001" }),
        json!({ "field": "account", "service": "facebook", "value": "an.nguyen", "logins": login }),
        json!({ "field": "account", "service": "vietcombank", "value": "0011000012345", "logins": login }),
        json!({ "field": "account", "service": "bidv", "value": "0900000001" }),
    ] {
        me.add(&an, account).await;
    }
    let uri = format!("/api/parties/facts/{phone}/accounts");
    let found = me.get(&uri).await;
    let told: Vec<_> = found["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["account"]["service"].clone(),
                a["roles"].clone(),
                a["is_identifier"].clone(),
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            (json!("zalo"), json!([]), json!(true)),
            (json!("facebook"), json!(["second_factor"]), json!(false)),
        ]
    );
    assert_eq!(found["hidden"], 1);
    let all = me.get(&format!("{uri}?reveal=true")).await;
    assert_eq!(
        (all["accounts"].as_array().unwrap().len(), &all["hidden"]),
        (3, &json!(0))
    );
    let zalo = id(fact(&me.show(&an, false).await, "messaging"));
    let of_account = format!("/api/parties/facts/{zalo}/accounts");
    let (status, _) = me.call("GET", &of_account, Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let stranger = Session::new(&ctx).await;
    assert_eq!(
        stranger.call("GET", &uri, Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn services_are_listed_and_a_line_is_recognised() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let all = me.get("/api/parties/services").await;
    let services = all["services"].as_array().unwrap();
    assert!(services.len() > 400);
    let zalo = services.iter().find(|s| s["key"] == "zalo").unwrap();
    assert_eq!(
        (&zalo["category"], &zalo["common"], &zalo["id"]),
        (&json!("messaging"), &json!(true), &json!("phone"))
    );
    for inner in ["links", "strength", "normalize", "format"] {
        assert_eq!(zalo[inner], Value::Null, "{inner}");
    }
    let found = me.get("/api/parties/services?query=ngoai%20thuong").await;
    assert_eq!(found["services"][0]["key"], "vietcombank");
    assert_eq!(found["categories"], all["categories"]);

    let recognise = |text: String| {
        let me = &me;
        async move {
            me.ok("POST", "/api/parties/recognise", json!({ "text": text }))
                .await
        }
    };
    let found = recognise("https://www.tiktok.com/@an.nguyen_85?lang=vi".into()).await;
    assert_eq!(
        (&found["service"], &found["field"], &found["identifier"]),
        (
            &json!("tiktok"),
            &json!("social_profile"),
            &json!("an.nguyen_85")
        )
    );
    let found = recognise(payment_code("0011000012345")).await;
    assert_eq!(
        (&found["service"], &found["identifier"]),
        (&json!("vietcombank"), &json!("0011000012345"))
    );
    let mut broken = payment_code("0011000012345");
    broken.replace_range(60..61, "9");
    assert_eq!(recognise(broken).await["problem"], "misread_code");
}

#[tokio::test]
async fn an_address_book_keeps_accounts_and_shares_only_open_ones() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let facts = json!([
        { "field": "account", "service": "zalo", "value": "0900000001" },
        { "field": "account", "service": "facebook", "value": "https://www.facebook.com/an.nguyen" },
        { "field": "account", "service": "instagram", "value": "an.cu", "details": { "state": "closed" } },
        { "field": "account", "service": "vietcombank", "value": "0011000012345" },
        { "field": "account", "service": "tinder", "value": "an85" },
    ]);
    let an = me.party("person", "Nguyễn Văn An", facts).await;
    let export = |format: &'static str| {
        let me = &me;
        async move {
            let uri = format!("/api/parties/export?format={format}&reveal=true");
            let (status, text) = me.raw("GET", &uri, String::new()).await;
            assert_eq!(status, StatusCode::OK);
            text
        }
    };
    let card = export("vcard").await.replace("\r\n ", "");
    assert!(
        card.contains(
            "IMPP;SERVICE-TYPE=\"Zalo\";USERNAME=\"0900000001\":https://zalo.me/0900000001"
        ),
        "{card}"
    );
    assert!(card.contains("X-SOCIALPROFILE;type=facebook"), "{card}");
    for hidden in ["0011000012345", "tinder", "an85", "an.cu"] {
        assert!(!card.contains(hidden), "{hidden}: {card}");
    }
    let table = export("csv").await;
    assert!(table.contains("0011000012345") && table.contains("bank_account (service)"));

    // Read back, both say what is known already.
    let import = |text: String| {
        let me = &me;
        async move {
            let (status, answer) = me.raw("POST", "/api/parties/import", text).await;
            (status, serde_json::from_str::<Value>(&answer).unwrap())
        }
    };
    for text in [card, table.clone()] {
        let (status, outcome) = import(text).await;
        assert_eq!(status, StatusCode::OK, "{outcome}");
        assert_eq!(
            (&outcome["created"], &outcome["facts_added"]),
            (&json!(0), &json!(0)),
            "{outcome}"
        );
    }
    // Into an empty list, the spreadsheet brings everything back.
    me.ok("DELETE", &format!("/api/parties/{an}"), Value::Null)
        .await;
    let (_, outcome) = import(table).await;
    assert_eq!(
        (&outcome["created"], &outcome["facts_added"]),
        (&json!(1), &json!(5)),
        "{outcome}"
    );
    let found = me.get("/api/parties?query=An").await;
    let record = me
        .show(found["parties"][0]["id"].as_str().unwrap(), true)
        .await;
    assert_eq!(fact(&record, "bank_account")["service"], "vietcombank");
    let closed = record["facts"].as_array().unwrap().iter();
    let closed = closed.filter(|f| f["details"]["state"] == "closed");
    assert_eq!(closed.count(), 1);

    let (status, answer) =
        import("name,url,username,password\nZalo,https://zalo.me,an,x\n".into()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(answer["code"], "PASSWORD_FILE_REFUSED", "{answer}");
}

#[tokio::test]
async fn a_password_in_an_address_book_leaves_only_its_fact_out() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let table = "name,phone,note\nNguyễn Văn An,0900000001,mật khẩu zalo: Abc@12345\n";
    let (status, outcome) = me.raw("POST", "/api/parties/import", table.into()).await;
    assert_eq!(status, StatusCode::OK, "{outcome}");
    let outcome: Value = serde_json::from_str(&outcome).unwrap();
    assert_eq!(
        (&outcome["created"], &outcome["facts_added"]),
        (&json!(1), &json!(1)),
        "{outcome}"
    );
}

#[tokio::test]
async fn accounts_recorded_before_services_were_get_theirs() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let db = &ctx.state().db;
    let an = me.party("person", "Nguyễn Văn An", json!([])).await;
    let old = |field: &'static str, value: &'static str, issuer: Option<&'static str>| {
        let party: Uuid = an.parse().unwrap();
        sqlx::query(
            "INSERT INTO party_facts (user_id, party_id, field, value, norm, issuer) VALUES ($1, $2, $3, $4, $4, $5)",
        )
        .bind(me.user)
        .bind(party)
        .bind(field)
        .bind(value)
        .bind(issuer)
        .execute(&db.pool)
    };
    old("bank_account", "0011 0000 12345", Some("Vietcombank"))
        .await
        .unwrap();
    old("messaging", "Zalo 0900 000 001", None).await.unwrap();
    old("social_profile", "Nhóm gia đình họ Nguyễn", None)
        .await
        .unwrap();
    assert!(db.read_recorded_accounts().await.unwrap() >= 3);
    assert_eq!(
        db.read_recorded_accounts().await.unwrap(),
        0,
        "once is enough"
    );
    let record = me.show(&an, true).await;
    let told = |field: &str| {
        let fact = fact(&record, field);
        (fact["value"].clone(), fact["service"].clone())
    };
    assert_eq!(
        told("bank_account"),
        (json!("0011 0000 12345"), json!("vietcombank"))
    );
    assert_eq!(
        told("messaging"),
        (json!("Zalo 0900 000 001"), json!("zalo"))
    );
    assert_eq!(
        told("social_profile"),
        (json!("Nhóm gia đình họ Nguyễn"), Value::Null)
    );
    let (linked, _) = me.concerned("STK 0011000012345 Vietcombank").await;
    assert_eq!(linked, names(&["Nguyễn Văn An"]));
}

#[tokio::test]
async fn analysis_proposes_accounts_and_never_a_password() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let an = me.party("person", "Nguyễn Văn An", json!([])).await;
    let server = MockServer::start().await;
    let says = |field: &str, value: &str, issuer: &str, quote: &str| json!({ "name": "Nguyễn Văn An", "field": field, "value": value, "issuer": issuer, "quote": quote });
    model(
        &server,
        "GIẤY ĐỀ NGHỊ",
        json!([{ "kind": "person", "name": "Nguyễn Văn An", "role": "signer" }]),
        json!([
            says(
                "bank_account",
                "0011000012345",
                "Vietcombank",
                "STK 0011000012345 Vietcombank"
            ),
            says("account", "an85", "", "Tài khoản an85, mật khẩu Abc@12345"),
        ]),
    )
    .await;
    let document = me
        .document(
            "de-nghi.pdf",
            "GIẤY ĐỀ NGHỊ. Tôi là Nguyễn Văn An. STK 0011000012345 Vietcombank. Tài khoản an85, mật khẩu Abc@12345",
        )
        .await;
    me.analyse(&server, document).await;
    let link =
        json!({ "kind": "person", "name": "Nguyễn Văn An", "action": "link", "party_id": an });
    me.ok("POST", "/api/parties/mentions", link).await;
    let review = me.get("/api/parties/review").await;
    assert_eq!(review["proposal_total"], 2, "{review}");
    assert!(!review.to_string().contains("Abc@12345"));
    let record = me.show(&an, true).await;
    let bank = fact(&record, "bank_account");
    assert_eq!(
        (&bank["status"], &bank["service"]),
        (&json!("proposed"), &json!("vietcombank"))
    );
}

#[tokio::test]
async fn agents_record_and_find_accounts() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let an = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([{ "field": "phone", "value": "0900000001" }]),
        )
        .await;
    let phone = id(fact(&me.show(&an, false).await, "phone"));
    let tool = |name: &'static str, arguments: Value| {
        let me = &me;
        async move {
            let answer = me.ctx.mcp_call_tool(&me.token, name, arguments).await;
            answer.to_string()
        }
    };
    let found = tool("find_account_services", json!({ "query": "zalo" })).await;
    assert!(found.contains("zalo: Zalo"), "{found}");
    let found = tool(
        "recognise_account",
        json!({ "text": "https://t.me/an_nguyen" }),
    )
    .await;
    assert!(found.contains("telegram: an_nguyen"), "{found}");
    let added = tool(
        "add_party_fact",
        json!({ "party_id": an, "field": "account", "service": "facebook", "value": "an.nguyen",
                "logins": [{ "fact_id": phone, "role": "login" }] }),
    )
    .await;
    assert!(added.contains("login with 0900000001"), "{added}");
    let found = tool("list_accounts_of_contact", json!({ "fact_id": phone })).await;
    assert!(
        found.contains("1 accounts") && found.contains("Facebook"),
        "{found}"
    );
    let refused = tool(
        "add_party_fact",
        json!({ "party_id": an, "field": "account", "service": "facebook", "value": "an2", "note": "pass Abc@12345" }),
    )
    .await;
    assert!(refused.contains("password"), "{refused}");
}

#[tokio::test]
async fn who_looks_after_an_account_can_go_and_the_number_stays() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let son = me.party("person", "Nguyễn Văn Bình", json!([])).await;
    let account = json!([{ "field": "account", "service": "vietcombank", "value": "0011000012345", "related_party_id": son }]);
    let an = me.party("person", "Nguyễn Văn An", account).await;
    me.ok("DELETE", &format!("/api/parties/{son}"), Value::Null)
        .await;
    let record = me.show(&an, true).await;
    let bank = fact(&record, "bank_account");
    assert_eq!(
        (&bank["value"], &bank["note"]),
        (&json!("0011000012345"), &json!("Nguyễn Văn Bình"))
    );
}
