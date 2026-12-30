//! Styles of tables that every PowerPoint knows, and that a file refers to without saying what they are.

use std::sync::Arc;

use iceoff_slides::{Colour, Fill, Line, Mod, Slot, TableLook, Zone};

fn all(l: &Line, inside: bool) -> [Option<Line>; 6] {
    let i = inside.then(|| l.clone());
    [Some(l.clone()), Some(l.clone()), Some(l.clone()), Some(l.clone()), i.clone(), i]
}

/// White lines, a heavy first row, and rows in turns: what a table gets when nobody chooses.
fn medium(ink: Slot) -> TableLook {
    let white = Line::of(1., Slot::Light.into());
    let c: Colour = ink.into();
    let heavy = |edges| Zone { bold: Some(true), edges, fill: Some(Fill::Solid(c.clone())), ink: Some(Slot::Light.into()), ..Zone::default() };
    let thick = Line::of(3., Slot::Light.into());
    TableLook {
        columns: [Zone { fill: Some(Fill::Solid(c.clone().with(Mod::Tint, 0.4))), ..Zone::default() }, Zone::default()],
        first_column: heavy([const { None }; 6]),
        first_row: heavy([None, None, None, Some(thick.clone()), None, None]),
        last_column: heavy([const { None }; 6]),
        last_row: heavy([None, None, Some(thick), None, None, None]),
        rows: [Zone { fill: Some(Fill::Solid(c.clone().with(Mod::Tint, 0.4))), ..Zone::default() }, Zone::default()],
        whole: Zone { edges: all(&white, true), fill: Some(Fill::Solid(c.with(Mod::Tint, 0.2))), ink: Some(Slot::Dark.into()), ..Zone::default() },
        ..TableLook::default()
    }
}

/// Only lines, all alike.
fn grid() -> TableLook {
    TableLook {
        whole: Zone { edges: all(&Line::of(1., Slot::Text.into()), true), ink: Some(Slot::Text.into()), ..Zone::default() },
        ..TableLook::default()
    }
}

pub fn known(id: &str) -> Option<Arc<TableLook>> {
    Some(Arc::new(match id {
        "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}" => medium(Slot::Accent(0)),
        "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}" => medium(Slot::Accent(1)),
        "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}" => medium(Slot::Accent(2)),
        "{00A15C55-8517-42AA-B614-E9B94910E393}" => medium(Slot::Accent(3)),
        "{7DF18680-E054-41AD-8BC1-D1AEF772440D}" => medium(Slot::Accent(4)),
        "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}" => medium(Slot::Accent(5)),
        "{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}" => medium(Slot::Dark),
        "{5940675A-B579-460E-94D1-54222C63F5DA}" => grid(),
        _ => return None,
    }))
}
