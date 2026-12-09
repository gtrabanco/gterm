# gterm shell integration for zsh.
#
# Sourced from the ZDOTDIR shim after the user's own zshrc. Emits OSC 133
# lifecycle sequences so gterm can group each command into a block, and
# reports cwd + git state as prompt metadata (OSC 133;A;cwd=...;git=...).
#
# The prompt itself is blank: gterm renders its own Warp-style input box
# from the idle prompt zone (133;A .. command start), so nothing is echoed
# twice. zle keeps owning editing, history and completion.

# Guard against double-sourcing.
if [[ -n "$GTERM_INTEGRATION_LOADED" ]]; then
  return 0
fi
GTERM_INTEGRATION_LOADED=1

# The app owns prompt visuals; keep the grid clean so the input zone only
# holds what the user typed.
PS1=''
PS2=''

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
  # Re-assert blank prompts every prompt cycle: user frameworks that set
  # PS1 in their own precmd hooks run before ours, so this wins last.
  PS1=''
  PS2=''
  RPS1=''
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
