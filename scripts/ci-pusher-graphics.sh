#!/usr/bin/env bash
# Linux software Vulkan. Keep both device processes and the offline check
# independent so a failing color oracle cannot erase the shadow evidence.
set -euo pipefail
out="${RUNNER_TEMP:?}/pusher-graphics"
mkdir "$out"
export SDL_VIDEODRIVER=offscreen POSTRUST_SHADOW_TEXELS=1
{
    printf 'source %s\n' "${SOURCE_SHA:?}"
    git log -1 --format='checkout %H%ntree %T'
    uname -a
    rustc -Vv
    cargo -V
    dpkg-query -W mesa-vulkan-drivers libvulkan1 vulkan-validationlayers
    printf 'SDL_VIDEODRIVER=%s POSTRUST_SHADOW_TEXELS=%s\n' "$SDL_VIDEODRIVER" "$POSTRUST_SHADOW_TEXELS"
} > "$out/manifest.txt"

failed=0
record() {
    local name=$1 status=0
    shift
    printf '%q ' "$@" >> "$out/manifest.txt"
    "$@" > "$out/$name.log" 2>&1 || status=$?
    printf '\n%s exit %d\n' "$name" "$status" >> "$out/manifest.txt"
    cat "$out/$name.log"
    if (( status != 0 )); then
        failed=1
    fi
}

device=(cargo run --locked -p engine-slice --example pusher_device --)
record color "${device[@]}" color
record shadow "${device[@]}" shadow
record verify python3 scripts/check-pusher-graphics.py --depth "$out/shadow.log" --csv "$out/depths.csv"
cat "$out/manifest.txt"
(cd "$out" && sha256sum ./* > SHA256SUMS)
exit "$failed"
