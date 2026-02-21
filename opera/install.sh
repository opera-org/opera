#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
cargo install --path . --force
echo "Installed: opera, opera-server → ~/.cargo/bin/"

# Install shell completions
install_completions() {
    local shell_name
    shell_name=$(basename "${SHELL:-}")

    case "$shell_name" in
        zsh)
            local zsh_dir="${HOME}/.config/zsh/completions"
            mkdir -p "$zsh_dir"
            opera completions zsh > "$zsh_dir/_opera"
            echo "Installed zsh completions → $zsh_dir/_opera"

            # zsh's built-in _webbrowser claims "opera" (the web browser),
            # so we need an explicit compdef after compinit to override it
            local zshrc="${HOME}/.zshrc"
            if [ -f "$zshrc" ] && ! grep -q 'compdef _opera opera' "$zshrc"; then
                # Insert after compinit line if it exists
                if grep -q 'compinit' "$zshrc"; then
                    sed -i '' '/autoload.*compinit.*&&.*compinit/a\
compdef _opera opera
' "$zshrc"
                    echo "Added 'compdef _opera opera' to ~/.zshrc (overrides _webbrowser)"
                else
                    echo "Hint: Add 'compdef _opera opera' after compinit in your .zshrc"
                fi
            fi
            ;;
        bash)
            local bash_dir="${HOME}/.local/share/bash-completion/completions"
            mkdir -p "$bash_dir"
            opera completions bash > "$bash_dir/opera"
            echo "Installed bash completions → $bash_dir/opera"
            ;;
        *)
            echo "Shell '$shell_name' not supported for completions (supported: bash, zsh)"
            echo "You can manually run: opera completions <shell>"
            ;;
    esac
}

install_completions
