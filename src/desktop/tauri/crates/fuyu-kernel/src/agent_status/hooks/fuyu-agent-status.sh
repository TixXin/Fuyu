#!/bin/sh
rest="$PATH:"
PATH=
while [ -n "$rest" ]; do
  case "$rest" in /*) PATH="$PATH:${rest%%:*}" ;; esac
  rest=${rest#*:}
done
PATH=${PATH#:}
[ -n "$PATH" ] || PATH=/usr/bin:/bin
umask 077
[ "$FUYU_AGENT_STATUS" = off ] && exit 0
provider=$1
phase=$2
task=$(printf '%s' "${3:-}" | tr -cd 'A-Za-z0-9_.:-')
minimum_visible_ms=800

providers="codex claudeCode workbuddy antigravity dsh qoder codebuddy qwen trae traeCn zcode kimiCode grok copilot droid pi cursor"
case "$provider" in
  updatedAt|statusPath|others|"") exit 1 ;;
  [A-Za-z]*)
    case "$provider" in *[!A-Za-z0-9_-]*) exit 1 ;; esac
    [ "${#provider}" -le 32 ] || exit 1
    ;;
  *) exit 1 ;;
esac
case "$phase" in idle|running|completed|failed) ;; *) exit 1 ;; esac
[ "$provider" = claudeCode ] && [ -n "$CURSOR_VERSION" ] && exit 0

status=$(cd "$(dirname "$0")" && pwd)/agent-status.json
dir=$(dirname "$status")
mkdir -p "$dir" || exit 1

perl_bin=/usr/bin/perl
[ -x "$perl_bin" ] || perl_bin=perl

pending_dir="$dir/agent-status-pending"

now=$("$perl_bin" -MTime::HiRes=time -e 'printf("%d", time() * 1000)' 2>/dev/null)
[ -n "$now" ] || now=$(($(date +%s) * 1000))

marker="$dir/agent-$provider-running.flag"
hold="$dir/agent-$provider-running-hold.flag"
if [ "$phase" = running ]; then
  : > "$marker"
  rm -f "$hold"
else
  visible_until=0
  if [ -f "$marker" ]; then
    marked_sec=$(stat -f %m "$marker" 2>/dev/null || stat -c %Y "$marker" 2>/dev/null || echo 0)
    marked=$((marked_sec * 1000))
    elapsed=$((now - marked))
    [ "$elapsed" -lt 0 ] && elapsed=0
    remaining=$((minimum_visible_ms - elapsed))
    [ "$remaining" -gt 0 ] && visible_until=$((now + remaining))
  fi
  rm -f "$marker"
  if [ "$visible_until" -gt "$now" ]; then
    printf '%s' "$visible_until" > "$hold"
  else
    rm -f "$hold"
  fi
fi

save_for_later() {
  mkdir -p "$pending_dir" 2>/dev/null
  name="$provider-$now-$$"
  task_json=
  [ -n "$task" ] && task_json=",\"taskId\":\"$task\""
  if printf '{"phase":"%s","updatedAt":%s%s}\n' "$phase" "$now" "$task_json" > "$pending_dir/$name.tmp" && mv -f "$pending_dir/$name.tmp" "$pending_dir/$name.json"; then
    for file in "$pending_dir/$provider"-*.json; do
      stamp=${file#"$pending_dir/$provider-"}
      stamp=${stamp%.json}
      case "$stamp" in *[!0-9-]*|*-*-*|-*|*-) continue ;; *-*) ;; *) continue ;; esac
      [ "${stamp%-*}" -lt "$now" ] 2>/dev/null && rm -f "$file"
    done
  else
    rm -f "$pending_dir/$name.tmp"
  fi
}

"$perl_bin" -MJSON::PP -MErrno -MFcntl=:flock -MTime::HiRes=time,sleep -e '
use strict;
use warnings;
my ($status_path, $pending_dir, $provider, $phase, $task, $pid, $providers_str) = @ARGV;
my $lock_wait = 0.8;
my $timed_out = 3;
my $stale_after = 3600;
my @builtins = split /\s+/, $providers_str;
my %is_builtin = map { $_ => 1 } @builtins;
my %valid_phase = map { $_ => 1 } qw(idle running completed failed);
my $coder = JSON::PP->new->utf8;

sub valid_id {
  my ($id) = @_;
  return 0 if !defined($id) || $id eq "updatedAt" || $id eq "statusPath" || $id eq "others";
  return $id =~ /\A[A-Za-z][A-Za-z0-9_-]{0,31}\z/ ? 1 : 0;
}

sub new_task_status {
  my ($p, $t, $at) = @_;
  my %s = (phase => ($valid_phase{$p // ""} ? $p : "idle"), updatedAt => int($at // 0));
  $s{taskId} = "$t" if defined($t) && "$t" ne "";
  return \%s;
}

sub copy_task_status {
  my ($src) = @_;
  return new_task_status("idle", "", 0) if ref($src) ne "HASH";
  my $p = (!ref($src->{phase}) && defined($src->{phase}) && $valid_phase{$src->{phase}}) ? $src->{phase} : "idle";
  my $at = (!ref($src->{updatedAt}) && defined($src->{updatedAt}) && $src->{updatedAt} =~ /\A-?\d+\z/) ? int($src->{updatedAt}) : 0;
  my $t = (!ref($src->{taskId}) && defined($src->{taskId})) ? "$src->{taskId}" : "";
  return new_task_status($p, $t, $at);
}

sub save_atomic {
  my ($path, $tmp, $bytes) = @_;
  my $saved = eval {
    open my $fh, ">", $tmp or die $!;
    binmode $fh;
    print $fh $bytes or die $!;
    close $fh or die $!;
    rename $tmp, $path or die $!;
    1;
  };
  return if $saved;
  my $error = $@;
  unlink $tmp;
  die $error;
}

sub take_lock {
  my ($path) = @_;
  my $fh;
  open($fh, ">>", $path) or (unlink($path) and open($fh, ">>", $path)) or return;
  my $deadline = time() + $lock_wait;
  until (eval { flock($fh, LOCK_EX | LOCK_NB) }) {
    return $fh unless $!{EWOULDBLOCK} || $!{EINTR};
    exit $timed_out if time() >= $deadline;
    sleep(0.02);
  }
  return $fh;
}

sub is_stale {
  my $changed = (stat $_[0])[9];
  return defined($changed) && time() - $changed > $stale_after;
}

sub sweep {
  my ($dir, $pattern) = @_;
  opendir my $dh, $dir or return;
  for my $file (grep { $_ =~ $pattern } readdir $dh) {
    unlink "$dir/$file" if is_stale("$dir/$file");
  }
  closedir $dh;
}

sub sweep_leftovers {
  my ($dir, $name) = $status_path =~ m{\A(.*)/([^/]+)\z}s ? ($1, $2) : (".", $status_path);
  sweep($dir, qr/\A\Q$name\E(?:\.\d+)?\.hook\.tmp\z/);
  sweep($pending_dir, qr/\A[A-Za-z][A-Za-z0-9_-]{0,31}-\d+-\d+\.tmp\z/);
  if (is_stale("$status_path.lock")) {
    unlink "$status_path.lock/pid";
    rmdir "$status_path.lock";
  }
}

sub list_pending {
  my ($dir) = @_;
  return () if !-d $dir;
  opendir my $dh, $dir or return ();
  my @out;
  while (my $file = readdir $dh) {
    next unless $file =~ /\A(.+)-(\d+)-(\d+)\.json\z/;
    my ($prov, $at, $fpid) = ($1, int($2), int($3));
    next unless valid_id($prov);
    push @out, { path => "$dir/$file", provider => $prov, updatedAt => $at, pid => $fpid };
  }
  closedir $dh;
  return sort { $a->{updatedAt} <=> $b->{updatedAt} || $a->{pid} <=> $b->{pid} } @out;
}

my $lock = take_lock("$status_path.flock");
my $now = int(time() * 1000);
my $current = new_task_status($phase, $task, $now);

my %state;
my $latest_at = $now;
for my $b (@builtins) {
  $state{$b} = new_task_status("idle", "", 0);
}

if (-f $status_path) {
  if (open my $fh, "<", $status_path) {
    binmode $fh;
    local $/;
    my $raw = <$fh>;
    close $fh;
    my $existing = eval { $coder->decode($raw) };
    if (ref($existing) eq "HASH") {
      for my $b (@builtins) {
        $state{$b} = copy_task_status($existing->{$b});
      }
      for my $k (keys %$existing) {
        next if $is_builtin{$k} || $k eq "updatedAt" || !defined($existing->{$k});
        $state{$k} = $existing->{$k};
      }
    }
  }
}

sub merge_entry {
  my ($name, $incoming, $latest) = @_;
  my $in_at = int($incoming->{updatedAt} // 0);
  my $ex = $state{$name};
  my $ex_at = -1;
  if (defined($ex)) {
    $ex_at = (ref($ex) eq "HASH" && !ref($ex->{updatedAt}) && defined($ex->{updatedAt}) && $ex->{updatedAt} =~ /\A-?\d+\z/) ? int($ex->{updatedAt}) : 0;
  }
  return unless $latest || $in_at > $ex_at;
  if ($is_builtin{$name} || ref($ex) ne "HASH") {
    $state{$name} = $incoming;
  } else {
    my %merged = %$ex;
    delete @merged{qw(phase updatedAt taskId)};
    $merged{phase} = $incoming->{phase};
    $merged{updatedAt} = $in_at;
    $merged{taskId} = $incoming->{taskId} if defined($incoming->{taskId}) && $incoming->{taskId} ne "";
    $state{$name} = \%merged;
  }
}

merge_entry($provider, $current, 1);

my @pending = list_pending($pending_dir);
my @processed;
for my $item (@pending) {
  if (open my $fh, "<", $item->{path}) {
    binmode $fh;
    local $/;
    my $raw = <$fh>;
    close $fh;
    push @processed, $item->{path};
    my $decoded = eval { $coder->decode($raw) };
    if (ref($decoded) eq "HASH") {
      my $late = copy_task_status($decoded);
      $latest_at = $late->{updatedAt} if $late->{updatedAt} > $latest_at;
      merge_entry($item->{provider}, $late, 0);
    }
  }
}

$state{updatedAt} = $latest_at;
save_atomic($status_path, "$status_path.$pid.hook.tmp", $coder->encode(\%state) . "\n");
unlink @processed if @processed;
sweep_leftovers();
' "$status" "$pending_dir" "$provider" "$phase" "$task" "$$" "$providers" || save_for_later
exit 0
