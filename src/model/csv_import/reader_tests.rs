use super::super::{CsvReadError, CsvRow, CsvTable, MAX_ROWS, read_csv, read_csv_with_limit};

#[test]
fn reads_lf_crlf_bom_and_no_final_newline() {
    let lf: CsvTable = read_csv(b"Date,Description,Amount\n04/11/2026,Coffee,4.50\n").unwrap();
    assert_eq!(lf.header_line, 1);
    assert_eq!(lf.headers, ["Date", "Description", "Amount"]);
    assert_eq!(lf.rows.len(), 1);
    assert_eq!(lf.rows[0], CsvRow { line: 2, fields: vec!["04/11/2026".into(), "Coffee".into(), "4.50".into()] });

    let crlf = read_csv(b"\xEF\xBB\xBFDate,Description,Amount\r\n04/11/2026,Coffee,4.50\r\n04/12/2026,Tea,3.00").unwrap();
    assert_eq!(crlf.headers, ["Date", "Description", "Amount"]);
    assert_eq!(crlf.rows.len(), 2);
    assert_eq!(crlf.rows[0].line, 2);
    assert_eq!(crlf.rows[1].line, 3);
    assert_eq!(crlf.rows[1].fields, ["04/12/2026", "Tea", "3.00"]);
}

#[test]
fn handles_quotes_commas_doubled_quotes_and_multiline_line_numbers() {
    let input = concat!(
        "Date,Description,Amount\r\n",
        "04/11/2026,\"Cafe, \"\"North\"\"\",12.50\r\n",
        "04/12/2026,\"Line one\r\nLine two\nLine three\",8.00\r\n",
        "04/13/2026,After multiline,5.25",
    );
    let table = read_csv(input.as_bytes()).unwrap();
    assert_eq!(table.rows.len(), 3);
    assert_eq!(table.rows[0].line, 2);
    assert_eq!(table.rows[0].fields, ["04/11/2026", "Cafe, \"North\"", "12.50"]);
    assert_eq!(table.rows[1].line, 3);
    assert_eq!(table.rows[1].fields, ["04/12/2026", "Line one\nLine two\nLine three", "8.00"]);
    assert_eq!(table.rows[2].line, 6);
    assert_eq!(table.rows[2].fields, ["04/13/2026", "After multiline", "5.25"]);
}

#[test]
fn skips_blank_lines_and_keeps_trailing_empty_fields() {
    let input = "\n  \t \r\nA,B,C\n\n1,2,\n   \n4,5,6,\n";
    let table = read_csv(input.as_bytes()).unwrap();
    assert_eq!(table.header_line, 3);
    assert_eq!(table.headers, ["A", "B", "C"]);
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0], CsvRow { line: 5, fields: vec!["1".into(), "2".into(), "".into()] });
    assert_eq!(table.rows[1], CsvRow { line: 7, fields: vec!["4".into(), "5".into(), "6".into(), "".into()] });

    // A comma-only line is NOT blank; it is preserved so the parser reports a malformed row.
    let commas = read_csv(b"A,B\n,\n").unwrap();
    assert_eq!(commas.rows.len(), 1);
    assert_eq!(commas.rows[0].fields, ["", ""]);

    // Trailing comma at EOF without a final newline still produces the trailing empty field.
    let eof_comma = read_csv(b"A,B\n1,").unwrap();
    assert_eq!(eof_comma.rows[0].fields, ["1", ""]);
}

#[test]
fn reports_non_utf8_binary_empty_and_quote_errors() {
    assert_eq!(read_csv(&[0xFF, 0xFE, b'a', 0x00]), Err(CsvReadError::NotUtf8));
    assert_eq!(read_csv(b"Date,Amount\n2026-01-01,\x0010.00"), Err(CsvReadError::NotUtf8));
    assert_eq!(read_csv(b""), Err(CsvReadError::Empty));
    assert_eq!(read_csv(b"\xEF\xBB\xBF   \r\n\n"), Err(CsvReadError::Empty));

    let unclosed = b"Date,Description,Amount\n04/11/2026,OK,5.00\n04/12/2026,\"Never closes\nmore text";
    assert_eq!(read_csv(unclosed), Err(CsvReadError::UnterminatedQuote { line: 3 }));

    let trailing = b"Date,Description,Amount\n04/11/2026,\"Bad\"extra,5.00\n";
    assert_eq!(read_csv(trailing), Err(CsvReadError::UnexpectedAfterQuote { line: 2 }));

    // Plain-words Display messages exist for every variant.
    assert!(CsvReadError::NotUtf8.to_string().contains("UTF-8"));
    assert!(CsvReadError::Empty.to_string().contains("empty"));
    assert!(CsvReadError::UnterminatedQuote { line: 3 }.to_string().contains("Line 3"));
    assert!(CsvReadError::UnexpectedAfterQuote { line: 2 }.to_string().contains("Line 2"));
    assert!(CsvReadError::TooManyRows { limit: 50_000 }.to_string().contains("50000"));
}

#[test]
fn header_only_file_returns_zero_rows() {
    let table = read_csv(b"Date,Description,Amount\n").unwrap();
    assert_eq!(table.headers, ["Date", "Description", "Amount"]);
    assert!(table.rows.is_empty());
}

#[test]
fn enforces_row_limit_without_truncating() {
    let mut buf = String::from("Date,Description,Amount\n");
    for _ in 0..3 {
        buf.push_str("04/11/2026,Coffee,4.50\n");
    }
    assert_eq!(read_csv_with_limit(buf.as_bytes(), 3).unwrap().rows.len(), 3);
    assert_eq!(read_csv_with_limit(buf.as_bytes(), 2), Err(CsvReadError::TooManyRows { limit: 2 }));

    // Exercise the default MAX_ROWS limit too.
    let mut huge = String::with_capacity((MAX_ROWS + 2) * 8);
    huge.push_str("A,B\n");
    for _ in 0..=MAX_ROWS {
        huge.push_str("1,2\n");
    }
    assert_eq!(read_csv(huge.as_bytes()), Err(CsvReadError::TooManyRows { limit: MAX_ROWS }));
}

#[test]
fn refuses_headerless_file_whose_first_row_has_date_and_amount() {
    let headerless = b"\"11/18/2026\",\"-45.10\",\"*\",\"\",\"LANTERN MARKET\"\n\"11/17/2026\",\"-12.30\",\"*\",\"\",\"PINE ROW\"\n";
    let err = read_csv(headerless).expect_err("headerless file must be refused");
    assert_eq!(
        err.to_string(),
        "This file has no heading row. Add one, or export it again with headings."
    );
}
