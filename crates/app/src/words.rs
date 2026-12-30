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
    chapters: "Contents", "目錄";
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
    make_pdf: "Make a PDF", "做成 PDF";
    make_word: "Make a Word file", "做成 Word 檔";
    no_word: "The Word file could not be made.", "Word 檔沒有做成。";
    see_before: "As it was before", "看打開前的樣子";
    word_kept: "Saved into the Word file. How it was before is kept too", "存回 Word 檔了，打開前的樣子也留著";
    word_is_open: "Word has this file open. It is saved here as soon as you close it there", "Word 正開著這個檔案，在那邊關掉以後，這裡會自己存";
    making_pdf: "Making the PDF…", "正在做 PDF…";
    no_pdf: "The PDF couldn’t be made.", "PDF 做不出來。";
    nothing_yet: "There’s nothing in it yet.", "裡面還沒有東西。";
    print: "Print…", "列印…";
    print_it: "Print", "列印";
    copies: "Copies", "份數";
    both_sides: "Both sides of the paper", "紙的兩面都印";
    looking: "Looking for printers…", "正在找印表機…";
    no_printer: "This computer has no printer yet. A PDF can be printed anywhere.", "這台電腦還沒有印表機。做成 PDF，拿到哪裡都能印。";
    not_printed: "The printer didn’t take it.", "印表機沒有收下。";
    open_it: "Open", "打開";
    see_folder: "Show in folder", "在資料夾裡看";
    link: "Link", "連結";
    link_here: "Paste or type an address", "貼上或輸入網址";
    link_make: "Add", "加上";
    link_remove: "Remove link", "拿掉連結";
    not_an_address: "That isn’t an address a link can open.", "這不是連結打得開的網址。";
    find: "Find", "尋找";
    ask: "Ask AI", "叫 AI 改";
    ask_here: "Ask AI about this", "叫 AI 改這裡";
    begin_with_ai: "Or say what this should be, and let AI begin", "也可以說說要寫什麼，讓 AI 起頭";
    wish: "What should change?", "想怎麼改？";
    wish_new: "What should be written here?", "這裡要寫什麼？";
    this_chapter: "This chapter", "這一章";
    all_of_it: "The whole document", "整份文件";
    these_words: "These words", "選的字";
    right_here: "Here", "這裡";
    this_table: "This table", "這張表格";
    wider: "Press for more of the document", "按一下，換成更大的範圍";
    working: "Writing…", "正在寫…";
    thinking: "Reading…", "正在看…";
    stop: "Stop", "停";
    keep_it: "Accept", "照這樣改";
    put_back: "Put back", "換回原本";
    turn_to: "Turn into", "換成";
    put_in_again: "Taken out. Press to put it back.", "這是拿掉的字，按一下放回來。";
    was_nothing: "New. Press to take it out.", "這是新加的，按一下拿掉。";
    nothing_to_change: "Nothing here needs changing.", "這裡沒有要改的地方。";
    you_changed_it: "You changed this part meanwhile, so yours stayed.", "這裡你剛才自己改過，所以留你的。";
    owl_missing: "iceoff writes with the AI you already have, through AnyOwl. It’s free, and iceoff goes on by itself once it’s there.", "iceoff 用你自己的 AI 幫忙，要先裝 AnyOwl。它是免費的，裝好這裡會自己接著做。";
    owl_get: "Get AnyOwl", "下載 AnyOwl";
    owl_allow: "Press Allow in your browser. It shows the same code:", "請在瀏覽器按允許，那裡的字會跟這個一樣：";
    owl_open: "Open the page", "打開那一頁";
    about_iceoff: "Writes in your documents where you ask it to", "在你的文件裡，照你說的寫和改";
    ai_refused: "You didn’t allow it in the browser, so nothing was sent.", "你在瀏覽器沒有允許，所以什麼都沒送出去。";
    ai_none: "No AI is ready yet. Set one up on the AnyOwl page.", "還沒有準備好的 AI，到 AnyOwl 那一頁設定一個。";
    ai_used_up: "Your AI has reached its limit for now. Try again later.", "你的 AI 這段時間的用量滿了，晚點再試。";
    ai_paused: "AnyOwl is paused. Resume it on its page.", "AnyOwl 暫停了，到它那一頁按繼續。";
    ai_too_long: "That’s too much at once. Ask about a smaller part.", "一次太多了，選小一點的範圍再試。";
    ai_failed: "The AI didn’t answer. Nothing was changed.", "AI 沒有回答，文件沒有動到。";
    again: "Try again", "再試一次";
    fine: "OK", "好";
    ready_shorter: "Shorter", "更短";
    ready_clearer: "Clearer", "更好懂";
    ready_mistakes: "Fix mistakes", "挑錯字";
    ready_go_on: "Go on writing", "接著寫下去";
    ready_outline: "Outline it", "先列大綱";
    ready_total: "Add totals", "加上合計";
    ready_in_words: "Say it in words", "寫成文字說明";
    next: "Next", "下一個";
    previous: "Previous", "上一個";
    nothing: "Not found", "找不到";
    cut: "Cut", "剪下";
    copy: "Copy", "複製";
    paste: "Paste", "貼上";
    paste_words: "Paste only the words", "只貼上文字";
    select_all: "Select all", "全選";
    close: "Close", "關閉";
    minimize: "Minimize", "縮到最小";
    maximize: "Maximize", "放到最大";
    file: "File", "檔案";
    edit: "Edit", "編輯";
    format: "Format", "格式";
    view: "View", "顯示方式";
    larger: "Larger", "放大";
    smaller: "Smaller", "縮小";
    own_size: "Actual size", "原來大小";
    hide: "Hide iceoff", "隱藏 iceoff";
    quit: "Quit iceoff", "結束 iceoff";
    new_one: "New document", "新文件";
    open_one: "Open…", "打開…";
    show_file: "Show in folder", "在資料夾裡看";
    documents: "Your documents", "你的文件";
    not_ours: "iceoff can’t open that file. Nothing in it was changed.", "這個檔案 iceoff 打不開，裡面什麼都沒有動到。";
    old_word: "That is a Word file of the old kind. Save it in Word as .docx, and it opens here.", "這是舊式的 Word 檔。在 Word 另存成 .docx，這裡就打得開。";
    not_a_picture: "That file isn’t a picture iceoff can show.", "這個檔案不是 iceoff 看得懂的圖片。";
    close_unsaved: "Your latest changes aren’t saved. Close it again to leave without them.", "剛才的修改沒有存到。再關一次，就不管它了。";
    there_is_new: "New version", "有新版";
    new_iceoff: "There’s a new iceoff", "有新版的 iceoff";
    renew_it: "Update", "更新";
    renew_says: "iceoff closes and opens again by itself. Everything you wrote is saved first.", "iceoff 會自己關掉再打開，你寫的都會先存好。";
    fetching: "Downloading the new iceoff", "正在下載新版";
    go_on_writing: "You can go on writing.", "你可以繼續寫。";
    swapping: "Changing to the new iceoff…", "正在換成新版…";
    is_new: "This is the new iceoff.", "已經換成新版了。";
    not_renewed: "Not updated", "沒有更新成";
    not_renewed_title: "The update didn’t work", "這次沒有更新成";
    still_the_old: "Nothing was lost. You still have the iceoff you had.", "什麼都沒有少，還是原來的 iceoff。";
    not_fetched: "The new version couldn’t be downloaded.", "新版沒有下載下來。";
    new_one_fails: "The new version doesn’t start on this computer.", "新版在這台電腦上打不開。";
    see_log: "See what happened", "看記錄";
    install_title: "Put iceoff on this computer", "把 iceoff 裝到這台電腦";
    install_it: "Install", "安裝";
    without: "Use it without installing", "先不裝，直接用";
    update_title: "Update iceoff", "更新 iceoff";
    update_says: "An older iceoff is on this computer.\nYour documents stay as they are.", "這台電腦上有比較舊的 iceoff。\n你的文件都不會動到。";
    update_it: "Update", "更新";
    there_title: "iceoff is on this computer already", "這台電腦上已經有 iceoff 了";
    there_says: "This download isn’t needed any more.", "這個下載的檔案用不到了，可以刪掉。";
    open_iceoff: "Open iceoff", "打開 iceoff";
    installed_title: "iceoff is ready", "裝好了";
    not_installed_title: "iceoff wasn’t installed", "沒有裝成";
    nothing_lost: "Your documents are as they were.", "你的文件都沒有動到。";
    remove_title: "Remove iceoff?", "要移除 iceoff 嗎？";
    remove_says: "Your documents stay where they are.", "你的文件都會留在原本的地方。";
    remove_it: "Remove", "移除";
    remove_not: "Keep it", "先不要";
    removed_title: "iceoff is removed", "iceoff 移除了";
    removed_says: "Your documents are where they were.", "你的文件都還在原本的地方。";
    not_removed_title: "iceoff wasn’t removed", "沒有移除成";
    step_closed: "Saved and closed the iceoff that was open", "開著的 iceoff 存好、關掉了";
    step_placed: "iceoff is in its place", "iceoff 放好了";
    step_files: "Opens iceoff and Word files", "iceoff 文件和 Word 檔都能用它打開";
    not_saved: "Your latest changes aren’t saved: this computer won’t let iceoff write its file.", "剛才的修改沒有存到：這台電腦不讓 iceoff 寫入檔案。";
}

pub fn paragraphs(count: usize) -> String {
    match (is_chinese(), count) {
        (true, 0 | 1) => "這一段".into(),
        (true, n) => format!("這 {n} 段"),
        (false, 0 | 1) => "This paragraph".into(),
        (false, n) => format!("These {n} paragraphs"),
    }
}

pub fn count(letters: usize) -> String {
    if is_chinese() { format!("{} 字", grouped(letters)) } else { format!("{} word{}", grouped(letters), if letters == 1 { "" } else { "s" }) }
}

pub fn selected(letters: usize) -> String {
    if is_chinese() { format!("選了 {}", count(letters)) } else { format!("{} selected", count(letters)) }
}

/// That the AI wrote something further up or down.
pub fn wet_away(below: bool, places: usize) -> String {
    match (is_chinese(), below) {
        (true, true) => format!("下面有 {places} 處改動"),
        (true, false) => format!("上面有 {places} 處改動"),
        (false, true) => format!("{places} changed further down"),
        (false, false) => format!("{places} changed further up"),
    }
}

/// That the text was made to follow a chapter that was moved.
pub fn counted(places: usize) -> String {
    match (is_chinese(), places) {
        (true, n) => format!("號碼重新排好了，內文有 {n} 處跟著改"),
        (false, 1) => "Numbered again, and 1 mention in the text follows".into(),
        (false, n) => format!("Numbered again, and {n} mentions in the text follow"),
    }
}

/// What a change leaves out and brings in, for the person to look at twice.
pub fn loss(l: &iceoff_doc::Loss) -> String {
    const MOST: usize = 4;
    let list = |all: &[String]| {
        let some = all[..all.len().min(MOST)].join(if is_chinese() { "、" } else { ", " });
        match (all.len() > MOST, is_chinese()) {
            (false, _) => some,
            (true, true) => format!("{some} 等 {} 項", all.len()),
            (true, false) => format!("{some} and {} more", all.len() - MOST),
        }
    };
    match (l.lost.is_empty(), l.new.is_empty(), is_chinese()) {
        (false, _, true) if l.whole => format!("整段拿掉了，裡面有 {}", list(&l.lost)),
        (false, _, false) if l.whole => format!("A whole paragraph goes, with {}", list(&l.lost)),
        (false, true, true) => format!("少了 {}", list(&l.lost)),
        (false, true, false) => format!("Leaves out {}", list(&l.lost)),
        (true, _, true) => format!("原本沒有 {}", list(&l.new)),
        (true, _, false) => format!("Not there before: {}", list(&l.new)),
        (false, false, true) => format!("少了 {}，多了 {}", list(&l.lost), list(&l.new)),
        (false, false, false) => format!("Leaves out {} and brings in {}", list(&l.lost), list(&l.new)),
    }
}

/// What putting a table's totals right does.
pub fn add_up(off: &[iceoff_doc::Off]) -> String {
    match (off, is_chinese()) {
        ([one], true) => format!("合計改成 {}", one.should),
        ([one], false) => format!("Make the total {}", one.should),
        (all, true) => format!("{} 個合計跟著改", all.len()),
        (all, false) => format!("Put {} totals right", all.len()),
    }
}

/// The text still tells totals as they were.
pub fn still_told(was: &str, places: usize, figures: usize) -> String {
    match (figures, is_chinese()) {
        (1, true) => format!("內文還有 {places} 處寫著 {was}"),
        (1, false) if places == 1 => format!("The text still says {was} in 1 place"),
        (1, false) => format!("The text still says {was} in {places} places"),
        (_, true) => format!("內文還有 {places} 處寫著原來的合計"),
        (_, false) => format!("The text still tells the old totals in {places} places"),
    }
}

pub fn tell(echo: &iceoff_doc::Echo) -> String {
    if is_chinese() { format!("{} 改成 {}", echo.was, echo.is) } else { format!("Make {} {}", echo.was, echo.is) }
}

pub fn leave() -> &'static str {
    if is_chinese() { "不用" } else { "Leave it" }
}

pub fn see_each(n: usize) -> String {
    if is_chinese() { format!("{n} 處要你看過") } else { format!("{n} to look at") }
}

/// That some changes were not taken along with the rest.
pub fn look_first(left: usize) -> String {
    match (is_chinese(), left) {
        (true, n) => format!("還有 {n} 處動到數字、日期或條號，請看過再決定"),
        (false, 1) => "1 change touches a figure, a date or a name. Look at it before you decide".into(),
        (false, n) => format!("{n} changes touch figures, dates or names. Look at them before you decide"),
    }
}

/// What the copy of a file is called that is as it was before it was changed.
pub fn before(name: &str) -> String {
    if is_chinese() { format!("{name}（打開前）") } else { format!("{name} (before)") }
}

pub fn undecided(n: usize) -> String {
    if is_chinese() {
        format!("有 {n} 處改動你還沒決定，會照改過的印")
    } else {
        format!("{n} changes you haven’t decided on are printed as accepted")
    }
}

pub fn pages(n: usize) -> String {
    match (is_chinese(), n) {
        (true, n) => format!("{n} 頁"),
        (false, 1) => "1 page".into(),
        (false, n) => format!("{n} pages"),
    }
}

pub fn sent(printer: &str) -> String {
    if is_chinese() { format!("已經送到「{printer}」") } else { format!("Sent to {printer}") }
}

/// A PDF is there. Changes nobody decided on are in it as if they were accepted.
pub fn pdf_made(name: &str, open: usize) -> String {
    match (is_chinese(), open) {
        (true, 0) => format!("「{name}」做好了"),
        (true, n) => format!("「{name}」做好了。有 {n} 處改動你還沒決定，裡面照改過的"),
        (false, 0) => format!("“{name}” is ready"),
        (false, n) => format!("“{name}” is ready. {n} changes you haven’t decided on are in it as accepted"),
    }
}

/// To keep all that the AI wrote, in so many places.
pub fn keep_all(places: usize) -> String {
    if is_chinese() { format!("{places} 處改動，全部照改") } else { format!("Accept all {places} changes") }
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

/// How long ago something was, as a person would say it.
pub fn ago(when: std::time::SystemTime) -> String {
    let minutes = when.elapsed().map_or(0, |d| d.as_secs() / 60);
    let (n, english, chinese) = match minutes {
        0 => return (if is_chinese() { "剛剛" } else { "just now" }).to_owned(),
        1..60 => (minutes, "min", "分鐘"),
        60..1440 => (minutes / 60, "h", "小時"),
        1440..43200 => (minutes / 1440, "d", "天"),
        43200..525600 => (minutes / 43200, "mo", "個月"),
        _ => (minutes / 525_600, "y", "年"),
    };
    if is_chinese() { format!("{n} {chinese}前") } else { format!("{n} {english} ago") }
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

/// Where iceoff will be found, in the words this computer uses for it.
pub fn install_says() -> &'static str {
    match (std::env::consts::OS, is_chinese()) {
        ("windows", true) => "不用系統管理員密碼。\n裝好以後，在「開始」裡就找得到。",
        ("windows", false) => "No administrator password is needed.\nYou’ll find it in the Start menu.",
        ("macos", true) => "會放進「應用程式」，之後從那裡打開。",
        ("macos", false) => "It goes into Applications, and opens from there.",
        (_, true) => "不用密碼。\n裝好以後，在應用程式清單裡就找得到。",
        (_, false) => "No password is needed.\nYou’ll find it among your applications.",
    }
}

pub fn installed_says() -> &'static str {
    match (std::env::consts::OS, is_chinese()) {
        ("windows", true) => "以後在「開始」裡找 iceoff。\n下載的檔案可以刪掉。",
        ("windows", false) => "From now on it’s in the Start menu.\nYou can delete what you downloaded.",
        ("macos", true) => "以後在「應用程式」裡找 iceoff。\n下載的檔案可以刪掉。",
        ("macos", false) => "From now on it’s in Applications.\nYou can delete what you downloaded.",
        (_, true) => "以後在應用程式清單裡找 iceoff。\n下載的檔案可以刪掉。",
        (_, false) => "From now on it’s among your applications.\nYou can delete what you downloaded.",
    }
}

pub fn step_listed() -> &'static str {
    match (std::env::consts::OS, is_chinese()) {
        ("windows", true) => "「開始」裡找得到了",
        ("windows", false) => "It’s in the Start menu",
        ("macos", true) => "「應用程式」裡找得到了",
        ("macos", false) => "It’s in Applications",
        (_, true) => "應用程式清單裡找得到了",
        (_, false) => "It’s among your applications",
    }
}

/// How much of the new iceoff is here.
pub fn coming(part: f32) -> String {
    let n = (part * 100.).floor();
    if is_chinese() { format!("更新 {n}%") } else { format!("Updating {n}%") }
}

/// Word would not let go of a file, so what was changed in it is in another one.
pub fn kept_aside(name: &str) -> String {
    if is_chinese() {
        format!("原本的檔案寫不進去，你改的另外存成「{name}」了")
    } else {
        format!("The file couldn’t be written, so your changes are in “{name}” now")
    }
}

pub fn cannot_leave(name: &str) -> String {
    if is_chinese() {
        format!("「{name}」還沒有存到。如果 Word 正開著它，先在那邊關掉，再試一次。")
    } else {
        format!("“{name}” isn’t saved yet. If Word has it open, close it there and try again.")
    }
}

pub fn first_decide(name: &str) -> String {
    if is_chinese() {
        format!("「{name}」裡還有 AI 改過、你還沒決定的地方。先決定要不要，再試一次。")
    } else {
        format!("“{name}” has changes by the AI that you haven’t decided on. Decide on them and try again.")
    }
}

pub fn still_writing(name: &str) -> String {
    if is_chinese() {
        format!("AI 還在寫「{name}」。等它寫完，再試一次。")
    } else {
        format!("The AI is still writing in “{name}”. Try again once it’s done.")
    }
}
