//! Formulas as Excel writes them into a file, which is not quite how people see them.

use std::fmt::Write;

/// Functions that came after 2007. In files they have a mark before their name, so that an old Excel knows what it does not know.
const LATER: &str = "ACOT ACOTH AGGREGATE ARABIC ARRAYTOTEXT BASE BETA.DIST BETA.INV BINOM.DIST BINOM.DIST.RANGE BINOM.INV BITAND BITLSHIFT \
BITOR BITRSHIFT BITXOR BYCOL BYROW CEILING.MATH CEILING.PRECISE CHISQ.DIST CHISQ.DIST.RT CHISQ.INV CHISQ.INV.RT CHISQ.TEST CHOOSECOLS \
CHOOSEROWS COMBINA CONCAT CONFIDENCE.NORM CONFIDENCE.T COT COTH COVARIANCE.P COVARIANCE.S CSC CSCH DAYS DECIMAL DROP ENCODEURL \
ERF.PRECISE ERFC.PRECISE EXPAND EXPON.DIST F.DIST F.DIST.RT F.INV F.INV.RT F.TEST FIELDVALUE FILTERXML FLOOR.MATH FLOOR.PRECISE \
FORECAST.ETS FORECAST.ETS.CONFINT FORECAST.ETS.SEASONALITY FORECAST.ETS.STAT FORECAST.LINEAR FORMULATEXT GAMMA GAMMA.DIST GAMMA.INV \
GAMMALN.PRECISE GAUSS GROUPBY HSTACK HYPGEOM.DIST IFNA IFS IMAGE IMCOSH IMCOT IMCSC IMCSCH IMSEC IMSECH IMSINH IMTAN ISFORMULA \
ISOMITTED ISOWEEKNUM LAMBDA LET LOGNORM.DIST LOGNORM.INV MAKEARRAY MAP MAXIFS MINIFS MODE.MULT MODE.SNGL MUNIT NEGBINOM.DIST \
NORM.DIST NORM.INV NORM.S.DIST NORM.S.INV NUMBERVALUE PDURATION PERCENTILE.EXC PERCENTILE.INC PERCENTOF PERCENTRANK.EXC \
PERCENTRANK.INC PERMUTATIONA PHI PIVOTBY POISSON.DIST QUARTILE.EXC QUARTILE.INC QUERYSTRING RANDARRAY RANK.AVG RANK.EQ REDUCE \
REGEXEXTRACT REGEXREPLACE REGEXTEST RRI SCAN SEC SECH SEQUENCE SHEET SHEETS SINGLE SKEW.P SORTBY STDEV.P STDEV.S STOCKHISTORY SWITCH \
T.DIST T.DIST.2T T.DIST.RT T.INV T.INV.2T T.TEST TAKE TEXTAFTER TEXTBEFORE TEXTJOIN TEXTSPLIT TOCOL TOROW TRANSLATE TRIMRANGE UNICHAR \
UNICODE UNIQUE VALUETOTEXT VAR.P VAR.S VSTACK WEBSERVICE WEIBULL.DIST WRAPCOLS WRAPROWS XLOOKUP XMATCH XOR Z.TEST";

/// Two of them have a longer mark.
const OF_SHEETS: &str = "FILTER SORT";

fn has(all: &str, name: &str) -> bool {
    all.split(' ').any(|n| n.eq_ignore_ascii_case(name))
}

/// Pieces of a formula: words that may name something, and all between them. What stands in quotation marks is between them.
fn pieces(text: &str) -> Vec<(bool, &str)> {
    let mut made = vec![];
    let is_letter = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\');
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let (is_word, len) = if c == '"' || c == '\'' {
            // Two in a row are one of them, and the piece begins anew right after, which comes to the same.
            (false, rest[1..].find(c).map_or(rest.len(), |i| i + 2))
        } else if is_letter(c) {
            (true, rest.find(|c| !is_letter(c)).unwrap_or(rest.len()))
        } else {
            (false, rest.find(|c| is_letter(c) || matches!(c, '"' | '\'')).unwrap_or(rest.len()))
        };
        made.push((is_word, &rest[..len]));
        at += len;
    }
    made
}

/// As a person sees it.
pub fn from_file(text: &str) -> String {
    if !text.contains("_xl") {
        return text.to_owned();
    }
    let mut made = String::with_capacity(text.len());
    // `_xlfn.ANCHORARRAY(B2)` is `B2#`, and `_xlfn.SINGLE(…)` is `@…`.
    let mut ends: Vec<(usize, &str)> = vec![];
    let mut deep = 0;
    let mut skip = false;
    for (is_word, p) in pieces(text) {
        if is_word {
            let name = p.strip_prefix("_xlfn.").unwrap_or(p);
            let name = name.strip_prefix("_xlws.").unwrap_or(name);
            let name = name.strip_prefix("_xlpm.").or_else(|| name.strip_prefix("_xlop.")).unwrap_or(name);
            if p.len() != name.len() && (name == "ANCHORARRAY" || name == "SINGLE") {
                if name == "SINGLE" {
                    made.push('@');
                }
                ends.push((deep, if name == "SINGLE" { "" } else { "#" }));
                skip = true;
                continue;
            }
            made.push_str(name);
            continue;
        }
        if p.starts_with(['"', '\'']) {
            made.push_str(p);
            continue;
        }
        for c in p.chars() {
            match c {
                '(' => {
                    deep += 1;
                    if std::mem::take(&mut skip) {
                        continue;
                    }
                }
                ')' => {
                    deep -= 1_usize.min(deep);
                    if ends.last().is_some_and(|e| e.0 == deep) {
                        made.push_str(ends.pop().map_or("", |e| e.1));
                        continue;
                    }
                }
                _ => {}
            }
            made.push(c);
        }
    }
    made
}

/// As it stands in a file.
pub fn to_file(text: &str) -> String {
    let all = pieces(text);
    // What LET and LAMBDA give a name to has a mark of its own. All words that are followed by a comma in them, or are named so later.
    let lets = all.iter().any(|(w, p)| *w && (p.eq_ignore_ascii_case("LET") || p.eq_ignore_ascii_case("LAMBDA")));
    let given = if lets { given(&all) } else { vec![] };
    let mut made = String::with_capacity(text.len() + 16);
    for (i, (is_word, p)) in all.iter().enumerate() {
        let next = all.get(i + 1).map_or("", |n| n.1);
        if !is_word {
            // `@` before a place or a function.
            made.push_str(p);
        } else if next.starts_with('!') {
            made.push_str(p);
        } else if given.iter().any(|g| g.eq_ignore_ascii_case(p)) {
            let _ = write!(made, "_xlpm.{p}");
        } else if next.starts_with('(') && has(LATER, p) {
            let _ = write!(made, "_xlfn.{}", p.to_ascii_uppercase());
        } else if next.starts_with('(') && has(OF_SHEETS, p) {
            let _ = write!(made, "_xlfn._xlws.{}", p.to_ascii_uppercase());
        } else if next.starts_with('(') {
            made.push_str(&p.to_uppercase());
        } else {
            made.push_str(p);
        }
    }
    anchors(&made)
}

/// The names that LET and LAMBDA give, by where they stand.
fn given<'a>(all: &[(bool, &'a str)]) -> Vec<&'a str> {
    let mut names = vec![];
    // For each bracket that is open: whether it is LET's or LAMBDA's, and how many commas were in it.
    let mut open: Vec<(char, usize, Option<&str>)> = vec![];
    let mut before = "";
    for (is_word, p) in all {
        if *is_word {
            if let Some(o) = open.last_mut() {
                o.2 = if o.2 == Some("") { Some(p) } else { None };
            }
            before = p;
            continue;
        }
        if p.starts_with(['"', '\'']) {
            if let Some(o) = open.last_mut() {
                o.2 = None;
            }
            continue;
        }
        for c in p.chars() {
            match c {
                '(' => {
                    let kind = if before.eq_ignore_ascii_case("LET") {
                        'L'
                    } else if before.eq_ignore_ascii_case("LAMBDA") {
                        'A'
                    } else {
                        ' '
                    };
                    if let Some(o) = open.last_mut() {
                        o.2 = None;
                    }
                    open.push((kind, 0, Some("")));
                }
                ')' => {
                    open.pop();
                }
                ',' => {
                    if let Some((kind, n, word)) = open.last_mut() {
                        if let Some(w) = word.filter(|w| !w.is_empty())
                            && (*kind == 'A' || *kind == 'L' && n.is_multiple_of(2))
                        {
                            names.push(all.iter().find(|a| a.1 == w).map_or("", |a| a.1));
                        }
                        *n += 1;
                        *word = Some("");
                    }
                }
                c if c.is_whitespace() => {}
                _ => {
                    if let Some(o) = open.last_mut() {
                        o.2 = None;
                    }
                }
            }
            before = "";
        }
    }
    names
}

/// `B2#` as `_xlfn.ANCHORARRAY(B2)`, and `@A1:A9` as `_xlfn.SINGLE(A1:A9)`.
fn anchors(text: &str) -> String {
    let Ok(f) = iceoff_calc::read(text) else { return text.to_owned() };
    let mut made = String::with_capacity(text.len());
    let mut done = 0;
    for (at, _) in &f.places {
        let spills = text[at.end..].starts_with('#') && !text[at.end..].starts_with("#REF!");
        let one = text[..at.start].ends_with('@');
        if !spills && !one {
            continue;
        }
        made.push_str(&text[done..at.start - usize::from(one)]);
        if one {
            made.push_str("_xlfn.SINGLE(");
        }
        let place = &text[at.clone()];
        let _ = if spills { write!(made, "_xlfn.ANCHORARRAY({place})") } else { write!(made, "{place}") };
        if one {
            made.push(')');
        }
        done = at.end + usize::from(spills);
    }
    made.push_str(&text[done..]);
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_go_into_files_and_back() {
        for (seen, filed) in [
            ("SUM(A1:A3)", "SUM(A1:A3)"),
            ("IFS(A1>1,\"IFS(\",TRUE,2)", "_xlfn.IFS(A1>1,\"IFS(\",TRUE,2)"),
            ("SORT(FILTER(A1:B9,B1:B9>2),,-1)", "_xlfn._xlws.SORT(_xlfn._xlws.FILTER(A1:B9,B1:B9>2),,-1)"),
            ("LET(x,A1,y,x+1,SUM(x,y))", "_xlfn.LET(_xlpm.x,A1,_xlpm.y,_xlpm.x+1,SUM(_xlpm.x,_xlpm.y))"),
            ("MAP(A1:A3,LAMBDA(值,值*2))", "_xlfn.MAP(A1:A3,_xlfn.LAMBDA(_xlpm.值,_xlpm.值*2))"),
            ("SUM(B2#)+1", "SUM(_xlfn.ANCHORARRAY(B2))+1"),
            ("@A1:A9*2", "_xlfn.SINGLE(A1:A9)*2"),
            ("Sort!A1+稅率", "Sort!A1+稅率"),
        ] {
            assert_eq!(to_file(seen), filed);
            assert_eq!(from_file(filed), seen);
        }
    }
}
