//! Colours that are said by what they are for, and what they are in the end.

/// Red, green, blue, and how much of what is behind it a colour covers, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Ink {
    pub const BLACK: Self = Self { r: 0., g: 0., b: 0., a: 1. };
    pub const WHITE: Self = Self { r: 1., g: 1., b: 1., a: 1. };

    pub fn of([r, g, b]: [u8; 3]) -> Self {
        let one = |c| f32::from(c) / 255.;
        Self { r: one(r), g: one(g), b: one(b), a: 1. }
    }

    pub fn bytes(self) -> [u8; 3] {
        [self.r, self.g, self.b].map(|c| (c.clamp(0., 1.) * 255.).round() as u8)
    }

    /// How light it looks, from 0 to 1.
    pub fn light(self) -> f32 {
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// How well it can be told from another one: 21 at the most, 1 for the same.
    pub fn against(self, o: Self) -> f32 {
        let (a, b) = (self.light(), o.light());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// So much of the way to another one.
    pub fn to(self, o: Self, part: f32) -> Self {
        let one = |a: f32, b: f32| a + (b - a) * part;
        Self { r: one(self.r, o.r), g: one(self.g, o.g), b: one(self.b, o.b), a: one(self.a, o.a) }
    }

    pub fn thin(self, a: f32) -> Self {
        Self { a: self.a * a, ..self }
    }

    /// Its hue, how strong it is, and how light, each from 0 to 1.
    pub fn hsl(self) -> [f32; 3] {
        let (most, least) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let l = f32::midpoint(most, least);
        let d = most - least;
        if d < 1e-6 {
            return [0., 0., l];
        }
        let s = if l > 0.5 { d / (2. - most - least) } else { d / (most + least) };
        let h = if most == self.r {
            (self.g - self.b) / d + if self.g < self.b { 6. } else { 0. }
        } else if most == self.g {
            (self.b - self.r) / d + 2.
        } else {
            (self.r - self.g) / d + 4.
        };
        [h / 6., s, l]
    }

    pub fn from_hsl([h, s, l]: [f32; 3], a: f32) -> Self {
        let (s, l) = (s.clamp(0., 1.), l.clamp(0., 1.));
        let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
        let p = 2. * l - q;
        let one = |t: f32| {
            let t = t.rem_euclid(1.);
            if t < 1. / 6. {
                p + (q - p) * 6. * t
            } else if t < 0.5 {
                q
            } else if t < 2. / 3. {
                p + (q - p) * (2. / 3. - t) * 6.
            } else {
                p
            }
        };
        Self { r: one(h + 1. / 3.), g: one(h), b: one(h - 1. / 3.), a }
    }
}

fn linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn curved(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1. / 2.4) - 0.055 }
}

/// What a colour is for. The theme says which one that is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// Words on the ground, and the ground: what a page makes of dark and light.
    Text,
    Ground,
    Text2,
    Ground2,
    /// The theme's own dark and light ones, whatever the page makes of them.
    Dark,
    Light,
    Dark2,
    Light2,
    Accent(u8),
    Link,
    Seen,
    /// Whatever the one who uses a style says.
    Given,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Base {
    Own([u8; 3]),
    Slot(Slot),
}

/// What is done to a colour, one after the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mod {
    Tint,
    Shade,
    Alpha,
    AlphaMod,
    AlphaOff,
    Hue,
    HueMod,
    HueOff,
    Sat,
    SatMod,
    SatOff,
    Lum,
    LumMod,
    LumOff,
    Gray,
    Other,
    Inverse,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Colour {
    pub base: Base,
    pub mods: Vec<(Mod, f32)>,
}

impl From<Slot> for Colour {
    fn from(s: Slot) -> Self {
        Self { base: Base::Slot(s), mods: vec![] }
    }
}

impl From<[u8; 3]> for Colour {
    fn from(c: [u8; 3]) -> Self {
        Self { base: Base::Own(c), mods: vec![] }
    }
}

impl Colour {
    pub fn accent(n: u8) -> Self {
        Slot::Accent(n).into()
    }

    #[must_use]
    pub fn with(mut self, m: Mod, by: f32) -> Self {
        self.mods.push((m, by));
        self
    }

    /// Lighter by so much of the way to white.
    #[must_use]
    pub fn lighter(self, part: f32) -> Self {
        self.with(Mod::LumMod, 1. - part).with(Mod::LumOff, part)
    }

    #[must_use]
    pub fn darker(self, part: f32) -> Self {
        self.with(Mod::LumMod, 1. - part)
    }

    /// The same, where a style has left the colour open.
    pub fn given(&self, given: Option<&Colour>) -> Self {
        match (self.base, given) {
            (Base::Slot(Slot::Given), Some(g)) => Self { base: g.base, mods: g.mods.iter().chain(&self.mods).copied().collect() },
            _ => self.clone(),
        }
    }

    pub fn ink(&self, p: &Palette) -> Ink {
        let mut c = match self.base {
            Base::Own(c) => Ink::of(c),
            Base::Slot(s) => p.get(s),
        };
        for &(m, v) in &self.mods {
            let hsl = |f: &dyn Fn(&mut [f32; 3])| {
                let mut h = c.hsl();
                f(&mut h);
                Ink::from_hsl(h, c.a)
            };
            c = match m {
                Mod::Tint => {
                    let one = |c: f32| curved(linear(c) * v + 1. - v);
                    Ink { r: one(c.r), g: one(c.g), b: one(c.b), a: c.a }
                }
                Mod::Shade => {
                    let one = |c: f32| curved(linear(c) * v);
                    Ink { r: one(c.r), g: one(c.g), b: one(c.b), a: c.a }
                }
                Mod::Alpha => Ink { a: v, ..c },
                Mod::AlphaMod => Ink { a: (c.a * v).clamp(0., 1.), ..c },
                Mod::AlphaOff => Ink { a: (c.a + v).clamp(0., 1.), ..c },
                Mod::Hue => hsl(&|h| h[0] = v),
                Mod::HueMod => hsl(&|h| h[0] *= v),
                Mod::HueOff => hsl(&|h| h[0] += v),
                Mod::Sat => hsl(&|h| h[1] = v),
                Mod::SatMod => hsl(&|h| h[1] *= v),
                Mod::SatOff => hsl(&|h| h[1] += v),
                Mod::Lum => hsl(&|h| h[2] = v),
                Mod::LumMod => hsl(&|h| h[2] *= v),
                Mod::LumOff => hsl(&|h| h[2] += v),
                Mod::Gray => {
                    let g = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
                    Ink { r: g, g, b: g, a: c.a }
                }
                Mod::Other => hsl(&|h| h[0] += 0.5),
                Mod::Inverse => Ink { r: 1. - c.r, g: 1. - c.g, b: 1. - c.b, a: c.a },
            };
        }
        c
    }
}

/// The twelve colours of a theme, and what a page makes of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Dark, light, dark, light, six accents, links, and links that were followed.
    pub own: [[u8; 3]; 12],
    /// Which of them are words, ground, words and ground: 0, 1, 2 and 3 where nobody said otherwise.
    pub map: [u8; 4],
}

impl Default for Palette {
    fn default() -> Self {
        let own = [
            [0, 0, 0],
            [255, 255, 255],
            [0x44, 0x54, 0x6a],
            [0xe7, 0xe6, 0xe6],
            [0x44, 0x72, 0xc4],
            [0xed, 0x7d, 0x31],
            [0xa5, 0xa5, 0xa5],
            [0xff, 0xc0, 0],
            [0x5b, 0x9b, 0xd5],
            [0x70, 0xad, 0x47],
            [0x05, 0x63, 0xc1],
            [0x95, 0x4f, 0x72],
        ];
        Self { map: [0, 1, 2, 3], own }
    }
}

impl Palette {
    pub fn get(&self, s: Slot) -> Ink {
        let i = match s {
            Slot::Text => self.map[0],
            Slot::Ground => self.map[1],
            Slot::Text2 => self.map[2],
            Slot::Ground2 => self.map[3],
            Slot::Dark | Slot::Given => 0,
            Slot::Light => 1,
            Slot::Dark2 => 2,
            Slot::Light2 => 3,
            Slot::Accent(n) => 4 + n.min(5),
            Slot::Link => 10,
            Slot::Seen => 11,
        };
        Ink::of(self.own[usize::from(i).min(11)])
    }
}
