use super::*;

fn files(raw: &[u8]) -> Vec<Attachment> {
    read_attachments(raw).expect("the message is readable")
}

fn names_of(raw: &str) -> Vec<String> {
    files(raw.replace('\n', "\r\n").as_bytes())
        .into_iter()
        .map(|file| file.name)
        .collect()
}

const HEAD: &str = "From: An <an@example.com>\nSubject: test\nMIME-Version: 1.0\n";

#[test]
fn headers_say_who_wrote_what_and_when() {
    let raw = "From: =?UTF-8?B?xJBp4buHbiBs4buxYw==?= <hoadon@evn.example.com>\r\n\
               Subject: =?UTF-8?Q?H=C3=B3a_=C4=91=C6=A1n?= 12\r\n\
               Date: Tue, 01 Dec 2026 09:30:00 +0700\r\n\
               Message-ID: <abc@evn.example.com>\r\n\r\n";
    assert_eq!(
        read_info(raw.as_bytes()),
        MessageInfo {
            from_name: "Điện lực".into(),
            from_address: "hoadon@evn.example.com".into(),
            subject: "Hóa đơn 12".into(),
            date: DateTime::from_timestamp(1_796_092_200, 0),
            message_id: Some("abc@evn.example.com".into()),
        }
    );
}

#[test]
fn headers_that_say_little_leave_blanks() {
    let info = read_info(b"From: an@example.com\r\nDate: yesterday\r\nMessage-ID:\r\n\r\n");
    assert_eq!(info.from_name, "");
    assert_eq!(info.from_address, "an@example.com");
    assert_eq!((info.date, info.message_id), (None, None));
    assert_eq!(read_info(b""), MessageInfo::default());
}

#[test]
fn a_sender_in_an_old_encoding_is_read() {
    let info = read_info(b"From: \"C\xF4ng ty N\xFD\xF5\xECc\" <a@example.com>\r\nSubject: Ho\xECa \xF0\xF5n\r\n\r\n");
    assert_eq!(info.from_name, "Công ty Nước");
    assert_eq!(info.subject, "Hóa đơn");
}

#[test]
fn files_are_found_in_nested_multiparts() {
    let raw = format!(
        "{HEAD}Content-Type: multipart/mixed; boundary=out

--out
Content-Type: multipart/alternative; boundary=\"in ner\"

--in ner
Content-Type: text/plain

Xin chào
--in ner
Content-Type: multipart/mixed; boundary=deep

--deep
Content-Type: text/html

<p>Xin chào</p>
--deep
Content-Type: application/pdf; name=\"inside.pdf\"
Content-Transfer-Encoding: base64

JVBERi0x
--deep--
--in ner--
--out
Content-Type: application/xml
Content-Disposition: attachment; filename=invoice.xml

<a/>
--out--
"
    );
    let found = files(raw.replace('\n', "\r\n").as_bytes());
    let named: Vec<_> = found
        .iter()
        .map(|f| (f.name.as_str(), f.data.as_slice()))
        .collect();
    assert_eq!(
        named,
        [
            ("inside.pdf", &b"%PDF-1"[..]),
            ("invoice.xml", &b"<a/>"[..])
        ]
    );
}

#[test]
fn a_message_can_be_nothing_but_a_file() {
    let raw = format!(
        "{HEAD}Content-Type: application/pdf; name=\"scan\"\nContent-Transfer-Encoding: base64\n\nJVBERi0x\n"
    );
    assert_eq!(names_of(&raw), ["scan.pdf"]);
}

#[test]
fn a_file_without_disposition_or_name_is_still_a_file() {
    let raw = format!(
        "{HEAD}Content-Type: multipart/mixed; boundary=b\n\n--b\n\nHello\n--b\nContent-Type: application/pdf\nContent-Transfer-Encoding: base64\n\nJVBERi0x\n--b--\n"
    );
    assert_eq!(names_of(&raw), ["attachment.pdf"]);
}

/// The bytes of an attached text are kept, whatever encoding they are in.
#[test]
fn attached_texts_are_not_converted() {
    let mut raw = format!(
        "{HEAD}Content-Type: multipart/mixed; boundary=b\n\n--b\nContent-Type: text/plain\n\nbody\n--b\nContent-Type: text/xml; charset=windows-1258; name=a.xml\nContent-Disposition: attachment\n\n"
    )
    .replace('\n', "\r\n")
    .into_bytes();
    raw.extend_from_slice(b"<n>Ho\xECa \xF0\xF5n</n>\r\n--b\r\nContent-Type: text/csv\r\nContent-Transfer-Encoding: quoted-printable\r\nContent-Disposition: inline; filename=b.csv\r\n\r\na=E9;=\r\nb\r\n--b--\r\n");
    let found = files(&raw);
    assert_eq!(found[0].data, b"<n>Ho\xECa \xF0\xF5n</n>");
    assert_eq!(found[1].data, b"a\xE9;b");
}

#[test]
fn files_of_forwarded_messages_count() {
    let inner = "From: b@example.com\nSubject: inner\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=i\n\n--i\n\nHi\n--i\nContent-Type: application/pdf; name=contract.pdf\nContent-Transfer-Encoding: base64\n\nJVBERi0x\n--i--\n";
    let plain = format!(
        "{HEAD}Content-Type: multipart/mixed; boundary=o\n\n--o\n\nSee below\n--o\nContent-Type: message/rfc822\nContent-Disposition: attachment; filename=mail.eml\n\n{inner}\n--o\nContent-Type: application/pdf; name=after.pdf\nContent-Transfer-Encoding: base64\n\nJVBERi0x\n--o--\n"
    );
    assert_eq!(names_of(&plain), ["contract.pdf", "after.pdf"]);

    use base64ct::{Base64, Encoding};
    let encoded = Base64::encode_string(inner.replace('\n', "\r\n").as_bytes());
    let wrapped = format!(
        "{HEAD}Content-Type: multipart/mixed; boundary=o\n\n--o\nContent-Type: message/rfc822\nContent-Transfer-Encoding: base64\n\n{encoded}\n--o--\n"
    );
    assert_eq!(names_of(&wrapped), ["contract.pdf"]);
}

#[test]
fn messages_inside_messages_do_not_go_on_forever() {
    let mut raw = String::new();
    for _ in 0..20_000 {
        raw.push_str("Content-Type: message/rfc822\r\n\r\n");
    }
    assert_eq!(files(raw.as_bytes()), []);

    let mut nested = String::new();
    for i in 0..5_000 {
        nested.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=b{i}\r\n\r\n--b{i}\r\n"
        ));
    }
    assert_eq!(files(nested.as_bytes()), []);
}

/// "outer" begins with "out", and a line of the text looks like a separator.
#[test]
fn separators_are_not_mixed_up() {
    let raw = format!(
        "{HEAD}Content-Type: multipart/mixed; boundary=\"out\"\n\n--out\nContent-Type: multipart/mixed; boundary=\"outer\"\n\n--outer\nContent-Type: text/csv; name=a.csv\nContent-Disposition: attachment\n\nx --out y\n--outside\n--outer--\n--out  \nContent-Type: application/pdf; name=b.pdf\n\nz\n--out--\n"
    );
    let found = files(raw.as_bytes());
    assert_eq!(found[0].data, b"x --out y\n--outside");
    assert_eq!((found.len(), found[1].name.as_str()), (2, "b.pdf"));
}

#[test]
fn a_missing_separator_is_reported() {
    let raw = format!(
        "{HEAD}Content-Type: multipart/mixed; boundary=right\n\n--wrong\nContent-Type: application/pdf\n\nx\n--wrong--\n"
    );
    assert_eq!(
        read_attachments(raw.as_bytes()),
        Err(MessageError::NoBoundary)
    );
    let nameless = format!("{HEAD}Content-Type: multipart/mixed\n\n--b\n\nx\n");
    assert_eq!(
        read_attachments(nameless.as_bytes()),
        Err(MessageError::NoBoundary)
    );
    assert_eq!(read_attachments(b""), Err(MessageError::NoHeaders));
    assert_eq!(
        read_attachments(b"\r\n\r\nno headers"),
        Err(MessageError::NoHeaders)
    );
}

/// Many programs forget the last separator. The file before it is whole all the same.
#[test]
fn a_missing_end_does_not_lose_the_file() {
    let raw = |data: &str| {
        format!("{HEAD}Content-Type: multipart/mixed; boundary=b\n\n--b\n\nHi\n--b\nContent-Type: application/pdf; name=a.pdf\nContent-Transfer-Encoding: base64\n\n{data}")
    };
    let whole = files(raw("JVBE\nRi0x\n").as_bytes());
    assert_eq!(
        (whole[0].data.as_slice(), whole[0].complete),
        (&b"%PDF-1"[..], true)
    );
    let cut = files(raw("JVBE\nRi").as_bytes());
    assert_eq!((cut.len(), cut[0].complete), (1, false));
    let stray = files(raw("JVBE!\nRi0x\n\n--b--\n").as_bytes());
    assert_eq!(
        (stray[0].data.as_slice(), stray[0].complete),
        (&b"%PDF-1"[..], true)
    );
}

#[test]
fn pictures_of_the_text_are_told_from_attached_ones() {
    let picture = |headers: &str| {
        format!("--r\nContent-Type: image/png\nContent-Transfer-Encoding: base64\n{headers}\niVBORw0K\n")
    };
    let raw = format!(
        "{HEAD}Content-Type: multipart/related; boundary=r\n\n--r\nContent-Type: text/html\n\n<img src=\"cid:Logo%40x\"><div style='background:url(cid:back)'>\n{}{}{}{}{}--r--\n",
        picture("Content-ID: <logo@x>\nContent-Disposition: attachment; filename=logo.png\n"),
        picture("Content-ID: <back>\n"),
        picture("Content-ID: <unused>\nContent-Disposition: inline; filename=unused.png\n"),
        picture("Content-ID: <photo>\nContent-Disposition: attachment; filename=photo.png\n"),
        picture("Content-Disposition: inline; filename=apple.png\n"),
    );
    let found = files(raw.as_bytes());
    let shown: Vec<_> = found
        .iter()
        .map(|f| (f.name.as_str(), f.shown_in_text))
        .collect();
    assert_eq!(
        shown,
        [
            ("logo.png", true),
            ("attachment.png", true),
            ("unused.png", true),
            ("photo.png", false),
            ("apple.png", false),
        ]
    );
}

#[test]
fn a_large_attachment_comes_through_whole() {
    use base64ct::{Base64, Encoding};
    let data: Vec<u8> = (0..50 * 1024 * 1024u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let encoded = Base64::encode_string(&data);
    let mut raw = format!(
        "{HEAD}Content-Type: multipart/mixed; boundary=b\n\n--b\nContent-Type: application/pdf; name=big.pdf\nContent-Transfer-Encoding: base64\n\n"
    )
    .into_bytes();
    for line in encoded.as_bytes().chunks(76) {
        raw.extend_from_slice(line);
        raw.extend_from_slice(b"\r\n");
    }
    raw.extend_from_slice(b"--b--\r\n");
    let found = files(&raw);
    assert!(found.len() == 1 && found[0].data == data);
}

#[test]
fn dangerous_names_are_made_safe() {
    let raw = format!(
        "{HEAD}Content-Type: multipart/mixed; boundary=b\n\n--b\nContent-Type: application/pdf\nContent-Disposition: attachment; filename=\"../../../etc/cron.d/x.pdf\"\n\nx\n--b--\n"
    );
    assert_eq!(names_of(&raw), ["x.pdf"]);
}
