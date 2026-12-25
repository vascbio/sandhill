#!/bin/sh
# Runs `cargo test` in the current folder with the arguments given, and
# says at the end which tests were skipped, and why:
#
#   tools/test.sh --workspace          the daemon, from the project's root
#   ../tools/test.sh                   the app, from app/
#
# A test that lacks a package, a kernel or an agent passes without checking
# anything (crates/proto/src/skips.rs). On GitHub the same goes on the run's
# summary page. The result is cargo's alone: a skip never fails a run.
#
#   tools/test.sh --said FILE [text|page] [RESULT]    only a file's summary,
#                                                     or standard input's (-)

# Reads a run's file, `all|part|ran<TAB>test<TAB>what<TAB>why` a line, and
# writes it by what was missing, as text or as GitHub's Markdown. With
# cargo's result, a run that failed is not said to have skipped nothing: its
# tests may never have started.
said() {
  LC_ALL=C sort -u -t "$(printf '\t')" -k1,1 -k4,4 -k2,2 -k3,3 "$1" | LC_ALL=C awk -F '\t' -v page="$2" -v result="${3:-0}" '
    # In a page, what R or Python said must not act as Markdown or HTML.
    function plain(s) {
      if (page != "page") return s
      gsub(/&/, "\\&amp;", s); gsub(/</, "\\&lt;", s); gsub(/>/, "\\&gt;", s)
      gsub(/\|/, "\\&#124;", s); gsub(/`/, "\\&#96;", s); gsub(/\*/, "\\&#42;", s)
      gsub(/_/, "\\&#95;", s); gsub(/\[/, "\\&#91;", s)
      return s
    }
    function count(n, one, more) { return n " " (n == 1 ? one : more) }
    NF >= 4 { kind[++lines] = $1; test[lines] = $2; what[lines] = $3; why[lines] = $4 }
    NF >= 4 && $1 == "ran" { ran[$2] = 1 }
    END {
      for (i = 1; i <= lines; i++) if (kind[i] == "all" && !(test[i] in ran)) {
        if (!(test[i] in whole)) { whole[test[i]] = 1; tests++ }
        if (!(why[i] in n)) order[++reasons] = why[i]
        list[why[i], ++n[why[i]]] = test[i]
      }
      # A test left out altogether has no parts to name.
      for (i = 1; i <= lines; i++) if (kind[i] != "ran" && !(test[i] in whole)) {
        if (!(test[i] in partly)) { partly[test[i]] = 1; some++ }
        parts[++left] = test[i] (what[i] == "" ? "" : ": " what[i]); partwhy[left] = why[i]
      }
      if (!tests && !some) {
        print (result == 0 ? "No test was skipped." : "The run failed, and no skipped test was recorded.")
        exit
      }
      head = tests ? count(tests, "test was", "tests were") " skipped" : "No test was skipped"
      if (some) head = head (tests ? ", and " : ", but ") count(some, "test", "tests") " left out a part"
      nothing = (tests == 1 ? "It counts" : "They count") " as passed, but checked nothing here."
      if (page == "page") {
        print "### " head "\n"
        if (tests) print nothing "\n\n| What is missing | Tests |\n| --- | --- |"
        for (i = 1; i <= reasons; i++) {
          row = "| " plain(order[i]) " (" n[order[i]] ") | "
          for (j = 1; j <= n[order[i]]; j++) row = row (j > 1 ? "<br>" : "") plain(list[order[i], j])
          print row " |"
        }
        if (left) print "\n| Left out of a test that ran | What is missing |\n| --- | --- |"
        for (i = 1; i <= left; i++) print "| " plain(parts[i]) " | " plain(partwhy[i]) " |"
        exit
      }
      print head "." (tests ? " " nothing : "")
      for (i = 1; i <= reasons; i++) {
        print "  " order[i] " (" n[order[i]] ")"
        for (j = 1; j <= n[order[i]]; j++) print "    " list[order[i], j]
      }
      if (left) print "  Left out of tests that ran:"
      for (i = 1; i <= left; i++) print "    " parts[i] ": " partwhy[i]
    }'
}

if [ "$1" = --said ]; then
  said "$2" "${3:-text}" "${4:-0}"
  exit
fi

file=$(mktemp "${TMPDIR:-/tmp}/sandhill-skipped.XXXXXX") || exit 1
trap 'rm -f "$file"' EXIT
SANDHILL_SKIPPED_TESTS=$file cargo test "$@"
result=$?
echo
said "$file" text "$result"
if [ -n "$GITHUB_STEP_SUMMARY" ]; then
  said "$file" page "$result" >> "$GITHUB_STEP_SUMMARY"
fi
exit "$result"
