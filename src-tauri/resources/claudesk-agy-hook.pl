#!/usr/bin/perl
# Claudesk `agy` hook (M19 WP6). Forwards Google Antigravity CLI (`agy`) lifecycle events
# from Claudesk's OWN `agy` sessions to Claudesk's hook socket, as one NDJSON line.
# Design: workflow-system/product/arch/agent-clis.md §C ("The script").
#
# Registered by `hook_install::commands::install_agent_hooks` (merged by
# `hook_install::named_entry`) in the GLOBAL ~/.gemini/config/hooks.json as
#
#   CLAUDESK_HOOK_SOCK='<sock>' /usr/bin/perl '<this script>' <Event> || true
#
# for PreInvocation, Stop, and PreToolUse/PostToolUse with matcher ^ask_question$.
#
# ⚠️ THE FILE IS GLOBAL: this script runs for EVERY `agy` session on the Mac (inside
# Claudesk or not), and `agy` runs it through `sh -c` and waits for it (hooks are
# synchronous). R-9 (WP1 probe, re-measured WP6 P1 on agy 1.5.22): a PreToolUse hook FAILS
# CLOSED. Exit != 0 DENIES the tool call even after `{"decision":"allow"}` was printed, and a
# timeout kills the whole process group (the `|| true` shell included) and denies. So the
# order of the lines below is the safety contract, not style:
#
#   1. Reset SIGALRM to its DEFAULT action and arm ONE `alarm(1)` as the very first statements,
#      against the 5 s hook timeout. It bounds EVERY later step for EVERY session (ours or not)
#      and event: the print, the stdin read, the socket connect and the write. SIGALRM keeps its
#      DEFAULT action (no handler), so the process is killed outright; the registered `|| true`
#      turns that into exit 0, with the no-op already on stdout = allow. ⚠️ Do not install a
#      $SIG{ALRM} handler: Perl's deferred ("safe") signals run a handler only between ops,
#      which a blocked read can postpone; the default action cannot be postponed. And do not
#      drop the 'DEFAULT' reset: an inherited "ignore" would disable the bound.
#   2. Print the no-op, from argv alone, before reading anything. PreToolUse prints
#      `{"decision":"allow"}` (`{}` DENIES, WP1 P1), Stop prints `{"decision":""}`
#      (`"continue"` would re-enter the loop), everything else `{}`.
#   3. Only core modules (JSON::PP, IO::Socket::UNIX, Time::HiRes), loaded AFTER the print.
#   4. Every failure is swallowed or ends the process by a signal (SIGALRM above; SIGPIPE if the
#      peer closes mid-write), which the registered `|| true` turns into exit 0 = allow; the
#      normal path ends in `exit 0`.
#
# FILTERS (an event that fails either is dropped silently, stdout unchanged):
#   - OWNERSHIP (R-1): forward only when $ENV{CLAUDESK_AGY_SOCK} (set on Claudesk's `agy`
#     spawn, inherited into every hook command, WP1 P1) equals $ENV{CLAUDESK_HOOK_SOCK} (set
#     by the registered command). Drops the Antigravity App/IDE (they share the global file),
#     an `agy` run in an outside terminal, and the OTHER identity (dev vs prod).
#   - ROOT CONVERSATION (WP6 P1): hooks also fire inside `agy` subagents, with the same cwd and
#     conversationId != rootConversationId. A subagent's Stop{fullyIdle:true} was captured
#     landing mid-turn, so it would read Idle while the main agent still runs. Forward only
#     root events (or events with no rootConversationId), EXCEPT the ask_question pair, which
#     is forwarded from any conversation: a subagent waiting on the operator must read blue.
#
# PRIVACY: the line carries only agent, hook_event_name, cwd, session_id (= conversationId),
# tool_name, fully_idle and timestamp. Never lastUserInput, toolCall.args, transcriptPath, or
# 1.5.22's PostToolUse `result` (the tool's OUTPUT).
#
# Pinned by src-tauri/tests/agy_hook_pl_output.rs.

use strict;
use warnings;

# --- 1. Bound EVERYTHING, before any other statement ---------------------------------------
# SIGALRM is reset to its DEFAULT action first: a disposition of "ignore" survives fork + exec,
# so a parent (an `agy`, or a shell with `trap '' ALRM`) that ignores it would otherwise disable
# the bound and leave this script free to hang. Then ONE alarm, never disarmed or re-armed. It
# is armed for EVERY session (ours or not: the file is global) and EVERY event, and nothing runs
# before it, so no step, now or added later, can block outside the bound.
$SIG{ALRM} = 'DEFAULT';
alarm(1);

my $arg = $ARGV[0] // '';

# --- 2. The no-op, before reading anything -------------------------------------------------
{
    my $noop = $arg eq 'PreToolUse' ? '{"decision":"allow"}'
             : $arg eq 'Stop'       ? '{"decision":""}'
             :                        '{}';
    local $| = 1;
    print STDOUT $noop;
}
close(STDOUT);

# Drain stdin even when the event is not ours: `agy` writes the payload into the pipe, and a
# payload larger than the pipe buffer (a long pasted prompt in `lastUserInput`) would hit a
# closed pipe if the script exited unread.
my $raw = '';
if (!-t STDIN) {
    local $/;
    $raw = <STDIN> // '';
}

my $mine      = $ENV{CLAUDESK_AGY_SOCK}  // '';
my $sock_path = $ENV{CLAUDESK_HOOK_SOCK} // '';
exit 0 if $sock_path eq '' || $mine ne $sock_path;
exit 0 if $raw eq '';

require JSON::PP;
require Time::HiRes;
require IO::Socket::UNIX;

my $payload = eval { JSON::PP::decode_json($raw) };
exit 0 unless ref($payload) eq 'HASH';

my $event = $payload->{hookEventName};
exit 0 unless defined $event && !ref $event && $event ne '';

my $call = $payload->{toolCall};
my $tool = (ref $call eq 'HASH' && defined $call->{name} && !ref $call->{name})
         ? $call->{name} : undef;

# The ROOT-CONVERSATION filter (see the header). The ask_question exception keys on the tool,
# because that pair is what lights the dot blue; the registered matcher is the same tool.
my $conv = $payload->{conversationId}     // '';
my $root = $payload->{rootConversationId} // '';
my $is_ask = defined $tool && $tool eq 'ask_question';
exit 0 if !ref $root && $root ne '' && $root ne $conv && !$is_ask;

my %out = (
    agent           => 'agy',
    hook_event_name => $event,
    cwd             => (ref $payload->{cwd} ? '' : ($payload->{cwd} // '')),
    session_id      => (ref $conv ? '' : $conv),
    timestamp       => int(Time::HiRes::time() * 1000),
);
$out{tool_name} = $tool if defined $tool;
my $idle = $payload->{fullyIdle};
$out{fully_idle} = $idle if $event eq 'Stop' && JSON::PP::is_bool($idle);

my $line = JSON::PP::encode_json(\%out) . "\n";

my $sock = eval {
    IO::Socket::UNIX->new(
        Type    => IO::Socket::UNIX::SOCK_STREAM(),
        Peer    => $sock_path,
        Timeout => 1,
    );
};
if ($sock) {
    print $sock $line;
    close($sock);
} else {
    # The CC hook's M6 WP1 trace: an `agy` event from Claudesk's own session that could not
    # reach the listener leaves a line in the SAME per-identity log the backend writes (the
    # socket's parent dir is app_data_dir). Best-effort; never changes the exit.
    eval {
        require File::Basename;
        my $log = File::Basename::dirname($sock_path) . '/status-channel.log';
        if (open(my $lf, '>>', $log)) {
            print $lf "- HOOK write-failed agent=agy event=$event cwd=$out{cwd} sock=$sock_path\n";
            close($lf);
        }
    };
}

exit 0;
