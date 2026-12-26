//! What R's own start-up files say, read without running R: `etc/Renviron` in
//! R's home, then `etc/Renviron.site`, as R reads them (`?Startup`). Debian
//! and Ubuntu name the folders of R's packages there, and keep both files in
//! `/etc/R`, with links to them in R's home.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The folders that `R_LIBS_SITE` names once R, whose home is `home` and
/// whose version is `version`, has read its files; `var` is what a variable
/// is before that. None when they don't say, or say nothing.
pub(super) fn site_libraries(
    home: &Path,
    version: &str,
    var: impl Fn(&str) -> Option<String>,
) -> Option<Vec<PathBuf>> {
    let mut set = HashMap::from([("R_HOME".to_string(), home.to_string_lossy().into_owned())]);
    for file in ["Renviron", "Renviron.site"] {
        let text = std::fs::read(home.join("etc").join(file)).unwrap_or_default();
        for line in String::from_utf8_lossy(&text).lines() {
            let line = line.trim();
            let Some((name, value)) = line.split_once('=').filter(|_| !line.starts_with('#'))
            else {
                continue;
            };
            let value = filled(value.trim(), &|name| {
                set.get(name).cloned().or_else(|| var(name))
            });
            set.insert(name.trim().to_string(), value.replace(['"', '\''], ""));
        }
    }
    // What R itself puts in for these.
    let minor = super::package_target::r_minor(version).unwrap_or(version);
    let folders = (set.remove("R_LIBS_SITE")?)
        .replace("%S", &home.join("site-library").to_string_lossy())
        .replace("%V", version)
        .replace("%v", minor);
    let folders: Vec<_> = std::env::split_paths(&folders)
        .filter(|path| path.is_absolute())
        .collect();
    (!folders.is_empty()).then_some(folders)
}

/// `value` with what each `${NAME}`, or `${NAME-other}` and `${NAME:-other}`
/// for one that is empty or not set, stands for.
fn filled(value: &str, var: &impl Fn(&str) -> Option<String>) -> String {
    let Some((before, rest)) = value.split_once("${") else {
        return value.into();
    };
    let mut depth = 1;
    let end = rest.find(|c| {
        depth += i32::from(c == '{') - i32::from(c == '}');
        depth == 0
    });
    let Some(end) = end else {
        return value.into();
    };
    let (name, other) = rest[..end].split_once('-').unwrap_or((&rest[..end], ""));
    let known = var(name.trim_end_matches(':').trim()).filter(|known| !known.is_empty());
    let known = known.unwrap_or_else(|| filled(other, var));
    format!("{before}{known}{}", filled(&rest[end + 1..], var))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The folders R looks in, with its home at `/usr/lib/R` and these two
    /// files; `was` is what `R_LIBS_SITE` was.
    fn folders(renviron: &str, site: &str, was: &str) -> Option<Vec<String>> {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("usr/lib/R");
        std::fs::create_dir_all(home.join("etc")).unwrap();
        std::fs::write(home.join("etc/Renviron"), renviron).unwrap();
        std::fs::write(home.join("etc/Renviron.site"), site).unwrap();
        let var = |name: &str| (name == "R_LIBS_SITE").then(|| was.to_string());
        let found = site_libraries(&home, "4.5.2", var)?;
        let root = tmp.path().to_string_lossy().into_owned();
        let shown = |path: PathBuf| path.to_string_lossy().replace(&root, "");
        Some(found.into_iter().map(shown).collect())
    }

    #[test]
    fn a_linux_servers_folders_are_where_its_files_say() {
        let (local, site, own) = (
            "/usr/local/lib/R/site-library",
            "/usr/lib/R/site-library",
            "/usr/lib/R/library",
        );
        for (from, renviron, renviron_site, expected) in [
            (
                "Debian 11",
                "# edd Jul 2007  Now use R_LIBS_SITE=, not R_LIBS\nR_LIBS_SITE=${R_LIBS_SITE-'/usr/local/lib/R/site-library:/usr/lib/R/site-library:/usr/lib/R/library'}\n",
                "",
                vec![local, site, own],
            ),
            (
                "Debian 12 and 13",
                "R_LIBS_USER=${R_LIBS_USER:-'%U'}\nR_LIBS_SITE=${R_LIBS_SITE:-'%S'}\n",
                "R_LIBS_SITE=\"/usr/local/lib/R/site-library/:${R_LIBS_SITE}:/usr/lib/R/library\"\n",
                vec!["/usr/local/lib/R/site-library/", site, own],
            ),
            (
                "Debian's R 4.6",
                "R_LIBS_SITE=${R_LIBS_SITE:-'/usr/local/lib/R/site-library:%S'}\n",
                "",
                vec![local, site],
            ),
            (
                "a lab's own",
                "R_LIBS_SITE=${R_LIBS_SITE:-'%S'}\n",
                " R_LIBS_SITE = /data/R/%v:${R_HOME}/site-library:${LAB-${R_HOME}/lab}\n",
                vec!["/data/R/4.5", site, "/usr/lib/R/lab"],
            ),
        ] {
            assert_eq!(
                folders(renviron, renviron_site, "").unwrap_or_default(),
                expected,
                "{from}"
            );
        }
        // One set already stays, beside what the files add to it.
        let debian = "R_LIBS_SITE=${R_LIBS_SITE:-'%S'}\n";
        assert_eq!(folders(debian, "", "/opt/R").unwrap(), ["/opt/R"]);
        assert_eq!(folders("R_PLATFORM=x\n", "", "/opt/R"), None);
        assert_eq!(folders("R_LIBS_SITE=\n", "", ""), None);
    }

    proptest! {
        /// A folder is found in each of the ways to write it.
        #[test]
        fn a_folder_is_found_however_it_is_written(
            names in prop::collection::vec("[A-Za-z0-9._ é差-]{0,8}[A-Za-z0-9]", 1..4),
            way in 0..6,
        ) {
            let paths: Vec<String> = names.iter().map(|name| format!("/{name}")).collect();
            let all = paths.join(":");
            let (renviron, site) = match way {
                0 => (format!("R_LIBS_SITE={all}"), String::new()),
                1 => (format!("R_LIBS_SITE=\"{all}\"\r\n"), String::new()),
                2 => (format!("R_LIBS_SITE=${{R_LIBS_SITE-'{all}'}}"), String::new()),
                3 => (format!("R_LIBS_SITE=${{R_LIBS_SITE:-{all}}}"), "# R_LIBS_SITE=/no".into()),
                4 => (format!("LAB='{all}'"), "R_LIBS_SITE=${NONE-${LAB}}".into()),
                _ => ("R_LIBS_SITE=/no".into(), format!("R_LIBS_SITE = '{all}'")),
            };
            prop_assert_eq!(folders(&renviron, &site, ""), Some(paths));
        }

        #[test]
        fn any_files_are_read(text in "(R_LIBS_SITE=|\\$\\{|[{}:'\"%SVv/=# \n差-]){0,40}") {
            let _ = folders(&text, &text, "/opt/R");
        }
    }
}
