//! Purpose: a person writes, changes their mind, and gets back what they had.

use iceoff_doc::{Block, Editor, Line, Look, Para, Place, Reach, Rich, Role, Table, Trait};

fn para(role: Role, text: &str) -> Block {
    Block::para(role, text)
}

fn text(e: &Editor) -> Vec<String> {
    e.blocks().iter().map(|b| (0..b.slots()).map(|s| b.words(s).text().to_owned()).collect::<Vec<_>>().join("|")).collect()
}

fn typed(e: &mut Editor, words: &str) {
    for c in words.chars() {
        e.insert(&c.to_string());
    }
}

/// Scenario: words typed letter by letter are taken back a word at a time, and come again.
#[test]
fn typing_is_taken_back_by_words() {
    let mut e = Editor::new(vec![]);
    typed(&mut e, "Ice floats");
    assert_eq!(text(&e), ["Ice floats"]);
    e.undo();
    assert_eq!(text(&e), ["Ice "]);
    e.undo();
    assert_eq!(text(&e), [""]);
    assert!(!e.can_undo());
    e.redo();
    e.redo();
    assert_eq!((text(&e), e.head()), (vec!["Ice floats".to_owned()], Place::new(0, 0, 10)));
}

/// Scenario: a heading, then what it is about, then a list that ends with an empty point.
#[test]
fn enter_goes_on_as_a_person_expects() {
    let mut e = Editor::new(vec![para(Role::Heading(1), "")]);
    typed(&mut e, "Winter");
    e.enter();
    typed(&mut e, "- one");
    e.enter();
    typed(&mut e, "two");
    e.tab(false);
    e.enter();
    e.enter();
    e.enter();
    typed(&mut e, "after");
    let roles: Vec<_> = e.blocks().iter().map(|b| b.as_para().map(|p| (p.role, p.depth))).collect();
    assert_eq!(text(&e), ["Winter", "one", "two", "after"]);
    assert_eq!(roles, [Some((Role::Heading(1), 0)), Some((Role::Bullet, 0)), Some((Role::Bullet, 1)), Some((Role::Body, 0))]);
}

/// Scenario: Enter before a heading's first letter moves the heading down; in the middle of a line it cuts it in two.
#[test]
fn enter_before_a_heading_makes_room_above_it() {
    let mut e = Editor::new(vec![para(Role::Heading(2), "Title")]);
    e.enter();
    assert_eq!(e.blocks()[0].as_para().map(|p| p.role), Some(Role::Body));
    assert_eq!(e.blocks()[1].as_para().map(|p| p.role), Some(Role::Heading(2)));
}

/// Scenario: "# " was meant as it was typed. One undo gives the sign back.
#[test]
fn a_sign_turned_into_a_heading_can_be_had_back() {
    let mut e = Editor::new(vec![]);
    typed(&mut e, "# ");
    assert_eq!((e.role(), text(&e)), (Some(Role::Heading(1)), vec![String::new()]));
    e.undo();
    assert_eq!((e.role(), text(&e)), (Some(Role::Body), vec!["# ".to_owned()]));
}

/// Scenario: letters that are several signs to a computer go as one, and Han letters one by one.
#[test]
fn backspace_takes_a_whole_letter() {
    let mut e = Editor::new(vec![para(Role::Body, "水👨‍👩‍👧é")]);
    e.go(e.end(), false);
    e.erase(false, Reach::Letter);
    assert_eq!(text(&e), ["水👨‍👩‍👧"]);
    e.erase(false, Reach::Letter);
    assert_eq!(text(&e), ["水"]);
}

/// Scenario: from the middle of one paragraph to the middle of a later one, over a table between them.
#[test]
fn what_is_selected_goes_and_comes_back() {
    let mut e = Editor::new(vec![para(Role::Heading(1), "Ice floats"), Block::Table(Table::new(2, 2)), para(Role::Body, "because it is light")]);
    e.select(Place::new(0, 0, 4), Place::new(2, 0, 8));
    e.insert("x");
    assert_eq!(text(&e), ["Ice xit is light"]);
    assert_eq!(e.role(), Some(Role::Heading(1)));
    e.undo();
    e.undo();
    assert_eq!(text(&e), ["Ice floats", "|||", "because it is light"]);
    assert_eq!(e.selection().ends(), (Place::new(0, 0, 4), Place::new(2, 0, 8)));
}

/// Scenario: a double press on a Chinese word takes the word, and the word keys go by words too.
#[test]
fn chinese_words_are_words() {
    let words = Rich::plain("冬天的湖面 freezes slowly");
    let word = |at: usize| &words.text()[words.word_at(at)];
    assert_eq!((word(0), word(3), word(6), word(17)), ("冬天", "冬天", "的", "freezes"));
    assert_eq!((words.word_after(0), words.word_before(6), words.word_before(words.len())), (6, 0, 24));
}

/// Scenario: bold on with nothing selected, a word typed, bold off, another typed.
#[test]
fn a_look_chosen_first_is_the_look_of_what_is_typed() {
    let mut e = Editor::new(vec![]);
    typed(&mut e, "a ");
    e.toggle(Trait::Bold);
    typed(&mut e, "bold");
    e.toggle(Trait::Bold);
    typed(&mut e, " c");
    let runs: Vec<_> = e.words().runs().iter().map(|r| (r.len, r.look.bold)).collect();
    assert_eq!(runs, [(2, false), (4, true), (2, false)]);
}

/// Scenario: bold over a selection with some bold in it makes all of it bold, and pressed again none.
#[test]
fn a_look_over_a_selection_goes_on_then_off() {
    let mut words = Rich::plain("one two");
    words.change(0..3, |l| l.bold = true);
    let mut e = Editor::new(vec![Block::Para(Para { words, ..Para::default() }), para(Role::Body, "three")]);
    e.select_all();
    assert!(!e.look().bold);
    e.toggle(Trait::Bold);
    assert!(e.look().bold);
    e.toggle(Trait::Bold);
    assert!(e.blocks().iter().all(|b| b.words(0).runs().iter().all(|r| r.look == Look::default())));
}

/// Scenario: an input method shows sounds, then a word to choose, then gives the word. One undo takes the word back.
#[test]
fn an_input_method_leaves_only_what_it_came_to() {
    let mut e = Editor::new(vec![para(Role::Body, "冬天的")]);
    e.go(e.end(), false);
    e.make("ㄅ", 3);
    e.make("ㄅㄧㄥ", 9);
    assert_eq!((text(&e), e.making()), (vec!["冬天的ㄅㄧㄥ".to_owned()], Some(9..18)));
    e.unmake();
    e.insert("冰");
    assert_eq!((text(&e), e.making()), (vec!["冬天的冰".to_owned()], None));
    e.undo();
    assert_eq!(text(&e), ["冬天的"]);
}

/// Scenario: the input method is given up on halfway, and then the person goes on elsewhere.
#[test]
fn an_input_method_given_up_leaves_nothing_or_what_it_showed() {
    let mut e = Editor::new(vec![para(Role::Body, "ab")]);
    e.go(Place::new(0, 0, 1), false);
    e.make("ㄅ", 3);
    e.make("", 0);
    assert_eq!((text(&e), e.can_undo()), (vec!["ab".to_owned()], false));
    e.make("ni", 2);
    e.enter();
    assert_eq!(text(&e), ["ani", "b"]);
}

/// Scenario: a table filled with Tab grows by a row at its end; Enter goes down, and out of it below.
#[test]
fn a_table_is_filled_from_the_keyboard() {
    let mut e = Editor::new(vec![]);
    e.put(Block::Table(Table::new(1, 2)));
    typed(&mut e, "a");
    e.tab(false);
    typed(&mut e, "b");
    e.tab(false);
    typed(&mut e, "c");
    assert_eq!(text(&e), ["a|b|c|", ""]);
    e.enter();
    assert_eq!(e.head(), Place::new(1, 0, 0));
    e.add_line(0, Line::Column, 1);
    assert_eq!(text(&e), ["a||b|c||", ""]);
    e.remove_line(0, Line::Row, 0);
    assert_eq!(text(&e), ["c||", ""]);
    let widths: f32 = e.blocks()[0].as_table().unwrap().widths.iter().sum();
    assert!((widths - 1.).abs() < 1e-4);
}

/// Scenario: cells are copied from one place of a table to another, and lines with tabs come in as a table.
#[test]
fn cells_go_where_cells_are() {
    let mut e = Editor::new(vec![]);
    e.insert("Month\tSold\nMay\t120\nJune\t180\n");
    let table = e.blocks()[0].as_table().unwrap().clone();
    assert_eq!((table.rows.len(), table.is_figures(0), table.is_figures(1)), (3, false, true));
    e.select(Place::new(0, 2, 0), Place::new(0, 3, 0));
    let cells = e.copy();
    e.go(Place::new(0, 4, 0), false);
    e.paste(cells);
    assert_eq!(text(&e)[0], "Month|Sold|May|120|May|120");
}

/// Scenario: two paragraphs are pasted into the middle of a line.
#[test]
fn pasted_paragraphs_open_the_line() {
    let mut e = Editor::new(vec![para(Role::Bullet, "leftright")]);
    e.go(Place::new(0, 0, 4), false);
    e.insert("one\ntwo");
    assert_eq!(text(&e), ["leftone", "tworight"]);
    assert_eq!(e.head(), Place::new(1, 0, 3));
}

/// Scenario: a line is moved down past the next and back up; the caret goes with it.
#[test]
fn a_line_is_moved_with_the_caret() {
    let mut e = Editor::new(vec![para(Role::Body, "a"), para(Role::Body, "b"), para(Role::Body, "c")]);
    e.go(Place::new(0, 0, 1), false);
    e.shift(true);
    assert_eq!((text(&e).concat(), e.head()), ("bac".to_owned(), Place::new(1, 0, 1)));
    e.shift(false);
    e.shift(false);
    assert_eq!(text(&e).concat(), "abc");
}

/// Scenario: a heading is dragged past the next one, and takes along what stands under it.
#[test]
fn a_heading_takes_its_section_along() {
    let mut e = Editor::new(vec![
        para(Role::Heading(1), "A"),
        para(Role::Body, "a"),
        para(Role::Heading(2), "A2"),
        para(Role::Heading(1), "B"),
        para(Role::Body, "b"),
    ]);
    assert_eq!((e.section(0), e.section(2), e.section(4)), (0..3, 2..3, 4..5));
    let places = |block| (0..=5).filter(|to| e.may_stand(block, *to)).collect::<Vec<_>>();
    assert_eq!((places(0), places(2), places(1)), (vec![0, 3, 5], vec![0, 2, 3, 5], vec![0, 1, 2, 3, 4, 5]));
    e.go(Place::new(1, 0, 1), false);
    e.carry(0..3, 5);
    assert_eq!((text(&e).join(" "), e.head()), ("B b A a A2".to_owned(), Place::new(3, 0, 1)));
    e.carry(2..5, 0);
    assert_eq!(text(&e).join(" "), "A a A2 B b");
    e.undo();
    e.undo();
    assert_eq!(text(&e).join(" "), "A a A2 B b");
}

/// Scenario: words are dragged further on in their line, back to an earlier one, and one undo puts them back.
#[test]
fn words_are_dragged_elsewhere() {
    let mut e = Editor::new(vec![para(Role::Body, "one two three"), para(Role::Body, "four")]);
    e.select(Place::new(0, 0, 0), Place::new(0, 0, 4));
    e.move_selected(Place::new(0, 0, 8));
    assert_eq!((text(&e), e.head()), (vec!["two one three".to_owned(), "four".to_owned()], Place::new(0, 0, 8)));
    e.undo();
    assert_eq!(text(&e), ["one two three", "four"]);
    e.redo();
    assert_eq!(text(&e), ["two one three", "four"]);
    e.select(Place::new(1, 0, 0), Place::new(1, 0, 4));
    e.move_selected(Place::new(0, 0, 0));
    assert_eq!(text(&e)[0], "fourtwo one three");
}

/// Scenario: everything a person could press, in no order. The caret is always somewhere, and undo leads all the way back.
#[test]
fn nothing_pressed_in_any_order_breaks_it() {
    let mut seed = 7_u64;
    let mut next = move |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for _ in 0..60 {
        let first = vec![para(Role::Title, "冬天的水"), para(Role::Bullet, "point 一"), Block::Table(Table::new(2, 3)), para(Role::Body, "end")];
        let mut e = Editor::new(first.clone());
        for _ in 0..400 {
            let some = |e: &Editor, n: &mut dyn FnMut(u64) -> u64| {
                let block = n(e.blocks().len() as u64) as usize;
                let slot = n(e.blocks()[block].slots() as u64) as usize;
                let words = e.blocks()[block].words(slot);
                let at =
                    words.text().char_indices().map(|c| c.0).chain([words.len()]).nth(n(words.text().chars().count() as u64 + 1) as usize).unwrap();
                Place::new(block, slot, at)
            };
            match next(26) {
                0..4 => e.insert(["水", "a", " ", "x\ny", "- ", "é"][next(6) as usize]),
                4 | 5 => e.enter(),
                6 => e.erase(false, Reach::Letter),
                7 => e.erase(true, Reach::Letter),
                8 => e.erase(false, Reach::Word),
                9 => {
                    e.tab(next(2) == 0);
                }
                10 | 11 => {
                    let (a, b) = (some(&e, &mut next), some(&e, &mut next));
                    e.select(a, b);
                }
                12 | 13 => {
                    let to = some(&e, &mut next);
                    e.go(to, false);
                }
                14 => e.toggle(Trait::Italic),
                15 => e.set_role([Role::Heading(2), Role::Bullet, Role::Task(false)][next(3) as usize]),
                16 => e.make("ㄅㄧ", 3),
                17 => e.unmake(),
                18 => {
                    let cut = e.copy();
                    let to = some(&e, &mut next);
                    e.go(to, false);
                    e.paste(cut);
                }
                19 => e.put(Block::Table(Table::new(1, 2))),
                20 => e.shift(next(2) == 0),
                21 => {
                    let b = e.head().block;
                    if e.blocks()[b].as_table().is_some() {
                        e.remove_line(b, if next(2) == 0 { Line::Row } else { Line::Column }, 0);
                    }
                }
                24 => {
                    let to = some(&e, &mut next);
                    e.move_selected(to);
                }
                25 => {
                    let n = e.blocks().len();
                    let (b, to) = (next(n as u64) as usize, next(n as u64 + 1) as usize);
                    e.carry(e.section(b), to);
                }
                22 => e.undo(),
                _ => e.redo(),
            }
            let (a, b) = e.selection().ends();
            for p in [a, b] {
                assert!(e.words_at(p).text().is_char_boundary(p.at));
            }
            let _ = (e.look(), e.role(), e.copy());
        }
        while e.can_undo() {
            e.undo();
        }
        assert_eq!(e.blocks().iter().map(|b| (**b).clone()).collect::<Vec<_>>(), first);
    }
}
