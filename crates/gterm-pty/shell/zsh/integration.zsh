# gterm shell integration for zsh.
#
# Sourced from the ZDOTDIR shim after the user's own zshrc. Emits OSC 133
# lifecycle sequences so gterm can group each command into a block, and
# reports cwd + git state as prompt metadata (OSC 133;A;cwd=...;git=...).
#
# The user's prompt is left alone by default: prompt frameworks
# (powerlevel10k, starship, ...) can fight a forced blank prompt and spin
# redrawing. Opt in via config (blank_prompt = true -> GTERM_BLANK_PROMPT=1)
# to get the pure Warp-style input box when your prompt setup cooperates.
# zle keeps owning editing, history and completion either way.

# Guard against double-sourcing.
if [[ -n "$GTERM_INTEGRATION_LOADED" ]]; then
  return 0
fi
GTERM_INTEGRATION_LOADED=1

# Strip bytes that would break the OSC payload.
__gterm_sanitize() {
  local v="$1"
  v="${v//$'\e'/}"
  v="${v//$'\a'/}"
  v="${v//$'\r'/}"
  v="${v//$'\n'/}"
  printf '%s' "$v"
}

# 133;A — prompt start, with cwd + git metadata when available.
__gterm_prompt_start() {
  local meta="cwd=$(__gterm_sanitize "$PWD")"
  if command -v git >/dev/null 2>&1; then
    local branch
    branch=$(git symbolic-ref --short -q HEAD 2>/dev/null)
    if [[ -z "$branch" ]]; then
      branch=$(git rev-parse --short -q HEAD 2>/dev/null)
    fi
    if [[ -n "$branch" ]]; then
      local dirty=0
      # Tracked-change check only: fast and enough for the block badge.
      if [[ -n "$(git status --porcelain -uno 2>/dev/null)" ]]; then
        dirty=1
      fi
      meta="$meta;git=$(__gterm_sanitize "$branch"):$dirty"
    fi
  fi
  printf '\e]133;A;%s\e\\' "$meta"
  # Optional blank prompt (GTERM_BLANK_PROMPT=1): runs last so it wins over
  # user frameworks that set PS1 in their own precmd hooks. Off by default.
  if [[ "$GTERM_BLANK_PROMPT" = "1" ]]; then
    PS1=''
    PS2=''
    RPS1=''
  fi
}

# 133;B + 133;C — the user's command starts executing; output begins
# immediately after, so C is emitted right after B. The command line is
# reported in the B payload (rejoined on ';' by the parser, so commands with
# semicolons survive).
__gterm_command_start() {
  printf '\e]133;B;%s\e\\' "$(__gterm_sanitize "$1")"
  printf '\e]133;C\e\\'
}

# 133;D — command finished with its exit code.
__gterm_command_done() {
  printf '\e]133;D;%d\e\\' "$?"
}

autoload -Uz add-zsh-hook
# precmd order matters: D (close the previous command) must come before A
# (next prompt start).
add-zsh-hook precmd __gterm_command_done
add-zsh-hook precmd __gterm_prompt_start
add-zsh-hook preexec __gterm_command_start
