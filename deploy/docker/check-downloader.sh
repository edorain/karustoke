#!/bin/sh
set -eu

: "${KARAOKE_YT_DLP_BIN:?Compose must configure the packaged downloader}"
test -x "$KARAOKE_YT_DLP_BIN"
printf '%s  %s\n' 64dc23fcd1838b1c085d20b4e60c63add7d8847f93348f58f28dc91ddf9a07cf \
    "$KARAOKE_YT_DLP_BIN" | sha256sum -c -
test "$("$KARAOKE_YT_DLP_BIN" --ignore-config --version)" = 2026.12.12
node -e 'if (Number(process.versions.node.split(".")[0]) < 22) process.exit(1)'

fixture_dir=$(mktemp -d)
trap 'rm -rf "$fixture_dir"' EXIT
printf 'WEBVTT\n\n00:00:00.000 --> 00:00:00.800\nCreator caption\n' > "$fixture_dir/captions.vtt"
ffmpeg -nostdin -v error -f lavfi -i color=size=96x64:rate=10 \
    -f lavfi -i sine=frequency=440 -i "$fixture_dir/captions.vtt" \
    -t 1 -c:v libx264 -c:a aac -c:s mov_text "$fixture_dir/captioned.mp4"
streams=$(ffprobe -v error -show_entries stream=codec_type -of csv=p=0 "$fixture_dir/captioned.mp4")
test "$streams" = "$(printf 'video\naudio\nsubtitle')"
mpv --no-config --vo=null --ao=null --sid=1 --really-quiet "$fixture_dir/captioned.mp4"
printf 'Packaged downloader, media tools, and headless playback passed.\n'
