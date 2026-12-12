#!/usr/bin/env bash
# Follows how hot the Quest plugged in over USB runs and whether it holds its clocks back, for the
# long runs of phase 6 (docs/QUEST.md's "Holding 90 Hz"): every few seconds one line of the GPU's
# clock and the most it may run at now (a throttled GPU's cap falls), its temperature, both CPU
# clusters' clocks and caps, the hottest of the system's sensors, and Android's thermal status
# (0 none, 1 light, 2 moderate, 3 severe and up: the system throttles from 2). Run it beside
# `scripts/quest-run.sh ... --still`, whose own log says the frame rate and the GPU's time.
#
#   scripts/quest-heat.sh [seconds between lines, 10] [minutes in all, 30]
set -euo pipefail

every=${1:-10}
minutes=${2:-30}
lines=$(( minutes * 60 / every ))

echo "time      gpu MHz (cap)  gpu °C  little MHz (cap)  big MHz (cap)  hottest °C  status"
for (( i = 0; i < lines; i++ )); do
    adb shell '
        k=/sys/class/kgsl/kgsl-3d0
        c=/sys/devices/system/cpu
        echo "$(cat $k/gpuclk) $(cat $k/max_gpuclk) $(cat $k/temp)"
        echo "$(cat $c/cpu0/cpufreq/scaling_cur_freq) $(cat $c/cpu0/cpufreq/scaling_max_freq) $(cat $c/cpu2/cpufreq/scaling_cur_freq) $(cat $c/cpu2/cpufreq/scaling_max_freq)"
        dumpsys thermalservice | sed -n "s/^Thermal Status: //p"
        dumpsys thermalservice | sed -n "/^Cached temperatures/,/^[A-Z]/p" | grep -E "mType=(0|3|9)," | sed -E "s/.*mValue=([0-9.]+).*/\1/" | sort -n | tail -1
    ' | tr '\n' ' ' | awk -v now="$(date +%H:%M:%S)" '{
        printf "%s  %4d (%4d)     %5.1f   %5d (%5d)     %5d (%5d)  %6.1f      %s\n",
            now, $1 / 1e6, $2 / 1e6, $3 / 1000, $4 / 1000, $5 / 1000, $6 / 1000, $7 / 1000, $9, $8
    }'
    sleep "$every"
done
