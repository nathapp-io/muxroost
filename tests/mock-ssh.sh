#!/bin/sh
set -eu
case "$*" in
  *-oBatchMode=yes*"-oStrictHostKeyChecking=yes"*"-- fixture "*' tmux list-panes -a'*) printf '%s\n' '321 $0 @1 %3  dev bash' ;;
  *"-- offline "*' tmux list-panes -a'*) echo 'Could not resolve hostname offline' >&2; exit 255 ;;
  *) exit 2 ;;
esac
