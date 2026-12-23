#!/bin/sh
# Work on Massif beside other sessions: each task in its own worktree, landed
# on main only as a fast-forward of a clean main checkout (see CLAUDE.md).
#
#   tools/task.sh start <name>   a worktree .worktrees/<name> on a new branch from main
#   tools/task.sh land           from a task's worktree, one session at a time (others
#                                wait their turn): rebase on main, lint and test,
#                                check the version and the notes, fast-forward main,
#                                push it, remove the worktree
#   tools/task.sh install        build the app from a copy of main and install it, one
#                                session at a time; nothing to build when main is installed
#                                already (--force builds it again)
#   tools/task.sh notes          move the notes waiting in .github/notes into the top
#                                section of .github/RELEASE_NOTES.md (before a release)
#   tools/task.sh cargo <args>   run cargo when one of the machine's build slots is free
#                                (MASSIF_BUILD_SLOTS, default 2): every build and test
#                                goes through it, so sessions take turns on the CPU
#   tools/task.sh status         the worktrees, and whether the main checkout is clean
set -eu
export PATH="$HOME/.cargo/bin:$PATH"
# Off where the disk is small (the Mac). On Windows, an edit to the app would
# compile all of it again.
case "$(uname -s)" in MINGW*|MSYS*) ;; *) export CARGO_INCREMENTAL=0 ;; esac

here=$(git rev-parse --show-toplevel)
# The main checkout is the first worktree git lists.
main=$(git -C "$here" worktree list --porcelain | sed -n '1s/^worktree //p')
# What every worktree shares: where installs take turns and say what they
# installed.
common=$(git -C "$main" rev-parse --path-format=absolute --git-common-dir)
lock="$common/massif-install.lock"
land_lock="$common/massif-land.lock"
held=""
build=""

# On a failure, say so plainly: nothing past the failed step was done. An
# install lets go of its turn and of its build, whatever happened.
args="$*"
finish() {
    code=$?
    [ -z "$build" ] || rm -rf "$build"
    [ -z "$held" ] || rm -rf "$held"
    [ -z "${land_turn:-}" ] || rm -rf "$land_turn"  # the land or install turn, held beside a build slot
    [ "$code" -eq 0 ] || echo "tools/task.sh $args: stopped (exit $code). Main moves only once it says \"Landed\"; fix the cause, commit, run it again." >&2
}
trap finish EXIT
trap 'exit 130' INT TERM HUP

clean() { [ -z "$(git -C "$1" status --porcelain --untracked-files=no)" ]; }

# Build caches on an external disk when it is plugged in: each worktree's
# target/ is then a link to a folder of its own there, and the Mac's small
# disk keeps only the sources. MASSIF_BUILD_DISK names the disk (default the
# user's SSD); without it, or with under 10 GB free on it, target/ stays in
# the worktree. Installs always build on the Mac: signing an app bundle on
# exFAT fails on the "._" files macOS writes there.
build_disk=${MASSIF_BUILD_DISK:-"/Volumes/T7 Shield"}
builds="$build_disk/massif-build"
place_target() {
    [ -d "$build_disk" ] && [ -w "$build_disk" ] || return 0
    [ "$(df -g "$build_disk" 2>/dev/null | awk 'NR == 2 { print $4 }')" -ge 10 ] || return 0
    mkdir -p "$builds/$2" && ln -sfn "$builds/$2" "$1/target" && echo "Builds of $2 go to $builds/$2."
}
# The build folder a worktree's target/ links to, removed with it.
drop_target() {
    if [ -L "$1/target" ]; then
        dest=$(readlink "$1/target")
        case "$dest" in "$builds"/*) rm -rf "$dest" ;; esac
    fi
}
free_gb() { df -g /System/Volumes/Data 2>/dev/null | awk 'NR == 2 { print $4 }'; }

# One install at a time, and one land at a time: two installs would build
# side by side and the first done would clean away the other's build; lands
# side by side each run every test and choke the machine, and all but one
# fail to fast-forward anyway. A turn left by a run that is no longer going
# (stopped, crashed) is taken over. take_turn <lock> <what is happening>.
take_turn() {
    said=""
    while ! mkdir "$1" 2>/dev/null; do
        owner=$(cat "$1/pid" 2>/dev/null || true)
        if [ -n "$owner" ] && ! ps -p "$owner" -o command= 2>/dev/null | grep -q "task.sh"; then
            rm -rf "$1"
            continue
        fi
        # Taken a moment ago and not yet signed, or never signed: left over
        # after a minute.
        if [ -z "$owner" ] && [ -n "$(find "$1" -maxdepth 0 -mmin +1 2>/dev/null)" ]; then
            rm -rf "$1"
            continue
        fi
        if [ -z "$said" ]; then
            echo "Another session is $2 (process ${owner:-?}): waiting for it to finish."
            said=1
        fi
        sleep 5
    done
    held="$1"
    echo $$ > "$1/pid"
}

# The machine runs at most MASSIF_BUILD_SLOTS builds at once, every session
# and land together: more side by side only slows each one and the user's
# desktop. A build waits for a free slot. take_slot <what is happening>.
slots=${MASSIF_BUILD_SLOTS:-2}
take_slot() {
    said=""
    while :; do
        i=1
        while [ "$i" -le "$slots" ]; do
            slot="$common/massif-build-slot-$i.lock"
            if mkdir "$slot" 2>/dev/null; then
                held="$slot"
                echo $$ > "$slot/pid"
                return 0
            fi
            owner=$(cat "$slot/pid" 2>/dev/null || true)
            if { [ -n "$owner" ] && ! ps -p "$owner" -o command= 2>/dev/null | grep -q "task.sh"; } || { [ -z "$owner" ] && [ -n "$(find "$slot" -maxdepth 0 -mmin +1 2>/dev/null)" ]; }; then
                rm -rf "$slot"
                continue
            fi
            i=$((i + 1))
        done
        if [ -z "$said" ]; then
            echo "All $slots build slots are busy: waiting for one to free up before $1."
            said=1
        fi
        sleep 5
    done
}

case "${1:-status}" in
cargo)
    shift
    take_slot "cargo $*"
    export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}
    nice -n 5 cargo "$@"
    ;;
start)
    name=${2:?"a name for the task: tools/task.sh start <name>"}
    git -C "$main" worktree add "$main/.worktrees/$name" -b "$name" main
    place_target "$main/.worktrees/$name" "$name"
    echo "Work in $main/.worktrees/$name, then land it with tools/task.sh land."
    ;;
land)
    if [ "$here" = "$main" ]; then
        echo "Run this from the task's worktree, not from the main checkout." >&2
        exit 1
    fi
    branch=$(git -C "$here" symbolic-ref --short HEAD)
    clean "$here" || { echo "Commit the changes first." >&2; exit 1; }
    take_turn "$land_lock" "landing on main"
    land_turn="$held"
    take_slot "landing"
    git -C "$here" rebase main
    # The version is the next release: not one already tagged, and the same
    # as the top of the release notes. A beta of it (vX.Y.Z-beta.N) does not
    # make it out: only the exact tag vX.Y.Z does.
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
    notes=$(sed -n 's/^## New in \(.*\)/\1/p' "$here/.github/RELEASE_NOTES.md" | head -1)
    if git -C "$here" rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
        echo "v$version is already published: bump Cargo.toml to the next version and open '## New in <next>' in .github/RELEASE_NOTES.md." >&2
        exit 1
    fi
    if [ "$version" != "$notes" ]; then
        echo "Cargo.toml says $version but the release notes start with '## New in $notes'." >&2
        exit 1
    fi
    (cd "$here" && cargo clippy --workspace --all-targets -q -- -D warnings)
    (cd "$here" && cargo test --workspace -q)
    clean "$main" || { echo "The main checkout has changes that are not committed: find whose they are (ListAgents) before landing." >&2; exit 1; }
    git -C "$main" merge --ff-only "$branch"
    git -C "$main" push -q origin main
    drop_target "$here"
    git -C "$main" worktree remove --force "$here"
    git -C "$main" branch -q -d "$branch"
    echo "Landed $branch on main ($(git -C "$main" log --oneline -1 | cut -c1-72)). Tell the other sessions if it touches their files."
    ;;
install)
    take_turn "$lock" "installing Massif"
    land_turn="$held"
    take_slot "installing"
    # Main as it is once this install's turn has come.
    clean "$main" || { echo "The main checkout has changes that are not committed: install once they are landed." >&2; exit 1; }
    head=$(git -C "$main" rev-parse HEAD)
    what=$(git -C "$main" log --oneline -1 "$head" | cut -c1-72)
    app=/Applications/Massif.app/Contents/MacOS/massif
    record="$common/massif-installed"
    # Installed from this commit already (by another session, waited for):
    # the app is still the one it put there.
    if [ "${2:-}" != "--force" ] && [ -f "$app" ] && [ "$(cat "$record" 2>/dev/null)" = "$head $(stat -f %m "$app")" ]; then
        echo "Massif is installed from main already ($what): nothing to build. (--force builds it again.)"
        exit 0
    fi
    [ "$(free_gb)" -ge 4 ] || { echo "Less than 4 GB free: clean some build caches first." >&2; exit 1; }
    # Built from a copy of that commit, in a folder of its own, removed
    # afterwards: a session landing meanwhile changes main's files, not the
    # ones being built.
    build="$main/.worktrees/.install"
    rm -rf "$build"
    mkdir -p "$build"
    git -C "$main" archive --format=tar "$head" | tar -x -C "$build"
    (cd "$build" && MASSIF_COMMIT="$head" sh tools/install-macos.sh)
    echo "$head $(stat -f %m "$app")" > "$record"
    echo "Installed from main ($what)."
    ;;
notes)
    # Oldest first: by the commit that added each note.
    dir="$here/.github/notes"
    files=$(for f in "$dir"/*.md; do
        [ -f "$f" ] && [ "$(basename "$f")" != README.md ] || continue
        printf '%s\t%s\n' "$(git -C "$here" log --diff-filter=A --format=%ct -1 -- "$f" 2>/dev/null || echo 0)" "$f"
    done | sort -n | cut -f2-)
    [ -n "$files" ] || { echo "No notes waiting in .github/notes."; exit 0; }
    notes="$here/.github/RELEASE_NOTES.md"
    body=$(printf '%s\n' "$files" | while IFS= read -r f; do cat "$f"; printf '\n\n'; done)
    python3 - "$notes" "$body" <<'PY'
import sys
path, body = sys.argv[1], sys.argv[2].strip()
s = open(path).read()
head = s.index("## New in ")
end = s.index("\n", head) + 1
# After the top section's existing paragraphs, before the next section.
nxt = s.find("\n## New in ", end)
cut = nxt + 1 if nxt >= 0 else len(s)
top = s[end:cut].rstrip("\n")
s = s[:end] + (top + "\n\n" if top.strip() else "\n") + body + "\n\n" + s[cut:]
open(path, "w").write(s)
PY
    printf '%s\n' "$files" | while IFS= read -r f; do git -C "$here" rm -q "$f" 2>/dev/null || rm -f "$f"; done
    echo "Moved $(echo "$files" | wc -l | tr -d ' ') notes into $(sed -n 's/^## New in \(.*\)/\1/p' "$notes" | head -1). Review, then commit."
    ;;
status)
    git -C "$main" worktree list
    if clean "$main"; then echo "The main checkout is clean."; else echo "The main checkout has changes that are not committed:"; git -C "$main" status --short --untracked-files=no; fi
    if [ -d "$land_lock" ]; then echo "A land is running (process $(cat "$land_lock/pid" 2>/dev/null || echo ?))."; fi
    for slot in "$common"/massif-build-slot-*.lock; do [ -d "$slot" ] && echo "A build holds $(basename "$slot" .lock) (process $(cat "$slot/pid" 2>/dev/null || echo ?))."; done
    if [ -d "$lock" ]; then echo "An install is running (process $(cat "$lock/pid" 2>/dev/null || echo ?))."; fi
    echo "$(free_gb) GB free."
    if [ -d "$build_disk" ]; then echo "Build caches on $build_disk: $(du -sh "$builds" 2>/dev/null | cut -f1) in $builds, $(df -h "$build_disk" | awk 'NR == 2 { print $4 }') free there."; else echo "$build_disk is not plugged in: builds stay on the Mac."; fi
    ;;
*)
    sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
    exit 1
    ;;
esac
