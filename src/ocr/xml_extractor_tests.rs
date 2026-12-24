use super::*;
use tempfile::TempDir;

fn create_test_extractor() -> (XmlOfficeExtractor, TempDir) {
    let temp_dir = TempDir::new().unwrap();
    let extractor = XmlOfficeExtractor::new(temp_dir.path().to_string_lossy().to_string());
    (extractor, temp_dir)
}

#[test]
fn test_validate_zip_entry_name() {
    // Valid names should pass
    assert!(XmlOfficeExtractor::validate_zip_entry_name("word/document.xml").is_ok());
    assert!(XmlOfficeExtractor::validate_zip_entry_name("xl/worksheets/sheet1.xml").is_ok());

    // Invalid names should fail
    assert!(XmlOfficeExtractor::validate_zip_entry_name("../../../etc/passwd").is_err());
    assert!(XmlOfficeExtractor::validate_zip_entry_name("/etc/passwd").is_err());
    assert!(XmlOfficeExtractor::validate_zip_entry_name("C:\\windows\\system32\\cmd.exe").is_err());
    assert!(
        XmlOfficeExtractor::validate_zip_entry_name("file<script>alert(1)</script>.xml").is_err()
    );

    // Too long name should fail
    let long_name = "a".repeat(300);
    assert!(XmlOfficeExtractor::validate_zip_entry_name(&long_name).is_err());
}

#[test]
fn test_count_words_safely() {
    let (extractor, _temp_dir) = create_test_extractor();

    // Normal text
    assert_eq!(extractor.count_words_safely("Hello world test"), 3);

    // Empty text
    assert_eq!(extractor.count_words_safely(""), 0);
    assert_eq!(extractor.count_words_safely("   "), 0);

    // Continuous text without spaces
    assert!(extractor.count_words_safely("HelloWorldTestingCamelCase") > 0);

    // Very large text should not panic
    let large_text = "word ".repeat(500_000); // 2MB+ of text
    let word_count = extractor.count_words_safely(&large_text);
    assert!(word_count > 0);
    assert!(word_count <= 10_000_000); // Should be capped
}

#[test]
fn test_read_zip_entry_safely() {
    use std::io::Cursor;

    let context = ExtractionContext::new(10 * 1024 * 1024); // 10MB limit

    // Test normal sized content
    let small_content = b"Hello World";
    let mut cursor = Cursor::new(small_content);
    let result = XmlOfficeExtractor::read_zip_entry_safely(&mut cursor, 1024, &context);
    assert!(result.is_ok());
    assert_eq!(result.unwrap(), "Hello World");

    // Test oversized content
    let large_content = vec![b'A'; 2048];
    let mut cursor = Cursor::new(large_content);
    let result = XmlOfficeExtractor::read_zip_entry_safely(&mut cursor, 1024, &context);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("exceeds maximum allowed size"));
}

/// LibreOffice gives the workbook's styles and theme the first ids; other programs write
/// absolute targets, or name the sheets' files freely.
#[tokio::test]
async fn every_sheet_is_read_whatever_its_relationship_is_called() {
    use std::io::Write;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    let sheet = |text: &str| {
        format!("<worksheet><sheetData><row><c t=\"inlineStr\"><is><t>{text}</t></is></c></row></sheetData></worksheet>")
    };
    let mut archive = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (name, content) in [
        ("xl/workbook.xml", r#"<workbook xmlns:r="x"><sheets>
            <sheet name="One" sheetId="1" state="visible" r:id="rId3"/>
            <sheet name="Two" sheetId="2" state="visible" r:id="rId4"/>
            <sheet name="Three" sheetId="3" r:id="Rabc"/></sheets></workbook>"#.to_string()),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships>
            <Relationship Id="rId1" Type="theme" Target="theme/theme1.xml"/>
            <Relationship Id="rId2" Type="styles" Target="styles.xml"/>
            <Relationship Id="rId3" Type="worksheet" Target="worksheets/sheet1.xml"/>
            <Relationship Id="rId4" Type="worksheet" Target="/xl/worksheets/sheet2.xml"/>
            <Relationship Id="Rabc" Type="worksheet" Target="worksheets/costs.xml"/></Relationships>"#.to_string()),
        ("xl/worksheets/sheet1.xml", sheet("Tiền nhà")),
        ("xl/worksheets/sheet2.xml", sheet("Tiền điện")),
        ("xl/worksheets/costs.xml", sheet("Tiền nước")),
    ] {
        archive.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(content.as_bytes()).unwrap();
    }
    archive.finish().unwrap();

    let extractor = XmlOfficeExtractor::new(dir.path().to_string_lossy().into_owned());
    let result = extractor
        .extract_text_from_office(
            path.to_str().unwrap(),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )
        .await
        .unwrap();
    assert_eq!(result.text, "Tiền nhà Tiền điện Tiền nước");
}
