# Match footer segments rather than arbitrary numbers in the conversation.
# Generic task totals may include the agents or shells already listed.
function work(line,    parts,k,j,t,count,job_count) {
    gsub(/  +/, " · ", line)
    gsub(/[[:space:]]+/, " ", line)
    k = split(line, parts, / · | • | │ | \| /)
    for (j = 1; j <= k; ++j) {
        t = parts[j]
        sub(/^[[:space:]│]+/, "", t)
        sub(/[[:space:]│]+$/, "", t)
        if (agent == "nax" && line ~ / · / && t ~ /^((plan|run|publish) [^ ]+( [0-9]+\/[0-9]+)?( \$[0-9.]+)?|bot_(review|fix) #[0-9]+)( \+[0-9]+)?$/) {
            job_count++
            if (match(t, / \+[0-9]+$/)) job_count += substr(t, RSTART+2) + 0
            continue
        }
        # Claude's switcher includes finished agents. A wrapped or padded
        # "← 2 agents" can also arrive here as a bare count without the arrow.
        if (agent == "claude" && t ~ /^[0-9]+ agents?$/) continue
        sub(/^running /, "", t)
        sub(/ in (the )?background$/, "", t)
        if (t ~ /^[0-9]+ tasks? running$/) sub(/ task/, " background task", t)
        sub(/ (running|active)$/, "", t)
        if (t !~ /^[1-9][0-9]?[0-9]? /) continue
        count = t + 0
        sub(/^[0-9]+ /, "", t)
        if (t ~ /^(background )?(sub-?)?agents?$/ && count > agents) agents = count
        if (t ~ /^background (terminals?|shells?|commands?)$/ ||
            (agent != "codex" && t ~ /^(shells?|bash(es)?)$/)) {
            if (count > shells) shells = count
        }
        if (t ~ /^background tasks?$/ && count > tasks) tasks = count
    }
    if (job_count > jobs) jobs = job_count
}
# Scan bottom-up for explicit work reports near the input box.
function claude_work(line, below,    suffix) {
    if (!completed && below ~ /^[[:space:]]*(──|--|❯|[^[:alnum:]]*update installed)/ &&
        match(line, /^[^[:alnum:]]+.+ for [0-9].* · done [0-9][0-9]?:[0-9][0-9]( [ap]m)?/)) {
        suffix = substr(line, RLENGTH + 1)
        if (suffix ~ /^[[:space:]]*$/) completed = 1
        else if (suffix ~ /^ · [1-9][0-9]?[0-9]? shells? still running[[:space:]]*$/) {
            completed = 1
            sub(/^ · /, "", suffix)
            completed_shells = suffix + 0
        }
    }
    if (!pending && (below == "" || below ~ /^[[:space:]]*(──|--|❯)/) &&
        line ~ /^[^[:alnum:]]*waiting for [1-9][0-9]?[0-9]? background agents? to finish[^[:alnum:]]*$/) {
        sub(/^.*waiting for /, "", line)
        pending = line + 0
    }
}

# Only inspect the last few nonblank lines of the visible screen. A footer
# can span multiple rows, and a busy agent can still show its input prompt.
NF { lines[n++ % 12] = tolower($0) }
END {
    run = agent == "nax-run"
    if (run) agent = "nax"
    for (i = 1; i <= 12 && i <= n; i++) {
        s = lines[(n-i) % 12]
        if (i <= 4) work(s)
        if (i <= 5 && s ~ /^[[:space:]]*(⏺ |● )?(background (task|command|shell|terminal)|subagent) .*(failed|exited with (code|status) [1-9])/) error = 1
        # A new progress footer supersedes an earlier permission dialog
        # still visible above it. A newer dialog still takes precedence.
        if (s ~ /esc to interrupt|esc to stop|ctrl[+-]c to interrupt/) busy = 1
        if (i <= 5 && s ~ /^[[:space:]]*(error:|api error:|■ |run failed:|fatal:)/) error = 1
        if (agent == "codex") {
            if (!busy && s ~ /would you like to (run the following command|make the following edits)|enter to confirm.*esc|press enter to confirm|enter to submit.*(esc|tab)|yes, proceed \(y\)/) waiting = 1
            # The folder trust dialog needs both its option and its footer.
            if (i <= 2 && s ~ /enter continue.*esc back/) dialog = 1
            if (dialog && i <= 6 && s ~ /^[^[:alnum:]]*1\. trust and continue/) waiting = 1
            if (i <= 5 && s ~ /^[[:space:]]*›|\? for shortcuts/) idle = 1
        } else if (agent == "claude") {
            # A narrow footer cuts off "esc to interrupt". The progress line keeps
            # its timer and starts at the edge, unlike quoted output.
            if (s ~ /^(·|✢|✳|✶|✻|✽|\*) [^[:space:]].*… \((.+ · )?([0-9]+[hms] ?)+( ·|\))/) busy = 1
            claude_work(s, i == 1 ? "" : lines[(n-i+1) % 12])
            if (!busy && s ~ /do you want to (proceed|allow|make this edit)|enter to select.*esc to cancel|enter to confirm.*esc to cancel|esc to cancel.*tab to amend|yes, allow once/) waiting = 1
            # Only count progress rows below the switcher. Finished entries
            # may remain listed, so the switcher total alone cannot prove activity.
            # Newer versions end the description without an ellipsis, draw a larger
            # circle and name no total, so their list is known by its "main" heading.
            if (!switcher && !roster && s ~ /^[[:space:]]*(○|◯) .+[[:space:]]([0-9]+[hms] +)+· +(↓|↑) +[0-9.]+[km]? tokens?[[:space:]]*$/) live_rows++
            if (!idle && s ~ /^[[:space:]]*(●|○|◯) main[[:space:]]*$/) roster = 1
            if (i <= 5 && s ~ /←[[:space:]]+[0-9]+ agents?([[:space:]]|$)/) switcher = 1
            if ((i <= 5 || switcher || roster) && s ~ /^[[:space:]]*❯([[:space:]]|$)|\? for shortcuts|shift\+tab to cycle/) idle = 1
        } else if (agent == "opencode") {
            if (s ~ /(^|[[:space:]])esc[[:space:]]+(again to )?interrupt[[:space:]]*$/) busy = 1
            if (!busy && (s ~ /^[^[:alnum:]]*(permission required|reject permission)[^[:alnum:]]*$/ ||
                s ~ /^[^[:alpha:]]*type your own answer[^[:alnum:]]*$/ ||
                s ~ /allow once[[:space:]]+allow always[[:space:]]+reject/)) waiting = 1
            if (i <= 5 && s ~ /tab[[:space:]]+agents[[:space:]]+ctrl\+p[[:space:]]+commands/) idle = 1
        } else if (agent == "nax") {
            # Question cards end in "esc declines". Their footer names closing the
            # card instead of interrupting, even after the answer has been started.
            if (!busy && s ~ /esc to deny|esc to cancel|esc declines|esc (again )?to close and stop|type your answer · enter to send|approval required/) waiting = 1
            if (i <= 4 && s ~ /\/ commands|shift\+tab to cycle/) idle = 1
            if (s ~ /starting chat · ctrl\+c to cancel/) busy = 1
        }
    }
    # The same shell count can appear in both the completion line and the footer.
    if (idle && completed_shells > shells) shells = completed_shells
    if (pending) agents = pending
    else if ((switcher || roster) && live_rows > agents) agents = live_rows
    tasks -= agents + shells
    if (tasks < 0) tasks = 0
    tasks += jobs
    if (waiting) state = "waiting"
    else if (error) state = "error"
    else if (busy || run) state = "working"
    else if (agents || shells || tasks) state = "background"
    else if (idle) state = "idle"
    if (state != "") {
        token = state ":" agent (run ? "-run-auto" : "-auto")
        if (agents || shells || tasks) token = token sprintf(",%d,%d,%d", agents, shells, tasks)
        print token
    }
}
