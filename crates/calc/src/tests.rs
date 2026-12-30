use crate::{Book, Id, Value, at};

/// A sheet from rows of what somebody types.
fn book(rows: &[&[&str]]) -> Book {
    let mut b = Book::new("Sheet1");
    let mut all = vec![];
    for (r, row) in rows.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            let id = (0, crate::At::new(r as u32, c as u32));
            b.put(id, text);
            all.push(id);
        }
    }
    b.reckon(all);
    b
}

fn id(place: &str) -> Id {
    (0, at(place).unwrap())
}

/// What a formula comes to beside some cells.
fn is(rows: &[&[&str]], all: &[(&str, &str)]) {
    let mut b = book(rows);
    for (formula, result) in all {
        b.put(id("Z50"), formula);
        b.reckon(vec![id("Z50")]);
        assert_eq!(b.see(id("Z50")).to_string(), *result, "{formula}");
    }
}

const SALES: &[&[&str]] = &[
    &["Item", "City", "Price", "Count", "Day"],
    &["Pen", "Taipei", "10", "3", "2026/1/5"],
    &["Paper", "Tainan", "25", "4", "2026/2/10"],
    &["Pen", "Tainan", "12", "5", "2026/2/28"],
    &["Clip", "Taipei", "3", "100", "2026/3/1"],
];

#[test]
fn sums_and_counts() {
    is(
        SALES,
        &[
            ("=SUM(C2:C5)", "50"),
            ("=SUM(C:C)", "50"),
            ("=SUM(C1:C5,\"7\",TRUE)", "58"),
            ("=SUMIF(A2:A5,\"pen\",C2:C5)", "22"),
            ("=SUMIF(C:C,\">=12\")", "37"),
            ("=SUMIFS(D:D,A:A,\"P*\",B:B,\"Tainan\")", "9"),
            ("=COUNTIF(A2:A5,\"P*\")", "3"),
            ("=COUNTIF(A2:A5,\"<>Pen\")", "2"),
            ("=COUNTIFS(C2:C5,\">5\",C2:C5,\"<20\")", "2"),
            ("=COUNTA(A:A)", "5"),
            ("=COUNT(A1:E5)", "12"),
            ("=COUNTBLANK(A1:A9)", "4"),
            ("=AVERAGE(D2:D5)", "28"),
            ("=AVERAGEIF(B2:B5,\"Taipei\",C2:C5)", "6.5"),
            ("=MAXIFS(C:C,B:B,\"Taipei\")", "10"),
            ("=SUMPRODUCT(C2:C5,D2:D5)", "490"),
            ("=SUMPRODUCT((A2:A5=\"Pen\")*C2:C5*D2:D5)", "90"),
            ("=SUM(C2:C5*D2:D5)", "490"),
            ("=MEDIAN(C2:C5)", "11"),
            ("=LARGE(C2:C5,2)", "12"),
            ("=RANK(C4,C2:C5)", "2"),
            ("=ROUND(STDEV(C2:C5),4)", "9.1833"),
            ("=SUBTOTAL(9,C2:C5)", "50"),
        ],
    );
}

#[test]
fn looking_up() {
    is(
        SALES,
        &[
            ("=VLOOKUP(\"Paper\",A:D,3,FALSE)", "25"),
            ("=VLOOKUP(\"pa*\",A:D,3,FALSE)", "25"),
            ("=VLOOKUP(\"None\",A:D,3,FALSE)", "#N/A"),
            ("=IFERROR(VLOOKUP(\"None\",A:D,3,0),\"—\")", "—"),
            ("=INDEX(C2:C5,MATCH(\"Clip\",A2:A5,0))", "3"),
            ("=XLOOKUP(\"Pen\",A2:A5,C2:C5)", "10"),
            ("=XLOOKUP(\"Pen\",A2:A5,C2:C5,,0,-1)", "12"),
            ("=XLOOKUP(\"None\",A2:A5,C2:C5,\"no\")", "no"),
            ("=SUM(XLOOKUP(\"Paper\",A2:A5,C2:D5))", "29"),
            ("=HLOOKUP(\"Price\",A1:E5,3,0)", "25"),
            ("=LOOKUP(11,{1,5,10,20},{\"a\",\"b\",\"c\",\"d\"})", "c"),
            ("=MATCH(11,{1,5,10,20})", "3"),
            ("=SUM(OFFSET(C1,1,0,2,1))", "35"),
            ("=INDIRECT(\"C\"&3)", "25"),
            ("=SUM(INDEX(C2:D5,0,2))", "112"),
            ("=SUM(C2:INDEX(C:C,3))", "35"),
            ("=ADDRESS(3,2)", "$B$3"),
            ("=ROWS(A2:A5)&COLUMNS(A1:E1)", "45"),
            ("=TEXTJOIN(\",\",TRUE,UNIQUE(A2:A5))", "Pen,Paper,Clip"),
            ("=TEXTJOIN(\",\",TRUE,SORT(C2:C5,,-1))", "25,12,10,3"),
            ("=TEXTJOIN(\",\",TRUE,FILTER(A2:A5,B2:B5=\"Taipei\"))", "Pen,Clip"),
            ("=TEXTJOIN(\",\",TRUE,SORTBY(A2:A5,D2:D5,-1))", "Clip,Pen,Paper,Pen"),
        ],
    );
}

#[test]
fn deciding() {
    is(
        SALES,
        &[
            ("=IF(C2>5,\"yes\",\"no\")", "yes"),
            ("=IF(FALSE,1)", "FALSE"),
            ("=IF(TRUE,,1)", "0"),
            ("=IFS(C2>20,\"a\",C2>5,\"b\")", "b"),
            ("=SWITCH(2,1,\"a\",2,\"b\",\"c\")", "b"),
            ("=AND(C2:C5>2)", "TRUE"),
            ("=1/0", "#DIV/0!"),
            ("=NOTHING(1)", "#NAME?"),
            ("=LET(x,3,y,x*2,x+y)", "9"),
            ("=LAMBDA(a,b,a*b)", "#CALC!"),
            ("=SUM(MAP(C2:C5,LAMBDA(x,x*2)))", "100"),
            ("=REDUCE(0,C2:C5,LAMBDA(a,b,a+b))", "50"),
            ("=SUM(BYROW(C2:D5,LAMBDA(r,MAX(r))))", "147"),
            ("=\"a\"=\"A\"", "TRUE"),
            ("=0.1+0.2=0.3", "TRUE"),
            ("=1.1-1-0.1", "0"),
            ("=-2^2", "4"),
            ("=10%+1", "1.1"),
            ("=\"3\"+4", "7"),
            ("=\"a\"+4", "#VALUE!"),
        ],
    );
}

#[test]
fn words_and_days() {
    is(
        &[&["王小明", " a  b ", "2026/1/31"]],
        &[
            ("=LEFT(A1)&\"先生\"", "王先生"),
            ("=LEN(A1)&LENB(A1)", "36"),
            ("=TRIM(B1)", "a b"),
            ("=MID(\"abcdef\",2,3)", "bcd"),
            ("=SUBSTITUTE(\"a-b-c\",\"-\",\"+\",2)", "a-b+c"),
            ("=SEARCH(\"B?\",\"aabc\")", "3"),
            ("=TEXT(1234.5,\"#,##0.00\")", "1,234.50"),
            ("=TEXT(C1,\"yyyy年m月d日\")", "2026年1月31日"),
            ("=TEXT(C1,\"[$-404]e/m/d\")", "115/1/31"),
            ("=TEXTBEFORE(\"a@b.c\",\"@\")&TEXTAFTER(\"a@b.c\",\".\")", "ac"),
            ("=TEXT(EDATE(C1,1),\"m/d\")", "2/28"),
            ("=TEXT(EOMONTH(C1,0),\"m/d\")", "1/31"),
            ("=YEAR(C1)&MONTH(C1)&DAY(C1)", "2026131"),
            ("=WEEKDAY(C1)", "7"),
            ("=DATEDIF(DATE(2024,2,29),C1,\"y\")", "1"),
            ("=NETWORKDAYS(DATE(2026,1,1),C1)", "22"),
            ("=TEXT(WORKDAY(C1,1),\"m/d\")", "2/2"),
            ("=DATE(2026,2,1)-C1", "1"),
            ("=ISOWEEKNUM(DATE(2026,1,1))", "1"),
            ("=NUMBERSTRING(71456,2)", "柒萬壹仟肆佰伍拾陸"),
        ],
    );
}

#[test]
fn money() {
    is(
        &[&["-1000", "300", "400", "500"]],
        &[
            ("=ROUND(PMT(2%/12,240,10000000),0)", "-50588"),
            ("=ROUND(IPMT(2%/12,1,240,10000000),2)", "-16666.67"),
            ("=ROUND(FV(5%,10,-100),2)", "1257.79"),
            ("=ROUND(PV(5%,10,-100),2)", "772.17"),
            ("=ROUND(NPER(1%,-100,1000),2)", "10.59"),
            ("=ROUND(RATE(10,-100,800),4)", "0.0428"),
            ("=ROUND(IRR(A1:D1),4)", "0.089"),
            ("=ROUND(NPV(10%,B1:D1),2)", "978.96"),
        ],
    );
}

#[test]
fn what_follows_is_reckoned_again() {
    let mut b = book(&[&["1", "=A1+1", "=B1*2", "=SUM(A1:C1)"], &["=D1"]]);
    assert_eq!(b.see(id("A2")).to_string(), "7");
    b.put(id("A1"), "10");
    b.reckon(vec![id("A1")]);
    assert_eq!(b.see(id("A2")).to_string(), "43");
    // One that looks at itself.
    b.put(id("A1"), "=A2");
    b.reckon(vec![id("A1")]);
    assert_eq!(b.see(id("A2")).to_string(), "#ROUND!");
    b.put(id("A1"), "1");
    b.reckon(vec![id("A1")]);
    assert_eq!(b.see(id("A2")).to_string(), "7");
}

#[test]
fn results_of_several_values_fill_cells() {
    let mut b = book(&[&["3", "=SEQUENCE(A1)", "=SUM(B1#)"], &["", "", ""], &["", "", "=B2*10"]]);
    let see = |b: &Book, p: &str| b.see(id(p)).to_string();
    assert_eq!((see(&b, "B2"), see(&b, "B3"), see(&b, "C1"), see(&b, "C3")), ("2".into(), "3".into(), "6".into(), "20".into()));
    b.put(id("A1"), "2");
    b.reckon(vec![id("A1")]);
    assert_eq!((see(&b, "B3"), see(&b, "C1")), (String::new(), "3".into()));
    b.put(id("B2"), "x");
    b.reckon(vec![id("B2")]);
    assert_eq!((see(&b, "B1"), see(&b, "B2")), ("#SPILL!".into(), "x".into()));
    b.put(id("B2"), "");
    b.reckon(vec![id("B2")]);
    assert_eq!((see(&b, "B1"), see(&b, "B2"), see(&b, "C1")), ("1".into(), "2".into(), "3".into()));
}

#[test]
fn a_long_sheet_is_reckoned_soon() {
    let mut b = Book::new("Sheet1");
    let mut all = vec![];
    for r in 0..20_000u32 {
        let (a, sum) = ((0, crate::At::new(r, 0)), (0, crate::At::new(r, 1)));
        b.put(a, "1");
        b.put(sum, &if r == 0 { "=A1".to_owned() } else { format!("=B{r}+A{}", r + 1) });
        all.extend([a, sum]);
    }
    let start = std::time::Instant::now();
    b.reckon(all);
    assert_eq!(*b.see((0, crate::At::new(19_999, 1))), Value::Number(20_000.));
    b.put(id("A1"), "2");
    b.reckon(vec![id("A1")]);
    assert_eq!(*b.see((0, crate::At::new(19_999, 1))), Value::Number(20_001.));
    println!("20,000 rows twice: {:?}", start.elapsed());
}

fn text(b: &Book, p: &str) -> String {
    b.formula(id(p)).map_or_else(|| b.see(id(p)).to_string(), |f| format!("={}", f.text))
}

fn shift(b: &mut Book, rows: bool, at: u32, by: i64) {
    b.step(|b| b.shift(crate::Move { at, by, rows, sheet: 0 }));
}

#[test]
fn rows_put_in_and_taken_out_change_no_result() {
    let mut b = book(&[
        &["Item", "Price", "Twice"],
        &["a", "1", "=B2*2"],
        &["b", "2", "=B3*2"],
        &["c", "3", "=B4*2"],
        &["All", "=SUM(B2:B4)", "=SUM($C$2:C4)"],
    ]);
    // In the middle.
    shift(&mut b, true, 2, 2);
    assert_eq!((text(&b, "B7"), text(&b, "C7"), text(&b, "C5")), ("=SUM(B2:B6)".into(), "=SUM($C$2:C6)".into(), "=B5*2".into()));
    assert_eq!(b.see(id("C7")).to_string(), "12");
    // Right above the sum: what is typed there counts.
    shift(&mut b, true, 6, 1);
    assert_eq!(text(&b, "B8"), "=SUM(B2:B7)");
    b.type_in(id("B7"), "10");
    assert_eq!(b.see(id("B8")).to_string(), "16");
    // Out again.
    shift(&mut b, true, 1, -1);
    assert_eq!((text(&b, "B7"), b.see(id("B7")).to_string()), ("=SUM(B2:B6)".into(), "15".into()));
    for _ in 0..4 {
        b.undo();
    }
    assert_eq!((text(&b, "B5"), b.see(id("B5")).to_string(), b.see(id("C5")).to_string()), ("=SUM(B2:B4)".into(), "6".into(), "12".into()));
    b.type_in(id("B2"), "5");
    assert_eq!(b.see(id("C5")).to_string(), "20");
    // A column goes, and with it what looked at it.
    shift(&mut b, false, 1, -1);
    assert_eq!((text(&b, "B2"), text(&b, "B5")), ("=#REF!*2".into(), "=SUM($B$2:B4)".into()));
    b.undo();
    b.undo();
    assert_eq!(b.see(id("C5")).to_string(), "12");
    b.redo();
    assert_eq!(b.see(id("C5")).to_string(), "20");
}

#[test]
fn copies_and_moves() {
    let area = |t| crate::area(t).unwrap();
    let mut b = book(&[&["1", "=A1*2", "=SUM(A1:A3)"], &["2"], &["3"]]);
    let clip = b.clip(0, area("B1"), false);
    b.step(|b| b.paste(&clip, 0, area("B2:B3"), false).0);
    assert_eq!((text(&b, "B3"), b.see(id("B3")).to_string()), ("=A3*2".into(), "6".into()));
    // Cells that are moved are still looked at.
    let clip = b.clip(0, area("A1:A3"), true);
    b.step(|b| b.paste(&clip, 0, area("E5"), false).0);
    assert_eq!((text(&b, "B3"), text(&b, "C1"), b.see(id("C1")).to_string()), ("=E7*2".into(), "=SUM(E5:E7)".into(), "6".into()));
    assert!(b.see(id("A1")).is_empty());
    let other = b.add_sheet("Other one");
    let clip = b.clip(0, area("E5:E7"), true);
    b.step(|b| b.paste(&clip, other, area("A1"), false).0);
    assert_eq!((text(&b, "C1"), b.see(id("C1")).to_string()), ("=SUM('Other one'!A1:A3)".into(), "6".into()));
    assert!(b.rename_sheet(other, "Data") && !b.rename_sheet(other, "a/b"));
    assert_eq!(text(&b, "C1"), "=SUM(Data!A1:A3)");
    let clip = b.clip(0, area("C1"), true);
    b.step(|b| b.paste(&clip, other, area("C1"), false).0);
    assert_eq!(b.see((other, at("C1").unwrap())).to_string(), "6");
    b.step(|b| b.remove_sheet(0).unwrap());
    assert_eq!(b.see((other, at("C1").unwrap())).to_string(), "6");
}

#[test]
fn looks_of_rows_and_columns() {
    let area = |t| crate::area(t).unwrap();
    let mut b = book(&[&["1", "2"], &["3", "4"]]);
    b.look(0, area("B:B"), |s| s.bold = true);
    b.look(0, area("2:2"), |s| s.italic = true);
    let is = |b: &Book, p: &str| (b.style_at(id(p)).bold, b.style_at(id(p)).italic);
    assert_eq!(
        (is(&b, "B1"), is(&b, "B2"), is(&b, "A2"), is(&b, "Z2"), is(&b, "B9")),
        ((true, false), (true, true), (false, true), (false, true), (true, false))
    );
    shift(&mut b, false, 1, 1);
    assert_eq!((is(&b, "C1"), is(&b, "B1")), ((true, false), (false, false)));
}
