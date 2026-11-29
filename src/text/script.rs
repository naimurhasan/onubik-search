#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Bengali,
    Latin,
    Digit,
    Other,
}

pub fn char_script(c: char) -> Script {
    let v = c as u32;
    if (0x0980..=0x09ff).contains(&v) {
        Script::Bengali
    } else if c.is_ascii_digit() {
        Script::Digit
    } else if c.is_alphabetic() && c.is_ascii() {
        Script::Latin
    } else if c.is_alphabetic() {
        Script::Other
    } else {
        Script::Other
    }
}

pub fn token_script(token: &str) -> Script {
    for c in token.chars() {
        match char_script(c) {
            Script::Other => continue,
            s => return s,
        }
    }
    Script::Other
}

pub fn is_bengali(text: &str) -> bool {
    text.chars().any(|c| char_script(c) == Script::Bengali)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies() {
        assert_eq!(token_script("ঢাকা"), Script::Bengali);
        assert_eq!(token_script("dhaka"), Script::Latin);
        assert_eq!(token_script("2024"), Script::Digit);
    }
}
