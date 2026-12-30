//! Which of the blocks that were read each block is now.

use std::collections::{HashMap, HashSet, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use iceoff_doc::Block;

/// More than this is not compared pair by pair.
const MOST: usize = 4_000_000;

pub fn sum(b: &Block) -> u64 {
    let mut h = DefaultHasher::new();
    match b {
        Block::Para(p) => (0, p.role, p.depth, &p.words).hash(&mut h),
        Block::Picture(p) => (1, p.file.len(), p.file.first_chunk::<64>(), p.size, (p.share * 1000.) as u32, &p.caption).hash(&mut h),
        Block::Table(t) => {
            (2, &t.rows).hash(&mut h);
            t.widths.iter().for_each(|w| ((w * 1000.) as u32).hash(&mut h));
        }
    }
    h.finish()
}

/// Pairs of the same, as many as there can be with both in their order.
pub fn pairs<T: Eq + Hash>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let mut made: Vec<(usize, usize)> = (0..start).map(|i| (i, i)).collect();
    let (x, y) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let across = y.len() + 1;
    if (x.len() + 1) * across <= MOST {
        let mut best = vec![0_u32; (x.len() + 1) * across];
        for i in (0..x.len()).rev() {
            for j in (0..y.len()).rev() {
                best[i * across + j] =
                    if x[i] == y[j] { best[(i + 1) * across + j + 1] + 1 } else { best[(i + 1) * across + j].max(best[i * across + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < x.len() && j < y.len() {
            if x[i] == y[j] {
                made.push((start + i, start + j));
                (i, j) = (i + 1, j + 1);
            } else if best[(i + 1) * across + j] >= best[i * across + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    } else {
        // Of very much, only what is there once is looked for, and what goes on from it.
        let mut where_in: HashMap<&T, Vec<usize>> = HashMap::new();
        x.iter().enumerate().for_each(|(i, t)| where_in.entry(t).or_default().push(i));
        let mut from = 0;
        for (j, t) in y.iter().enumerate() {
            let near = where_in.get(t).and_then(|all| all.iter().find(|i| **i >= from));
            if let Some(i) = near.filter(|i| **i < from + 2000) {
                made.push((start + i, start + j));
                from = i + 1;
            }
        }
    }
    made.extend((0..end).map(|k| (a.len() - end + k, b.len() - end + k)));
    made
}

/// Which letters stand beside which.
type Pairs = HashSet<(char, char)>;

fn letters(b: &Block) -> Pairs {
    let mut made = HashSet::new();
    for s in 0..b.slots() {
        let t = b.words(s).text();
        made.extend(t.chars().zip(t.chars().skip(1)));
    }
    made
}

/// How alike two blocks of the same kind are, from 0 to 1.
fn alike(a: &Block, b: &Block, of: (&Pairs, &Pairs)) -> f32 {
    match (a, b) {
        (Block::Picture(a), Block::Picture(b)) => f32::from(u8::from(Arc::ptr_eq(&a.file, &b.file) || a.file == b.file)),
        (Block::Para(_), Block::Para(_)) | (Block::Table(_), Block::Table(_)) => {
            2. * of.0.intersection(of.1).count() as f32 / (of.0.len() + of.1.len()).max(1) as f32
        }
        _ => 0.,
    }
}

/// For each of the new blocks, the old one it was, and whether nothing in it changed.
pub fn blocks(old: &[Arc<Block>], new: &[Arc<Block>]) -> Vec<Option<(usize, bool)>> {
    let sums = |all: &[Arc<Block>]| all.iter().map(|b| sum(b)).collect::<Vec<u64>>();
    let (a, b) = (sums(old), sums(new));
    let mut made: Vec<Option<(usize, bool)>> = vec![None; new.len()];
    let mut taken = vec![false; old.len()];
    for (i, j) in pairs(&a, &b) {
        made[j] = Some((i, true));
        taken[i] = true;
    }
    // Moved to another place. An empty line is nowhere at home.
    let mut free: HashMap<u64, Vec<usize>> = HashMap::new();
    (0..old.len()).rev().filter(|i| !taken[*i] && !old[*i].is_empty()).for_each(|i| free.entry(a[i]).or_default().push(i));
    for j in 0..new.len() {
        if made[j].is_none()
            && let Some(i) = free.get_mut(&b[j]).and_then(Vec::pop)
        {
            made[j] = Some((i, true));
            taken[i] = true;
        }
    }
    let left: Vec<usize> = (0..old.len()).filter(|i| !taken[*i]).collect();
    let open: Vec<usize> = (0..new.len()).filter(|j| made[*j].is_none()).collect();
    // Between which of the old a new one stands.
    let gap = |j: usize| -> Range<usize> {
        let before = made[..j].iter().rev().find_map(|m| m.map(|m| m.0 + 1)).unwrap_or(0);
        let after = made[j + 1..].iter().find_map(|m| m.map(|m| m.0)).unwrap_or(old.len());
        before..after.max(before)
    };
    let gaps: Vec<Range<usize>> = open.iter().map(|j| gap(*j)).collect();
    let far = left.len() * open.len() <= 250_000;
    let (x, y): (Vec<_>, Vec<_>) = (left.iter().map(|i| letters(&old[*i])).collect(), open.iter().map(|j| letters(&new[*j])).collect());
    let mut scored: Vec<(f32, usize, usize)> = vec![];
    for (n, j) in open.iter().enumerate() {
        for (m, i) in left.iter().enumerate() {
            let near = gaps[n].contains(i);
            if !near && !far {
                continue;
            }
            let kind = std::mem::discriminant(&*old[*i]) == std::mem::discriminant(&*new[*j]);
            let same = alike(&old[*i], &new[*j], (&x[m], &y[n]));
            // One line in the place of one other is that line written anew.
            let alone =
                near && kind && gaps[n].len() == 1 && gaps.iter().filter(|g| **g == gaps[n]).count() == 1 && !matches!(*old[*i], Block::Picture(_));
            let score = same + if near { 0.3 } else { 0. } + if alone { 0.5 } else { 0. };
            if kind && (same > 0.45 || alone || near && same > 0.2) {
                scored.push((score, *i, *j));
            }
        }
    }
    scored.sort_by(|p, q| q.0.total_cmp(&p.0).then((p.1, p.2).cmp(&(q.1, q.2))));
    for (_, i, j) in scored {
        if !taken[i] && made[j].is_none() {
            made[j] = Some((i, false));
            taken[i] = true;
        }
    }
    made
}
