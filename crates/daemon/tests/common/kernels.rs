//! Which kernels a test can use, and what it says when it goes without one.

use sandhill_daemon::test_runtime::find_kernel;
use sandhill_proto::skips;

pub async fn has_kernel(name: &str) -> bool {
    find_kernel(name, None).await.is_ok()
}

/// Whether the kernel a test needs is installed. If not, says that the test
/// was skipped.
pub async fn have_kernel(name: &str) -> bool {
    any_kernel(&[name]).await.is_some()
}

/// The first of these kernels that is installed. If none is, says that the
/// test was skipped.
pub async fn any_kernel<'a>(names: &[&'a str]) -> Option<&'a str> {
    for name in names {
        if has_kernel(name).await {
            return Some(name);
        }
    }
    skips::test(skips::kernel(names.join(" or ")));
    None
}

/// Those of these kernels that are installed, for a test that goes through
/// each. Says which it goes without.
pub async fn installed<'a>(names: &[&'a str]) -> Vec<&'a str> {
    let mut found = Vec::new();
    for name in names {
        if has_kernel(name).await {
            found.push(*name);
        }
    }
    went_without(names, &found);
    found
}

/// Says which of these kernels, or languages, a test went without: a part of
/// it for each, or all of it when none was `found`.
pub fn went_without(wanted: &[&str], found: &[&str]) {
    if found.is_empty() {
        skips::test(skips::kernel(wanted.join(" or ")));
        return;
    }
    for name in wanted.iter().filter(|name| !found.contains(name)) {
        let with = format!("with {}", skips::kernel_name(name));
        skips::part(with, skips::kernel(name));
    }
}
