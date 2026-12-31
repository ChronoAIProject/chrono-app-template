#!/bin/sh
# Run one flow on an already opened, fresh Chinese home screen.
set -eu

if [ "$#" -ne 4 ] || [ -z "$1" ] || [ -z "$3" ]; then
  echo 'Usage: sh .maestro/test.sh DEVICE_ID APP_ID OUTPUT_DIR starter|navigation|language' >&2
  exit 2
fi
device=$1
app=$2
out=$3
flow=$4
case "$device" in *,*) echo 'Choose a single device.' >&2; exit 2 ;; esac
case "$app" in
  *.qa|host.exp.exponent|host.exp.Exponent) ;;
  *) echo 'Choose the QA package or Expo Go.' >&2; exit 2 ;;
esac
case "$flow" in
  starter|navigation|language) ;;
  *) echo "Unsupported flow: $flow" >&2; exit 2 ;;
esac

mkdir -p "$out"
if [ -e "$out/result.xml" ]; then
  echo "Choose a new output directory: $out" >&2
  exit 2
fi
export MAESTRO_CLI_NO_ANALYTICS=true MAESTRO_CLI_NO_UPDATE_CHECK=true
export MAESTRO_CLI_ANALYSIS_NOTIFICATION_DISABLED=true
maestro test --device "$device" -e "APP_ID=$app" \
  --format JUNIT --output "$out/result.xml" \
  --test-output-dir "$out/artifacts" --debug-output "$out/artifacts" \
  "$(dirname "$0")/$flow.yaml"
test -s "$out/result.xml"
