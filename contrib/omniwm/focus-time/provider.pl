#!/usr/bin/perl
# Publishes focus-time's `status` as the `status` topic once a second, `null` without a
# session, and forwards `toggle-pause` actions to the session.
use strict;
use warnings;
use IO::Select;
use IO::Socket::UNIX;
use JSON::PP;

my $json = JSON::PP->new->canonical;

# The same directory focus-time binds in: the runtime dir, else the user's temp dir.
my $dir = $ENV{XDG_RUNTIME_DIR} || $ENV{TMPDIR} || `/usr/bin/getconf DARWIN_USER_TEMP_DIR`;
chomp $dir;
$dir =~ s{/+$}{};
my $socket = "$dir/focus-time.sock";

# Sends one request to the session; returns its reply, or `undef` without a session.
sub ask {
    my ($cmd) = @_;
    my $conn = IO::Socket::UNIX->new(Peer => $socket, Type => SOCK_STREAM, Timeout => 2)
        or return undef;
    print $conn $json->encode({ cmd => $cmd }), "\n";
    my $line = <$conn>;
    return defined $line ? eval { $json->decode($line) } : undef;
}

sub emit {
    print $json->encode(\@_), "\n";
}

$| = 1;
my $stdin = IO::Select->new(\*STDIN);
my $buffer = "";
my $last = "";
while (1) {
    my $reply = ask("status");
    my $state = $reply && exists $reply->{remaining_secs} ? $reply : undef;
    my $encoded = $json->encode([$state]);
    # Unchanged state needs no redraw.
    if ($encoded ne $last) {
        emit("state", "status", $state);
        $last = $encoded;
    }

    # Waiting for an action doubles as the one-second tick.
    next unless $stdin->can_read(1);
    # End of input: OmniWM stops the provider.
    sysread(STDIN, $buffer, 65536, length $buffer) or exit 0;
    while ($buffer =~ s/^(.*)\n//) {
        my $frame = eval { $json->decode($1) };
        next unless ref $frame eq "ARRAY" && ($frame->[0] // "") eq "action";
        my ($id, $action) = @$frame[1, 2];
        my $result = $action eq "toggle-pause" ? ask("toggle-pause") : { error => "Unknown action" };
        if ($result && $result->{ok}) {
            emit("result", $id, JSON::PP::true, {});
        } else {
            emit("result", $id, JSON::PP::false,
                $result ? $result->{error} : "No focus session running");
        }
    }
}
