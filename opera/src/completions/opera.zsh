#compdef opera

# Zsh completion for opera CLI
# Handles both static commands and dynamic project/branch/task names

_opera() {
    local -a static_commands
    static_commands=(
        'init:Initialize a new project (interactive)'
        'ls:List all projects'
        'status:Show system status dashboard'
        'reset:Kill server, clear state, and restart fresh'
        'go:Interactive project/branch navigator'
        'afk:Enter AFK mode'
        'atk:Return from AFK mode'
        'project:Project management'
        'completions:Generate shell completions'
    )

    local -a project_subcommands
    project_subcommands=(
        'start:Start the project (tmux sessions for all branches)'
        'remove:Remove the project'
        'branch:Branch management'
        'prune:Remove branches merged into default branch'
    )

    local -a branch_keyword_subcommands
    branch_keyword_subcommands=(
        'ls:List all branches in the project'
    )

    local -a branch_subcommands
    branch_subcommands=(
        'start:Get attach info for this branch'
        'remove:Remove this branch (worktree + tmux session)'
        'task:Task management'
    )

    local -a task_keyword_subcommands
    task_keyword_subcommands=(
        'ls:List all tasks on this branch'
    )

    local -a task_subcommands
    task_subcommands=(
        'remove:Remove this task'
        'claude:Spawn Claude on this task'
        'stop:Stop Claude on this task'
    )

    local -a project_action_subcommands
    project_action_subcommands=(
        'init:Initialize a new project'
        'remove:Remove a project'
    )

    # Get dynamic names, silently fail if opera is not available
    local -a projects branches tasks
    _opera_projects() {
        local -a names
        names=("${(@f)$(opera __complete projects 2>/dev/null)}")
        # Filter empty lines
        names=(${names:#})
        reply=("${names[@]}")
    }

    _opera_branches() {
        local -a names
        names=("${(@f)$(opera __complete branches "$1" 2>/dev/null)}")
        names=(${names:#})
        reply=("${names[@]}")
    }

    _opera_tasks() {
        local -a names
        names=("${(@f)$(opera __complete tasks "$1" "$2" 2>/dev/null)}")
        names=(${names:#})
        reply=("${names[@]}")
    }

    _opera_is_project() {
        local -a projs
        _opera_projects
        projs=("${reply[@]}")
        (( ${projs[(Ie)$1]} ))
    }

    _opera_is_branch() {
        local -a brs
        _opera_branches "$1"
        brs=("${reply[@]}")
        (( ${brs[(Ie)$2]} ))
    }

    _opera_is_task() {
        local -a tks
        _opera_tasks "$1" "$2"
        tks=("${reply[@]}")
        (( ${tks[(Ie)$3]} ))
    }

    case $CURRENT in
        2)
            # Position 1: static commands + project names
            local -a projs
            _opera_projects
            projs=("${reply[@]}")
            local -a proj_completions
            for p in "${projs[@]}"; do
                [[ -n "$p" ]] && proj_completions+=("$p:project")
            done
            _describe 'command' static_commands -- proj_completions
            ;;
        3)
            local word1="${words[2]}"
            case "$word1" in
                project)
                    _describe 'project action' project_action_subcommands
                    ;;
                init|ls|status|reset|go|afk|atk|completions)
                    # These static commands take specific args or none
                    case "$word1" in
                        completions)
                            local -a shells
                            shells=('bash:Bash completion script' 'zsh:Zsh completion script')
                            _describe 'shell' shells
                            ;;
                    esac
                    ;;
                *)
                    # Assume it's a project name — offer project subcommands + branch names
                    if _opera_is_project "$word1"; then
                        local -a brs
                        _opera_branches "$word1"
                        brs=("${reply[@]}")
                        local -a branch_completions
                        for b in "${brs[@]}"; do
                            [[ -n "$b" ]] && branch_completions+=("$b:branch")
                        done
                        _describe 'command' project_subcommands -- branch_completions
                    fi
                    ;;
            esac
            ;;
        4)
            local word1="${words[2]}" word2="${words[3]}"
            case "$word1" in
                project)
                    # opera project remove <name>
                    case "$word2" in
                        remove)
                            local -a projs
                            _opera_projects
                            projs=("${reply[@]}")
                            local -a proj_completions
                            for p in "${projs[@]}"; do
                                [[ -n "$p" ]] && proj_completions+=("$p:project")
                            done
                            _describe 'project' proj_completions
                            ;;
                    esac
                    ;;
                *)
                    case "$word2" in
                        branch)
                            # opera <project> branch <name|ls>
                            if _opera_is_project "$word1"; then
                                local -a brs
                                _opera_branches "$word1"
                                brs=("${reply[@]}")
                                local -a branch_name_completions
                                for b in "${brs[@]}"; do
                                    [[ -n "$b" ]] && branch_name_completions+=("$b:existing branch")
                                done
                                _describe 'branch command' branch_keyword_subcommands -- branch_name_completions
                            fi
                            ;;
                        start|remove)
                            # No further completions
                            ;;
                        *)
                            # opera <project> <branch> <subcommand|task-name>
                            if _opera_is_project "$word1" && _opera_is_branch "$word1" "$word2"; then
                                local -a tks
                                _opera_tasks "$word1" "$word2"
                                tks=("${reply[@]}")
                                local -a task_completions
                                for t in "${tks[@]}"; do
                                    [[ -n "$t" ]] && task_completions+=("$t:task")
                                done
                                _describe 'command' branch_subcommands -- task_completions
                            fi
                            ;;
                    esac
                    ;;
            esac
            ;;
        5)
            local word1="${words[2]}" word2="${words[3]}" word3="${words[4]}"
            case "$word3" in
                task)
                    # opera <project> <branch> task <name|ls>
                    if _opera_is_project "$word1" && _opera_is_branch "$word1" "$word2"; then
                        local -a tks
                        _opera_tasks "$word1" "$word2"
                        tks=("${reply[@]}")
                        local -a task_name_completions
                        for t in "${tks[@]}"; do
                            [[ -n "$t" ]] && task_name_completions+=("$t:existing task")
                        done
                        _describe 'task command' task_keyword_subcommands -- task_name_completions
                    fi
                    ;;
                start|remove)
                    # No further completions
                    ;;
                *)
                    # opera <project> <branch> <task> <subcommand>
                    if _opera_is_project "$word1" && _opera_is_branch "$word1" "$word2" && _opera_is_task "$word1" "$word2" "$word3"; then
                        _describe 'command' task_subcommands
                    fi
                    ;;
            esac
            ;;
    esac
}

_opera "$@"

# Override zsh's built-in _webbrowser binding for the Opera web browser
compdef _opera opera
