#!/bin/sh
# Test OpenSSH over private pipes. No listener, login shell session or user config.
set -eu
umask 077
dir=$(mktemp -d /tmp/muxroost-ssh.XXXXXXXX)
trap 'rm -rf "$dir"' EXIT
for key in host client other; do
    ssh-keygen -q -t ed25519 -N '' -f "$dir/$key"
done
# The one-shot sshd reads only fixture keys under a private temporary directory.
# StrictModes otherwise rejects the /tmp ancestor. No user commands are accepted.
cat > "$dir/server" <<CONFIG
HostKey $dir/host
AuthorizedKeysFile $dir/client.pub
StrictModes no
AuthenticationMethods publickey
DisableForwarding yes
PermitUserRC no
PermitTTY no
ForceCommand $dir/session
CONFIG
printf 'fixture,denied,healthy %s\nchanged %s\n' "$(cat "$dir/host.pub")" "$(cat "$dir/other.pub")" > "$dir/known"
cp "$dir/known" "$dir/before"
cat > "$dir/config" <<CONFIG
Host denied
    IdentityFile $dir/other
Host fixture changed unknown healthy
    IdentityFile $dir/client
Host *
    ProxyCommand $dir/transport %h
    IdentityAgent none
    IdentitiesOnly yes
    UserKnownHostsFile $dir/known
    GlobalKnownHostsFile /dev/null
    UpdateHostKeys no
CONFIG
cat > "$dir/transport" <<SCRIPT
#!/bin/sh
if [ "\$1" = fixture ] && [ -e "$dir/offline" ]; then exit 1; fi
exec /usr/sbin/sshd -i -f "$dir/server"
SCRIPT
cat > "$dir/probe" <<SCRIPT
#!/bin/sh
test "\$SSH_ASKPASS_REQUIRE" = never || exit 2
exec /usr/bin/ssh -F "$dir/config" "\$@"
SCRIPT
cat > "$dir/session" <<'SCRIPT'
#!/bin/sh
if [ "$SSH_ORIGINAL_COMMAND" = muxroost-input ]; then
    echo ready
    while IFS= read -r line; do
        if [ "$line" = disconnect-fixture ]; then exit 0; fi
        printf 'received:%s\n' "$line"
    done
else
    # Exercise backpressure over a real SSH channel before inventory arrives.
    dd if=/dev/zero bs=65536 count=16 2>/dev/null | tr '\000' x >&2
    echo '|321 $0 @1 %3 10 20 0		bash	fixture'
fi
SCRIPT
chmod 700 "$dir/session" "$dir/probe" "$dir/transport"
MUXROOST_SSH_FIXTURE="$dir" cargo test --locked --bin muxroost remote::openssh_recovery -- --ignored --exact
MUXROOST_SSH_FIXTURE="$dir" cargo test --locked --bin muxroost terminal::tests::interrupted_ssh_discards_input_before_reattach -- --ignored --exact
cmp "$dir/known" "$dir/before"
