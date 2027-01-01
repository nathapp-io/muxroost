#!/bin/sh
# Builds a fake Linux release for update tests: DIR VERSION KIND.
# A shell creates every file, so no test runs a file it has just written itself.
set -eu
dir=$1
version=$2
kind=$3
name=muxroost-Linux-x86_64
stage=$dir/stage
release=$dir/v$version
mkdir -p "$stage/$name" "$release"

printf 'https://fixture.invalid%s/tag/v%s' "$dir" "$version" > "$dir/redirect"

reported=$version
[ "$kind" != version ] || reported=0.0.1
printf '#!/bin/sh\necho "muxroost %s"\n' "$reported" > "$stage/$name/muxroost"
chmod 755 "$stage/$name/muxroost"

target='"$HOME/.local/bin/muxroost"'
{
    printf '#!/bin/sh\nset -eu\ncd "$(dirname "$0")"\nmkdir -p "$HOME/.local/bin"\n'
    # Long enough that a caller which does not wait is sure to be caught.
    [ "$kind" != slow-install ] || printf 'sleep 1\n'
    # Whatever the test wants checked from inside the installer.
    [ "$kind" != checked-install ] || cat "$dir/installer-check"
    case $kind in
    early-exit) printf 'exit 1\n' ;;
    broken-install) printf 'echo broken > %s\nexit 1\n' "$target" ;;
    wrong-install) printf 'echo wrong > %s\n' "$target" ;;
    *)
        printf 'cp muxroost "$HOME/.local/bin/muxroost.new"\n'
        printf 'mv -f "$HOME/.local/bin/muxroost.new" %s\n' "$target"
        ;;
    esac
} > "$stage/$name/install.sh"

set -- "$name"
case $kind in
link) ln -s muxroost "$stage/$name/alias" ;;
outside)
    echo stray > "$stage/stray"
    set -- "$name" stray
    ;;
esac

archive=$release/$name.tar.gz
tar -czf "$archive" -C "$stage" "$@"
(cd "$release" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
case $kind in
checksum) printf '%064d  %s.tar.gz\n' 0 "$name" > "$archive.sha256" ;;
partial)
    size=$(wc -c < "$archive")
    head -c "$((size / 2))" "$archive" > "$stage/half"
    mv "$stage/half" "$archive"
    ;;
esac
