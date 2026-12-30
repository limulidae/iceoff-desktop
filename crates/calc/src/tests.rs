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
            ("=ROW(Z50)+SUM(ROWS(A1:Z60))", "110"),
            ("=MAX(SUMIF(A2:A5,A2:A5,C2:C5))", "25"),
            ("=SUM(COUNTIFS(A2:A5,A2:A5,C2:C5,\">0\"))", "6"),
            ("=MAX(AVERAGEIF(A2:A5,A2:A5,C2:C5))", "25"),
            ("=SUM(MAXIFS(C2:C5,A2:A5,A2:A5))", "52"),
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

#[test]
fn what_is_around_a_cell_is_known() {
    let area = |t| crate::area(t).unwrap();
    let mut b = book(&[
        &["2026 年進貨"],
        &["品名", "數量", "單價", "金額"],
        &["紙", "3", "10", "=B3*C3"],
        &["筆", "4", "5", "=B4*C4"],
        &["膠", "2", "8", "=B5*C5"],
        &["", "", "", "=SUM(D3:D5)"],
    ]);
    let s = b.sheet(0).unwrap();
    assert_eq!((s.block(at("B4").unwrap()), s.heading_row(area("A1:D6"))), (area("A1:D6"), Some(1)));
    assert_eq!(s.heading_of(at("C4").unwrap()).as_deref(), Some("單價"));
    let jump = |p: &str, r, c| s.jump(at(p).unwrap(), r, c).to_string();
    assert_eq!((jump("B3", 1, 0), jump("B5", 1, 0), jump("A3", 0, 1), jump("F4", 0, -1)), ("B5".into(), "B1048576".into(), "D3".into(), "D4".into()));
    let words: Vec<_> = b.in_words(id("D4")).unwrap().into_iter().map(|s| s.heading.map_or(s.text, |h| h.to_string())).collect();
    assert_eq!(words, ["數量", "*", "單價"]);
    let sum: Vec<_> = b.in_words(id("D6")).unwrap().into_iter().map(|s| s.heading.map_or(s.text, |h| h.to_string())).collect();
    assert_eq!(sum, ["SUM(", "金額", ")"]);
    // Named by their headings.
    assert_eq!(b.from_words("數量*單價*1.05", id("E4")).as_deref(), Some("B4*C4*1.05"));
    // What adds the column up already is not added again.
    assert_eq!(b.from_words("SUM(金額)", id("G9")).as_deref(), Some("SUM(D3:D5)"));
    assert_eq!(b.from_words("單價/SUM(單價)", id("E3")).as_deref(), Some("C3/SUM(C$3:C$5)"));
    // Rows have names as well.
    b.type_in(id("A6"), "合計");
    b.type_in(id("A7"), "稅");
    b.type_in(id("D7"), "=D6*5%");
    assert_eq!(b.from_words("金額/合計", id("E3")).as_deref(), Some("D3/$D$6"));
    assert_eq!(b.from_words("合計+稅", id("D9")).as_deref(), Some("$D$6+$D$7"));
    let tax: Vec<_> = b.in_words(id("D7")).unwrap().into_iter().map(|s| s.heading.map_or(s.text, |h| h.to_string())).collect();
    assert_eq!(tax, ["合計", "*5%"]);
    assert!(b.headings(id("E3")).iter().any(|h| &*h.1 == "合計"));
    b.step(|b| b.empty(0, area("A6:A7")).into_iter().chain(b.empty(0, area("D7"))).collect());
    assert_eq!(b.from_words("IF(A3=\"品名\",1,2)", id("E3")), None);
    // A new row under the others.
    b.step(|b| b.shift(crate::Move { at: 5, by: 1, rows: true, sheet: 0 }));
    b.type_in(id("A6"), "尺");
    let more: Vec<_> = b.follow(id("A6")).into_iter().map(|(at, f)| format!("{at}={}", f.text)).collect();
    assert_eq!(more, ["D6=B6*C6"]);
    assert_eq!(b.sum_of(0, &[area("B3:B5")]).sum, 9.);
    // The sum at the foot is not counted once more.
    assert_eq!(b.sum_of(0, &[area("D:D")]).sum, 66.);
}

#[test]
fn cells_go_on_as_they_began() {
    let area = |t: &str| crate::area(t).unwrap();
    let goes = |rows: &[&[&str]], from: &str, to: &str| -> Vec<String> {
        let mut b = book(rows);
        b.step(|b| b.go_on(0, area(from), area(to)));
        area(to).cells().map(|c| b.see((0, c)).to_string()).collect()
    };
    assert_eq!(goes(&[&["1"], &["3"]], "A1:A2", "A1:A4"), ["1", "3", "5", "7"]);
    assert_eq!(goes(&[&["5"]], "A1", "A1:C1"), ["5", "5", "5"]);
    assert_eq!(goes(&[&["一月"]], "A1", "A1:C1"), ["一月", "二月", "三月"]);
    assert_eq!(goes(&[&["第9項"]], "A1", "A1:A3"), ["第9項", "第10項", "第11項"]);
    assert_eq!(goes(&[&["2026/1/31"], &["2026/2/28"]], "A1:A2", "A1:A3").len(), 3);
    assert_eq!(goes(&[&["2", "=A1*2"]], "B1", "B1:B1"), ["4"]);
    let mut b = book(&[&["2026/1/31"], &["2026/3/31"]]);
    b.step(|b| b.go_on(0, area("A1:A2"), area("A1:A4")));
    assert_eq!(crate::Format::read("m/d").show(b.see(id("A3")), 9).text, "5/31");
}

#[test]
fn only_what_is_asked_for_is_seen() {
    use crate::{Only, Span, area};
    let rows: &[&[&str]] = &[
        &["姓名", "地區", "到職日", "業績"],
        &["林", "台北", "2024/3/5", "120"],
        &["陳", "台中", "2024/3/9", "80"],
        &["張", "高雄", "2025/1/2", "1,500"],
        &["王", "台北", "2025/7/1", "300"],
        &["黃", "", "2024/3/5", "90"],
        &["合計", "", "", "=SUM(D2:D6)"],
        &["看到的", "", "", "=SUBTOTAL(109,D2:D6)"],
    ];
    let mut b = book(rows);
    let s = b.sheets()[0].id;
    let a = b.to_filter(s, at("B3").unwrap()).unwrap();
    assert_eq!(a, area("A1:D6").unwrap());
    let seen = |b: &Book| (2..=6).filter(|r| !b.is_filtered(s, r - 1)).map(|r| b.see(id(&format!("A{r}"))).to_string()).collect::<String>();
    let ask = |b: &mut Book, c: u32, o: Only| b.step(|b| b.filter(s, a, c, Some(o)));
    let among = |b: &Book, c: u32| b.among(s, a, c).iter().map(|v| format!("{} {}", v.text, v.rows)).collect::<Vec<_>>().join(", ");
    assert_eq!(among(&b, 1), "台中 1, 台北 2, 高雄 1,  1");

    ask(&mut b, 1, Only::These { blank: false, days: vec![], texts: vec!["台北".into(), "台中".into()] });
    assert_eq!((seen(&b).as_str(), b.see(id("D8")).to_string().as_str(), b.see(id("D7")).to_string().as_str()), ("林陳王", "500", "2090"));
    assert_eq!((b.filter_seen(s), b.filter_missed(s)), ((3, 5), 0));
    // What the other columns leave is what can be asked for.
    assert_eq!(among(&b, 3), "80 1, 120 1, 300 1");
    ask(&mut b, 3, Only::Like { all: true, tests: vec![">=100".into()] });
    assert_eq!(seen(&b), "林王");
    ask(&mut b, 2, Only::These { blank: false, days: vec![Span { day: None, month: Some(3), year: 2024 }], texts: vec![] });
    assert_eq!(seen(&b), "林");
    b.type_in(id("D2"), "5");
    assert_eq!((seen(&b).as_str(), b.filter_missed(s)), ("林", 1));
    b.undo();
    b.step(|b| b.filter_none(s));
    assert_eq!((seen(&b).as_str(), b.see(id("D8")).to_string().as_str()), ("林陳張王黃", "2090"));
    b.undo();
    assert_eq!((seen(&b).as_str(), b.see(id("D8")).to_string().as_str()), ("林", "120"));
    b.step(|b| b.filter_none(s));
    ask(&mut b, 3, Only::Top { least: false, many: 2., percent: false });
    assert_eq!(seen(&b), "張王");
    ask(&mut b, 3, Only::Mean { above: true });
    assert_eq!(seen(&b), "張");
    b.step(|b| b.filter_none(s));
    ask(&mut b, 1, Only::Like { all: true, tests: vec!["=*北*".into()] });
    assert_eq!(seen(&b), "林王");

    // What is copied is what is seen, and it goes where it is seen.
    let clip = b.clip(s, area("A2:A5").unwrap(), false);
    b.step(|b| b.paste(&clip, s, area("F2").unwrap(), false).0);
    assert_eq!([2, 3, 4, 5, 6, 7].map(|r| text(&b, &format!("F{r}"))).join("|"), "林|||王||");
    let clip = b.clip(s, area("A7").unwrap(), false);
    b.step(|b| b.paste(&clip, s, area("F2:F6").unwrap(), false).0);
    assert_eq!([2, 3, 4, 5, 6].map(|r| text(&b, &format!("F{r}"))).join("|"), "合計|||合計|");
    assert_eq!(b.in_sight(s, area("A1:B7").unwrap()), ["A1:B2", "A5:B5", "A7:B7"].map(|a| area(a).unwrap()));

    // Rows and columns that come and go.
    shift(&mut b, false, 0, 1);
    shift(&mut b, true, 0, 2);
    assert_eq!(b.sheet(s).unwrap().filters[0].area, area("B3:E8").unwrap());
    assert_eq!(b.sheet(s).unwrap().filters[0].only[0].0, 2);
    assert_eq!(&*b.names()[0].formula.text, "Sheet1!$B$3:$E$8");
    shift(&mut b, false, 2, -1);
    assert_eq!(b.filter_seen(s), (0, 0));
    assert!(!b.is_filtered(s, 4));
}

#[test]
fn cells_are_chosen_from_a_list() {
    use crate::{At, List, Worry, area};
    let mut b = Book::new("訂單");
    for (i, t) in ["狀態", "已出貨", "待付款", "己出貨", "已出貨", "完全不一樣的話"].iter().enumerate() {
        b.put((0, At::new(i as u32, 1)), t);
    }
    for r in 1..6 {
        b.put((0, At::new(r, 0)), &format!("A{r}"));
    }
    let column = area("B2:B6").unwrap();
    assert_eq!(b.words_in(0, column)[0], ("已出貨".into(), 2));
    b.step(|b| {
        b.set_pick(0, column, Some(["已出貨", "待付款"].map(Into::into).to_vec()));
        vec![]
    });
    let id = |p: &str| (0, at(p).unwrap());
    assert_eq!(b.choices(id("B3")).unwrap().len(), 2);
    assert!(b.choices(id("A3")).is_none());
    assert_eq!(b.worry(id("B2")), None);
    // Mistyped, and something else altogether.
    assert_eq!(b.worry(id("B4")), Some(Worry::Unlisted(Some("已出貨".into()))));
    assert_eq!(b.worry(id("B6")), Some(Worry::Unlisted(None)));
    b.step(|b| b.mend(id("B4")));
    assert_eq!(b.see(id("B4")).to_string(), "已出貨");
    // It goes on in a new row, and along when rows come.
    b.put(id("A7"), "A6");
    b.stretch(id("A7"));
    assert!(b.choices(id("B7")).is_some() && b.choices(id("B8")).is_none());
    b.shift(crate::Move { at: 0, by: 1, rows: true, sheet: 0 });
    assert_eq!(b.sheet(0).unwrap().picks[0].areas, [area("B3:B8").unwrap()]);
    // Taken from some of them, it stays with the others.
    b.set_pick(0, area("B5").unwrap(), None);
    assert!(b.choices(id("B5")).is_none() && b.choices(id("B6")).is_some());
    // From other cells, as they are seen there.
    b.put(id("D1"), "2026/3/5");
    b.put(id("D2"), "台北");
    b.sheet_mut(0).unwrap().picks[0].list = List::Cells(crate::read("$D$1:$D$4").unwrap());
    assert_eq!(b.choices(id("B6")).unwrap().join("|"), "2026/3/5|台北");
}
