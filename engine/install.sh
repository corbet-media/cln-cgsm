#!/bin/sh
# Installs the pinned engine into this folder and the pinned headless browser into ../browser.
# CGSM_ENGINE then names the folder above this one. Needs node, npm and the network.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export HYPERFRAMES_NO_TELEMETRY=1 DO_NOT_TRACK=1 HYPERFRAMES_NO_UPDATE_CHECK=1
cd "$here"
# No install scripts: a package gets to run nothing while being installed.
npm ci --ignore-scripts
"$here/node_modules/.bin/browsers" install chrome-headless-shell@150.0.7871.124 --path "$here/../browser"
