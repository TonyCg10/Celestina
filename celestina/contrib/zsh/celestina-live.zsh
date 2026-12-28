# Celestina: a long terminal command on the Island. Source it from ~/.zshrc.
# The typed line never leaves this shell: only the label built below does.

: ${CELESTINA_LIVE_SUBCOMMANDS='cargo git npm pnpm yarn make just docker podman pacman paru systemctl go uv zig meson ninja cmake'}
: ${CELESTINA_LIVE_SKIP='vi vim nvim nano hx emacs less more man top htop btop ssh mosh tmux zellij screen claude yazi ranger watch fg zsh bash fish sh su'}

# Sets REPLY to the label of the line `$1` and `reply` to the word that named
# its program; fails for a line of which nothing is to be told.
_celestina_live_label() {
  emulate -L zsh
  setopt extended_glob
  local IFS=$' \t\n'
  REPLY= reply=()
  [[ -n $1 && $1 != [[:space:]]* ]] || return 1
  # Split as the shell splits, without expanding anything; comments dropped.
  local -a rest=( ${(Z+C+)1} )
  local word wrapper=
  while (( $#rest )); do
    word=$rest[1]
    if [[ $word == [A-Za-z_][A-Za-z0-9_]#(\[*\]|)(+|)=* ]]; then
      # An array's `name=(` splits from its values, which would follow.
      [[ $word == *'(' ]] && return 1
    elif [[ $word == (sudo|doas|env|time|nice|nohup) ]]; then
      wrapper=$word
    else
      break
    fi
    shift rest
  done
  (( $#rest )) || return 1
  # A wrapper's option may take a value: only the wrapper is named.
  if [[ -n $wrapper && $rest[1] == -* ]]; then
    REPLY=$wrapper reply=($wrapper)
    return 0
  fi
  word=${rest[1]#\\}
  # The end of an address may be a key.
  [[ $word != *://* ]] || return 1
  local program=${word:t}
  [[ $program == [A-Za-z0-9_][A-Za-z0-9._+-]# ]] && (( $#program <= 64 )) || return 1
  local -a skip=( ${=CELESTINA_LIVE_SKIP} ) deep=( ${=CELESTINA_LIVE_SUBCOMMANDS} )
  # `exec` replaces the shell: it would never end.
  [[ $program != exec ]] && (( ! ${skip[(Ie)$program]} )) || return 1
  REPLY=$program reply=($word)
  (( ${deep[(Ie)$program]} )) || return 0
  shift rest
  local next=1 part
  for part in $rest; do
    # Past a separator, a redirection or `--` nothing is the program's.
    [[ $part == (--|'('|')'|*[\;\&\|\<\>]*) ]] && break
    # The subcommand is the word right after the program: any later one may be
    # the value of an option.
    if [[ $part == --[a-z][a-z-]# ]] || { (( next )) && [[ $part == [a-z][a-z0-9:-]# ]] }; then
      (( $#REPLY + 1 + $#part <= 64 )) || break
      REPLY+=" $part"
    fi
    # `cargo +toolchain` comes before the subcommand.
    [[ $program == cargo && $part == +* ]] || next=0
  done
}

_celestina_live_preexec() {
  emulate -L zsh
  setopt no_bg_nice
  _celestina_live_token=
  local REPLY
  local -a reply
  # `$1` is the line as typed: aliases are not expanded into it.
  _celestina_live_label "$1" || return 0
  # A word that names nothing may be a password typed at the prompt.
  whence -- ${reply[1]/#\~\//$HOME/} >/dev/null 2>&1 || return 0
  _celestina_live_token=$$-${EPOCHREALTIME//[^0-9]/}
  command celestina live command-start $_celestina_live_token $$ "$REPLY" </dev/null >/dev/null 2>&1 &!
}

_celestina_live_precmd() {
  local code=$?
  emulate -L zsh
  setopt no_bg_nice
  # `command-end` takes a status of one byte; `return` may give any number.
  (( code < 0 || code > 255 )) && code=255
  [[ -n ${_celestina_live_token-} ]] || return 0
  command celestina live command-end $_celestina_live_token $code </dev/null >/dev/null 2>&1 &!
  _celestina_live_token=
}

if [[ -o interactive && -n ${WAYLAND_DISPLAY-} && -z ${SSH_CONNECTION-} ]] && (( ${+commands[celestina]} )); then
  zmodload zsh/datetime && autoload -Uz add-zsh-hook &&
    add-zsh-hook preexec _celestina_live_preexec &&
    add-zsh-hook precmd _celestina_live_precmd
fi
