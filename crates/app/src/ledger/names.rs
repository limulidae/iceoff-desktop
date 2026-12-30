//! What functions are called, for people who do not know them by heart, and formulas as they are written neatly.

use std::sync::OnceLock;

use iceoff_calc::{Book, Formula, Id};

use crate::words as say;

/// A function: its name, what it is called in Chinese, other words somebody may look for it by, what goes into it, and what it does.
struct Known {
    name: &'static str,
    called: &'static str,
    also: &'static str,
    takes: (&'static str, &'static str),
    does: (&'static str, &'static str),
}

macro_rules! known {
    ($($name:literal $called:literal $also:literal, $takes:literal / $gibt:literal, $does:literal / $tut:literal;)*) => {
        const KNOWN: &[Known] = &[$(Known { also: $also, called: $called, does: ($does, $tut), name: $name, takes: ($takes, $gibt) }),*];
    };
}

known! {
    "SUM" "合計" "加總 總和 總計 相加", "numbers" / "數字…", "adds them up" / "全部加起來";
    "AVERAGE" "平均" "平均值 均值", "numbers" / "數字…", "the average" / "算平均";
    "COUNT" "個數" "數量 計數 幾個", "cells" / "儲存格…", "how many numbers there are" / "有幾個數字";
    "COUNTA" "筆數" "有資料 非空白", "cells" / "儲存格…", "how many cells have something in them" / "有填東西的有幾格";
    "MAX" "最大" "最大值 最高", "numbers" / "數字…", "the largest" / "最大的那個";
    "MIN" "最小" "最小值 最低", "numbers" / "數字…", "the smallest" / "最小的那個";
    "IF" "如果" "條件 判斷 假如", "is it so, then, else" / "條件, 是的話, 不是的話", "one of two results" / "看情況給不同的結果";
    "IFS" "多個如果" "多條件 判斷", "is it so, then, …" / "條件, 結果, …", "the first that is so" / "第一個成立的結果";
    "IFERROR" "出錯時" "錯誤", "value, instead" / "算式, 出錯時給什麼", "something else where it fails" / "算不出來時改給別的";
    "SUMIF" "條件合計" "條件加總 符合 加總", "cells, condition, numbers" / "範圍, 條件, 數字", "adds up those that fit" / "符合條件的加起來";
    "SUMIFS" "多條件合計" "條件加總", "numbers, cells, condition, …" / "數字, 範圍, 條件, …", "adds up those that fit all" / "每個條件都符合的加起來";
    "COUNTIF" "條件個數" "條件計數 符合 幾個", "cells, condition" / "範圍, 條件", "how many fit" / "符合條件的有幾個";
    "COUNTIFS" "多條件個數" "條件計數", "cells, condition, …" / "範圍, 條件, …", "how many fit all" / "每個條件都符合的有幾個";
    "AVERAGEIF" "條件平均" "符合 平均", "cells, condition, numbers" / "範圍, 條件, 數字", "the average of those that fit" / "符合條件的平均";
    "XLOOKUP" "查找" "查表 對照 查詢 尋找", "what, where, result" / "找什麼, 在哪裡找, 拿哪一欄", "finds a row and takes something from it" / "找到那一列，拿它的另一欄";
    "VLOOKUP" "查表" "對照 查詢 尋找", "what, table, column, FALSE" / "找什麼, 表格, 第幾欄, FALSE", "finds it in the first column" / "在第一欄找，拿同一列的別欄";
    "INDEX" "第幾個" "取值", "cells, row, column" / "範圍, 第幾列, 第幾欄", "one of these cells" / "拿範圍裡的某一格";
    "MATCH" "在第幾個" "位置", "what, where, 0" / "找什麼, 在哪裡找, 0", "at which place it is" / "排在第幾個";
    "ROUND" "四捨五入" "取整 小數", "number, digits" / "數字, 小數幾位", "rounds it" / "四捨五入到幾位小數";
    "ROUNDUP" "無條件進位" "進位", "number, digits" / "數字, 小數幾位", "rounds up" / "一律進位";
    "ROUNDDOWN" "無條件捨去" "捨去 去尾", "number, digits" / "數字, 小數幾位", "rounds down" / "一律捨去";
    "INT" "取整數" "整數", "number" / "數字", "without what is behind the point" / "去掉小數";
    "MOD" "餘數" "取餘數", "number, by" / "數字, 除以", "what is left over" / "除完剩多少";
    "ABS" "絕對值" "正數", "number" / "數字", "without its sign" / "去掉負號";
    "SUMPRODUCT" "相乘再合計" "乘積 加總", "numbers, numbers" / "數字, 數字", "multiplies pairs and adds them up" / "一對一對相乘，再加起來";
    "SUBTOTAL" "看得到的合計" "小計 篩選", "9, numbers" / "9, 數字", "only the rows a filter leaves" / "只算篩選後看得到的";
    "RANK" "名次" "排名", "number, numbers" / "數字, 全部", "its place among them" / "排第幾名";
    "LARGE" "第幾大" "前幾名", "numbers, which" / "數字, 第幾", "the second largest, for example" / "第幾大的那個";
    "SMALL" "第幾小" "", "numbers, which" / "數字, 第幾", "the second smallest, for example" / "第幾小的那個";
    "MEDIAN" "中位數" "", "numbers" / "數字…", "the one in the middle" / "排在中間的那個";
    "AND" "而且" "都要 同時", "conditions" / "條件…", "whether all are so" / "是不是全部成立";
    "OR" "或者" "其中 任一", "conditions" / "條件…", "whether any is so" / "是不是有一個成立";
    "NOT" "不是" "相反", "condition" / "條件", "the other way round" / "反過來";
    "TODAY" "今天" "今日 日期", "" / "", "today's date" / "今天的日期";
    "NOW" "現在" "時間", "" / "", "date and time" / "現在的日期和時間";
    "DATE" "日期" "年月日", "year, month, day" / "年, 月, 日", "a day" / "拼成一個日期";
    "YEAR" "年" "西元", "date" / "日期", "its year" / "是哪一年";
    "MONTH" "月" "月份", "date" / "日期", "its month" / "是幾月";
    "DAY" "日" "幾號", "date" / "日期", "its day" / "是幾號";
    "WEEKDAY" "星期幾" "禮拜 週幾", "date, 2" / "日期, 2", "1 for Monday" / "星期一是 1";
    "DATEDIF" "相差多久" "年資 年齡 間隔", "from, to, \"y\"" / "開始, 結束, \"y\"", "whole years, months or days between" / "差幾年、幾月或幾天";
    "EDATE" "幾個月後" "月份", "date, months" / "日期, 幾個月", "the same day some months later" / "幾個月後的同一天";
    "EOMONTH" "月底" "月末", "date, months" / "日期, 幾個月", "the last day of a month" / "那個月的最後一天";
    "NETWORKDAYS" "工作天數" "上班日", "from, to, holidays" / "開始, 結束, 假日", "days without weekends" / "中間有幾個上班日";
    "WORKDAY" "幾個工作天後" "上班日", "from, days, holidays" / "開始, 幾天, 假日", "the day after so many days of work" / "幾個上班日之後";
    "LEFT" "前幾個字" "左邊", "words, how many" / "文字, 幾個字", "the first letters" / "拿前面幾個字";
    "RIGHT" "後幾個字" "右邊", "words, how many" / "文字, 幾個字", "the last letters" / "拿後面幾個字";
    "MID" "中間幾個字" "", "words, from, how many" / "文字, 從第幾個, 幾個字", "letters from the middle" / "拿中間的字";
    "LEN" "字數" "長度", "words" / "文字", "how many letters" / "有幾個字";
    "TEXT" "寫成" "格式 文字", "value, pattern" / "數字, 寫法", "a number in a pattern" / "把數字寫成某種樣子";
    "TEXTJOIN" "串起來" "合併 連接", "between, TRUE, words" / "中間放什麼, TRUE, 文字", "words in a row" / "把文字一個接一個連起來";
    "SUBSTITUTE" "換字" "取代 替換", "words, old, new" / "文字, 舊的, 新的", "other words instead" / "把字換成別的";
    "TRIM" "去空白" "空格", "words" / "文字", "without gaps before and behind" / "去掉多的空白";
    "VALUE" "變成數字" "轉數字", "words" / "文字", "a number from words" / "把文字變成數字";
    "UNIQUE" "不重複" "去重複", "cells" / "範圍", "each of them once" / "重複的只留一個";
    "SORT" "排序" "排列", "cells, column, 1" / "範圍, 第幾欄, 1", "in order" / "照順序排好";
    "FILTER" "篩選" "挑出 過濾", "cells, condition" / "範圍, 條件", "only those that fit" / "只留符合條件的";
    "SEQUENCE" "連續數字" "序號 編號", "rows" / "幾列", "1, 2, 3 …" / "1、2、3……";
    "PMT" "每期付款" "貸款 房貸 分期", "rate, times, amount" / "每期利率, 幾期, 借多少", "what a loan costs each time" / "貸款每期要付多少";
    "RAND" "隨機" "亂數", "" / "", "some number from 0 to 1" / "0 到 1 的隨機數";
    "RANDBETWEEN" "隨機整數" "亂數 抽籤", "from, to" / "最小, 最大", "some whole number" / "隨機一個整數";
}

/// Something that can be put where a name is being typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub name: String,
    /// Beside it, more quietly.
    pub called: String,
    pub does: String,
    pub put: String,
}

fn of(k: &Known) -> Offer {
    let zh = say::is_chinese();
    let pick = |p: (&'static str, &'static str)| if zh { p.1 } else { p.0 };
    Offer {
        called: if zh { k.called.to_owned() } else { String::new() },
        does: pick(k.does).to_owned(),
        name: k.name.to_owned(),
        put: format!("{}()", k.name),
    }
}

/// The best few for what is typed so far: headings of this block, functions by their name, and by what they are called.
pub fn offers(half: &str, book: &Book, id: Id) -> Vec<Offer> {
    let up = half.to_uppercase();
    let mut made: Vec<Offer> = vec![];
    if iceoff_calc::at(&up).is_some() {
        return made;
    }
    let headings = book.headings(id);
    if headings.iter().any(|h| h.1.trim() == half) {
        return made;
    }
    for (at, t) in headings {
        let t = t.trim();
        let is_row = book.formula((id.0, at)).is_some();
        if (is_row || at.column != id.1.column) && t != half && t.to_uppercase().contains(&up) {
            made.push(Offer {
                called: String::new(),
                does: if is_row { at.to_string() } else { say::a_column(&iceoff_calc::letters(at.column)) },
                name: t.to_owned(),
                put: t.to_owned(),
            });
        }
    }
    made.truncate(3);
    let mut found: Vec<(u8, &Known)> = KNOWN
        .iter()
        .filter_map(|k| {
            let rank = match () {
                () if k.name == up => 0,
                () if k.name.starts_with(&up) => 1,
                () if k.called.starts_with(half) => 2,
                () if k.called.contains(half) || k.also.split(' ').any(|a| a.starts_with(half)) => 3,
                _ => return None,
            };
            Some((rank, k))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    made.extend(found.into_iter().map(|f| of(f.1)));
    // Those nobody needs to be told about, by their name alone.
    if half.len() > 1 && half.is_ascii() {
        for name in iceoff_calc::all_functions() {
            if made.len() >= 8 {
                break;
            }
            if name.starts_with(&up) && !KNOWN.iter().any(|k| k.name == *name) {
                made.push(Offer { called: String::new(), does: String::new(), name: name.to_string(), put: format!("{name}()") });
            }
        }
    }
    made.truncate(8);
    // One that is written out already is no offer.
    if made.len() == 1 && made[0].name == up && !made[0].put.ends_with("()") { vec![] } else { made }
}

/// What goes into the function whose brackets the caret is in, and which of these it is at.
pub fn takes(text: &str, at: usize) -> Option<(&'static str, &'static str, usize)> {
    let mut open: Vec<(usize, usize)> = vec![];
    let mut quoted = false;
    for (i, c) in text[..at].char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' | '（' => open.push((i, 0)),
            ')' | '）' => {
                open.pop();
            }
            ',' | '，' => {
                if let Some(o) = open.last_mut() {
                    o.1 += 1;
                }
            }
            _ => {}
        }
    }
    let (from, n) = *open.last()?;
    let name = text[..from].rsplit(|c: char| !(c.is_alphanumeric() || c == '.')).next()?.to_uppercase();
    let k = KNOWN.iter().find(|k| k.name == name || k.called == name)?;
    let takes = if say::is_chinese() { k.takes.1 } else { k.takes.0 };
    (!takes.is_empty()).then_some((k.name, takes, n))
}

/// Functions by their Chinese name, as every other program knows them.
pub fn in_english(f: &str) -> String {
    if f.is_ascii() {
        return f.to_owned();
    }
    static ALL: OnceLock<Vec<(&str, &str)>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let mut all: Vec<(&str, &str)> = KNOWN
            .iter()
            .flat_map(|k| std::iter::once(k.called).chain(k.also.split(' ')).filter(|c| !c.is_empty()).map(move |c| (c, k.name)))
            .collect();
        all.sort_by_key(|a| std::cmp::Reverse(a.0.len()));
        all
    });
    let mut made = String::new();
    let mut quoted = false;
    let mut at = 0;
    while let Some(c) = f[at..].chars().next() {
        quoted ^= c == '"';
        let starts = made.chars().next_back().is_none_or(|b| !b.is_alphanumeric());
        let found = all.iter().find(|(c, _)| !quoted && starts && f[at..].starts_with(c) && f[at + c.len()..].starts_with('('));
        if let Some((c, name)) = found {
            made.push_str(name);
            at += c.len();
            continue;
        }
        made.push(c);
        at += c.len_utf8();
    }
    made
}

/// With large letters for functions and places.
pub fn neat(f: &Formula) -> String {
    let mut text = String::new();
    let mut done = 0;
    let small = |t: &str| -> String {
        // Only names before a bracket.
        let mut made = String::new();
        let mut word = String::new();
        let mut quoted = false;
        for c in t.chars() {
            if !quoted && (c.is_ascii_alphanumeric() || matches!(c, '.' | '_')) {
                word.push(c);
                continue;
            }
            if !word.is_empty() {
                let up = word.to_ascii_uppercase();
                made.push_str(if c == '(' || matches!(&*up, "TRUE" | "FALSE") { &up } else { &word });
                word.clear();
            }
            quoted ^= c == '"';
            made.push(c);
        }
        let up = word.to_ascii_uppercase();
        made.push_str(if matches!(&*up, "TRUE" | "FALSE") { &up } else { &word });
        made
    };
    // A place may stand within quotation marks only as part of a sheet's name, which it brings itself.
    for (at, n) in &f.places {
        text.push_str(&small(&f.text[done..at.start]));
        text.push_str(&n.text());
        done = at.end;
    }
    text.push_str(&small(&f.text[done..]));
    text
}

/// A pattern with more or fewer digits behind the point.
pub fn with_places(code: &str, by: i8) -> String {
    let one = |part: &str| -> String {
        let Some(last) = part.rfind(['0', '#', '?']) else { return part.to_owned() };
        let from = part[..=last]
            .rfind(|c: char| !matches!(c, '0' | '#' | '?' | '.' | ','))
            .map_or(0, |i| i + part[i..].chars().next().map_or(1, char::len_utf8));
        let number = &part[from..=last];
        let (whole, places) = number.split_once('.').unwrap_or((number, ""));
        let n = (places.len() as i64 + i64::from(by)).clamp(0, 15) as usize;
        let new = if n == 0 { whole.to_owned() } else { format!("{whole}.{}", if by > 0 { format!("{places}0") } else { places[..n].to_owned() }) };
        format!("{}{new}{}", &part[..from], &part[last + 1..])
    };
    code.split(';').map(one).collect::<Vec<_>>().join(";")
}

/// Today, or now, as somebody would type it.
pub fn today(with_time: bool) -> String {
    let mut b = Book::new("a");
    let id = (0, iceoff_calc::At::default());
    b.type_in(id, "=NOW()");
    iceoff_calc::Format::read(if with_time { "yyyy/m/d h:mm" } else { "yyyy/m/d" }).show(b.see(id), 30).text
}

/// A formula in the words of its headings, if it has any. Nothing for one that only names cells.
pub fn in_words(book: &Book, id: Id) -> Option<String> {
    let all = book.in_words(id)?;
    let zh = say::is_chinese();
    let mut made = String::new();
    for p in all {
        if let Some(h) = p.heading {
            let h = h.replace('\n', "");
            made.push_str(&h);
            continue;
        }
        let mut word = String::new();
        for c in p.text.chars().chain(['\0']) {
            if c.is_ascii_alphanumeric() || c == '.' {
                word.push(c);
                continue;
            }
            if !word.is_empty() {
                let known = KNOWN.iter().find(|k| c == '(' && zh && k.name == word);
                made.push_str(known.map_or(word.as_str(), |k| k.called));
                word.clear();
            }
            match c {
                '\0' => {}
                '*' => made.push_str(" × "),
                '/' => made.push_str(" ÷ "),
                '+' => made.push_str(" + "),
                '-' => made.push_str(" − "),
                ',' => made.push_str(", "),
                '$' => {}
                c => made.push(c),
            }
        }
    }
    Some(made.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_are_known_by_what_they_are_called() {
        assert_eq!(in_english("合計(A1:A3)*四捨五入(B1,0)&\"合計(\""), "SUM(A1:A3)*ROUND(B1,0)&\"合計(\"");
        assert_eq!(in_english("數量*單價"), "數量*單價");
        let f = iceoff_calc::read("sum(a1:b2)+if(true,c3,\"sum(\")").unwrap();
        assert_eq!(neat(&f), "SUM(A1:B2)+IF(TRUE,C3,\"sum(\")");
        assert_eq!((takes("=IF(A1>2,", 9).unwrap().2, takes("=SUM(IF(1,2),", 13).unwrap().0), (1, "SUM"));
        let b = Book::new("a");
        let first = |t| offers(t, &b, (0, iceoff_calc::At::default())).first().map(|o| o.name.clone());
        assert_eq!((first("加總"), first("su"), first("平均")), (Some("SUM".into()), Some("SUM".into()), Some("AVERAGE".into())));
    }

    #[test]
    fn places_behind_the_point_come_and_go() {
        assert_eq!(with_places("0", 1), "0.0");
        assert_eq!(with_places("#,##0.00", -1), "#,##0.0");
        assert_eq!(with_places("#,##0.0", -1), "#,##0");
        assert_eq!(with_places("\"NT$\"#,##0;[Red]-\"NT$\"#,##0", 1), "\"NT$\"#,##0.0;[Red]-\"NT$\"#,##0.0");
        assert_eq!(with_places("0%", 2), "0.0%");
    }
}
