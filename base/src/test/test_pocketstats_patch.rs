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

/// Checks the cells that a formula in H1 spills to, one row after another.
fn check_spill(cases: &[(&str, &[&[&str]])]) {
    for (formula, expected) in cases {
        let mut model = data();
        model._set("H1", formula);
        model.evaluate();
        for (i, row) in expected.iter().enumerate() {
            for (j, value) in row.iter().enumerate() {
                let cell = model._get_text_at(0, i as i32 + 1, j as i32 + 8);
                assert_eq!(cell, *value, "{formula}, row {i}, column {j}");
            }
        }
    }
}

// The expected values of the tests below are Excel's.

#[test]
fn arrays_for_single_values() {
    check(&[
        ("=SUM(LARGE(B1:B4,{1,2}))", "7"),
        ("=SUM(SMALL(B1:B4,ROW(B1:B3)))", "6"),
        ("=SUM(LARGE(B1:B4,SEQUENCE(3)))", "9"),
        ("=SUM(INDEX(B1:B4,{1,3}))", "4"),
        ("=SUM(VLOOKUP({1,3},B1:B4,1,FALSE))", "4"),
        ("=SUM(IFERROR(VLOOKUP({1,99},B1:B4,1,FALSE),10))", "11"),
        ("=SUM(--ISNUMBER(MATCH(A1:A4,{\"x\",\"z\"},0)))", "3"),
        ("=SUMPRODUCT(MOD(ROW(B1:B4),2)*B1:B4)", "4"),
        ("=SUM(ROUND(B1:B4/3,1))", "3.3"),
        ("=LET(s,B1:B4,SUM(ROUND(s/3,1)))", "3.3"),
        ("=LET(k,2,ROUND(k/3,k))", "0.67"),
        ("=SUM(N({TRUE,\"a\",3}))", "4"),
        ("=N(B2:B4)", "2"),
        ("=SUM(QUARTILE.INC(B1:B4,{0,4}))", "5"),
        ("=SUM(RANK.EQ({1,4},B1:B4))", "5"),
    ]);
    check_spill(&[
        (
            "=ROUND({1.24,5.678},{1;2})",
            &[&["1.2", "5.7"], &["1.24", "5.68"]],
        ),
        ("=ROUND({1.24,5.68,9},{1,2})", &[&["1.2", "5.68", "#N/A"]]),
        ("=ROUND({1.24,#N/A},1)", &[&["1.2", "#N/A"]]),
        ("=EDATE(46000,{1,2})", &[&["46031", "46062"]]),
        ("=NOT({TRUE,FALSE})", &[&["FALSE", "TRUE"]]),
        ("=XLOOKUP({2,3},B1:B4,C1:C4)", &[&["FED", "AUTO TX"]]),
        (
            "=INDEX(A1:C4,{1;2},{1,3})",
            &[&["x", "AUTO UT"], &["y", "FED"]],
        ),
        // An element is a single value, also if the function gives a whole row.
        ("=INDEX(A1:C4,{1,2},0)", &[&["x", "y"]]),
        (
            "=IFS(B1:B4>3,\"hi\",B1:B4>1,A1:A4,TRUE,\"lo\")",
            &[&["lo"], &["y"], &["x"], &["hi"]],
        ),
        (
            "=SWITCH(A1:A4,\"x\",1,\"y\",B1:B4,0)",
            &[&["1"], &["2"], &["1"], &["0"]],
        ),
        ("=SWITCH({1,3},1,\"a\",2,\"b\")", &[&["a", "#N/A"]]),
    ]);
}

#[test]
fn ifs_and_switch_only_evaluate_what_they_need() {
    check(&[
        ("=IFS(FALSE,1/0,TRUE,3)", "3"),
        ("=SWITCH(1,1,2,3,1/0)", "2"),
        ("=IFS(1/0,1,TRUE,2)", "#DIV/0!"),
    ]);
}

#[test]
fn aggregates_of_arrays() {
    check(&[
        ("=COUNT({1,\"a\",TRUE})", "1"),
        ("=COUNT(FILTER(B1:B4,A1:A4=\"x\"))", "2"),
        ("=COUNT(1/(A1:A4=\"x\"))", "2"),
        ("=COUNTA(FILTER(A1:B5,{1;0;0;0;1}))", "4"),
        ("=COUNTA(A1:A5)", "4"),
        ("=ROUND(NPV(0.1,{100,\"a\",TRUE,300}),4)", "338.843"),
        ("=ROUND(NPV(0.1,-100,{50,60}),4)", "-4.5079"),
        ("=PRODUCT({2,\"3\",TRUE})", "2"),
        ("=PRODUCT(FILTER(B1:B4,A1:A4=\"x\"))", "3"),
        ("=TEXTJOIN(\",\",TRUE,IF(B1:B4>2,A1:A4,\"\"))", "x,z"),
        ("=TEXTJOIN(\",\",TRUE,\"a\",\"\",\"b\")", "a,b"),
        ("=TEXTJOIN(\",\",FALSE,\"a\",\"\",\"b\")", "a,,b"),
        ("=CONCAT(A1:A4&\"-\")", "x-y-x-z-"),
    ]);
}

#[test]
fn choose_columns() {
    check_spill(&[
        ("=CHOOSE({1,2},B1:B2,A1:A2)", &[&["1", "x"], &["2", "y"]]),
        ("=CHOOSE({1,2},B1:B2,A1)", &[&["1", "x"], &["2", "x"]]),
        (
            "=CHOOSECOLS(A1:C2,{3,1})",
            &[&["AUTO UT", "x"], &["FED", "y"]],
        ),
        ("=CHOOSEROWS(A1:B4,{4;1})", &[&["z", "4"], &["x", "1"]]),
    ]);
    check(&[("=VLOOKUP(\"z\",CHOOSE({1,2},A1:A4,B1:B4),2,0)", "4")]);
}

#[test]
fn xlookup_of_a_whole_row() {
    check_spill(&[
        ("=XLOOKUP(2,B1:B4,A1:C4)", &[&["y", "2", "FED"]]),
        ("=XLOOKUP(2,B:B,A:C)", &[&["y", "2", "FED"]]),
        ("=XLOOKUP(\"y\",A1:A4,B1:C4)", &[&["2", "FED"]]),
    ]);
    check(&[("=XLOOKUP(9,B1:B4,A1:C4,\"none\")", "none")]);
}

#[test]
fn lookups_in_sorted_values() {
    check(&[
        // The last of several equal values
        ("=MATCH(3,{1,3,3,3,5},1)", "4"),
        ("=LOOKUP(3,{1,3,3,5},{\"a\",\"b\",\"c\",\"d\"})", "c"),
        ("=VLOOKUP(3,{1,\"a\";3,\"b\";3,\"c\";5,\"d\"},2)", "c"),
        // Errors and other types don't count
        ("=LOOKUP(2,1/(A1:A4=\"x\"),B1:B4)", "3"),
        ("=LOOKUP(2,1/(A1:A4=\"q\"),B1:B4)", "#N/A"),
        ("=MATCH(9E+306,{1,\"a\",3,\"b\",\"c\"})", "3"),
        ("=MATCH(\"zz\",{1,\"a\",3,\"b\",5})", "4"),
        ("=MATCH(0,{1,3,5},1)", "#N/A"),
    ]);
}

#[test]
fn sort_by_several_columns() {
    check_spill(&[
        (
            "=SORT(A1:B4,{1,2},{1,-1})",
            &[&["x", "3"], &["x", "1"], &["y", "2"], &["z", "4"]],
        ),
        ("=SORT(A1:B4,{1,2},{1,1,1})", &[&["#VALUE!"]]),
    ]);
}

#[test]
fn text_order() {
    check_spill(&[
        (
            "=SORT({\"_z\";\"a\";\"10\";\"b\";\"-x\";\"$5\";\"a b\";\"ab\";\"a-c\";\"Z\"})",
            &[
                &["$5"],
                &["_z"],
                &["10"],
                &["a"],
                &["a b"],
                &["ab"],
                &["a-c"],
                &["b"],
                &["-x"],
                &["Z"],
            ],
        ),
        (
            "=SORT({\"co-op\";\"coop\";\"it's\";\"its\";\"é\";\"e\";\"f\"})",
            &[
                &["coop"],
                &["co-op"],
                &["e"],
                &["é"],
                &["f"],
                &["its"],
                &["it's"],
            ],
        ),
    ]);
    check(&[
        ("=\"_z\"<\"a\"", "TRUE"),
        ("=\"a-c\"<\"ab\"", "FALSE"),
        ("=\"é\"<\"f\"", "TRUE"),
        ("=\"A\"=\"a\"", "TRUE"),
        ("=\"co-op\"=\"coop\"", "FALSE"),
        ("=\"é\"=\"e\"", "FALSE"),
    ]);
}

#[test]
fn regex_options() {
    check(&[
        ("=REGEXTEST(\"ABC\",\"b\")", "FALSE"),
        ("=REGEXTEST(\"ABC\",\"b\",1)", "TRUE"),
        ("=REGEXTEST(\"a\",\"b\",2)", "#VALUE!"),
        ("=REGEXREPLACE(\"aXbXc\",\"x\",\"-\",0,1)", "a-b-c"),
        ("=REGEXREPLACE(\"aXbXc\",\"X\",\"-\",2)", "aXb-c"),
        ("=REGEXREPLACE(\"aXbXc\",\"X\",\"-\",-2)", "a-bXc"),
        ("=REGEXREPLACE(\"aXbXc\",\"X\",\"-\",5)", "aXbXc"),
        ("=REGEXEXTRACT(\"abcABC\",\"B\",0,1)", "b"),
        ("=SUM(--REGEXTEST(A1:A4,\"x|y\"))", "3"),
    ]);
}
