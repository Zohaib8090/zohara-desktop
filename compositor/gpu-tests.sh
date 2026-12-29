#!/bin/bash
# gpu-tests.sh [LOG_DIR]   Off-screen tests on this machine's real graphics cards (Intel and NVIDIA).
# Builds in the zd-build container, then runs each test on the host, one at a time with a time limit. Only render nodes
# are opened: no seat, no screen, no window. Exits 1 if any test fails.
L=${1:-$(mktemp -d /tmp/zohara-gpu.XXXXXX)}
mkdir -p "$L" && L=$(cd "$L" && pwd) || exit 1
podman start zd-build >/dev/null || exit 1
podman exec zd-build bash -c 'cd /src/compositor && export CARGO_TARGET_DIR=/root/target
    cargo test --offline --release --features drm,nested --bin zohara-session --no-run 2>&1' >"$L/build.log" ||
    { tail -40 "$L/build.log"; exit 1; }
B=$(grep -oE '/root/target/[^)]*zohara_session-[0-9a-f]+' "$L/build.log" | tail -1)
podman cp "zd-build:$B" "$L/gpu-tests" || exit 1
cd "$L" || exit 1
failed=0
for t in intel_only nvidia_only hybrid_nvidia_to_intel_zero_copy hybrid_intel_to_nvidia_zero_copy \
    hybrid_nvidia_to_intel_cpu_copy hybrid_intel_to_nvidia_cpu_copy hybrid_multigpu time_intel_alone \
    time_nvidia_alone time_nvidia_draws_intel_shows time_intel_draws_nvidia_shows \
    time_nvidia_picture_to_intel_through_memory stages_nvidia_draws_intel_shows \
    stages_intel_draws_nvidia_shows stages_smithay_nvidia_draws_intel_shows stages_smithay_intel_draws_nvidia_shows \
    pipeline_nvidia_to_intel_one_at_a_time pipeline_nvidia_to_intel_overlapped \
    pipeline_load3_one_at_a_time pipeline_load3_overlapped pipeline_load5_one_at_a_time pipeline_load5_overlapped \
    pipeline_area25_one_at_a_time pipeline_area25_overlapped pipeline_area5_one_at_a_time pipeline_area5_overlapped \
    pipeline_area1_one_at_a_time pipeline_area1_overlapped \
    smithay_damage100_nvidia_to_intel smithay_damage25_nvidia_to_intel smithay_damage5_nvidia_to_intel \
    smithay_damage1_nvidia_to_intel smithay_damage25_intel_to_nvidia smithay_damage5_intel_to_nvidia nvidia_draws_into_an_intel_buffer \
    nvidia_to_a_mapped_intel_buffer nvidia_copies_into_an_intel_buffer paced_noload_depth1 paced_noload_depth2 paced_noload_depth3 \
    paced_load3_depth1 paced_load3_depth2 paced_load3_depth3 paced_load5_depth1 paced_load5_depth2 paced_load5_depth3 \
    explicit_sync_nvidia_to_intel explicit_sync_intel_to_nvidia; do
    [ -n "$ONLY" ] && [[ $t != *$ONLY* ]] && continue
    if timeout 150 ./gpu-tests "gpu_tests::$t" --exact --ignored --test-threads=1 --nocapture >"$t.log" 2>&1 &&
        grep -q '1 passed' "$t.log"; then
        echo "PASS $t"
        grep -oE '(PATH|TIME|STAGE|PIPE|LOAD) .*' "$t.log" | cut -c1-260 | sed 's/^/     /'
        case $t in time_* | stages_* | pipeline_* | smithay_* | paced_*) echo "     NVIDIA after: $(nvidia-smi --query-gpu=pstate,clocks.gr,clocks.mem --format=csv,noheader 2>/dev/null)" ;; esac
    else
        echo "FAIL $t"
        failed=1
    fi
done
echo "logs: $L"
exit $failed
