#!/usr/bin/env bash
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/postrust-completion.bash"

for command in engine-slice engine-slice.exe; do
    complete -p "$command" | grep -Fx "complete -F _postrust_complete $command" >/dev/null
done

# Bash supplies this builtin's completion context in an interactive session.
# Record the requested behavior when invoking the callback directly.
compopt() {
    [[ $1 == -o && $2 == dirnames ]]
    directories=yes
}

expect() {
    local expected=$1 expected_directories=$2 cursor=$3 prefix=$4 directories=no
    shift 4
    local COMP_CWORD=$cursor
    local -a COMP_WORDS=("$@")
    _postrust_complete "${COMP_WORDS[0]}" "$prefix" ""
    if [[ ${COMPREPLY[*]} != "$expected" || $directories != "$expected_directories" ]]; then
        printf 'Completion failed for [%s] at word %s\n' "${COMP_WORDS[*]}" "$cursor" >&2
        printf 'Expected [%s] (directories %s), got [%s] (directories %s)\n' \
            "$expected" "$expected_directories" "${COMPREPLY[*]}" "$directories" >&2
        exit 1
    fi
}

expect '--sim' no 1 --si engine-slice --si
expect '--presence' no 2 --pr engine-slice --sim --pr
expect '' no 2 --pr engine-slice --scene --pr
expect 'tour' no 3 t ./target/debug/engine-slice.exe --sim --presence tx --ticks 10
expect 'mailbox' no 3 m engine-slice '"--render"' --present m
expect 'garage' no 2 g engine-slice --scene g
expect '--present' no 3 --pr engine-slice --scene garage --pr
expect '--fps' no 1 --fp engine-slice --fp --render
expect '' no 3 '' engine-slice --sim --ticks ''
expect '' no 3 --pr engine-slice --sim --render --pr
expect 'new open objects add-box move bind-sign active-sign route import-pusher collider pusher-record pusher-verify' no 2 '' engine-slice --app ''
expect 'pusher-record pusher-verify' no 2 pusher- engine-slice --app pusher-
expect '' yes 3 '' engine-slice --app pusher-verify ''
expect '' no 4 '' engine-slice --app move project ''
expect '' yes 2 '[pi' engine-slice --demo-persist '[pi'
expect '' yes 3 '\[pi' engine-slice --app open '\[pi'
expect '' yes 4 './[pi' engine-slice --demo-persist project --evidence-dir './[pi'

scratch=$(mktemp -d)
cleanup() {
    cd /
    rmdir -- "$scratch"
}
trap cleanup EXIT
cd "$scratch"
expect '' no 3 --nothing engine-slice '--$(touch unexpected)' --sim --nothing
[[ ! -e unexpected ]]

printf 'PostRust workbench completion passed on Bash %s.\n' "$BASH_VERSION"
