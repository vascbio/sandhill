"""The part of tools/test.sh that runs the tests, given cargo test's arguments
(docs/design/done/slimmer-tests-plan.md, section 2.2). Needs Python 3.9 and nothing
installed.

Cargo builds the test programs, and each names its tests. A crate's small
tests stay the one program they are; every other test is a process of its own,
several at a time and the longest first. A test that was named and didn't end
fails the run.
"""

import concurrent.futures
import contextlib
import fcntl
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

TOOLS = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(TOOLS)
SCRIPT = os.path.join(TOOLS, "test.sh")
ON_MAC = sys.platform == "darwin"

# On a Mac that several people or agents work on, one full run goes at a time.
# More tests than FULL, each a process of its own, are a full run.
LOCK = os.environ.get("SANDHILL_TESTS_LOCK", "/private/tmp/sandhill-full-tests.lock")
FULL = 100
# With `--second-go`, at most this many that failed run again.
A_BAD_MOMENT = 10

# These check that an answer comes within one to four seconds while a kernel is
# busy. They run last, and never more than FEW beside each other.
BY_THE_CLOCK = (
    "kernel_language::",
    "console_prompt::",
    "console_prompt_python::",
    "step_runs::an_update_does_not_wait_for_a_step",
)
FEW = 4

# The program that holds all big tests of a side (tests/all.rs), each named by
# its file already: `plots::r_plots_show_up`. crates/proto/src/skips.rs leaves
# this name out as well.
JOINED = "all"

# Cargo's options that take a value, those that choose packages and programs,
# and those with which cargo does it all, as `cargo test` would.
VALUED = set(
    "-p --package --exclude --bin --example --test --bench -F --features -j --jobs "
    "--profile --target --target-dir --color --config --manifest-path --lockfile-path -Z -C".split()
)
PACKAGES = {"--workspace", "--all", "-p", "--package", "--exclude"}
PROGRAMS = set("--lib --bins --bin --examples --example --tests --test --all-targets".split())
CARGOS = set("--doc --no-run --bench --benches --message-format --unit-graph --help -h".split())
# What this script knows of the arguments after `--`.
BY_HAND = {"--ignored", "--include-ignored"}
SHOWN = {"--nocapture", "--no-capture", "--show-output"}

RESULT = re.compile(r"test result: \w+\. (\d+) passed; (\d+) failed; ")
FAILURES = re.compile(r"\nfailures:\n((?:    \S+\n)+)\s*test result: FAILED")
ENDED = re.compile(r"test (\S+)(?: - should panic)? \.\.\. (ok|FAILED)")


class CargoFailed(Exception):
    """The tests don't build, or a program doesn't name its own."""


def say(text=""):
    print(text, flush=True)


def output_of(command, **more):
    """What a program prints that isn't a test, and its exit."""
    done = subprocess.run(
        command, stdout=subprocess.PIPE, encoding="utf-8", errors="replace", **more
    )
    return done.stdout, done.returncode


class Asked:
    """The arguments: what cargo builds, and which tests run and how."""

    def __init__(self, args):
        self.both = self.programs = self.shown = self.second_go = False
        self.at_once = None
        # Something this script doesn't know is left to cargo.
        self.cargos = False
        # For cargo; which tests; and what a second run needs of the first's.
        self.build, self.choice, self.kept = [], [], []
        cut = args.index("--") if "--" in args else len(args)
        rest = iter(args[:cut])
        for arg in rest:
            name, equals, _ = arg.partition("=")
            words = [arg]
            if arg == "--both":
                self.both = True
            elif arg == "--second-go":
                self.second_go = True
            elif arg == "--no-fail-fast":
                # It always runs them all.
                pass
            elif not arg.startswith("-"):
                # `cargo test NAME` is `cargo test -- NAME`.
                self.choice.append(arg)
            else:
                if name in VALUED and not equals:
                    words += [value for value in [next(rest, None)] if value]
                self.cargos |= name in CARGOS
                self.programs |= name in PROGRAMS
                self.build += words
                self.kept += [] if name in PACKAGES | PROGRAMS else words
        rest = iter(args[cut + 1 :])
        for arg in rest:
            name, _, value = arg.partition("=")
            if name == "--test-threads":
                self.at_once = int(value or next(rest))
            elif name == "--skip":
                self.choice += ["--skip", value or next(rest)]
            elif arg in SHOWN:
                self.shown = True
            elif arg in BY_HAND or arg == "--exact" or not arg.startswith("-"):
                self.choice.append(arg)
            else:
                self.cargos = True
        self.by_hand = bool(BY_HAND & set(self.choice))


class Program:
    """One test program that cargo built, and the tests it names."""

    def __init__(self, folder, artifact):
        self.folder, self.exe = folder, artifact["executable"]
        self.name, kinds = artifact["target"]["name"], artifact["target"]["kind"]
        self.own_file = "test" in kinds
        self.chosen_by = "--lib" if "lib" in kinds else f"--{kinds[0]} {self.name}"
        # `path+file:///…/crates/daemon#sandhill-daemon@0.1.0`, or `…/link#0.1.0`.
        path, _, version = artifact["package_id"].partition("#")
        self.package = version.split("@")[0] if "@" in version else path.rsplit("/", 1)[-1]
        self.cwd = os.path.dirname(artifact["manifest_path"])
        self.env = dict(os.environ, CARGO_MANIFEST_DIR=self.cwd)

    def names(self, choice):
        command = [self.exe, *choice, "--list", "--format", "terse"]
        said, failed = output_of(command, cwd=self.cwd, env=self.env, stdin=subprocess.DEVNULL)
        if failed:
            say(f"{self.exe} doesn't name its tests (exit {failed})")
            raise CargoFailed(101)
        return [line[: -len(": test")] for line in said.splitlines() if line.endswith(": test")]

    def list(self, asked):
        named = self.names(asked.choice)
        self.by_hand = set() if asked.by_hand else set(self.names([*asked.choice, "--ignored"]))
        self.tests = [test for test in named if test not in self.by_hand]
        return self

    def called(self, test):
        """A test's name in what a run says."""
        return test if self.own_file and self.name == JOINED else f"{self.name}::{test}"


class Job:
    """A process: one test, or a crate's small tests together."""

    def __init__(self, program, tests, more, room=1):
        self.program, self.tests, self.room = program, tests, room
        self.command, self.env = [program.exe, *more], program.env
        if program.own_file:
            self.label = program.called(tests[0])
        else:
            self.label = f"{program.name}, its {len(tests):,} small tests"
        self.by_the_clock = self.label.startswith(BY_THE_CLOCK)
        self.key = f"{program.package}\t{self.label}"

    def start(self, folder):
        self.output = os.path.join(folder, str(id(self)))
        self.began = time.time()
        with open(self.output, "wb") as out:
            self.process = subprocess.Popen(
                self.command,
                cwd=self.program.cwd,
                env=self.env,
                stdin=subprocess.DEVNULL,
                stdout=out,
                stderr=subprocess.STDOUT,
                start_new_session=True,
            )

    def end(self, status):
        self.seconds = time.time() - self.began
        code = -os.WTERMSIG(status) if os.WIFSIGNALED(status) else os.WEXITSTATUS(status)
        self.process.returncode = code
        self.how = f"signal {-code}" if code < 0 else f"exit {code}"
        with open(self.output, encoding="utf-8", errors="replace") as out:
            self.text = out.read()
        os.remove(self.output)
        results, listed = RESULT.findall(self.text), FAILURES.findall(self.text)
        self.passed, failed = map(int, results[-1]) if results else (0, 0)
        self.failed, self.lost = listed[-1].split() if listed else [], []
        if self.passed + failed != len(self.tests):
            # A program that broke off gives no result. A test that it hadn't
            # spoken of by then is lost.
            spoken = dict(ENDED.findall(self.text))
            self.failed = [test for test in self.tests if spoken.get(test) == "FAILED"]
            self.lost = [test for test in self.tests if test not in spoken]
            self.passed = len(self.tests) - len(self.failed) - len(self.lost)
        if code and not self.failed and not self.lost:
            self.failed, self.passed = self.tests, 0
        self.ok = not self.failed and not self.lost

    def printed(self):
        """All it printed, but no line for each small test that passed."""
        text = self.text
        if len(self.tests) > 1:
            text = re.sub(r"(?m)^test \S+( - should panic)? \.\.\. (ok|ignored.*)\n", "", text)
        return f"---- {self.label} ({self.how}) printed:\n{text.strip()}\n----"


def build(sides):
    """Builds each side's test programs, and has them name their tests."""
    programs = []
    for folder, asked in sides:
        command = ["cargo", "test", "--no-run", "--message-format=json-render-diagnostics"]
        command += asked.build
        built = []
        with subprocess.Popen(
            command, cwd=folder, stdout=subprocess.PIPE, encoding="utf-8"
        ) as cargo:
            for line in cargo.stdout or []:
                message = json.loads(line) if line.startswith("{") else {}
                if message.get("executable") and message["profile"]["test"]:
                    built.append(Program(folder, message))
        if cargo.returncode:
            raise CargoFailed(cargo.returncode)
        # Several at a time: macOS looks at a new program for two seconds.
        with concurrent.futures.ThreadPoolExecutor(16) as pool:
            programs += pool.map(lambda program: program.list(asked), built)
    return programs


def jobs_of(programs, asked, at_once, times):
    """The processes, in the order they start."""
    jobs = []
    for program in programs:
        if program.own_file:
            hand = ["--include-ignored"] if asked.by_hand else []
            jobs += [Job(program, [test], ["--exact", *hand, test]) for test in program.tests]
        elif program.tests:
            room = max(1, at_once // 2) if len(program.tests) > FULL else 1
            more = [*asked.choice, "--test-threads", str(at_once)]
            jobs.append(Job(program, program.tests, more, room))
    # One that no run has timed yet may be long.
    unknown = 30 if times else 0
    jobs.sort(key=lambda job: (job.by_the_clock, -job.room, -times.get(job.key, unknown)))
    return jobs


def made(command):
    """The disk that one of the Mac's own commands made."""
    said, failed = output_of(command, stderr=subprocess.DEVNULL)
    disk = re.search(r"(?:/dev/|Disk from APFS operation: )(disk\w+)", said)
    if failed or not disk:
        raise OSError(f"{' '.join(command[:3])} failed")
    return disk[1]


@contextlib.contextmanager
def memory_disk(jobs):
    """A folder in the computer's memory for the temporary files of a crate's
    small tests. Some save files as Sandhill does, so that they outlast a power
    cut, thousands of times, and a real disk takes 5 ms for each. Where it
    can't be had, they use the disk."""
    folder = disk = None
    jobs = [job for job in jobs if len(job.tests) > FULL]
    try:
        if jobs and ON_MAC:
            try:
                disk = made(["hdiutil", "attach", "-nomount", "ram://4194304"])
                # The Mac's own format, so that names and times are kept as usual.
                volumes = made(["diskutil", "apfs", "createContainer", disk])
                add = ["diskutil", "apfs", "addVolume", volumes, "APFS", "tests", "-nomount"]
                volume = made(add)
                # A short path, as a socket's holds 104 bytes at most, and
                # through a link, /tmp, as the Mac's usual one.
                folder = tempfile.mkdtemp(prefix="sandhill-", dir="/tmp")
                mount = ["diskutil", "mount", "nobrowse", "-mountPoint", folder, volume]
                subprocess.run(mount, stdout=subprocess.DEVNULL, check=True)
            except (OSError, subprocess.CalledProcessError) as error:
                say(f"No disk in memory for the small tests, so they use the real one: {error}")
                jobs = []
        elif jobs and os.access("/dev/shm", os.W_OK):
            folder = tempfile.mkdtemp(prefix="sandhill-", dir="/dev/shm")
        for job in jobs if folder else []:
            job.env = dict(job.env, TMPDIR=folder)
        yield
    finally:
        if disk:
            output_of(["hdiutil", "detach", "-force", disk], stderr=subprocess.DEVNULL)
        if folder:
            shutil.rmtree(folder, ignore_errors=True)


def run(jobs, at_once, folder, shown):
    """Runs them, and says of each how it ended."""
    waiting, running, ended = list(jobs), {}, []
    only = shown and len(jobs) == 1
    try:
        while waiting or running:
            while waiting:
                places = min(FEW, at_once) if waiting[0].by_the_clock else at_once
                if sum(job.room for job in running.values()) + waiting[0].room > places:
                    break
                job = waiting.pop(0)
                job.start(folder)
                running[job.process.pid] = job
            pid, status = follow(jobs[0]) if only else os.wait()
            job = running.pop(pid)
            job.end(status)
            ended.append(job)
            say(f"{'ok' if job.ok else 'FAILED':<6} {job.seconds:7.1f} s  {job.label}")
            if not only and (shown or not job.ok):
                say(job.printed())
    finally:
        for job in running.values():
            say(f"Stopped after {time.time() - job.began:.0f} s: {job.label}")
            # One that has just ended by itself can't be stopped any more.
            with contextlib.suppress(ProcessLookupError, PermissionError):
                os.killpg(job.process.pid, signal.SIGKILL)
    return ended


def second_go(ended, folder):
    """Runs each that failed once more, by itself, and gives those that passed
    then: some fail now and then on a busy computer. Many that failed are no
    bad moment, and stay failed."""
    failed = [job for job in ended if not job.ok]
    if not failed or len(failed) > A_BAD_MOMENT:
        return []
    say("\nOnce more, each by itself:")
    for job in failed:
        job.room = 1
    run(failed, 1, folder, False)
    passed = [job.label for job in failed if job.ok]
    if passed and "GITHUB_ACTIONS" in os.environ:
        say(f"::warning title=Passed only the second time::{', '.join(passed)}")
    return passed


def follow(job):
    """Shows what the only test prints while it runs, and waits for its end."""
    pid = status = 0
    with open(job.output, encoding="utf-8", errors="replace") as out:
        while not pid:
            time.sleep(0.05)
            pid, status = os.waitpid(job.process.pid, os.WNOHANG)
            print(out.read(), end="", flush=True)
    return pid, status


def documentation(folder, asked):
    """The examples in the documentation, which only cargo can run: whether
    they failed, and how many there are."""
    command = ["cargo", "test", "--doc", *asked.build, "--", *asked.choice]
    said, failed = output_of(command, cwd=folder, stderr=subprocess.STDOUT)
    if failed:
        say(said)
    return failed, sum(int(a) + int(b) for a, b in RESULT.findall(said))


def in_its_turn():
    """Whether a program that started this one holds the lock already, as in
    `lockf -k FILE tools/test.sh`."""
    pid = os.getppid()
    while pid > 1:
        said = output_of(["ps", "-o", "ppid=", "-o", "command=", "-p", str(pid)])[0].split()
        if len(said) < 2:
            return False
        names = [os.path.basename(word) for word in said[1:]]
        if names[0] == "lockf" and os.path.basename(LOCK) in names:
            return True
        pid = int(said[0])
    return False


def take_turn():
    """Waits until no other full run goes on. Gives the lock, held until this
    program ends, and whether it waited."""
    lock = open(LOCK, "a")
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return lock, False
    except BlockingIOError:
        if in_its_turn():
            return lock, False
    say(f"Another full run is on; this one waits for its turn since {time.strftime('%H:%M')}.")
    fcntl.flock(lock, fcntl.LOCK_EX)
    say(f"Its turn came at {time.strftime('%H:%M')}.")
    return lock, True


def times_file():
    """How long each test took the last time on this computer, for all working
    folders of the repository: beside its history, and so never committed."""
    git = ["git", "-C", ROOT, "rev-parse", "--path-format=absolute", "--git-common-dir"]
    said, failed = output_of(git, stderr=subprocess.DEVNULL)
    return "" if failed else os.path.join(said.strip(), "sandhill-test-times.tsv")


def read_times(file):
    try:
        with open(file, encoding="utf-8") as lines:
            timed = [line.rstrip("\n").rsplit("\t", 1) for line in lines]
        return {key: float(seconds) for key, seconds in timed}
    except (OSError, ValueError):
        return {}


def add_times(file, ended):
    times = read_times(file)
    times.update((job.key, job.seconds) for job in ended if job.ok and job.program.own_file)
    if file and times:
        new = f"{file}.{os.getpid()}"
        with open(new, "w", encoding="utf-8") as lines:
            lines.writelines(f"{key}\t{seconds:.1f}\n" for key, seconds in sorted(times.items()))
        os.replace(new, file)


def again(ended, asked):
    """A line for each package that runs only its failed tests again."""
    found = {}
    # On Liquid Glass or without it, if this run was told which.
    look = os.environ.get("SANDHILL_LIQUID")
    look = f"SANDHILL_LIQUID={look} " if look else ""
    for job in ended:
        if not job.ok:
            program = job.program
            programs, tests = found.setdefault((program.folder, program.package), ({}, []))
            programs[program.chosen_by] = True
            tests += job.failed + job.lost
    for (folder, package), (programs, tests) in found.items():
        inside = f"cd {os.path.relpath(folder, ROOT)} && " if folder != ROOT else ""
        # A program that broke off early lost hundreds: all of it runs again.
        chosen = ["--exact", *tests] if len(tests) < FULL else []
        hand = ["--include-ignored"] if asked.by_hand else []
        line = ["-p", package, *programs, *asked.kept, "--", *hand, *chosen]
        yield f"{inside}{look}{os.path.relpath(SCRIPT, folder)} {' '.join(line)}"


def report(ended, programs, documented, asked, at_once, minutes, by_itself):
    """Says what came of the run, and whether all is well."""
    named = sum(len(program.tests) for program in programs) + documented
    by_hand = sum(len(program.by_hand) for program in programs)
    passed = sum(job.passed for job in ended) + documented
    failed = [job.program.called(test) for job in ended for test in job.failed]
    lost = [job.program.called(test) for job in ended for test in job.lost]
    added = sum(job.seconds for job in ended) / 60
    say(
        f"\n{named:,} test{'' if named == 1 else 's'}: {passed:,} passed, {len(failed):,} failed"
        + (f", {len(lost):,} never ended" if lost else "")
        + (f"; {by_hand} more run only by hand" if by_hand else "")
        + f". {minutes:.1f} minutes, {added:.1f} added up, {at_once} at once."
    )
    slowest = sorted((job for job in ended if job.program.own_file), key=lambda job: -job.seconds)
    if len(slowest) > 10:
        lines = [f"{job.seconds:6.1f} s  {job.label}" for job in slowest[:10]]
        say("\n  ".join(["The ten slowest:", *lines]))
    told = (
        ("Failed:", failed),
        ("Never ended:", lost),
        ("Passed only the second time, by itself:", by_itself),
    )
    for what, tests in told:
        if tests:
            more = [f"and {len(tests) - FULL:,} more"] if len(tests) > FULL else []
            say("\n  ".join([what, *tests[:FULL], *more]))
    if failed or lost:
        say("\n  ".join(["To run only these again:", *again(ended, asked)]))
    # Whatever came of it, each test that was named is counted once.
    counted = passed + len(failed) + len(lost) == named
    if not counted:
        say("The tests that ended are not as many as were named.")
    return counted and not failed and not lost


def tests(args, folder):
    """Runs the tests that `cargo test ARGS` would, and gives its result."""
    asked = Asked(args)
    if asked.cargos:
        return subprocess.call(["cargo", "test", *args])
    sides = [(folder, asked)]
    if asked.both:
        sides = [(ROOT, Asked(["--workspace", *args])), (os.path.join(ROOT, "app"), asked)]
    at_once = asked.at_once or int(os.environ.get("SANDHILL_TESTS_AT_ONCE") or 0)
    at_once = at_once or min(16, os.cpu_count() or 1)
    programs = build(sides)
    big = sum(len(program.tests) for program in programs if program.own_file)
    lock = None
    if ON_MAC and LOCK and big > FULL and "GITHUB_ACTIONS" not in os.environ:
        lock, waited = take_turn()
        if waited:
            # The code may have changed meanwhile.
            programs = build(sides)
    times, began = times_file(), time.time()
    jobs = jobs_of(programs, asked, at_once, read_times(times))
    with tempfile.TemporaryDirectory(prefix="sandhill-tests-") as output, memory_disk(jobs):
        ended = run(jobs, at_once, output, asked.shown)
        by_itself = second_go(ended, output) if asked.second_go else []
    add_times(times, ended)
    # As cargo does, unless some programs were named. Only a library has any.
    libraries = {program.folder for program in programs if program.chosen_by == "--lib"}
    if asked.programs:
        libraries = set()
    documented = [documentation(*side) for side in sides if side[0] in libraries]
    minutes = (time.time() - began) / 60
    examples = sum(n for _, n in documented)
    well = report(ended, programs, examples, asked, at_once, minutes, by_itself)
    if lock:
        lock.close()
    return 0 if well and not any(failed for failed, _ in documented) else 101


def main():
    # Told to stop, it stops the tests as well.
    for number in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(number, lambda number, _: sys.exit(128 + number))
    if os.environ.get("LANG", "C") == "C" and os.environ.get("LC_CTYPE") == "C.UTF-8":
        # Python's own doing, which the tests' programs would inherit.
        del os.environ["LC_CTYPE"]
    with tempfile.NamedTemporaryFile(prefix="sandhill-skipped-") as skipped:
        # Each test that is skipped adds a line (crates/proto/src/skips.rs).
        os.environ["SANDHILL_SKIPPED_TESTS"] = skipped.name
        try:
            result = tests(sys.argv[1:], os.getcwd())
        except CargoFailed as failed:
            result = failed.args[0]
        except KeyboardInterrupt:
            return 130
        say()
        said = ["sh", SCRIPT, "--said", skipped.name]
        subprocess.call([*said, "text", str(result)])
        if os.environ.get("GITHUB_STEP_SUMMARY"):
            with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as page:
                subprocess.call([*said, "page", str(result)], stdout=page)
    return result


if __name__ == "__main__":
    sys.exit(main())
