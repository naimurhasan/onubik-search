const PREDEFINED: &[(&str, char)] = &[
    ("lt", '<'),
    ("gt", '>'),
    ("amp", '&'),
    ("apos", '\''),
    ("quot", '"'),
];

pub fn named(name: &str) -> String {
    PREDEFINED
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, c)| c.to_string())
        .unwrap_or_else(|| format!("&{name};"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_the_five_xml_entities() {
        assert_eq!(named("lt"), "<");
        assert_eq!(named("gt"), ">");
        assert_eq!(named("amp"), "&");
        assert_eq!(named("apos"), "'");
        assert_eq!(named("quot"), "\"");
    }

    #[test]
    fn keeps_unknown_entities_verbatim_rather_than_dropping_them() {
        assert_eq!(named("nbsp"), "&nbsp;");
        assert_eq!(named("ndash"), "&ndash;");
    }
}
