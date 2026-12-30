use crate::{Op, Step, read, size_of};

fn record(kind: u16, rest: &[i16]) -> Vec<u8> {
    let mut made = (3 + rest.len() as u32).to_le_bytes().to_vec();
    made.extend(kind.to_le_bytes());
    rest.iter().for_each(|v| made.extend(v.to_le_bytes()));
    made
}

fn wmf(records: &[Vec<u8>]) -> Vec<u8> {
    let mut made = vec![1, 0, 9, 0, 0, 3];
    made.resize(18, 0);
    records.iter().for_each(|r| made.extend(r));
    made.extend(record(0, &[]));
    made
}

/// A window, a red brush, and with it a triangle.
fn triangle() -> Vec<u8> {
    wmf(&[
        record(0x20b, &[0, 0]),
        record(0x20c, &[1000, 2000]),
        record(0x2fc, &[0, 0x00ff, 0, 0]),
        record(0x12d, &[0]),
        record(0x324, &[3, 0, 0, 2000, 0, 1000, 1000]),
    ])
}

#[test]
fn a_brush_fills_and_a_pen_draws() {
    let d = read(&triangle()).expect("a drawing");
    assert_eq!(d.frame, [0., 0., 2000., 1000.]);
    assert_eq!(size_of(&triangle()), Some((100., 50.)));
    let Op::Fill { steps, ink, .. } = &d.ops[0] else { panic!("{:?}", d.ops) };
    assert_eq!(*ink, [255, 0, 0]);
    assert_eq!(steps[..], [Step::Go(0., 0.), Step::Line(2000., 0.), Step::Line(1000., 1000.), Step::Close]);
    assert!(matches!(&d.ops[1], Op::Line { ink: [0, 0, 0], .. }));
}

#[test]
fn greek_letters_come_from_the_typeface_of_signs() {
    let mut font = vec![-200, 0, 0, 0, 400, 0, 0x0200, 0, 0];
    font.extend([0x7953, 0x626d, 0x6c6f, 0]);
    let text = record(0xa32, &[500, 100, 2, 0, 0x6153]);
    let d = read(&wmf(&[record(0x20c, &[1000, 1000]), record(0x2fb, &font), record(0x12d, &[0]), text])).expect("a drawing");
    let Some(Op::Words(w)) = d.ops.first() else { panic!("{:?}", d.ops) };
    assert_eq!((w.text.as_str(), w.font.as_str(), w.size), ("Σα", "Symbol", 200.));
}

#[test]
fn a_file_that_ends_too_soon_or_lies_does_no_harm() {
    let whole = triangle();
    for n in 0..whole.len() {
        let _ = read(&whole[..n]);
    }
    for i in 18..whole.len() {
        for v in [0, 0x7f, 0xff] {
            let mut broken = whole.clone();
            broken[i] = v;
            let _ = read(&broken);
        }
    }
    let mut emf = vec![0u8; 200];
    emf[0] = 1;
    emf[4] = 108;
    emf[40..44].copy_from_slice(b" EMF");
    emf[24..40].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 100, 0, 0, 0, 100, 0, 0, 0]);
    emf[72] = 10;
    emf[76] = 10;
    emf[80] = 10;
    emf[84] = 10;
    for kind in 0..=122u8 {
        for v in [0, 1, 0xff] {
            let mut one = emf.clone();
            one[108] = kind;
            one[112] = 92;
            one[116..].fill(v);
            let _ = read(&one);
        }
    }
}
