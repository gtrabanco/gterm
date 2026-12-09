# gterm shell integration for zsh.
#
# Sourced from the ZDOTDIR shim after the user's own zshrc. Emits OSC 133
# lifecycle sequences so gterm can group each command into a block, and
# reports git state as prompt metadata (OSC 133;A;git=branch:dirty).

# Guard against double-sourcing.
if [[ -n "$GTERM_INTEGRATION_LOADED" ]]; then
  return 0
fi
GTERM_INTEGRATION_LOADED=1

# 133;A — prompt start, with git metadata when inside a repository.
__gterm_prompt_start() {
  local branch="" dirty=0
  if command -v git >/dev/null 2>&1; then
    branch=$(git symbolic-ref --short -q HEAD 2>/dev/null)
    if [[ -z "$branch" ]]; then
      branch=$(git rev-parse --short -q HEAD 2>/dev/null)
    fi
    if [[ -n "$branch" ]]; then
      # Tracked-change check only: fast and enough for the block badge.
      if [[ -n "$(git status --porcelain -uno 2>/dev/null)" ]]; then
        dirty=1
      fi
      printf '\e]133;A;git=%s:%d\e\\' "${branch//[$'\r\n']/}" "$dirty"
      return 0
    fi
  fi
  printf '\e]133;A\e\\'
}

# 133;B + 133;C — the user's command starts executing; output begins
# immediately after, so C is emitted right after B.
__gterm_command_start() {
  printf '\e]133;B\e\\'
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
