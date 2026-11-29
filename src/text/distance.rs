use crate::text::normalize::graphemes;

const SUB_DEFAULT: f32 = 1.0;
const INDEL: f32 = 1.0;
const TRANSPOSE: f32 = 0.4;
const CONFUSION: f32 = 0.2;
const OPTIONAL_MARK: f32 = 0.15;
const KEYBOARD: f32 = 0.45;

const BENGALI_CLASSES: &[&[&str]] = &[
    &["ই", "ঈ"],
    &["ি", "ী"],
    &["উ", "ঊ"],
    &["ু", "ূ"],
    &["শ", "ষ", "স"],
    &["ন", "ণ"],
    &["জ", "য"],
    &["র", "ড়", "ঢ়"],
    &["ব", "ভ"],
    &["ড", "ঢ"],
    &["ত", "ট"],
    &["থ", "ঠ"],
    &["দ", "ড"],
    &["ং", "ঙ"],
    &["ো", "ৌ"],
    &["ে", "ৈ"],
    &["ক্ষ", "খ"],
    &["ঋ", "রি"],
];

const OPTIONAL_MARKS: &[char] = &['ঁ', '\u{09cd}', '\u{09bc}', '\u{0981}'];

const LATIN_NEIGHBOURS: &[(char, char)] = &[
    ('a', 's'), ('a', 'q'), ('s', 'd'), ('d', 'f'), ('f', 'g'), ('g', 'h'),
    ('h', 'j'), ('j', 'k'), ('k', 'l'), ('q', 'w'), ('w', 'e'), ('e', 'r'),
    ('r', 't'), ('t', 'y'), ('y', 'u'), ('u', 'i'), ('i', 'o'), ('o', 'p'),
    ('z', 'x'), ('x', 'c'), ('c', 'v'), ('v', 'b'), ('b', 'n'), ('n', 'm'),
    ('e', 'i'), ('o', 'u'), ('a', 'e'), ('i', 'y'), ('c', 'k'), ('s', 'z'),
];

fn in_class(a: &str, b: &str) -> bool {
    BENGALI_CLASSES
        .iter()
        .any(|class| class.contains(&a) && class.contains(&b))
}

fn char_in_class(a: char, b: char) -> bool {
    let (sa, sb) = (a.to_string(), b.to_string());
    in_class(&sa, &sb)
}

fn keyboard_neighbours(a: char, b: char) -> bool {
    LATIN_NEIGHBOURS
        .iter()
        .any(|(x, y)| (*x == a && *y == b) || (*x == b && *y == a))
}

pub fn substitution_cost(a: &str, b: &str) -> f32 {
    if a == b {
        return 0.0;
    }
    if in_class(a, b) {
        return CONFUSION;
    }
    let xa: Vec<char> = a.chars().collect();
    let xb: Vec<char> = b.chars().collect();

    if xa.len() == 1 && xb.len() == 1 && keyboard_neighbours(xa[0], xb[0]) {
        return KEYBOARD;
    }
    if let Some(cost) = cluster_cost(&xa, &xb) {
        return cost;
    }
    SUB_DEFAULT
}

fn cluster_cost(xa: &[char], xb: &[char]) -> Option<f32> {
    if xa.len() == xb.len() {
        let diff: Vec<(char, char)> = xa
            .iter()
            .zip(xb.iter())
            .filter(|(p, q)| p != q)
            .map(|(p, q)| (*p, *q))
            .collect();
        if diff.len() == 1 {
            let (p, q) = diff[0];
            if char_in_class(p, q) {
                return Some(CONFUSION);
            }
            if keyboard_neighbours(p, q) {
                return Some(KEYBOARD);
            }
            return Some(0.75);
        }
        return None;
    }
    let (long, short) = if xa.len() > xb.len() {
        (xa, xb)
    } else {
        (xb, xa)
    };
    if long.len() != short.len() + 1 {
        return None;
    }
    let mut skipped = None;
    let mut j = 0usize;
    for &c in long.iter() {
        if j < short.len() && short[j] == c {
            j += 1;
        } else if skipped.is_none() {
            skipped = Some(c);
        } else {
            return None;
        }
    }
    match skipped {
        Some(c) if OPTIONAL_MARKS.contains(&c) => Some(OPTIONAL_MARK),
        Some(_) => Some(0.8),
        None => None,
    }
}

fn indel_cost(g: &str) -> f32 {
    let chars: Vec<char> = g.chars().collect();
    if chars.len() == 1 && OPTIONAL_MARKS.contains(&chars[0]) {
        OPTIONAL_MARK
    } else {
        INDEL
    }
}

pub fn weighted_distance(a: &str, b: &str) -> f32 {
    let x = graphemes(a);
    let y = graphemes(b);
    if x.is_empty() {
        return y.iter().map(|g| indel_cost(g)).sum();
    }
    if y.is_empty() {
        return x.iter().map(|g| indel_cost(g)).sum();
    }
    let mut prev2: Vec<f32> = vec![0.0; y.len() + 1];
    let mut prev: Vec<f32> = (0..=y.len())
        .map(|j| y[..j].iter().map(|g| indel_cost(g)).sum())
        .collect();
    let mut cur = vec![0.0f32; y.len() + 1];
    for i in 1..=x.len() {
        cur[0] = x[..i].iter().map(|g| indel_cost(g)).sum();
        for j in 1..=y.len() {
            let sub = prev[j - 1] + substitution_cost(x[i - 1], y[j - 1]);
            let del = prev[j] + indel_cost(x[i - 1]);
            let ins = cur[j - 1] + indel_cost(y[j - 1]);
            let mut best = sub.min(del).min(ins);
            if i > 1 && j > 1 && x[i - 1] == y[j - 2] && x[i - 2] == y[j - 1] {
                best = best.min(prev2[j - 2] + TRANSPOSE);
            }
            cur[j] = best;
        }
        prev2 = std::mem::take(&mut prev);
        prev = std::mem::replace(&mut cur, vec![0.0; y.len() + 1]);
    }
    prev[y.len()]
}

pub fn grapheme_len(s: &str) -> usize {
    graphemes(s).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_is_zero() {
        assert_eq!(weighted_distance("ঢাকা", "ঢাকা"), 0.0);
    }

    #[test]
    fn conjunct_counts_as_one_unit() {
        assert_eq!(grapheme_len("ক্ষ"), 1);
        assert!(weighted_distance("ক্ষমা", "খমা") < 1.0);
    }

    #[test]
    fn same_sound_vowel_sign_inside_a_cluster_is_cheap() {
        assert!(
            weighted_distance("শরীর", "শরির") < 0.5,
            "got {}",
            weighted_distance("শরীর", "শরির")
        );
    }

    #[test]
    fn same_sound_consonant_is_cheap() {
        assert!(weighted_distance("বিশ্বাস", "বিশ্বাশ") < 0.5);
        assert!(weighted_distance("বর্ণ", "বর্ন") < 0.5);
    }

    #[test]
    fn unrelated_substitution_costs_more() {
        assert!(weighted_distance("ঢাকা", "ঢাকু") > weighted_distance("শরীর", "শরির"));
    }

    #[test]
    fn missing_chandrabindu_is_nearly_free() {
        assert!(
            weighted_distance("চাঁদ", "চাদ") < 0.3,
            "got {}",
            weighted_distance("চাঁদ", "চাদ")
        );
    }

    #[test]
    fn keyboard_neighbour_is_discounted() {
        assert!(weighted_distance("dhaka", "dhska") < 0.6);
    }

    #[test]
    fn transposition_is_cheap() {
        assert!(weighted_distance("search", "saerch") < 0.6);
    }
}
