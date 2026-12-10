#!/bin/sh
# Build and run the extension in an isolated headless rhun session.
set -eu
cd "$(dirname "$0")/.."
RHUN=${1:-$(command -v rhun || echo "$HOME/.local/bin/rhun")}
name=$(sed -n 's/^name *= *//p' extension.ini | head -1)
owner=$(sed -n 's/^owner *= *//p' extension.ini | head -1)
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) target=linux-x86_64 ;;
    Darwin-arm64) target=macos-arm64 ;;
    *) echo "no target for $(uname -s)-$(uname -m)"; exit 77 ;;
esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dir=$work/exts/$owner/$name
mkdir -p "$dir/bin" "$work/proj" "$work/config/rhun" "$work/state" "$work/tmp"
sh tests/layout.sh "$dir"
cargo build --offline --quiet
cp "target/debug/$name" "$dir/bin/$name-$target"
printf '# Notes\nCurrent text.\n' > "$work/proj/notes.md"
printf '# Outside\n' > "$work/outside.md"
printf 'Plain text.\n' > "$work/proj/plain.txt"
printf '# Unopened\n' > "$work/proj/unopened.md"
printf '[files]\nrestore_session = false\nrestore_project = false\n[updates]\ncheck = false\n[git]\nenabled = false\n[ui]\nsidebar = false\nagents_panel = false\n[editor]\ncursor_blink = false\n' > "$work/config/rhun/config"
sed -e "s|PROJ|$work/proj|g" -e "s|OUTSIDE|$work/outside.md|g" tests/basic.txt > "$work/basic.txt"
HOME=$work XDG_CONFIG_HOME=$work/config XDG_STATE_HOME=$work/state TMPDIR=$work/tmp \
    "$RHUN" "$work/proj" --headless 1000x600 --scale 1 --extensions "$work/exts" --script "$work/basic.txt" 2>&1 \
    | sed -e '/^rhun: the bridge for terminal claude found no free port on 127\.0\.0\.1$/d' -e "s|$work|WORK|g" -e 's/pid=[1-9][0-9]*/pid=PID/g' -e 's/ confined=2/ confined=1/g' -e 's/ at=[0-9,]* size=[0-9x]*//g' -e 's/ at=[0-9,]*/ at=X,Y,W,H/g' > "$work/out.txt"
[ -z "${UPDATE:-}" ] || cp "$work/out.txt" tests/basic.expected
if cmp -s "$work/out.txt" tests/basic.expected; then echo 'ok   basic'; else echo 'FAIL basic'; diff -u tests/basic.expected "$work/out.txt" || true; exit 1; fi
for pdf in "$work/proj/notes.pdf" "$work/proj/custom.pdf" "$work/proj/unopened.pdf" "$work/state/rhun/extensions/$owner--$name/exports/outside.pdf" "$work/state/rhun/extensions/$owner--$name/exports/Untitled.pdf"; do
    [ -f "$pdf" ] || { echo "FAIL missing PDF: $pdf"; exit 1; }
    [ "$(head -c 5 "$pdf")" = '%PDF-' ] || { echo "FAIL PDF header: $pdf"; exit 1; }
done
echo 'ok   PDF files'
