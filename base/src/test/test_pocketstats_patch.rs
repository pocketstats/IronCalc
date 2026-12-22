#![allow(clippy::unwrap_used)]

use crate::{test::util::new_empty_model, types::Table, types::TableColumn, Model};

/// Keys in A, amounts in B, codes in C (rows 1 to 4).
fn data() -> Model<'static> {
    let mut model = new_empty_model();
    for (i, (key, amount, code)) in [
        ("x", "1", "AUTO UT"),
        ("y", "2", "FED"),
        ("x", "3", "AUTO TX"),
        ("z", "4", "OTHER"),
    ]
    .iter()
    .enumerate()
    {
        let row = i as i32 + 1;
        model._set(&format!("A{row}"), key);
        model._set(&format!("B{row}"), amount);
        model._set(&format!("C{row}"), code);
    }
    model
}

fn check(cases: &[(&str, &str)]) {
    for (formula, expected) in cases {
        let mut model = data();
        model._set("H1", formula);
        model.evaluate();
        assert_eq!(model._get_text("H1"), *expected, "{formula}");
    }
}

#[test]
fn ifs_with_array_criteria() {
    check(&[
        ("=SUMPRODUCT((COUNTIF(A1:A4,A1:A4)>1)*B1:B4)", "4"),
        (r#"=SUM(COUNTIFS(A1:A4,{"x","y"}))"#, "3"),
        (r#"=SUM(COUNTIFS(A1:A4,{"x","y"},B1:B4,">1"))"#, "2"),
        (r#"=SUM(SUMIFS(B1:B4,A1:A4,{"x","y"}))"#, "6"),
        (r#"=SUM(MAXIFS(B1:B4,A1:A4,{"x","y"}))"#, "5"),
        (r#"=SUM(MINIFS(B1:B4,A1:A4,{"x","y"}))"#, "3"),
        (r#"=SUM(AVERAGEIFS(B1:B4,A1:A4,{"x","y"}))"#, "4"),
        ("=LET(k,FILTER(A1:A4,B1:B4>1),SUM(COUNTIF(A1:A4,k)))", "4"),
        (r#"=COUNTIFS(A1:A4,"X")"#, "2"),
    ]);
}

#[test]
fn xlookup_in_computed_arrays() {
    check(&[
        (r#"=XLOOKUP(1,(A1:A4="x")*(B1:B4>1),C1:C4,"")"#, "AUTO TX"),
        (r#"=XLOOKUP(1,(A1:A4="x")*(B1:B4>9),C1:C4,"none")"#, "none"),
        (r#"=XLOOKUP(1,(A1:A4="x")*1,C1:C4,"",0,-1)"#, "AUTO TX"),
        ("=XLOOKUP(TRUE,B1:B4>2,C1:C4)", "AUTO TX"),
        ("=XLOOKUP(TRUE,B1:B4>9,C1:C4)", "#N/A"),
        (
            "=LET(k,FILTER(A1:A4,B1:B4>1),XLOOKUP(TRUE,COUNTIF(A1:A4,k)>1,k))",
            "x",
        ),
        ("=XLOOKUP(TRUE,B1:B4>2,C1:C3)", "#VALUE!"),
    ]);
}

#[test]
fn element_wise_find_is_and_minus() {
    check(&[
        (r#"=SUMPRODUCT(ISNUMBER(FIND("UT",C1:C4))*B1:B4)"#, "4"),
        (r#"=SUMPRODUCT(ISNUMBER(SEARCH("ut",C1:C4))*B1:B4)"#, "4"),
        (r#"=SUMPRODUCT(--ISERROR(FIND("UT",C1:C4)))"#, "2"),
        (r#"=SUMPRODUCT(--(A1:A4="x"))"#, "2"),
        ("=SUM(-B1:B4)", "-10"),
        ("=--TRUE", "1"),
        (r#"=FIND("T","AUTO")"#, "3"),
        (r#"=FIND("q","AUTO")"#, "#VALUE!"),
    ]);
}

#[test]
fn whole_table_reference() {
    let mut model = data();
    model.workbook.tables.insert(
        "Data".to_string(),
        Table {
            name: "Data".to_string(),
            display_name: "Data".to_string(),
            sheet_name: "Sheet1".to_string(),
            reference: "A1:B4".to_string(),
            totals_row_count: 0,
            header_row_count: 1,
            header_row_dxf_id: None,
            data_dxf_id: None,
            totals_row_dxf_id: None,
            style_info: Default::default(),
            has_filters: false,
            columns: ["x", "1"]
                .iter()
                .enumerate()
                .map(|(i, n)| TableColumn {
                    id: i as u32,
                    name: n.to_string(),
                    ..Default::default()
                })
                .collect(),
        },
    );
    // The parser learns the tables when the model is created.
    let mut model = Model::from_workbook(model.workbook, "en").unwrap();
    model._set("H1", "=SUM(INDEX(Data[],0,2))");
    model._set("H2", "=ROWS(Data)");
    model._set("H3", "=SHEET(Data[])");
    model.evaluate();
    assert_eq!(model._get_text("H1"), "9");
    assert_eq!(model._get_text("H2"), "3");
    assert_eq!(model._get_text("H3"), "1");
}

#[test]
fn long_criteria_ranges_use_the_same_rules() {
    let mut model = new_empty_model();
    for row in 1..=200 {
        let key = ["abc", "ABC", "00123", "123", "7.5", "0.5"][row as usize % 6];
        if row % 12 == 2 {
            model.update_cell_with_text(0, row, 1, "00123").unwrap();
        } else {
            model._set(&format!("A{row}"), key);
        }
        model._set(&format!("B{row}"), &row.to_string());
    }
    let criteria = [
        "\"abc\"",
        "\"=Abc\"",
        "123",
        "\"00123\"",
        "7.5",
        "0.5",
        "\">100\"",
        "\"a*\"",
    ];
    for (i, criterion) in criteria.iter().enumerate() {
        let row = i + 1;
        model._set(
            &format!("D{row}"),
            &format!("=SUMIFS(B1:B200,A1:A200,{criterion})"),
        );
        // Short ranges aren't indexed, so these scan.
        let parts: Vec<String> = (0..4)
            .map(|p| {
                let (a, b) = (p * 50 + 1, p * 50 + 50);
                format!("SUMIFS(B{a}:B{b},A{a}:A{b},{criterion})")
            })
            .collect();
        model._set(&format!("E{row}"), &format!("={}", parts.join("+")));
    }
    model.evaluate();
    for row in 1..=criteria.len() {
        let indexed = model._get_text(&format!("D{row}"));
        assert_eq!(
            indexed,
            model._get_text(&format!("E{row}")),
            "{}",
            criteria[row - 1]
        );
    }
}

#[test]
fn recalculate_matches_evaluate() {
    let build = || {
        let mut model = new_empty_model();
        model._set("A1", "1");
        model._set("A2", "=IF(A1>5,B1,B2)"); // the untaken branch depends on A1 too
        model._set("B1", "=A1*100");
        model._set("B2", "=A1+1");
        model._set("C1", "=SEQUENCE(3)*A1");
        model._set("D1", "=SUM(C1:C3)+A2+B3");
        model._set("B3", "=A3"); // independent of A1
        model._set("A3", "7");
        model.evaluate();
        model
    };
    let mut fast = build();
    let plan = fast.recalc_plan(&[(0, 1, 1)], &[(0, 1, 4)]).unwrap();
    for value in ["2", "9", "4", "50"] {
        fast._set("A1", value);
        assert!(fast.recalculate(&plan));
        let mut full = build();
        full._set("A1", value);
        full.evaluate();
        assert_eq!(fast._get_text("D1"), full._get_text("D1"), "A1={value}");
    }
}

#[test]
fn recalculate_reports_resized_arrays_and_unknown_dependencies() {
    let mut model = new_empty_model();
    model._set("A1", "2");
    model._set("C1", "=SEQUENCE(A1)");
    model._set("D1", "=SUM(C1:C9)");
    model.evaluate();
    let plan = model.recalc_plan(&[(0, 1, 1)], &[(0, 1, 4)]).unwrap();
    model._set("A1", "4");
    assert!(!model.recalculate(&plan));

    model._set("E1", "=INDIRECT(\"A1\")");
    model.evaluate();
    assert!(model.recalc_plan(&[(0, 1, 1)], &[(0, 1, 5)]).is_none());
}

#[test]
fn double_minus_in_array_formulas() {
    for formula in [
        r#"=SUMPRODUCT(--(A1:A4="x"))"#,
        r#"=SUM(--(A1:A4="x"))"#,
        r#"=SUMPRODUCT(--(Sheet1!$A$1:$A$4="x"))"#,
        r#"=SUM(-(-(A1:A4="x")))"#,
        r#"=SUMPRODUCT((A1:A4="x")*1)"#,
    ] {
        let mut model = data();
        model
            .set_user_array_formula(0, 1, 8, 1, 1, formula)
            .unwrap();
        model.evaluate();
        let first = model._get_text("H1");
        // Again after a round trip through the stored formula.
        let mut model = Model::from_workbook(model.workbook, "en").unwrap();
        model.evaluate();
        assert_eq!(
            (first.as_str(), model._get_text("H1").as_str()),
            ("2", "2"),
            "{formula}"
        );
    }
}

#[test]
fn percent_keeps_its_parentheses() {
    for (formula, expected) in [
        ("=(B1+B2)%", "0.03"),
        ("=(B2*B3)%", "0.06"),
        ("=B4%", "0.04"),
    ] {
        let mut model = data();
        model._set("H1", formula);
        let mut model = Model::from_workbook(model.workbook, "en").unwrap();
        model.evaluate();
        assert_eq!(model._get_text("H1"), expected, "{formula}");
    }
}
