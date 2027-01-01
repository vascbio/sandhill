//! `tools/test.sh` runs each big test as a process of its own
//! (`tools/run_tests.py`), and no test may get lost on the way. Here with a
//! stand-in for cargo, whose test programs are scripts that end in every way
//! a test can.
#![cfg(unix)]

use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A test program as Rust makes them, whose tests are `TESTS`: a name, then
/// how it ends.
const PROGRAM: &str = r##"#!/bin/sh
tests='TESTS'
all=1 list= hand= skip= names=
for word; do
  if [ -n "$skip" ]; then skip=; continue; fi
  case $word in
    --list) list=1 ;;
    --ignored) hand=only ;;
    --include-ignored) hand=too ;;
    --format | --test-threads) skip=1 ;;
    --exact) ;;
    *) all=; names="$names $word " ;;
  esac
done
passed=0 failed=0 ignored=0 failures= badly=
while read -r name how; do
  [ -n "$all" ] || case $names in *" $name "*) ;; *) continue ;; esac
  [ "$hand" != only ] || [ "$how" = hand ] || continue
  if [ -n "$list" ]; then echo "$name: test"; continue; fi
  if [ "$how" = hand ] && [ -z "$hand" ]; then
    ignored=$((ignored + 1)); echo "test $name ... ignored"; continue
  fi
  # One that fails only the first time.
  if [ "$how" = once ]; then
    if [ -e "$0.$name" ]; then how=ok; else : > "$0.$name"; how=fails; fi
  fi
  case $how in
    fails) failed=$((failed + 1)); failures="$failures    $name
"; echo "test $name ... FAILED" ;;
    breaks) echo "it broke off here"; kill -KILL $$ ;;
    leaves) exit 0 ;;
    *) [ "$how" != badly ] || badly=1; passed=$((passed + 1)); echo "test $name ... ok" ;;
  esac
done <<END
$tests
END
[ -z "$list" ] || exit 0
if [ "$failed" != 0 ]; then
  printf '\nfailures:\n\n---- stdout ----\nwhat it printed\n\n\nfailures:\n%s\n' "$failures"
fi
result=ok; [ "$failed" = 0 ] || result=FAILED
echo "test result: $result. $passed passed; $failed failed; $ignored ignored; 0 measured; 0 filtered out; finished in 0.00s"
[ "$failed" = 0 ] || exit 101
[ -z "$badly" ] || exit 3
"##;

/// A project with tools/ and a cargo that has built `programs` already.
struct Project {
    root: PathBuf,
    artifacts: String,
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn project(name: &str) -> Project {
    let id = std::process::id();
    let root = std::env::temp_dir().join(format!("sandhill-run-tests-{name}-{id}"));
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools");
    std::fs::create_dir_all(root.join("tools")).unwrap();
    std::fs::create_dir_all(root.join("app")).unwrap();
    for file in ["test.sh", "run_tests.py"] {
        std::fs::copy(tools.join(file), root.join("tools").join(file)).unwrap();
    }
    Project {
        root,
        artifacts: String::new(),
    }
}

fn script(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl Project {
    /// A program of `kind` (lib, bin or test) with these tests.
    fn has(mut self, package: &str, kind: &str, name: &str, tests: &str) -> Self {
        let exe = self.root.join(format!("{package}-{kind}-{name}"));
        script(&exe, &PROGRAM.replace("TESTS", tests));
        let line = serde_json::json!({
            "reason": "compiler-artifact",
            "package_id": format!("path+file:///x/{package}#0.1.0"),
            "manifest_path": self.root.join("Cargo.toml"),
            "target": {"kind": [kind], "name": name},
            "profile": {"test": true},
            "executable": exe,
        });
        writeln!(self.artifacts, "{line}").unwrap();
        self
    }

    /// What the script says and its result, started by `before`, if any.
    fn run_by(&self, before: &[&str], args: &[&str]) -> (String, i32) {
        let said = self.command(before, args).output().unwrap();
        let mut text = String::from_utf8(said.stdout).unwrap();
        text.push_str(&String::from_utf8(said.stderr).unwrap());
        (text, said.status.code().unwrap())
    }

    fn run(&self, args: &[&str]) -> (String, i32) {
        self.run_by(&[], args)
    }

    fn command(&self, before: &[&str], args: &[&str]) -> Command {
        let bin = self.root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(self.root.join("artifacts"), &self.artifacts).unwrap();
        // It says what it was asked, and names the programs when they are built.
        let cargo = "#!/bin/sh\necho \"cargo $*\" >> \"$ASKED\"\nenv > \"$ASKED.env\"\n\
            case \" $* \" in *' --no-run '*) cat \"$ARTIFACTS\" ;; esac\n";
        script(&bin.join("cargo"), cargo);
        let sh = ["sh", "tools/test.sh"];
        let words: Vec<&str> = before.iter().chain(&sh).chain(args).copied().collect();
        let mut command = Command::new(words[0]);
        command
            .args(&words[1..])
            .current_dir(&self.root)
            .env("PATH", format!("{}:/usr/bin:/bin:/usr/sbin", bin.display()))
            .env("ASKED", self.root.join("asked"))
            .env("ARTIFACTS", self.root.join("artifacts"))
            .env("SANDHILL_TESTS_LOCK", self.lock())
            // This test may itself run in such a run, or on GitHub.
            .env_remove("SANDHILL_TESTS_AT_ONCE")
            .env_remove("SANDHILL_LIQUID")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("GITHUB_ACTIONS");
        command
    }

    fn lock(&self) -> PathBuf {
        self.root.join("stand-in.lock")
    }

    /// What cargo was asked, a line each time.
    fn asked(&self) -> String {
        std::fs::read_to_string(self.root.join("asked")).unwrap()
    }
}

#[track_caller]
fn has(said: &str, line: &str) {
    assert!(said.lines().any(|l| l.trim() == line), "{line}\n--\n{said}");
}

#[test]
fn a_run_counts_every_test() {
    let project = project("all")
        .has("one", "lib", "one", "a::b ok\na::c ok")
        .has("one", "test", "big", "first ok\nsecond ok\nlong hand");
    let (said, result) = project.run(&["--workspace", "--no-fail-fast"]);
    assert_eq!(result, 0, "{said}");
    assert!(
        said.contains("\n4 tests: 4 passed, 0 failed; 1 more run only by hand. "),
        "{said}"
    );
    assert!(said.ends_with("\nNo test was skipped.\n"), "{said}");
    assert_eq!(
        project.asked(),
        "cargo test --no-run --message-format=json-render-diagnostics --workspace\n\
         cargo test --doc --workspace --\n"
    );
}

#[test]
fn names_choose_the_tests() {
    let project = project("names")
        .has("one", "lib", "one", "a::b ok\na::c ok")
        .has("one", "test", "big", "first ok\nsecond ok\nlong hand");
    let (said, result) = project.run(&["-p", "one", "--test", "big", "second"]);
    assert_eq!(result, 0, "{said}");
    assert!(said.contains("\n1 test: 1 passed, 0 failed. "), "{said}");
    // Programs were named, so there are no examples to run.
    assert_eq!(project.asked().lines().count(), 1, "{}", project.asked());
    let (said, _) = project.run(&["--", "--ignored"]);
    assert!(said.contains("\n1 test: 1 passed, 0 failed. "), "{said}");
    // Shown at once, as with cargo.
    let (said, _) = project.run(&["first", "--", "--exact", "--nocapture"]);
    has(&said, "test first ... ok");
}

/// However a test ends, the run says so, and with which line it runs again.
#[test]
fn a_test_that_fails_or_never_ends_fails_the_run() {
    let project = project("bad")
        .has("small", "lib", "small", "s::ok ok\ns::bad fails\ns::end ok")
        .has("cut", "bin", "cut", "c::ok ok\nc::off breaks\nc::after ok")
        .has(
            "big",
            "test",
            "big",
            "good ok\nbad fails\noff breaks\ngone leaves\nlate badly",
        );
    let (said, result) = project.run(&["--release"]);
    assert_eq!(result, 101, "{said}");
    assert!(
        said.contains("\n11 tests: 4 passed, 3 failed, 4 never ended. "),
        "{said}"
    );
    let list = |after: &str| -> Vec<String> {
        let lines = said.lines().skip_while(|line| *line != after).skip(1);
        let mut names: Vec<String> = lines
            .take_while(|line| line.starts_with("  "))
            .map(|line| line.trim().to_string())
            .collect();
        names.sort();
        names
    };
    assert_eq!(list("Failed:"), ["big::bad", "big::late", "small::s::bad"]);
    assert_eq!(
        list("Never ended:"),
        ["big::gone", "big::off", "cut::c::after", "cut::c::off"]
    );
    has(
        &said,
        "tools/test.sh -p small --lib --release -- --exact s::bad",
    );
    has(
        &said,
        "tools/test.sh -p cut --bin cut --release -- --exact c::off c::after",
    );
    // What the bad ones printed, and nothing of the good ones.
    assert!(said.contains("what it printed"), "{said}");
    assert!(said.contains("it broke off here"), "{said}");
    assert!(!said.contains("test good ... ok"), "{said}");
    assert!(!said.contains("test s::ok ... ok"), "{said}");
    assert!(said.ends_with("The run failed, and no skipped test was recorded.\n"));
}

/// With `--second-go` a test that failed runs once more by itself, and only
/// one that fails again fails the run. Many that failed don't run again.
#[test]
fn a_second_go_tells_a_bad_moment_from_a_fault() {
    let tests = "good ok\nnow_and_then once\nbad fails";
    let project = project("second").has("big", "test", "big", tests);
    let liquid = ["env", "SANDHILL_LIQUID=1"];
    let (said, result) = project.run_by(&liquid, &["--second-go", "--test", "big"]);
    assert_eq!(result, 101, "{said}");
    assert!(said.contains("\n3 tests: 2 passed, 1 failed. "), "{said}");
    let after = |line: &str| said.lines().skip_while(|l| *l != line).nth(1);
    assert_eq!(after("Failed:"), Some("  big::bad"), "{said}");
    let second = "Passed only the second time, by itself:";
    assert_eq!(after(second), Some("  big::now_and_then"), "{said}");
    // On the look that it failed with.
    has(
        &said,
        "SANDHILL_LIQUID=1 tools/test.sh -p big --test big -- --exact bad",
    );
    // Alone, a bad moment doesn't fail the run.
    let project = self::project("moment").has("big", "test", "big", "now_and_then once");
    let (said, result) = project.run(&["--second-go"]);
    assert_eq!(result, 0, "{said}");

    let many: Vec<String> = (0..11).map(|n| format!("t{n} once")).collect();
    let project = self::project("many").has("big", "test", "big", &many.join("\n"));
    let (said, result) = project.run(&["--second-go"]);
    assert_eq!(result, 101, "{said}");
    assert!(said.contains("\n11 tests: 0 passed, 11 failed. "), "{said}");
}

/// A side's big tests are one program, `all`, and are said by their files. The
/// ones that go by the clock still run last.
#[test]
fn a_joined_programs_tests_are_said_by_their_files() {
    let tests = "kernel_language::quick ok\nplots::shown ok\nplots::bad fails";
    let project = project("joined").has("side", "test", "all", tests);
    let (said, result) = project.run(&["--", "--test-threads", "1"]);
    assert_eq!(result, 101, "{said}");
    let at = |line: &str| {
        said.find(line)
            .unwrap_or_else(|| panic!("{line}\n--\n{said}"))
    };
    assert!(
        at(" s  plots::shown") < at(" s  kernel_language::quick"),
        "{said}"
    );
    has(&said, "plots::bad");
    has(
        &said,
        "tools/test.sh -p side --test all -- --exact plots::bad",
    );
    assert!(!said.contains("all::"), "{said}");
}

#[test]
fn what_it_does_not_know_is_left_to_cargo() {
    let project = project("cargo");
    let (_, result) = project.run(&["--doc", "-p", "one", "--", "--color", "never"]);
    assert_eq!(result, 0);
    assert_eq!(
        project.asked(),
        "cargo test --doc -p one -- --color never\n"
    );
}

/// Cargo builds libraries again when Apple's or Python's variables change, so
/// it gets what `cargo test` typed by hand would.
#[test]
fn cargo_gets_the_environment_as_it_is() {
    let project = project("environment").has("one", "test", "big", "first ok");
    let mut run = project.command(&[], &[]);
    for name in ["LANG", "LC_ALL", "LC_CTYPE", "SDKROOT", "CPATH"] {
        run.env_remove(name);
    }
    assert!(run.output().unwrap().status.success());
    let env = std::fs::read_to_string(project.root.join("asked.env")).unwrap();
    for name in ["LC_CTYPE", "SDKROOT", "CPATH", "LIBRARY_PATH", "MANPATH"] {
        let given = std::env::var(name).ok();
        let got = env
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{name}=")));
        let given = given.filter(|_| ["LIBRARY_PATH", "MANPATH"].contains(&name));
        assert_eq!(got, given.as_deref(), "{name}");
    }
}

#[test]
fn both_sides_are_built_and_run_as_one() {
    let project = project("both").has("one", "test", "big", "first ok");
    let (said, result) = project.run(&["--both"]);
    assert_eq!(result, 0, "{said}");
    // The stand-in gives the same program for the project and for app/.
    assert!(said.contains("\n2 tests: 2 passed, 0 failed. "), "{said}");
    let build = "cargo test --no-run --message-format=json-render-diagnostics";
    assert_eq!(project.asked(), format!("{build} --workspace\n{build}\n"));
}

/// Two full runs on one Mac take turns, and a few named tests don't wait.
#[cfg(target_os = "macos")]
#[test]
fn one_full_run_goes_at_a_time() {
    use std::io::{BufRead as _, BufReader};
    let many: Vec<String> = (0..101).map(|n| format!("t{n} ok")).collect();
    let project = project("turns").has("one", "test", "big", &many.join("\n"));
    let lock = std::fs::File::create(project.lock()).unwrap();
    lock.lock().unwrap();
    let (said, result) = project.run(&["t7"]);
    assert_eq!((result, said.contains("waits")), (0, false), "{said}");
    let mut waits = project
        .command(&[], &[])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(waits.stdout.take().unwrap()).lines();
    let first = said.next().unwrap().unwrap();
    assert!(first.starts_with("Another full run is on"), "{first}");
    lock.unlock().unwrap();
    assert!(said.next().unwrap().unwrap().starts_with("Its turn came"));
    let rest: Vec<String> = said.map(Result::unwrap).collect();
    assert!(waits.wait().unwrap().success(), "{}", rest.join("\n"));
    assert!(rest.iter().any(|l| l.starts_with("101 tests: 101 passed")));
    // Started inside its own turn, as the rule was until then, it goes on.
    let path = project.lock();
    let turn = ["/usr/bin/lockf", "-k", path.to_str().unwrap()];
    let (said, result) = project.run_by(&turn, &[]);
    assert_eq!((result, said.contains("waits")), (0, false), "{said}");
}
