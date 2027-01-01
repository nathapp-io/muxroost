# Simulated processes and tmux panes for the actual inventory script.
ps() {
    echo ps >&3
    case ",$3," in
        *,ttys005,*) echo 'ttys005 S+ bun --config=/dev/null --no-env-file /Users/test/.bun/bin/nax run private-argument' ;;
    esac
    case ",$3," in
        *,ttys009,*)
            echo 'ttys009 Ss+ bash'
            echo 'ttys009 S+ bun --config=/dev/null --no-env-file /Users/test/.bun/bin/nax run private-argument'
            echo 'ttys009 S+ caffeinate -i bun /bin/nax run' ;;
    esac
    for id in 3 4 5 6 7 20 42 43; do
        case ",$3," in *,pts/$id,*) ;; *) continue ;; esac
        printf 'pts/%s ' "$id"
        case "pts/$id" in
            pts/3) echo 'Sl+ bun /bin/nax chat' ;;
            pts/4) echo 'S+ node /bin/unrelated.js private-argument' ;;
            pts/5) echo 'S+ /opt/bun /bin/nax.js run feature private-argument' ;;
            pts/42) echo 'Sl+ node /opt/opencode-ai/bin/opencode private-argument' ;;
            pts/43) echo 'S+ bun run /bin/opencode.js' ;;
            pts/7) echo 'S bun /bin/nax run' ;;
            pts/20) echo 'S+ bun unrelated.js /bin/nax run' ;;
            pts/6) echo 'S node /bin/codex' ;;
        esac
    done
}

fixture() {
    [ "$1" = -u ] || return 1
    shift
    if [ "$1" = list-panes ]; then
        for pair in 1:codex 2:claude 3:bun 4:node 5:bun 6:node 7:bash 8:codex 9:claude 10:nax 11:codex 12:claude 13:nax 14:codex 15:codex 16:claude 17:codex 18:nax 19:codex 20:bash 21:nax 22:claude 23:codex 24:claude 25:codex 26:nax 27:claude 28:nax 29:nax 30:codex 31:claude 32:claude 33:claude 34:claude 35:claude 36:claude 37:claude 38:claude 39:claude 40:claude \
            41:opencode 42:node 43:bun 44:opencode 45:opencode 46:opencode-linux-x64 47:opencode 48:codex 49:claude 50:nax 51:codex 52:claude 53:opencode 54:opencode 55:nax 56:codex 57:opencode 58:opencode 59:codex 60:codex 61:codex; do
            id=${pair%:*}
            cmd=${pair#*:}
            event=
            dead=0
            if [ "$id" = 8 ]; then event=idle:claude-123; fi
            case "$id" in
                51) event=idle:codex-123 ;;
                52) event=idle:claude-456 ;;
                53) event=waiting:opencode-789 ;;
                56) event=idle:codex-901 ;;
            esac
            if [ "$id" = 15 ]; then dead=1; fi
            printf '/dev/pts/%s|%s|%%%s|%s|%s|321 $0 @1 %%%s 10 20 0\t%s\t%s\tdev|test\n' "$id" "$dead" "$id" "$cmd" "$event" "$id" "$event" "$cmd"
        done
        printf '/dev/ttys005|0|%%62|bun||321 $0 @1 %%62 10 20 0\t\tbun\tdev|test\n'
        printf '/dev/ttys009|0|%%63|bash||321 $1 @2 %%63 10 20 0\t\tbash\tdev|test\n'
        printf '/dev/pts/64|0|%%64|claude||321 $2 @3 %%64 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/65|0|%%65|claude|idle:claude-567|321 $3 @4 %%65 10 20 0\tidle:claude-567\tclaude\tdev|test\n'
        printf '/dev/pts/66|0|%%66|claude||321 $3 @4 %%66 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/67|0|%%67|claude|idle:claude-789|321 $3 @4 %%67 10 20 0\tidle:claude-789\tclaude\tdev|test\n'
        printf '/dev/pts/68|0|%%68|claude||321 $3 @4 %%68 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/69|0|%%69|nax||321 $3 @4 %%69 10 20 0\t\tnax\tdev|test\n'
        printf '/dev/pts/70|0|%%70|nax||321 $3 @4 %%70 10 20 0\t\tnax\tdev|test\n'
        printf '/dev/pts/71|0|%%71|nax||321 $3 @4 %%71 10 20 0\t\tnax\tdev|test\n'
        printf '/dev/pts/72|0|%%72|nax||321 $3 @4 %%72 10 20 0\t\tnax\tdev|test\n'
        printf '/dev/pts/73|0|%%73|claude||321 $3 @4 %%73 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/74|0|%%74|claude|idle:claude-321|321 $3 @4 %%74 10 20 0\tidle:claude-321\tclaude\tdev|test\n'
        printf '/dev/pts/75|0|%%75|claude||321 $3 @4 %%75 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/76|0|%%76|claude||321 $3 @4 %%76 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/77|0|%%77|claude||321 $3 @4 %%77 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/78|0|%%78|claude||321 $3 @4 %%78 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/79|0|%%79|claude||321 $3 @4 %%79 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/80|0|%%80|claude||321 $3 @4 %%80 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/81|0|%%81|claude||321 $3 @4 %%81 10 20 0\t\tclaude\tdev|test\n'
        printf '/dev/pts/1|0|%%1|codex||321 $9 @1 %%1 10 20 0\t\tcodex\tdev|test\n'
        return
    fi
    case "$4" in
        %1) echo capture >&3; printf 'Working (4s • esc to interrupt)\n› private-text\n' ;;
        %2) printf 'Do you want to proceed?\n❯ 1. Yes\n' ;;
        %3) echo '/ commands · shift+tab to cycle' ;;
        %5) echo 'Executing story private-text' ;;
        %9) printf '❯ \n? for shortcuts\n' ;;
        %10) echo 'type your answer · enter to send' ;;
        %11) echo 'Would you like to run the following command?' ;;
        %12) echo 'API Error: private-text' ;;
        %13) echo 'esc to interrupt · ctrl+b to background' ;;
        %14) echo 'esc to interrupt'; printf '%s\n' a b c d e f g h i j k l '› ' ;;
        %16) printf 'Thinking… (esc to interrupt)\n❯ \n' ;;
        %17) echo '■ private-text' ;;
        %18) echo 'esc to deny' ;;
        %19) echo 'unrecognized private-text' ;;
        %21) echo '/ commands · shift+tab to cycle          1 shell · 2 agents · private-text' ;;
        %22) printf '❯ \n  2 background tasks · ↓ to manage\n' ;;
        %23) printf '› \n1 background terminal running · /ps to view · /stop to close\n' ;;
        %24) printf 'Do you want to proceed?\n2 agents running · 3 background tasks\n' ;;
        %25) echo 'Working (esc to interrupt) · 2 sub-agents running' ;;
        %26) echo 'Background task build failed · / commands' ;;
        %27) printf 'I have used 3 agents to help.\n❯ \n' ;;
        %28) echo '/ commands · run feature 2/8 $0.20 · 3 shells' ;;
        %29) echo '/ commands · plan feature · bot_review #15 +2 · 2 agents' ;;
        %30) echo '›' ; echo '2 subagents running in the background · 1 background terminal running · /ps to view' ;;
        %31) printf '%s\n' '✻ Waiting for 1 background agent to finish' '────────' '❯ private-text' '────────' '  ⏵⏵ bypass permissions on (shift+tab to cycle) · project · ← 2 agents · ↓ to manage' '  ● main' '  ○ general-purpose  private-text' ;;
        %32) printf '%s\n' '❯ ' '← 4 agents · ↓ to manage' '● main' '○ general-purpose' '○ Explore' '○ Plan' ;;
        %33) printf '%s\n' '✻ Waiting for 2 background agents to finish…' '────────' '❯ ' '────────' '  bypass permissions on (shift+tab to cycle)' ;;
        %34) printf '%s\n' '✻ Waiting for 1 background agent to finish' 'All work finished.' '────────' '❯ ' '────────' '  bypass permissions on (shift+tab to cycle)' ;;
        %35) printf '%s\n' '❯ ' '← 1 agent · ↓ to manage' '● main' ;;
        %36) printf '%s\n' '✻ Sautéed for 25s · done 11:53 PM' '✔ Update installed · /restart to apply' '────────' '❯ private-text' '────────' '  ⏵⏵ bypass permissions on (shift+tab to cycle) · ← 2 agents' ;;
        %37) printf '%s\n' '✻ Worked for 1m · done 18:30' '────────' '❯ ' '────────' '← 2 agents · 1 background shell running' ;;
        %38) printf '%s\n' '✻ Worked for 1m · done 18:30' '✻ Waiting for 1 background agent to finish' '────────' '❯ ' '────────' '← 2 agents' ;;
        %39) printf '%s\n' '✻ Worked for 32s · done 11:58 PM · 1 shell still running' '✔ Update installed · /restart to apply' '────────' '❯ ' '────────' '  ⏵⏵ bypass permissions on · 1 shell · ← 2 agents · ↓ to manage' ;;
        %40) printf '%s\n' '✻ Worked for 1m · done 18:30 · 2 shells still running' '────────' '❯ ' '────────' '← 3 agents · ↓ to manage' ;;
        %41) printf '%s\n' '┃ Ask anything… "private-text"' '┃ Build · Big Pickle OpenCode Zen' 'tab agents   ctrl+p commands' '● Tip Run /connect to add an AI provider' ;;
        %42) printf '%s\n' 'Permission required' 'private-text' 'Allow once   Allow always   Reject' ;;
        %43) echo 'esc  interrupt' ;;
        %44) echo 'API Error: private-text' ;;
        %45) echo 'private-text about permission required for something' ;;
        %46) echo '2 subagents running · 1 background shell' ;;
        %47) printf '%s\n' 'esc interrupt' 'Permission required' ;;
        %48) printf '%s\n' 'Would you like to run the following command?' 'Working (2s · esc to interrupt)' '› ' ;;
        %49) printf '%s\n' 'Do you want to proceed?' 'Thinking… (esc to interrupt)' '❯ ' ;;
        %50) printf '%s\n' 'Approval required' 'esc to interrupt · ctrl+b to background' ;;
        %51) echo '2 background terminals running · /ps to view' ;;
        %52) printf '%s\n' '✻ Waiting for 2 background agents to finish' '────────' '❯ ' '← 3 agents · ↓ to manage' ;;
        %54) printf '%s\n' 'Permission required' 'esc interrupt' ;;
        %55) echo 'Background task build failed · / commands' ;;
        %56) echo '› ' ;;
        %57) echo '  3. Type your own answer  ' ;;
        %58) echo 'esc again to interrupt' ;;
        %59) printf '%s\n' 'Folder access' '/private-text' 'Trust this folder? Codex can read, edit, and run files here.' '› 1. Trust and continue' '  2. Back to Agent Command Center' '  enter continue · esc back · ⌃c quit' ;;
        %60) printf '%s\n' 'Choose this option:' '1. Trust and continue' '› ' '? for shortcuts' ;;
        %61) printf '%s\n' 'Press enter continue · esc back' '› ' ;;
        %64) printf '%s\n' '✻ Baked for 22s · done 6:22 PM' '※ recap: private-text' 'wrapped recap' '────────' '❯ ' '────────' '⏵⏵ bypass permissions on (shift+tab to cycle) · ← 2 agents' ;;
        %65) printf '%s\n' '❯ ' '←  3 agents · ↓ to manage' ;;
        %66) printf '%s\n' '❯ private-text' '────────' '⏵⏵ bypass permissions on (shift+tab to cycle) · ← 2 agents · ↓ to man…' '  ● main' '  ○ general-purpose  Grepping private-text… 2m 11s · ↓ 260.0k tokens' ;;
        %67) printf '%s\n' '❯ ' '← 4 agents' '● main' '○ Explore  Reading… 12s · ↓ 500 tokens' '○ Plan  Done' '○ general-purpose  Searching… 1m · ↓ 1.2k tokens' ;;
        %68) printf '%s\n' '○ Explore  Searching… 12s · ↓ 500 tokens' '❯ ' '← 2 agents' '● main' '○ Explore  Done' ;;
        %69) printf '%s\n' '✢ Writing… (7m 12s · ↑ 88.1k ↓ 19.6k tokens · esc to close and stop)' '────────' 'nax asks      expires in 8:36' 'private-text' '❯ 1. private-text' '  private-text' '  2. private-text' '  Other...' 'enter chooses · 1-3 picks · down for Other · esc declines' '────────' '⏵⏵ full · esc to close and stop      1 shell · 83.0k/1M ctx (8%) · $0.01' ;;
        %70) printf '%s\n' 'nax asks' 'private-text' '────────' '❯ private-text' '────────' '⏵⏵ full · esc again to close and stop      1 shell' ;;
        %71) printf '%s\n' 'nax asks' '❯ [x] 1. private-text' 'space toggles · enter continues · esc declines' '────────' '⏵⏵ full · esc to close' ;;
        %72) printf '%s\n' 'enter chooses · 1-3 picks · esc declines' '✢ Writing… (2s · esc to interrupt)' '⏵⏵ full · esc to interrupt      1 shell' ;;
        %73) printf '%s\n' '────────' '❯ private-text' '────────' '  ⏵⏵ bypass permissions on (shift+tab to cycle) · ↓ to manage' '  ● main' '  ○ general-purpose  Review private-text (spec + quality) 24s · ↓ 63.6k tokens' ;;
        %74) printf '%s\n' '❯ ' '────────' '  ⏵⏵ bypass permissions on (shift+tab to cycle) · ↓ to manage' '  ● main' '  ◯ general-purpose  private-text      1m 18s · ↓ 38.1k tokens' '  ◯ Explore  private-text       0s · ↑ 38.0k tokens' ;;
        %75) printf '%s\n' '● main' '◯ Explore  private-text  12s · ↓ 500 tokens' '────────' '❯ ' '────────' '  ⏵⏵ bypass permissions on (shift+tab to cycle)' ;;
        %76) printf '%s\n' '❯ ' '────────' '  ⏵⏵ bypass permissions on (shift+tab to cycle) · ↓ to manage' '  ● main' '  ◯ Explore  private-text' ;;
        %77) printf '%s\n' '❯ ' '────────' '  ⏵⏵ bypass permissions on · 2 background tasks · ↓ to manage' '  ● main' '  ◯ Explore  private-text  12s · ↓ 500 tokens' ;;
        %78) printf '%s\n' '✢ Scampering… (1m 13s · ↓ 5.5k tokens)' '  ⎿  Tip: private-text' '────────' '❯ ' '────────' '  ⏵⏵ bypass permissions on · 2 background tasks · /tasks to se…' '  ● main' '  ◯ Explore  private-text  52s · ↓ 38.1k tokens' ;;
        %79) printf '%s\n' '● The status line reads' '     ✽ Scampering… (17s · ↓ 1.8k tokens)' '✻ Baked for 22s · done 6:22 PM' '────────' '❯ ' '────────' '  ⏵⏵ bypass permissions on · 1 shell' ;;
        %80) printf '%s\n' '✽ Scampering… (17s · ↓ 1.8k tokens · thought for 8s)' 'Do you want to proceed?' '❯ 1. Yes' ;;
        %81) printf '%s\n' '✽ Scampering… (running private-text hooks… 1/2 · 33s · ↓ 4.0k tokens)' '────────' '❯ ' '────────' '  ⏵⏵ bypass permissions on · 1 shell · /tasks to se…' ;;
        %63) printf '\n\n' ;;
        %62) echo '[17:50:54] ⚠ coding-tool Edit error old_string not found' ;;
        *) echo 'esc to interrupt'; echo unexpected-capture >&3 ;;
    esac
}
