#!/bin/sh
set -eu
case " $* " in
  *" -T -x "*) ;;
  *) exit 3 ;;
esac
case "$*" in
  "-p 2222 -T "*"-oStrictHostKeyChecking=yes"*"-- dev@fixture "*'mux list-panes -a'*) printf '%s\n' '|321 $0 @1 %4 10 20 0		bash	dev' ;;
  *-oBatchMode=yes*"-oStrictHostKeyChecking=yes"*"-- fixture "*'mux list-panes -a'*) printf '%s\n' '|321 $0 @1 %3 10 20 0		bash	dev' ;;
  *"-- offline "*'mux list-panes -a'*) echo 'Could not resolve hostname offline' >&2; exit 255 ;;
  *"-- noisy "*|*"-- noisy-denied "*)
    dd if=/dev/zero bs=65536 count=32 2>/dev/null | tr '\000' x >&2
    case "$*" in
      *"-- noisy-denied "*) printf '\nPermission denied (publickey).\n' >&2; exit 255 ;;
    esac
    echo ready ;;
  *"-- exact "*) exec dd if=/dev/zero bs=65536 count=1 2>/dev/null ;;
  *"-- oversized "*) exec dd if=/dev/zero bs=65536 count=32 2>/dev/null ;;
  *) exit 2 ;;
esac
