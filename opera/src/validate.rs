/// Validate that a name is a valid slug: lowercase alphanumeric and hyphens,
/// must start and end with alphanumeric. Matches the TG bot's SLUG_REGEX:
/// `^[a-z0-9]([a-z0-9-]*[a-z0-9])?$`
pub fn is_valid_slug(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let bytes = name.as_bytes();
    let is_alnum = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    // Must start and end with lowercase alphanumeric
    if !is_alnum(&bytes[0]) || !is_alnum(&bytes[bytes.len() - 1]) {
        return false;
    }
    // All characters must be lowercase alphanumeric or hyphen
    bytes.iter().all(|b| is_alnum(b) || *b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_slugs() {
        assert!(is_valid_slug("a"));
        assert!(is_valid_slug("abc"));
        assert!(is_valid_slug("fix-login"));
        assert!(is_valid_slug("auth-refactor"));
        assert!(is_valid_slug("a1"));
        assert!(is_valid_slug("1a"));
        assert!(is_valid_slug("123"));
    }

    #[test]
    fn invalid_slugs() {
        assert!(!is_valid_slug(""));
        assert!(!is_valid_slug("-abc"));
        assert!(!is_valid_slug("abc-"));
        assert!(!is_valid_slug("-"));
        assert!(!is_valid_slug("ABC"));
        assert!(!is_valid_slug("has space"));
        assert!(!is_valid_slug("has_underscore"));
        assert!(!is_valid_slug("$(whoami)"));
        assert!(!is_valid_slug("a;b"));
        assert!(!is_valid_slug("a`b"));
    }
}
