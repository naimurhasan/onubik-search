use crate::text::segment::spans;

const SHINGLE: usize = 3;

pub fn simhash(text: &str) -> u64 {
    let tokens = spans(text);
    if tokens.is_empty() {
        return 0;
    }
    let mut bits = [0i32; 64];
    let mut buf = String::with_capacity(96);
    let last = tokens.len().saturating_sub(SHINGLE);
    let step = if tokens.len() < SHINGLE { tokens.len() } else { SHINGLE };
    for start in 0..=last {
        buf.clear();
        for offset in 0..step {
            if offset > 0 {
                buf.push(' ');
            }
            let (a, b) = tokens[start + offset];
            buf.push_str(&text[a..b]);
        }
        let h = hash64(&buf);
        for (i, slot) in bits.iter_mut().enumerate() {
            if h >> i & 1 == 1 {
                *slot += 1;
            } else {
                *slot -= 1;
            }
        }
    }
    let mut out = 0u64;
    for (i, b) in bits.iter().enumerate() {
        if *b > 0 {
            out |= 1 << i;
        }
    }
    out
}

#[cfg(test)]
pub fn distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

fn hash64(s: &str) -> u64 {
    let h = blake3::hash(s.as_bytes());
    u64::from_le_bytes(h.as_bytes()[..8].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_text_matches() {
        let a = "ঢাকা বাংলাদেশের রাজধানী এবং বৃহত্তম শহর।";
        assert_eq!(distance(simhash(a), simhash(a)), 0);
    }

    fn article(extra: &str) -> String {
        format!(
            "ঢাকা বাংলাদেশের রাজধানী এবং বৃহত্তম শহর। এটি বুড়িগঙ্গা নদীর তীরে অবস্থিত।              শহরটি দেশের রাজনৈতিক ও অর্থনৈতিক কেন্দ্র। ঢাকার জনসংখ্যা দুই কোটির বেশি।              এখানে অনেক ঐতিহাসিক স্থাপনা রয়েছে। লালবাগ কেল্লা তাদের একটি। {extra}"
        )
    }

    #[test]
    fn near_duplicate_is_close() {
        let a = article("এটি সতেরো শতকে নির্মিত হয়।");
        let b = article("এটি সতেরো শতকে তৈরি হয়েছিল।");
        let d = distance(simhash(&a), simhash(&b));
        assert!(d <= 12, "near duplicates were {d} bits apart");
    }

    #[test]
    fn unrelated_text_is_far() {
        let a = article("শেষ বাক্য।");
        let b = "রুস্ট একটি সিস্টেম প্রোগ্রামিং ভাষা যা মেমরি নিরাপত্তা দেয়।                  এটি গারবেজ কলেক্টর ছাড়াই নিরাপত্তা নিশ্চিত করে। মালিকানা ব্যবস্থা এর মূল ধারণা।"
            .to_string();
        let d = distance(simhash(&a), simhash(&b));
        assert!(d > 20, "unrelated texts were only {d} bits apart");
    }
}
