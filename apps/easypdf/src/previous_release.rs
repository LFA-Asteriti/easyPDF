//! Manual rollback uses only published, stable easyPDF packages from the official repository.
use serde_json::Value;

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut result = [0; 3];
    for number in &mut result {
        let part = parts.next()?;
        *number = part.parse().ok()?;
        if number.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

fn previous(releases: &[Value], current: &str, suffix: &str) -> Option<String> {
    let installed = version(current)?;
    let candidate = releases
        .iter()
        .filter_map(|release| {
            if release["draft"] != false || release["prerelease"] != false {
                return None;
            }
            let tag = release["tag_name"].as_str()?.strip_prefix('v')?;
            let number = version(tag)?;
            let name = format!("easypdf-{tag}-{suffix}");
            (number < installed && release["assets"].as_array()?.iter().any(|a| a["name"] == name && a["state"] == "uploaded"))
                .then_some((number, tag))
        })
        .max_by_key(|(number, _)| *number)?;
    Some(candidate.1.to_owned())
}

pub(crate) fn find() -> Result<Option<String>, String> {
    let suffix = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64.msi",
        ("macos", "aarch64" | "x86_64") => "macos-universal.dmg",
        ("linux", "x86_64") => "linux-x86_64.tar.gz",
        _ => return Ok(None),
    };
    let mut response = crate::portal::configured_agent(0)?
        .get("https://api.github.com/repos/LFA-Asteriti/easyPDF/releases?per_page=100")
        .header("User-Agent", "easyPDF")
        .call()
        .map_err(|e| e.to_string())?;
    let body = response.body_mut().with_config().limit(8_000_000).read_to_string().map_err(|e| e.to_string())?;
    let releases: Vec<Value> = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    Ok(previous(&releases, env!("CARGO_PKG_VERSION"), suffix).map(|v| format!("v{v}/easypdf-{v}-{suffix}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selects_only_the_nearest_compatible_stable_package() {
        let package = |tag: &str, draft: bool, pre: bool, suffix: &str| {
            serde_json::json!({
                "tag_name":format!("v{tag}"),"draft":draft,"prerelease":pre,
                "assets":[{"name":format!("easypdf-{tag}-{suffix}"),"state":"uploaded"}]
            })
        };
        let releases = [
            package("0.1.9", false, false, "a"),
            package("0.1.10", false, false, "a"),
            package("0.1.11", true, false, "a"),
            package("0.1.12", false, true, "a"),
            package("0.1.13", false, false, "b"),
            package("0.1.14", false, false, "a"),
            package("0.1.15", false, false, "a"),
            package("0.1.11/path", false, false, "a"),
        ];
        assert_eq!(previous(&releases, "0.1.14", "a").as_deref(), Some("0.1.10"));
        assert_eq!(previous(&releases, "0.1.9", "a"), None);
        assert_eq!(previous(&releases, "0.1.14", "c"), None);
    }
}
