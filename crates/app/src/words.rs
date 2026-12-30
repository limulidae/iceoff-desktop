//! What iceoff says, in the languages it speaks.

use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq)]
enum Tongue {
    English,
    Chinese,
}

fn tongue() -> Tongue {
    static TONGUE: OnceLock<Tongue> = OnceLock::new();
    *TONGUE.get_or_init(|| {
        let locale = locale();
        if locale.starts_with("zh") { Tongue::Chinese } else { Tongue::English }
    })
}

/// The language the computer is set to, as in `zh-TW`.
pub fn locale() -> String {
    std::env::var("ICEOFF_LANG").ok().or_else(sys_locale::get_locale).unwrap_or_default().replace('_', "-")
}

pub fn is_chinese() -> bool {
    tongue() == Tongue::Chinese
}

macro_rules! words {
    ($($name:ident: $english:literal, $chinese:literal;)*) => {
        $(pub fn $name() -> &'static str { if is_chinese() { $chinese } else { $english } })*
    };
}

words! {
    bold: "Bold", "粗體";
    italic: "Emphasis", "強調";
    underline: "Underline", "底線";
    strike: "Strikethrough", "刪除線";
    marker: "Highlighter", "螢光筆";
    no_marker: "None", "不用";
    insert: "Insert", "插入";
    table: "Table", "表格";
    picture: "Picture…", "圖片…";
    a_picture: "Picture", "圖片";
    title: "Title", "大標題";
    heading1: "Heading 1", "標題 1";
    heading2: "Heading 2", "標題 2";
    heading3: "Heading 3", "標題 3";
    body: "Text", "內文";
    quote: "Quote", "引言";
    bullets: "Bulleted list", "項目清單";
    numbers: "Numbered list", "編號清單";
    tasks: "To-do list", "待辦清單";
    undo: "Undo", "復原";
    redo: "Redo", "重做";
    to_night: "Dark", "深色";
    to_day: "Light", "淺色";
    add_row: "Add row below", "下面加一列";
    add_column: "Add column to the right", "右邊加一欄";
    remove_row: "Delete row", "刪除這一列";
    remove_column: "Delete column", "刪除這一欄";
    head_row: "Header row", "標題列";
    remove_table: "Delete table", "刪除表格";
    remove_picture: "Delete picture", "刪除圖片";
    caption: "Add a caption", "寫一句說明";
    untitled: "Untitled", "未命名文件";
    start: "Write something", "從這裡開始寫";
    name_tip: "Press to change, drag to move", "按一下可以換，拖著可以搬";
    more: "More", "更多";
    link: "Link", "連結";
    link_here: "Paste or type an address", "貼上或輸入網址";
    link_make: "Add", "加上";
    link_remove: "Remove link", "拿掉連結";
    not_an_address: "That isn’t an address a link can open.", "這不是連結打得開的網址。";
    find: "Find", "尋找";
    next: "Next", "下一個";
    previous: "Previous", "上一個";
    nothing: "Not found", "找不到";
    cut: "Cut", "剪下";
    copy: "Copy", "複製";
    paste: "Paste", "貼上";
    select_all: "Select all", "全選";
    close: "Close", "關閉";
    minimize: "Minimize", "縮到最小";
    maximize: "Maximize", "放到最大";
    not_a_picture: "That file isn’t a picture iceoff can show.", "這個檔案不是 iceoff 看得懂的圖片。";
    not_saved: "Your latest changes aren’t saved: this computer won’t let iceoff write its file.", "剛才的修改沒有存到：這台電腦不讓 iceoff 寫入檔案。";
}

pub fn count(letters: usize) -> String {
    if is_chinese() { format!("{} 字", grouped(letters)) } else { format!("{} word{}", grouped(letters), if letters == 1 { "" } else { "s" }) }
}

pub fn selected(letters: usize) -> String {
    if is_chinese() { format!("選了 {}", count(letters)) } else { format!("{} selected", count(letters)) }
}

pub fn cells(cells: usize) -> String {
    if is_chinese() { format!("選了 {cells} 格") } else { format!("{cells} cells selected") }
}

pub fn of(now: usize, all: usize) -> String {
    if is_chinese() { format!("第 {now} 個，共 {all} 個") } else { format!("{now} of {all}") }
}

pub fn page(page: usize, pages: usize) -> String {
    if is_chinese() { format!("第 {page} 頁，共 {pages} 頁") } else { format!("Page {page} of {pages}") }
}

pub fn sum(sum: f64, average: f64) -> String {
    let (sum, average) = (figure(sum), figure(average));
    if is_chinese() { format!("加起來 {sum}，平均 {average}") } else { format!("Sum {sum}, average {average}") }
}

fn figure(x: f64) -> String {
    let text = format!("{:.4}", x.abs());
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let (whole, part) = text.split_once('.').map_or((text, None), |(w, p)| (w, Some(p)));
    let whole = whole.parse().map_or_else(|_| whole.to_owned(), grouped);
    format!("{}{whole}{}", if x < 0. { "−" } else { "" }, part.map_or(String::new(), |p| format!(".{p}")))
}

fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut made = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            made.push(',');
        }
        made.push(d);
    }
    made
}

/// A key as people of this computer read it.
pub fn keys(mac: &str, other: &str) -> String {
    if cfg!(target_os = "macos") { mac.to_owned() } else { other.to_owned() }
}

/// How long a text is: Chinese by its characters, the rest by its words.
pub fn length(text: &str) -> usize {
    use iceoff_typeset::Kind;
    let (mut n, mut inside) = (0, false);
    for c in text.chars() {
        match Kind::of(c) {
            Kind::Han => {
                n += 1;
                inside = false;
            }
            Kind::Word => {
                n += usize::from(!inside);
                inside = true;
            }
            _ => inside &= c == '\'' || c == '’' || c == '-' || c == '.',
        }
    }
    n
}
