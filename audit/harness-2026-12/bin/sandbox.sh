#!/usr/bin/env bash
# sandbox.sh <workdir> <homedir> <target-mode: base|overlay:<upper>:<work>> -- command...
# Runs command in a private mount namespace where /work/noa-gpui is <workdir>, /work/home is
# <homedir>, and the audit dir, the original repo, other runs and the controller's state are hidden.
set -euo pipefail
wd=$1; home=$2; tmode=$3; shift 4
exec unshare --mount --propagation private bash -c '
set -euo pipefail
wd=$1; home=$2; tmode=$3; shift 3
mount --bind "$wd" /work/noa-gpui
mkdir -p /work/noa-gpui/target
case "$tmode" in
  base) mount --bind "$BASE_TARGET" /work/noa-gpui/target ;;
  overlay:*) IFS=: read -r _ up wk <<<"$tmode"; mount -t overlay overlay -o lowerdir=$BASE_TARGET,upperdir=$up,workdir=$wk /work/noa-gpui/target ;;
esac
mount --bind "$home" /work/home
for d in /home/user /root/.claude /tmp /mnt/user-data /work/ctl; do
  [ -d "$d" ] && mount -t tmpfs none "$d"
done
mount --bind /dev/null /root/.claude.json
cd /work/noa-gpui
exec env -i PATH=/root/.cargo/bin:/opt/node22/bin:/usr/local/bin:/usr/bin:/bin HOME=/work/home \
  ANTHROPIC_BASE_URL="$ANTHROPIC_BASE_URL" CARGO_HOME=/root/.cargo RUSTUP_HOME=/root/.rustup \
  CARGO_NET_OFFLINE=true RUSTFLAGS="-D warnings" IS_SANDBOX=1 LANG=C.UTF-8 TERM=dumb "$@"
' sandbox "$wd" "$home" "$tmode" "$@"
