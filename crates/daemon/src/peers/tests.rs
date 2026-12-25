use super::*;

/// `line` as `ps` shows it, one program a line, nearest first. The terminal
/// `a1` is Claude Code's, `b2` is a shell and `c3` a job.
fn agents_line(line: &[&str]) -> bool {
    let program = |line: &&str| Program {
        path: String::new(),
        args: line.split(' ').map(str::to_owned).collect(),
    };
    let kind = |id: &str| match id {
        "a1" => Some("claude".to_owned()),
        "b2" => Some("shell".to_owned()),
        "c3" => Some("job".to_owned()),
        _ => None,
    };
    started_by_agent(line.iter().map(program), kind)
}

const CONVERSATION: &str =
    "/x/sandhilld terminal-host --dir /home/me/.sandhill/terminals/a1 --cwd /p";
const TAB: &str = "/x/sandhilld terminal-host --dir /home/me/.sandhill/terminals/b2 --cwd /p";
const JOB: &str = "/x/sandhilld terminal-host --dir /home/me/.sandhill/terminals/c3 --cwd /p";
const ELSEWHERE: &str = "/x/sandhilld terminal-host --dir /tmp/test/terminals/d4 --cwd /p";
const ATTACH: &str = "/x/sandhilld attach --start --confirm-exit";
const SERVE: &str = "/x/sandhilld --state-dir /home/me/.sandhill serve --started-by app";

#[test]
fn what_runs_in_an_agents_conversation_is_the_agents() {
    assert!(agents_line(&[
        ATTACH,
        "/bin/zsh -c x",
        "claude",
        CONVERSATION
    ]));
    assert!(agents_line(&[
        "python3 x.py",
        "sh -c y",
        "sh -c x",
        "claude",
        CONVERSATION
    ]));
    // Whatever its program is called.
    assert!(agents_line(&[
        "python3 x.py",
        "2.1.3 --model opus",
        CONVERSATION
    ]));
    // A daemon that it tries, with a terminal of that one's.
    assert!(agents_line(&[
        "python3 x.py",
        "-zsh",
        ELSEWHERE,
        SERVE,
        "claude",
        CONVERSATION
    ]));
}

#[test]
fn a_tab_is_the_agents_only_below_the_agent() {
    for agent in [
        "claude",
        "/Users/me/.local/bin/claude --resume",
        "codex",
        "/opt/homebrew/bin/codex resume",
        "node /usr/local/bin/codex",
        "/usr/bin/node --no-warnings --enable-source-maps /usr/local/bin/claude --resume",
        "/bin/sh /Users/me/bin/claude",
    ] {
        assert!(
            agents_line(&[ATTACH, "/bin/zsh -c x", agent, "-zsh", TAB]),
            "{agent}"
        );
        assert!(agents_line(&[agent, "-zsh", TAB]), "{agent}");
        // The agent started a tab's worth of daemon above it, or runs
        // outside Sandhill.
        assert!(!agents_line(&[
            ATTACH,
            "-zsh",
            TAB,
            SERVE,
            ATTACH,
            agent,
            CONVERSATION
        ]));
        assert!(!agents_line(&[
            ATTACH,
            "/bin/zsh -c x",
            agent,
            "-zsh",
            "login -pf me"
        ]));
        assert!(!agents_line(&[
            ATTACH,
            "-zsh",
            ELSEWHERE,
            SERVE,
            "cargo test",
            agent
        ]));
    }
    for mine in [
        "-zsh",
        "/bin/bash -l",
        "vim claude",
        "less /usr/local/bin/codex",
        "ssh codex",
        "sh -c claude",
        "node server.js claude",
        "python3 claude.py",
        "/Users/me/claude/run",
        "",
    ] {
        assert!(!agents_line(&[ATTACH, mine, "-zsh", TAB]), "{mine}");
        assert!(!agents_line(&[ATTACH, mine, JOB]), "{mine}");
    }
}

/// The app opened from an agent's terminal is still the user's window; the
/// command line tool, which has the app's name, is no window.
#[test]
fn the_apps_own_connection_is_never_an_agents() {
    let app = "/Applications/Sandhill.app/Contents/MacOS/sandhill";
    assert!(!agents_line(&[ATTACH, app]));
    assert!(!agents_line(&[
        ATTACH,
        app,
        "/bin/zsh -c x",
        "claude",
        CONVERSATION
    ]));
    assert!(!agents_line(&[ATTACH, app, "claude", "-zsh", TAB]));
    assert!(agents_line(&[
        "/usr/local/bin/sandhill run x.R",
        "claude",
        CONVERSATION
    ]));
    // Over ssh, and by hand.
    assert!(!agents_line(&[
        ATTACH,
        "sh -c x",
        "sshd: me@notty",
        "sshd: me [priv]"
    ]));
    assert!(!agents_line(&[ATTACH]));
    assert!(!agents_line(&[]));
}

#[test]
fn macs_answer_is_read_up_to_the_environment() {
    let answer = |count: i32, rest: &str| [&count.to_ne_bytes()[..], rest.as_bytes()].concat();
    let program = |path: &str, args: &[&str]| Program {
        path: path.into(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
    };
    let read = |count, rest| Program::parse(&answer(count, rest));
    assert_eq!(
        read(3, "/bin/sh\0\0\0\0sh\0/x/claude\0\0KEY=secret\0A=b\0"),
        Some(program("/bin/sh", &["sh", "/x/claude", ""]))
    );
    assert_eq!(read(0, "/bin/sh\0\0"), Some(program("/bin/sh", &[])));
    assert_eq!(read(2, "/bin/sh"), None);
    assert_eq!(read(-1, "/bin/sh\0sh\0"), None);
    assert_eq!(Program::parse(&[1, 0]), None);
}

/// This test and the `cargo` that runs it, or whatever does.
#[test]
fn a_running_program_and_its_parents_are_read() {
    let mut child = std::process::Command::new("/bin/sh")
        .args(["-c", "read wait", "claude"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // A child shows this program's own arguments until it has become `sh`.
    let sh = || Program::read(child.id()).filter(|sh| sh.args.len() == 4);
    let started = std::time::Instant::now();
    let read = loop {
        if let Some(read) = sh().filter(|read| read.args[2] == "read wait") {
            break read;
        }
        assert!(started.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert_eq!(read.args[1..], ["-c", "read wait", "claude"]);
    assert_eq!(
        ProcessIdentity::parent(child.id()),
        Some(std::process::id())
    );
    // It stops below the program that asks, here the test as the daemon.
    assert_eq!(and_parents(child.id()).count(), 1);
    assert_eq!(and_parents(std::process::id()).count(), 0);
    drop(child.stdin.take());
    child.wait().unwrap();
}
