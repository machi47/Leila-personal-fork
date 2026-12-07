"""Linux component model: real zlib, synthetic storage deadlines, not native IOCP."""
import concurrent.futures as cf
import heapq
import json
import math
import platform
import queue
import random
import threading
import time
import zlib

N, WORKERS, OWNERS, BUDGET, SIZE = 96, 4, 16, 32 << 20, 256 << 10
PROFILES = {"warm": [0.0002, 0.0005, 0.001, 0.002],
            "mixed": [0.001, 0.003, 0.018, 0.050],
            "slow": [0.008, 0.025, 0.050, 0.080]}
rng = random.Random(404)
plain = [rng.randbytes(SIZE) for _ in range(8)]
compressed = [zlib.compress(p, 1) for p in plain]
checks = [zlib.crc32(p) for p in plain]


def run(mode, delays):
    cv = threading.Condition()
    ready = queue.Queue(OWNERS)
    active = live = reserved = peak = peak_active = peak_reserved = 0
    blocked = allocations = 0
    latency = []
    started = time.perf_counter()

    def acquire(i):
        nonlocal active, live, reserved, peak, peak_active, peak_reserved, allocations
        data = bytearray(compressed[i % 8])
        active += 1
        live += len(data)
        reserved += len(data) + SIZE
        allocations += 1
        peak = max(peak, live)
        peak_active = max(peak_active, active)
        peak_reserved = max(peak_reserved, reserved)
        assert reserved <= BUDGET and active <= OWNERS
        return data

    def decode(i, holder):
        nonlocal active, live, reserved, peak, allocations
        data = holder.pop()
        decoded = zlib.decompress(data)
        assert len(decoded) == SIZE and zlib.crc32(decoded) == checks[i % 8]
        with cv:
            live += len(decoded)
            allocations += 1
            peak = max(peak, live)
        # Account only explicitly owned payloads, not Python/zlib internals.
        size = len(data) + len(decoded)
        del data, decoded
        with cv:
            live -= size
            reserved -= size
            active -= 1
            latency.append(time.perf_counter() - started)
            cv.notify_all()

    def synchronous(i):
        nonlocal blocked
        with cv:
            data = acquire(i)
        begin = time.perf_counter_ns()
        time.sleep(delays[i % len(delays)])
        with cv:
            blocked += time.perf_counter_ns() - begin
        holder = [data]
        del data
        decode(i, holder)

    def decoder():
        while True:
            task = ready.get()
            if task is None:
                return
            decode(*task)
            del task

    with cf.ThreadPoolExecutor(WORKERS) as pool:
        if mode == "sync":
            list(pool.map(synchronous, range(N)))
        else:
            workers = [pool.submit(decoder) for _ in range(WORKERS)]
            pending = []
            i = 0
            while i < N or pending:
                with cv:
                    while i < N and active < OWNERS and reserved + len(compressed[i % 8]) + SIZE <= BUDGET:
                        data = acquire(i)
                        heapq.heappush(pending, (time.perf_counter() + delays[i % len(delays)], i, data))
                        del data
                        i += 1
                    now = time.perf_counter()
                    if pending and pending[0][0] <= now:
                        _, index, data = heapq.heappop(pending)
                        ready.put_nowait((index, [data]))
                        del data
                    else:
                        cv.wait(max(0, pending[0][0] - now) if pending else None)
            for _ in workers:
                ready.put(None)
            for worker in workers:
                worker.result()
    elapsed = time.perf_counter() - started
    assert len(latency) == N and (active, live, reserved) == (0, 0, 0)
    return {"mode": mode, "requests": N, "elapsed_s": round(elapsed, 6),
            "decoded_MiB_s": round(N * SIZE / (1 << 20) / elapsed, 3),
            "p95_completion_ms": round(sorted(latency)[math.ceil(N * .95) - 1] * 1000, 3),
            "decoder_blocked_ms": round(blocked / 1e6, 3),
            "payload_allocations": allocations, "peak_owned_payload_bytes": peak,
            "peak_reserved_bytes": peak_reserved, "peak_owners": peak_active}


if __name__ == "__main__":
    results = []
    for profile, delays in PROFILES.items():
        for repeat in range(2):
            for mode in (["sync", "completion"] if repeat == 0 else ["completion", "sync"]):
                results.append(dict(profile=profile, repeat=repeat, **run(mode, delays)))
    print(json.dumps({"kind": "synthetic storage-delay model with real zlib decode; not IOCP or game performance",
                      "python": platform.python_version(), "platform": platform.platform(),
                      "zlib": zlib.ZLIB_RUNTIME_VERSION, "seed": 404, "workers": WORKERS,
                      "owner_limit": OWNERS, "byte_budget": BUDGET, "decoded_bytes_per_request": SIZE,
                      "compressed_lengths": list(map(len, compressed)), "delays_s": PROFILES,
                      "results": results}, indent=2))
