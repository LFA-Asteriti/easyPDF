//! ICC v2.1 sRGB intent with an easyPDF description for newly exported files.

#[path = "icc_v2.rs"]
mod profile;

pub fn srgb() -> Vec<u8> {
    profile::srgb("sRGB (easyPDF)")
}

#[cfg(test)]
mod tests {
    #[test]
    fn shared_profile_preserves_original_bytes() {
        let reference = craft_cms_v2::builtin::srgb_v2();
        let label = b"sRGB (";
        let start = reference.windows(label.len()).position(|w| w == label).unwrap();
        let end = reference[start..].iter().position(|&b| b == 0).unwrap();
        let description = std::str::from_utf8(&reference[start..start + end]).unwrap();
        assert_eq!(super::profile::srgb(description), reference);
        let branded = super::srgb();
        assert!(branded.windows(14).any(|w| w == b"sRGB (easyPDF)"));
    }
}
