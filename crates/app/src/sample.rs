//! The document iceoff opens with the first time: one worth reading, with one of everything in it.

use std::sync::Arc;

use iceoff_doc::{Block, Marker, Para, Picture, Rich, Role, Table};

use crate::words::is_chinese;

const LAKE: &[u8] = include_bytes!("../../../assets/sample/lake.png");

/// Words with `*bold*`, `_stressed_` and `=marked=` in them.
fn rich(text: &str) -> Rich {
    let mut made = Rich::default();
    let mut look = iceoff_doc::Look::default();
    let mut from = 0;
    for (i, c) in text.char_indices() {
        if !matches!(c, '*' | '_' | '=') {
            continue;
        }
        made.push(&Rich::with(&text[from..i], look.clone()));
        match c {
            '*' => look.bold = !look.bold,
            '_' => look.italic = !look.italic,
            _ => look.marker = if look.marker.is_some() { None } else { Some(Marker::Yellow) },
        }
        from = i + 1;
    }
    made.push(&Rich::with(&text[from..], look));
    made
}

fn p(role: Role, text: &str) -> Block {
    Block::Para(Para { depth: 0, role, words: rich(text) })
}

fn deeper(text: &str) -> Block {
    Block::Para(Para { depth: 1, role: Role::Bullet, words: rich(text) })
}

fn table(rows: &[[&str; 4]], widths: [f32; 4]) -> Block {
    Block::Table(Table { head: true, rows: rows.iter().map(|r| r.iter().map(|c| rich(c)).collect()).collect(), widths: widths.to_vec() })
}

fn lake(caption: &str) -> Block {
    Block::Picture(Picture { caption: rich(caption), file: Arc::new(LAKE.to_vec()), share: 1., size: (1600, 800) })
}

pub fn blocks() -> Vec<Block> {
    use Role::{Body, Bullet, Heading, Number, Quote, Task, Title};
    if is_chinese() {
        vec![
            p(Title, "冬天的湖，為什麼不會一路結到底"),
            p(
                Body,
                "入冬以後，北方的湖面先是起霧，接著在某個無風的夜裡，悄悄蓋上一層冰。站在岸邊看，整座湖像是凍住了。可是鑿開一個洞，底下仍然是水，魚也還在游。",
            ),
            p(
                Body,
                "原因藏在水的一個怪脾氣裡：*大多數東西愈冷愈重，水卻不是。*它在大約 4 °C 時最重，再冷下去反而變輕，結成冰以後又更輕，於是冰只能浮在上面。",
            ),
            lake("冰在上，4 °C 的水在底，魚待在最暖的那一層。"),
            p(Heading(1), "湖是從上面開始結冰的"),
            p(Body, "秋天，湖面的水先變冷、變重，往下沉，底下較暖的水升上來補位。這樣上下翻動，直到整座湖都降到 4 °C 左右。"),
            p(Body, "再往下降，事情就反過來了。表面的水比 4 °C 還冷，卻比較輕，_不再下沉_。冷空氣只能一直帶走最上面那一層的熱，直到它結成冰。"),
            p(Quote, "冰是湖的被子。它愈厚，底下的水就冷得愈慢。"),
            p(Heading(2), "同樣一公升，重量差多少"),
            table(
                &[
                    ["狀態", "溫度（°C）", "一公升的重量（公克）", "和最重時相比"],
                    ["冰", "0", "916.7", "−8.3%"],
                    ["水", "0", "999.8", "−0.01%"],
                    ["水", "4", "1,000.0", "最重"],
                    ["水", "20", "998.2", "−0.18%"],
                ],
                [0.2, 0.22, 0.32, 0.26],
            ),
            p(Body, "只差百分之八，就決定了誰在上、誰在下。所以冰塊浮在杯子裡時，大約有=十分之九泡在水面下=。"),
            p(Heading(1), "如果冰會沉"),
            p(Body, "想像一下相反的世界。湖面一結冰就沉到底，新的水露出來，再結冰，再沉下去。幾個冬天之後："),
            p(Bullet, "湖會從底部往上，整個凍成一塊；"),
            p(Bullet, "夏天的陽光照不到深處，底下的冰終年不化；"),
            deeper("淺一點的湖也許還能融開，"),
            deeper("深一點的就再也沒有機會了；"),
            p(Bullet, "魚、水草和躲在泥裡過冬的青蛙，都沒有地方可去。"),
            p(Heading(1), "自己在家試試看"),
            p(Number, "拿一個透明的杯子，裝八分滿的冷水。"),
            p(Number, "放一塊冰，等它停下來，在杯子外面畫出水面的高度。"),
            p(Number, "等冰全部融化，再看一次水面。它幾乎沒有動。"),
            p(Heading(2), "出門前"),
            p(Task(true), "查過這週的氣溫"),
            p(Task(true), "帶保溫瓶和手套"),
            p(Task(false), "問湖邊的人，哪裡的冰夠厚，可以走上去"),
            p(Body, "沒有人能替你保證的冰，就在岸上看。"),
        ]
    } else {
        vec![
            p(Title, "Why a lake never freezes all the way down"),
            p(
                Body,
                "Early in winter the water steams. Then, one still night, a skin of ice closes over it. From the shore the whole lake looks frozen. Cut a hole, though, and there is water underneath, with fish still swimming in it.",
            ),
            p(
                Body,
                "The reason is an odd habit of water: *most things get heavier as they cool, and water does not.* It is heaviest at about 4 °C. Colder than that it grows lighter again, and as ice it is lighter still, so ice can only float.",
            ),
            lake("Ice on top, water at 4 °C at the bottom, and the fish where it is warmest."),
            p(Heading(1), "A lake freezes from the top"),
            p(
                Body,
                "In autumn the water at the surface cools, gets heavier and sinks, and warmer water rises to take its place. The lake turns over like this until all of it is at about 4 °C.",
            ),
            p(
                Body,
                "Then it goes the other way. Water at the top gets colder than 4 °C but lighter, and it _stays where it is_. The cold air keeps taking heat from that one layer until it turns to ice.",
            ),
            p(Quote, "Ice is the lake’s blanket. The thicker it gets, the slower the water below it cools."),
            p(Heading(2), "What a litre weighs"),
            table(
                &[
                    ["", "Temperature (°C)", "Weight (g)", "Next to the heaviest"],
                    ["Ice", "0", "916.7", "−8.3%"],
                    ["Water", "0", "999.8", "−0.01%"],
                    ["Water", "4", "1,000.0", "Heaviest"],
                    ["Water", "20", "998.2", "−0.18%"],
                ],
                [0.2, 0.25, 0.25, 0.3],
            ),
            p(Body, "Eight per cent settles which goes on top. It is also why an ice cube floats with =about nine tenths of it under water=."),
            p(Heading(1), "If ice sank"),
            p(Body, "Picture it the other way round. Ice forms, sinks, and leaves new water to freeze. After a few winters:"),
            p(Bullet, "the lake would freeze solid, from the bottom up;"),
            p(Bullet, "summer sun would never reach the deep ice;"),
            deeper("a shallow lake might still thaw,"),
            deeper("a deep one never would;"),
            p(Bullet, "fish, weeds and the frogs asleep in the mud would have nowhere to go."),
            p(Heading(1), "Try it at home"),
            p(Number, "Fill a clear glass most of the way with cold water."),
            p(Number, "Add an ice cube, let it settle, and mark the water’s height on the glass."),
            p(Number, "Wait until the ice has melted and look again. The water has hardly moved."),
            p(Heading(2), "Before you go out"),
            p(Task(true), "Check this week’s temperatures"),
            p(Task(true), "Pack a flask and gloves"),
            p(Task(false), "Ask someone who lives there where the ice is thick enough to walk on"),
            p(Body, "If nobody can promise you the ice will hold, watch from the shore."),
        ]
    }
}
