# Source this file to register completion for the workbench in this session.
if (( BASH_VERSINFO[0] < 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] < 2) )); then
    printf '%s\n' 'PostRust completion requires Bash 4.2 or later.' >&2
    return 1
fi

_postrust_load_completion() {
    local source=${BASH_SOURCE[0]} directory=. kind key value value_kind values
    if [[ $source == */* ]]; then
        directory=${source%/*}
    fi
    declare -gA _postrust_mode_options=() _postrust_arg_kind=() _postrust_arg_values=()
    _postrust_modes=
    _postrust_help=
    while IFS=' ' read -r kind key value; do
        case $kind in
            help) _postrust_help="$key $value" ;;
            mode)
                _postrust_modes+=" $key"
                _postrust_mode_options[$key]=$value
                ;;
            arg)
                IFS=' ' read -r value_kind values <<< "$value"
                _postrust_arg_kind[$key]=$value_kind
                _postrust_arg_values[$key]=$values
                ;;
        esac
    done < "$directory/postrust-completion.txt"
}

_postrust_complete() {
    local prefix=$2 token i mode= pending= kind= candidates= entry
    local -a words options
    COMPREPLY=()
    words=("${COMP_WORDS[@]}")

    # The parser selects the mode from the whole command. Skip the word
    # under the cursor so an edited mode can be replaced.
    for (( i=1; i<${#words[@]}; ++i )); do
        token=${words[i]}
        case $token in
            \'*\'|\"*\") token=${token:1:${#token}-2} ;;
        esac
        words[i]=$token
        [[ $i == "$COMP_CWORD" || $token != --* || $token == *[!a-z-]* ]] && continue
        if [[ ${_postrust_mode_options[$token]+present} ]]; then
            [[ -z $mode || $mode == "$token" ]] || return 0
            mode=$token
        fi
    done

    if [[ -z $mode ]]; then
        candidates="$_postrust_help $_postrust_modes"
    elif [[ $mode == --app && $COMP_CWORD -gt 2 ]]; then
        if [[ $COMP_CWORD == 3 ]]; then
            IFS=' ' read -r -a options <<< "${_postrust_arg_values[--app]}"
            for entry in "${options[@]}"; do
                [[ ${words[2]} == "$entry" ]] && kind=directory
            done
        fi
    else
        for (( i=1; i<COMP_CWORD; ++i )); do
            token=${words[i]}
            if [[ -n $pending ]]; then
                pending=
            elif [[ $token == --* && $token != *[!a-z-]* && ${_postrust_arg_kind[$token]+present} ]]; then
                pending=$token
            fi
        done
        if [[ -n $pending ]]; then
            kind=${_postrust_arg_kind[$pending]}
            candidates=${_postrust_arg_values[$pending]}
        else
            candidates="$_postrust_help ${_postrust_mode_options[$mode]}"
        fi
    fi

    if [[ $kind == directory ]]; then
        compopt -o dirnames
        return 0
    fi
    [[ -n $candidates ]] || return 0

    IFS=' ' read -r -a options <<< "$candidates"
    for entry in "${options[@]}"; do
        if [[ $entry == "$prefix"* ]]; then
            COMPREPLY+=("$entry")
        fi
    done
    return 0
}

_postrust_load_completion || return
complete -F _postrust_complete engine-slice engine-slice.exe
