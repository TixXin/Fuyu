#!/bin/sh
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

status=${FOCUSD_AGENT_STATUS_PATH:-$(cd "$(dirname "$0")" && pwd)/agent-status.json}
dir=$(dirname "$status")
mkdir -p "$dir" || exit 1

perl_bin=/usr/bin/perl
[ -x "$perl_bin" ] || perl_bin=perl

lock="$status.lock"
has_lock=0
tries=0
while :; do
  if mkdir "$lock" 2>/dev/null; then
    printf '%s\n' "$$" > "$lock/pid" 2>/dev/null
    has_lock=1
    break
  fi
  if [ -f "$lock/pid" ]; then
    owner=$(cat "$lock/pid" 2>/dev/null)
    case "$owner" in
      ''|*[!0-9]*) ;;
      *)
        if { ! kill -0 "$owner" 2>/dev/null && ! ps -p "$owner" >/dev/null 2>&1; } || [ -n "$(find "$lock" -maxdepth 0 -mmin +1 2>/dev/null)" ]; then
          rm -f "$lock/pid" 2>/dev/null
          rmdir "$lock" 2>/dev/null
          continue
        fi
        ;;
    esac
  fi
  tries=$((tries + 1))
  if [ "$tries" -ge 20 ]; then
    if [ ! -f "$lock/pid" ] && rmdir "$lock" 2>/dev/null && mkdir "$lock" 2>/dev/null; then
      printf '%s\n' "$$" > "$lock/pid" 2>/dev/null
      has_lock=1
    fi
    break
  fi
  sleep 0.1
done
[ "$has_lock" -eq 1 ] && trap 'rm -f "$lock/pid" 2>/dev/null; rmdir "$lock" 2>/dev/null' EXIT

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

"$perl_bin" -MJSON::PP -e '
use strict;
use warnings;
my ($has_lock, $status_path, $pending_dir, $provider, $phase, $task, $now, $pid, $providers_str) = @ARGV;
$now += 0;
$pid += 0;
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
  open my $fh, ">", $tmp or die $!;
  binmode $fh;
  print $fh $bytes or die $!;
  close $fh or die $!;
  rename $tmp, $path or die $!;
}

sub list_pending {
  my ($dir, $only) = @_;
  return () if !-d $dir;
  opendir my $dh, $dir or return ();
  my @out;
  while (my $file = readdir $dh) {
    next unless $file =~ /\A(.+)-(\d+)-(\d+)\.json\z/;
    my ($prov, $at, $fpid) = ($1, int($2), int($3));
    next if defined($only) && $only ne "" && $prov ne $only;
    next unless valid_id($prov);
    push @out, { path => "$dir/$file", provider => $prov, updatedAt => $at, pid => $fpid };
  }
  closedir $dh;
  return sort { $a->{updatedAt} <=> $b->{updatedAt} || $a->{pid} <=> $b->{pid} } @out;
}

my $current = new_task_status($phase, $task, $now);

if (!$has_lock) {
  mkdir $pending_dir, 0700 if !-d $pending_dir;
  my $base = "$pending_dir/$provider-$now-$pid";
  save_atomic("$base.json", "$base.tmp", $coder->encode($current));
  my @entries = list_pending($pending_dir, $provider);
  if (@entries > 1) {
    my $keep = $entries[-1]{path};
    for my $e (@entries) {
      unlink $e->{path} if $e->{path} ne $keep;
    }
  }
  exit 0;
}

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

my @pending = list_pending($pending_dir, "");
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
' "$has_lock" "$status" "$dir/agent-status-pending" "$provider" "$phase" "$task" "$now" "$$" "$providers"
exit 0
