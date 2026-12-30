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

/// Whether files from before Unicode are likely to be in the Chinese of Taiwan.
pub fn page_of(n: usize, all: usize) -> String {
    if is_chinese() { format!("第 {n} 頁，共 {all} 頁") } else { format!("Page {n} of {all}") }
}

pub fn is_taiwan() -> bool {
    let l = locale();
    is_chinese() && !["-CN", "-SG", "-Hans"].iter().any(|e| l.contains(e))
}

macro_rules! words {
    ($($name:ident: $english:literal, $chinese:literal;)*) => {
        $(pub fn $name() -> &'static str { if is_chinese() { $chinese } else { $english } })*
    };
}

words! {
    charts: "Chart", "圖表";
    a_line: "Line", "折線";
    columns: "Columns", "直條";
    beside: "Side by side", "並排";
    lying: "Bars", "橫條";
    stacked: "Stacked", "疊起來";
    whole: "Share of each", "佔比";
    an_area: "Area", "面積";
    shares: "Shares", "各佔多少";
    a_pie: "Pie", "圓餅";
    a_ring: "Ring", "圓環";
    other_way: "The other way", "換個方向";
    together: "Together", "有沒有關係";
    month: "Month", "月份";
    how_many_rows: "Count", "筆數";
    with_values: "Show the numbers", "顯示數字";
    take_away: "Remove", "拿掉";
    chart_title: "Title", "標題";
    no_chart: "There are no numbers here to draw", "這裡沒有數字可以畫成圖表";
    makes_sums: "Adds a small table beside it", "旁邊會多一張小表";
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
    subtitle: "Subtitle", "副標題";
    content: "Points", "寫重點";
    words_box: "Text", "文字";
    a_shape: "Shape", "圖形";
    slides_look: "Look of all slides", "整份的樣子";
    a_group: "Group", "群組";
    new_page: "New slide", "新的一頁";
    twice: "Duplicate", "再來一份";
    hide_page: "Skip when presenting", "放映時跳過";
    show_page: "Show when presenting", "放映時要放";
    remove_page: "Delete slide", "刪除這一頁";
    to_front: "Bring to front", "移到最前面";
    to_back: "Send to back", "移到最後面";
    group: "Group", "組成群組";
    ungroup: "Ungroup", "拆開群組";
    remove: "Delete", "刪除";
    stroke: "Outline", "外框線";
    no_fill: "None", "不要";
    points: "List", "項目符號";
    deck_kept: "Saved into the PowerPoint file. How it was before is kept too", "存回 PowerPoint 檔了，打開前的樣子也留著";
    untitled_deck: "Untitled presentation", "未命名簡報";
    new_deck: "New presentation", "新的簡報";
    show: "Show", "放映";
    show_here: "Show from this page", "從這一頁放映";
    show_all: "Show from the beginning", "從頭放映";
    show_inside: "Show in a window, for video calls", "在視窗裡放映，視訊會議用";
    stop_showing: "Stop showing", "結束放映";
    speaker: "Your own view, with notes", "講者畫面，看得到講稿";
    next_page: "Next", "下一頁";
    page_back: "Back", "上一頁";
    all_pages: "All pages", "全部頁面";
    find_page: "Words or a page number", "找字，或打頁碼";
    no_page: "Nothing like that on any page", "沒有一頁有這些字";
    covered: "The screen is dark. Press any key to go on.", "螢幕暫時關掉了，按下一頁就回來";
    go_light: "Light up again", "打開畫面";
    go_dark: "Darken", "先關掉畫面";
    swap_screens: "Swap screens", "對調螢幕";
    notes_ghost: "Notes: what you want to say to this page. Only you see them", "講稿：這一頁想說的話，放映時只有你看得到";
    comes_how: "From page to page", "換頁的時候";
    comes_cut: "At once", "直接換";
    comes_fade: "Softly", "淡入";
    comes_push: "Push", "推過去";
    comes_morph: "Grow into it", "變形";
    one_by_one: "Points come one by one", "重點一個一個出現";
    on_this_page: "This page", "這一頁";
    on_all_pages: "All pages", "全部頁面";
    comes_next: "Next", "接下來";
    last_page: "This is the last page", "這是最後一頁";
    notes: "Notes", "講稿";
    no_notes: "No notes for this page. They can be written below the page before you show it.", "這一頁沒有講稿。平常可以在頁面下面先寫好。";
    from_zero: "Start the clock again", "重新計時";
    old_power: "This is a PowerPoint file from before 2007 (.ppt). iceoff can’t open it yet", "這是 2007 年以前的 PowerPoint 檔（.ppt），iceoff 還打不開";
    untitled: "Untitled", "未命名文件";
    untitled_book: "Untitled sheet", "未命名試算表";
    new_book: "New spreadsheet", "新的試算表";
    has_password: "This workbook has a password. iceoff can’t open it yet", "這個檔案有密碼，iceoff 還打不開";
    old_excel: "This is an Excel file from before 2007 (.xls). iceoff can’t open it yet", "這是 2007 年以前的 Excel 檔（.xls），iceoff 還打不開";
    from_old: "All that is in this file is here, formulas too. How it looked and its charts could not come along", "這個檔案的內容和公式都帶過來了，格式和圖表帶不過來";
    as_text: "A copy as CSV", "這張工作表存一份 CSV";
    excel_kept: "Saved into the Excel file. How it was before is kept too", "存回 Excel 檔了，打開前的樣子也留著";
    excel_is_open: "Another program has this file open. It is saved here as soon as you close it there", "別的程式正開著這個檔案，在那邊關掉以後，這裡會自己存";
    ink: "Letter colour", "字的顏色";
    fill: "Background", "底色";
    usual_ink: "Usual", "一般";
    edges: "Lines", "框線";
    edges_all: "All lines", "每一格都框";
    edges_around: "Around", "外框";
    edges_under: "Below", "下面一條";
    edges_over: "Above", "上面一條";
    edges_none: "No lines", "不要框線";
    aligned: "Alignment", "對齊";
    left: "Left", "靠左";
    middle: "Centre", "置中";
    right: "Right", "靠右";
    top: "Top", "靠上";
    centre: "Middle", "上下置中";
    bottom: "Bottom", "靠下";
    wraps: "Several lines in a cell", "字太長就換行";
    merge: "Make one cell of these", "合併成一格";
    unmerge: "Split into cells again", "拆回原本的格子";
    total: "Sum", "合計";
    more_places: "More digits behind the point", "多一位小數";
    fewer_places: "Fewer digits behind the point", "少一位小數";
    more: "More", "更多";
    sort_up: "Sort, smallest first", "由小到大排";
    sort_down: "Sort, largest first", "由大到小排";
    blank: "Empty", "空白";
    look_at: "See only some rows", "只看一部分";
    see_all: "See all rows", "全部都看";
    ask_again: "Look again", "再篩一次";
    leave_out: "Not these", "不看";
    type_words: "Find, or type part of a word", "找，或打其中幾個字";
    type_numbers: "Such as > 500, 100~200, top 10", "例如 > 500、100~200、前 10";
    type_days: "Such as 2026/3, or > 2026/1/15", "例如 2026/3、2026/1/15 以後";
    from_a_list: "Choose from a list", "下拉選單";
    one_more: "Add one more", "加一個選項";
    no_list: "No list", "不用選單";
    in_colours: "In colours", "上顏色";
    no_choices: "Type what can be chosen here. Several at once with commas.", "打進可以選的項目，用逗號隔開可以一次加好幾個。";
    put_in_list: "Add to the list", "加進選單";
    list_elsewhere: "This list comes from other cells. Add it there.", "這個選單的項目寫在別的格子裡，到那邊加。";
    mark_out: "Mark what matters", "標出重點";
    no_marks: "Remove all", "全部拿掉";
    mark_words: "Such as unpaid", "例如 未付、重複";
    mark_numbers: "Such as < 60, 60~80, top 3", "例如 < 60、60~80、前 3";
    mark_days: "Such as overdue, or 2026/3", "例如 過期、2026/3";
    bars: "Bars", "長條";
    shades: "Shades", "深淺";
    lights: "Lights", "燈號";
    small_first: "Smallest first", "由小到大";
    early_first: "Earliest first", "由早到晚";
    late_first: "Latest first", "由晚到早";
    no_sum_of_days: "Adding up dates gives nothing useful. Choose a column of numbers", "日期加起來沒有意義，選一欄數字就能合計";
    large_first: "Largest first", "由大到小";
    freeze: "Keep what is above and left in sight", "捲動時，上面和左邊留著";
    freeze_head: "Keep the headings in sight", "捲動時，標題列留著";
    unfreeze: "Let everything scroll", "全部一起捲動";
    paste_values: "Paste only the values", "只貼上數值";
    clear_looks: "Remove colours and lines", "拿掉顏色和格式";
    hide_rows: "Hide these rows", "藏起這幾列";
    hide_columns: "Hide these columns", "藏起這幾欄";
    show_rows: "Show hidden rows", "把藏起的列叫出來";
    show_columns: "Show hidden columns", "把藏起的欄叫出來";
    add_sheet: "New sheet", "加一張工作表";
    rename: "Rename", "改名字";
    copy_sheet: "Make a copy", "複製一張";
    remove_sheet: "Delete this sheet", "刪除這張";
    hide_sheet: "Hide this sheet", "藏起這張";
    show_sheet: "Show", "叫出來";
    move_left: "Move left", "往左移";
    move_right: "Move right", "往右移";
    last_sheet: "A workbook needs at least one sheet.", "至少要留一張工作表。";
    bad_name: "A sheet’s name can’t be empty, be used twice, or have : / ? * [ ] in it.", "名字不能空白、不能跟別張一樣，也不能有 : / ? * [ ]。";
    where_to: "A cell to go to, such as B12", "要去哪一格，例如 B12";
    average: "Average", "平均";
    how_many: "Count", "個數";
    put_sum: "Press to write it below", "按一下，寫在下面";
    as_it_is: "As it is", "一般";
    a_number: "Number", "數字";
    a_decimal: "Two decimals", "兩位小數";
    money: "Money", "金額";
    percent: "Percent", "百分比";
    a_day: "Date", "日期";
    own_year: "Date, Taiwanese year", "民國日期";
    a_time: "Time", "時間";
    only_words: "Words, not a number", "當文字，不當數字";
    not_here: "This sheet can only be opened in Excel. It stays in the file as it is", "這張只有 Excel 打得開，會原樣留在檔案裡";
    dress: "Make it a neat table", "排成好看的表格";
    no_table: "Choose a cell in the table first.", "先點表格裡的一格。";
    leave_it: "Leave it", "就這樣";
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
    print_or_pdf: "Print or PDF…", "列印或做成 PDF…";
    print_what: "What", "印哪些";
    on_paper: "On each sheet", "一張紙上";
    one_a_sheet: "One page", "一頁";
    four_a_sheet: "Four pages", "四頁";
    with_notes: "One page with its notes", "一頁，下面是講稿";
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
    ask_the_ai: "Have the AI help", "請 AI 幫忙";
    ask_for_all: "Say what it’s about, and get the whole thing", "說你要講什麼，整份幫你做好";
    from_a_file: "Make it from a file…", "用一份檔案來做…";
    wish_deck: "What are you going to talk about, and to whom?", "你要講什麼？講給誰聽？";
    wish_table: "Ask something about your numbers, or say what to do with them", "問這些數字，或說要怎麼改，例如「哪個客戶買最多」";
    wish_new_table: "What table do you need?", "你要做什麼表？例如「記錄每個月的水電費」";
    ask_for_table: "Say what table you need, and get all of it", "說你要什麼表，整張幫你做好";
    ready_budget: "Income and expenses by month", "每個月的收入和支出";
    ready_quote: "A quote with tax", "含稅的報價單";
    ready_plan: "Who does what by when", "誰在什麼時候做完什麼";
    did_not_work: "The AI’s answer couldn’t be worked out, twice. Nothing was changed. Try saying it another way.", "AI 兩次給的算法都算不出來，什麼都沒有動到。換個說法再試一次。";
    ready_stands_out: "What stands out?", "有什麼值得注意？";
    ready_chart: "Draw the most important", "把最重要的畫成圖";
    ready_check: "Is anything wrong here?", "有沒有不對的地方？";
    sheet_added: "The AI added this sheet", "AI 加了這張表";
    another: "Ask something else", "再問一個";
    into_cell: "Put it in this cell", "放進這一格";
    from_here: "Press to see which cells it is from", "按一下，看是用哪些格子算的";
    make_of_it: "Make a presentation of the material", "把這份資料做成簡報";
    how_long: "You speak for", "要講多久";
    this_page: "This page", "這一頁";
    all_pages_of_it: "All pages", "整份簡報";
    ready_said: "Write what I say", "幫我寫講稿";
    ready_said_all: "Write what I say on each page", "每一頁都寫講稿";
    ready_other_tongue: "Translate into Chinese", "翻成英文";
    nothing_in_it: "There’s nothing to read in that file.", "那份檔案裡讀不到字。";
    ai_changed: "The AI has changed this page", "AI 改了這一頁";
    keep_this: "Keep it", "留著";
    that_is_right: "That’s right", "沒問題";
    see_old: "See the old one", "看原來的";
    see_new: "See the new one", "看改過的";
    see_them: "Look at them", "去看看";
    bring_back: "Bring back", "放回來";
    and: ", ", "，";
    into_slides: "Make a presentation of it", "做成簡報";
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

pub fn so_long(minutes: u32) -> String {
    if is_chinese() {
        format!("（要講 {minutes} 分鐘，大約一分鐘一頁）")
    } else {
        format!(" (to be spoken in {minutes} minutes, about a page a minute)")
    }
}

pub fn minutes(n: u32) -> String {
    if is_chinese() { format!("{n} 分鐘") } else { format!("{n} minutes") }
}

pub fn writing_page(n: usize) -> String {
    if is_chinese() { format!("正在寫第 {n} 頁") } else { format!("Writing page {n}") }
}

pub fn pasted(letters: usize) -> String {
    if is_chinese() { format!("貼上的文字，{letters} 字") } else { format!("The text you pasted, {letters} words") }
}

pub fn deck_made(pages: usize, doubts: usize) -> String {
    match (is_chinese(), doubts) {
        (true, 0) => format!("{pages} 頁做好了"),
        (true, _) => format!("{pages} 頁做好了，其中 {doubts} 頁有地方要你確認"),
        (false, 0) => format!("{pages} pages are ready"),
        (false, _) => format!("{pages} pages are ready, and {doubts} of them need a look"),
    }
}

pub fn pages_changed(pages: usize) -> String {
    if is_chinese() {
        format!("改了 {pages} 頁，有藍點的就是")
    } else if pages == 1 {
        "One page changed, the one with a dot".into()
    } else {
        format!("{pages} pages changed, those with a dot")
    }
}

pub fn pages_to_see(pages: usize) -> String {
    if is_chinese() { format!("還有 {pages} 頁要看") } else { format!("{pages} more to look at") }
}

pub fn pages_gone(pages: usize) -> String {
    if is_chinese() { format!("AI 拿掉了 {pages} 頁") } else { format!("The AI took out {pages}") }
}

pub fn keep_every(pages: usize) -> String {
    if is_chinese() { format!("{pages} 頁都留著") } else { format!("Keep all {pages}") }
}

/// Figures nobody has given, and what the AI did not know.
pub fn cells_changed(n: usize) -> String {
    match (is_chinese(), n) {
        (true, 0) => "AI 改好了".to_owned(),
        (true, _) => format!("AI 改了 {n} 格"),
        (false, 0) => "Done by the AI".to_owned(),
        (false, 1) => "The AI changed 1 cell".to_owned(),
        _ => format!("The AI changed {n} cells"),
    }
}

/// That something stood in the cells before.
pub fn cells_over(n: usize) -> String {
    if is_chinese() { format!("其中 {n} 格原本就有東西") } else { format!("{n} of them had something in them") }
}

pub fn it_was(cell: &str, was: &str) -> String {
    if is_chinese() { format!("{cell} 原本是 {was}") } else { format!("{cell} was {was}") }
}

/// Figures in an answer that were not worked out from the cells.
pub fn not_from_cells(figures: &[String]) -> String {
    let all = figures.iter().take(4).cloned().collect::<Vec<_>>().join(if is_chinese() { "、" } else { ", " });
    if is_chinese() { format!("這不是從你的表算出來的：{all}") } else { format!("Not worked out from your cells: {all}") }
}

pub fn doubts(figures: &[String], missing: &[String]) -> String {
    let some = |all: &[String]| all.iter().take(4).cloned().collect::<Vec<_>>().join(if is_chinese() { "、" } else { ", " });
    let mut told = vec![];
    if !figures.is_empty() {
        told.push(if is_chinese() {
            format!("你的資料裡沒有：{}", some(figures))
        } else {
            format!("Not in what you gave: {}", some(figures))
        });
    }
    if !missing.is_empty() {
        told.push(if is_chinese() { format!("還缺：{}", some(missing)) } else { format!("Still missing: {}", some(missing)) });
    }
    told.join(if is_chinese() { "；" } else { "; " })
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

pub fn kept_as(name: &str, ending: &str) -> String {
    if is_chinese() {
        format!("另外存成「{name}」，原來的 .{ending} 沒有動")
    } else {
        format!("Saved as {name}. The .{ending} stays as it was")
    }
}

pub fn all_sheets() -> String {
    if is_chinese() { "所有工作表".into() } else { "All sheets".into() }
}

pub fn chosen_cells(which: &str) -> String {
    if is_chinese() { format!("只有選的 {which}") } else { format!("Only {which}") }
}

pub fn making_pages(done: usize, all: usize) -> String {
    match (is_chinese(), done) {
        (true, 0) => "正在排版…".into(),
        (false, 0) => "Making the pages…".into(),
        (true, n) => format!("正在排版…第 {n} 頁，共 {all} 頁"),
        (false, n) => format!("Making the pages… {n} of {all}"),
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

pub fn sheet_name(n: usize) -> String {
    if is_chinese() { format!("工作表{n}") } else { format!("Sheet{n}") }
}

/// Where a cell's value comes from, if it is not its own.
pub fn filled_from(from: &str) -> String {
    if is_chinese() {
        format!("這一格是 {from} 的公式算出來的，要改請改 {from}")
    } else {
        format!("The formula in {from} fills this cell. Change it there")
    }
}

pub fn a_column(letters: &str) -> String {
    if is_chinese() { format!("{letters} 欄") } else { format!("Column {letters}") }
}

pub fn rows(n: usize) -> String {
    match (is_chinese(), n) {
        (true, _) => format!("{n} 列"),
        (false, 1) => "1 row".into(),
        (false, _) => format!("{n} rows"),
    }
}

pub fn seen_of(name: &str) -> String {
    if is_chinese() { format!("看得到的{name}") } else { format!("{name}, rows in sight") }
}

pub fn seen_rows(seen: usize, all: usize) -> String {
    if is_chinese() { format!("{all} 列看 {seen} 列") } else { format!("{seen} of {all} rows") }
}

pub fn see_only(what: &str) -> String {
    if is_chinese() { format!("只看「{what}」") } else { format!("See only “{what}”") }
}

pub fn has_changed(n: usize) -> String {
    match (is_chinese(), n) {
        (true, _) => format!("有 {n} 列改過了"),
        (false, 1) => "1 row has changed".into(),
        (false, _) => format!("{n} rows have changed"),
    }
}

pub fn more_lines(n: usize) -> String {
    if is_chinese() { format!("還有 {n} 種，打字可以找") } else { format!("{n} more. Type to find them") }
}

pub fn sorted(rows: usize) -> String {
    if is_chinese() { format!("{rows} 列排好了") } else { format!("{rows} rows sorted") }
}

pub fn wrong_formula(why: iceoff_calc::Why) -> String {
    use iceoff_calc::Why;
    match (why, is_chinese()) {
        (Why::Ends, true) => "公式還沒寫完",
        (Why::Ends, false) => "The formula isn’t finished",
        (Why::Bracket, true) => "少了一個括號",
        (Why::Bracket, false) => "A bracket is missing",
        (Why::Quote, true) => "文字後面少了一個引號 \"",
        (Why::Quote, false) => "A quotation mark \" is missing after the words",
        (Why::Odd, true) => "公式在這裡看不懂，看看有沒有多打或少打",
        (Why::Odd, false) => "The formula can’t be read here. Is something missing, or too much?",
    }
    .to_owned()
}

/// Rows or columns that are put in or taken out, in a menu.
pub fn put_rows(n: u32) -> String {
    if is_chinese() {
        format!("上面加 {n} 列")
    } else if n == 1 {
        "Add a row above".into()
    } else {
        format!("Add {n} rows above")
    }
}

pub fn put_columns(n: u32) -> String {
    if is_chinese() {
        format!("左邊加 {n} 欄")
    } else if n == 1 {
        "Add a column to the left".into()
    } else {
        format!("Add {n} columns to the left")
    }
}

pub fn take_rows(n: u32) -> String {
    if is_chinese() {
        format!("刪除 {n} 列")
    } else if n == 1 {
        "Delete the row".into()
    } else {
        format!("Delete {n} rows")
    }
}

pub fn take_columns(n: u32) -> String {
    if is_chinese() {
        format!("刪除 {n} 欄")
    } else if n == 1 {
        "Delete the column".into()
    } else {
        format!("Delete {n} columns")
    }
}

/// What is likely wrong with a cell, in a sentence, and what a button would do about it.
pub fn worry(w: &iceoff_calc::Worry, name: impl Fn(iceoff_calc::Id) -> String, shown: impl Fn(iceoff_calc::Id) -> String) -> (String, String) {
    use iceoff_calc::{Fault, Worry};
    let zh = is_chinese();
    let s = |z: &str, e: &str| if zh { z.to_owned() } else { e.to_owned() };
    match w {
        Worry::Words(n) => (
            s("這看起來是數字，可是被當成文字，合計不會算到它。", "This looks like a number but is kept as words, so sums leave it out."),
            if zh {
                if *n > 1 { format!("這一欄 {n} 格都改成數字") } else { "改成數字".into() }
            } else if *n > 1 {
                format!("Make all {n} numbers")
            } else {
                "Make it a number".into()
            },
        ),
        Worry::Unlike(f) => (
            if zh {
                format!("旁邊的都是 ={}，只有這一格不一樣。", f.text)
            } else {
                format!("Those around it are ={}, and only this one is not.", f.text)
            },
            s("改成跟旁邊一樣", "Make it like the others"),
        ),
        Worry::Typed(f) => (
            if zh {
                format!("旁邊都是算出來的，這一格是直接打的數字，前面的改了它不會跟著變。照旁邊的算法是 ={}。", f.text)
            } else {
                format!("Those around it are formulas, but this is a typed number that won’t follow. Like the others it would be ={}.", f.text)
            },
            s("換成公式", "Use the formula"),
        ),
        Worry::Unlisted(near) => (
            s("這個字不在選單裡。", "This isn’t in the list."),
            near.as_ref().map(|n| if zh { format!("改成「{n}」") } else { format!("Make it “{n}”") }).unwrap_or_default(),
        ),
        Worry::Short(a, _) => (if zh { format!("{a} 沒有加進去。") } else { format!("{a} isn’t included.") }, s("一起加", "Include it")),
        Worry::Fault { fault, from, odd, words } => {
            let why = match fault {
                Fault::Div0 => s("除以 0 或空白的格子，算不出來", "It divides by zero or by an empty cell"),
                Fault::Na => s("要找的東西找不到", "What it looks for isn’t there"),
                Fault::Name => match odd {
                    Some((o, _)) => {
                        if zh {
                            format!("不認得「{o}」")
                        } else {
                            format!("“{o}” isn’t known")
                        }
                    }
                    None => s("有一個名字不認得", "It has a name in it that isn’t known"),
                },
                Fault::Value => match words {
                    Some(id) => {
                        if zh {
                            format!("{} 裡是文字「{}」，不能拿來算", name(*id), shown(*id))
                        } else {
                            format!("{} has words in it, “{}”, which can’t be reckoned with", name(*id), shown(*id))
                        }
                    }
                    None => s("這樣的東西不能拿來算", "It can’t be reckoned with what it is given"),
                },
                Fault::Ref => s("它看的格子已經刪掉了", "The cells it looked at were deleted"),
                Fault::Num => s("數字太大，或是這樣算沒有答案", "The number is too large, or there is no answer"),
                Fault::Spill => s("結果有好幾格，旁邊的格子有東西，放不下", "The result needs several cells, and something is in the way"),
                Fault::Round => s("它要用到自己的結果，會一直繞圈", "It needs its own result, so it goes in circles"),
                Fault::Null => s("兩個範圍沒有重疊", "The two areas don’t meet"),
                Fault::Calc => s("沒有東西可以列出來", "There is nothing to list"),
            };
            let why = match from {
                Some(id) if zh => format!("問題出在 {}：{why}。", name(*id)),
                Some(id) => format!("It comes from {}: {why}.", name(*id)),
                None if zh => format!("{why}。"),
                None => format!("{why}."),
            };
            let does = match (fault, odd) {
                (Fault::Name, Some((_, Some(like)))) => {
                    if zh {
                        format!("改成 {like}")
                    } else {
                        format!("Use {like}")
                    }
                }
                (Fault::Na, _) => s("找不到時留空白", "Leave it empty then"),
                _ => s("算不出來時留空白", "Leave it empty then"),
            };
            (why, does)
        }
    }
}

/// What a chart of sums is called.
pub fn each(by: &str, of: &str) -> String {
    if is_chinese() { format!("每個{by}的{of}").replace("每個月份的", "每個月的") } else { format!("{of} by {}", by.to_lowercase()) }
}

pub fn a_month(year: Option<i32>, month: u32) -> String {
    match (year, is_chinese()) {
        (Some(y), _) => format!("{y}/{month}"),
        (None, true) => format!("{month} 月"),
        (None, false) => ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(month as usize - 1) % 12].to_owned(),
    }
}
