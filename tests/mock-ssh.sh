#!/bin/sh
set -eu
case "$*" in
  "-p 2222 -T "*"-oStrictHostKeyChecking=yes"*"-- dev@fixture "*'mux list-panes -a'*) printf '%s\n' '|321 $0 @1 %4 10 20 0		bash	dev' ;;
  *-oBatchMode=yes*"-oStrictHostKeyChecking=yes"*"-- fixture "*'mux list-panes -a'*) printf '%s\n' '|321 $0 @1 %3 10 20 0		bash	dev' ;;
  *"-- offline "*'mux list-panes -a'*) echo 'Could not resolve hostname offline' >&2; exit 255 ;;
  *) exit 2 ;;
esac
