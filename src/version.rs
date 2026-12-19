//! Comparaison de versions « X.Y.Z » (fonction pure).

/// « v1.2.3 » ou « 1.2.3 » en nombres comparables. Tout autre format est refusé.
pub fn parse(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse::<u32>().ok());
    let r = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(r)
}

/// `remote` est-elle strictement plus récente que `local` ?
pub fn newer(remote: &str, local: &str) -> bool {
    matches!((parse(remote), parse(local)), (Some(r), Some(l)) if r > l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparaison_numerique() {
        assert!(newer("v0.16.0", "0.15.0"));
        assert!(newer("v0.100.0", "0.99.9"));
        assert!(newer("1.0.0", "0.99.99"));
        assert!(!newer("v0.16.0", "0.16.0"));
        assert!(!newer("v0.15.0", "0.16.0"));
    }

    #[test]
    fn formats_invalides() {
        assert!(!newer("latest", "0.16.0"));
        assert!(!newer("v1.2", "0.1.0"));
        assert!(!newer("v1.2.3.4", "0.1.0"));
        assert!(!newer("v1.2.3", "inconnue"));
        assert_eq!(parse("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse("1.x.3"), None);
    }
}
