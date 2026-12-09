#!/usr/bin/env perl
# tests/compositor-reads/scan.pl — content of the `compositor-reads` flake check
# (lib/checks.nix Check 16: lib/ wires it, this directory holds it).
#
# The rices and the shell take the desktop from Strillix's `stage/desktop.json`
# and click through the bridge (Widget-Bridge-Contract.md, rule 1); they never
# read the compositor themselves. This scan fails the tree when one does.
#
#   perl tests/compositor-reads/scan.pl <repo-root>
#
# SCANNED. Every `.qml` and `.js` file under `rices/`, except in a rice's
# `design/` (which lib/rices.nix's `runFiles` leaves out too), and under
# `pkgs/strillix-shell/qml/`. A symlink is skipped.
#
# A READ. A line that is neither a full-line comment (its first non-space
# characters are `//`, `/*` or `*`, the boundary scan's rule) nor an import
# statement (`import` and a space), and that names one of these as a word of
# its own:
#   - `Hyprland`, Quickshell's Hyprland singleton. `Hyprland.workspaces`,
#     `target: Hyprland`, `property var h: Hyprland` and `H.Hyprland.workspaces`
#     (under `import Quickshell.Hyprland as H`) are reads; `HyprlandFocusGrab`
#     and `GlobalShortcut` are not;
#   - `HyprlandToplevel` or `ToplevelManager`, which reach the compositor's
#     windows without the singleton;
#   - `hyprctl`.
#
# EXCEPTIONS. %ALLOWED, below: each read the owner approved, as its file and its
# line with the indentation trimmed. An entry allows one such line, so a second
# copy of it is a read. A read on any other line fails the scan, and so does an
# exception no line matches any more, so none outlives its read.
use strict;
use warnings;
use File::Find ();

my $root = shift // die "usage: perl tests/compositor-reads/scan.pl <repo-root>\n";

my %ALLOWED = (
    # The bar peek's capture handle: a window's pixels are no file's to carry.
    'rices/barcarolle/widgets/bar.qml' => ['var ts = Hyprland.toplevels.values'],
    # The launcher's key list: desktop.json carries no key binds.
    'rices/barcarolle/widgets/launcher.qml' => ['command: ["hyprctl", "binds", "-j"]'],
);

my %allowed;    # "<file>\t<line>" -> how many such lines the exceptions allow
for my $p (keys %ALLOWED) { $allowed{"$p\t$_"}++ for @{ $ALLOWED{$p} } }

my @files;
for my $top (grep { -d "$root/$_" } qw(rices pkgs/strillix-shell/qml)) {
    File::Find::find({
        no_chdir => 1,
        wanted   => sub {
            (my $rel = $File::Find::name) =~ s{^\Q$root\E/}{};
            if (-d $_) { $File::Find::prune = 1 if $rel =~ m{^rices/[^/]+/design$}; return }
            push @files, $rel if $rel =~ /\.(?:qml|js)$/ && !-l $_;
        },
    }, "$root/$top");
}

my (@reads, %held);
for my $p (sort @files) {
    open my $fh, '<', "$root/$p" or die "compositor-reads: cannot read $p: $!\n";
    while (my $line = <$fh>) {
        next if $line =~ m{^\s*(?://|/\*|\*)} || $line =~ /^\s*import\s/;
        next unless $line =~ /\b(?:Hyprland|HyprlandToplevel|ToplevelManager|hyprctl)\b/;
        (my $text = $line) =~ s/^\s+|\s+$//g;
        my $key = "$p\t$text";
        if (($held{$key} // 0) < ($allowed{$key} // 0)) { $held{$key}++; next }
        push @reads, "$p:$.: $text";
    }
    close $fh;
}

my @gone = map { s/\t/: /r } grep { ($held{$_} // 0) < $allowed{$_} } sort keys %allowed;

if (@reads) {
    print STDERR "compositor-reads: these lines read the compositor; a rice or the shell takes the\n",
        "desktop from Strillix's stage/desktop.json and clicks through the bridge\n",
        "(docs/Aoide-Wiki/concepts/desktop/Widget-Bridge-Contract.md, rule 1):\n",
        map { "  $_\n" } @reads;
}
if (@gone) {
    print STDERR "compositor-reads: no line matches these exceptions any more; delete them from\n",
        "%ALLOWED in tests/compositor-reads/scan.pl:\n",
        map { "  $_\n" } @gone;
}
exit 1 if @reads || @gone;
my $n = 0;
$n += $_ for values %held;
printf "compositor-reads: ok, %d files scanned, %d exceptions held\n", scalar @files, $n;
