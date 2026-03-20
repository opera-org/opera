# Bash completion for opera CLI
# Handles both static commands and dynamic project/branch/task names

_opera() {
    local cur prev words cword
    _init_completion || return

    local static_commands="init ls status reset go afk atk project completions"

    # Helper: get project names
    _opera_projects() {
        opera __complete projects 2>/dev/null
    }

    # Helper: get branch names for a project
    _opera_branches() {
        opera __complete branches "$1" 2>/dev/null
    }

    # Helper: get task names for a project + branch
    _opera_tasks() {
        opera __complete tasks "$1" "$2" 2>/dev/null
    }

    # Helper: check if word is in list
    _opera_in_list() {
        local word="$1" list="$2"
        [[ " $list " == *" $word "* ]]
    }

    case $cword in
        1)
            # Position 1: static commands + project names
            local projects
            projects=$(_opera_projects)
            COMPREPLY=($(compgen -W "$static_commands $projects" -- "$cur"))
            ;;
        2)
            local word1="${words[1]}"
            case "$word1" in
                project)
                    COMPREPLY=($(compgen -W "init remove" -- "$cur"))
                    ;;
                completions)
                    COMPREPLY=($(compgen -W "bash zsh" -- "$cur"))
                    ;;
                init|ls|status|reset|go|afk|atk)
                    # No further completions
                    ;;
                *)
                    # Assume project name — offer subcommands + branch names
                    local branches
                    branches=$(_opera_branches "$word1")
                    COMPREPLY=($(compgen -W "start remove branch prune $branches" -- "$cur"))
                    ;;
            esac
            ;;
        3)
            local word1="${words[1]}" word2="${words[2]}"
            case "$word1" in
                project)
                    # opera project remove <name>
                    case "$word2" in
                        remove)
                            local projects
                            projects=$(_opera_projects)
                            COMPREPLY=($(compgen -W "$projects" -- "$cur"))
                            ;;
                    esac
                    ;;
                *)
                    case "$word2" in
                        branch)
                            # opera <project> branch <name|ls>
                            local branches
                            branches=$(_opera_branches "$word1")
                            COMPREPLY=($(compgen -W "ls $branches" -- "$cur"))
                            ;;
                        start|remove)
                            # No further completions (flags could go here)
                            ;;
                        *)
                            # opera <project> <branch> — subcommands + task names
                            local tasks
                            tasks=$(_opera_tasks "$word1" "$word2")
                            COMPREPLY=($(compgen -W "start remove task $tasks" -- "$cur"))
                            ;;
                    esac
                    ;;
            esac
            ;;
        4)
            local word1="${words[1]}" word2="${words[2]}" word3="${words[3]}"
            case "$word3" in
                task)
                    # opera <project> <branch> task <name|ls>
                    local tasks
                    tasks=$(_opera_tasks "$word1" "$word2")
                    COMPREPLY=($(compgen -W "ls $tasks" -- "$cur"))
                    ;;
                start|remove)
                    # No further completions
                    ;;
                *)
                    # opera <project> <branch> <task> <subcommand>
                    COMPREPLY=($(compgen -W "remove claude stop" -- "$cur"))
                    ;;
            esac
            ;;
    esac
}

complete -F _opera opera
