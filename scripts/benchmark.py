"""Linux material benchmark driver. Build both release binaries first; requires Pillow."""
import argparse
import csv
import hashlib
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time
from PIL import Image

GRAPHS = {
    'wall': 'examples/brick_wall/compact.matdesk',
    'trim': 'examples/curve_map.matdesk',
    'oak': 'examples/oak/planks.matdesk',
    'marble': 'examples/marble/slab.matdesk',
    'concrete': 'examples/concrete/panel.matdesk',
}
BIN = 'target/release/'
RAW = ['graph', 'domain', 'threads', 'trial', 'phase', 'ns', 'hits', 'evaluated', 'cache_bytes', 'process_peak_kib']


def child(command):
    # wait4 reports this child only, not the high-water mark of all previous children.
    with tempfile.TemporaryFile() as output:
        start = time.perf_counter_ns()
        with subprocess.Popen(command, stdout=output) as proc:
            _, status, usage = os.wait4(proc.pid, 0)
            elapsed = time.perf_counter_ns() - start
            proc.returncode = os.waitstatus_to_exitcode(status)
            if proc.returncode:
                raise subprocess.CalledProcessError(proc.returncode, command)
        output.seek(0)
        return elapsed, usage.ru_maxrss, output.read().decode().splitlines()


def pixels(folder):
    result = {}
    for file in folder.glob('*.png'):
        with Image.open(file) as img:
            result[file.name] = (img.size, img.mode, hashlib.sha256(img.tobytes()).hexdigest())
    if len(result) != 7:
        raise ValueError('expected six maps and preview')
    return result


def record(writer, rows):
    writer.writerows(rows)
    samples = sorted(row[5] / 1e6 for row in rows)
    stats = {tuple(row[6:9]) for row in rows}
    if len(stats) != 1:
        raise ValueError('cache counts changed between trials')
    hits, evaluated, cache = stats.pop()
    peak = max(row[-1] for row in rows) / 1024
    label, domain, workers, _, phase = rows[0][:5]
    p95 = samples[math.ceil(.95 * len(samples)) - 1]
    cache_mib = '' if cache == '' else f'{cache / 2**20:.1f}'
    print(f'{label},{domain},{workers},{phase},{len(rows)},{statistics.median(samples):.4f},'
          f'{p95:.4f},{peak:.1f},{hits},{evaluated},{cache_mib}', flush=True)


def measure(writer, graph, domain, workers, trials, edit):
    w, h = domain.split('x')
    command = [BIN + 'examples/material_bench', GRAPHS[graph], w, h, workers]
    child(command + ['0', edit])
    _, peak, lines = child(command + [str(trials), edit])
    groups = {}
    for line in lines:
        threads, trial, phase, ns, hits, evaluated, cache = line.split(',')
        if trial == '0' or (edit != '-' and phase != 'edit'):
            continue
        if phase == 'edit':
            phase = edit
        groups.setdefault(phase, []).append([graph, domain, threads, int(trial), phase, int(ns),
                                            int(hits), int(evaluated), int(cache), peak])
    for rows in groups.values():
        record(writer, rows)
    return threads


def export(writer, graph, domain, threads, trials):
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        command = [BIN + 'matdesk', '--threads', threads, GRAPHS[graph], '--pbr', *domain.split('x'), tmp]
        child(command)
        original = pixels(folder)
        rows = []
        for i in range(1, trials + 1):
            ns, peak, _ = child(command)
            rows.append([graph, domain, threads, i, 'export', ns, '', '', '', peak])
        if pixels(folder) != original:
            raise ValueError('repeated export changed pixels')
        record(writer, rows)
        return original


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('raw', type=Path, help='new file for individual samples')
    parser.add_argument('--domains', nargs='+', default=['384x256', '512x512', '1024x1024', '2048x2048'])
    parser.add_argument('--graphs', nargs='+', choices=GRAPHS, default=['wall', 'trim'])
    parser.add_argument('--workers', nargs='+', default=['default'])
    parser.add_argument('--trials', type=int, default=20)
    parser.add_argument('--edits', action='store_true', help='also measure wall dirt, joint and seed changes')
    args = parser.parse_args()
    if not sys.platform.startswith('linux') or args.trials < 1:
        parser.error('requires Linux and positive trials')
    print('graph,domain,threads,phase,trials,median_ms,p95_ms,peak_mib,hits,evaluated,cache_mib')
    with args.raw.open('x', newline='') as raw:
        writer = csv.writer(raw, lineterminator='\n')
        writer.writerow(RAW)
        for domain in args.domains:
            for graph in args.graphs:
                reference = None
                for workers in args.workers:
                    threads = measure(writer, graph, domain, workers, args.trials, '-')
                    result = export(writer, graph, domain, threads, args.trials)
                    if reference is not None and reference != result:
                        raise ValueError('worker count changed pixels')
                    reference = result
                    if args.edits and graph == 'wall':
                        for edit in ['dirt=0', 'joint=.14', 'seed=419']:
                            measure(writer, graph, domain, workers, args.trials, edit)
                    raw.flush()


if __name__ == '__main__':
    main()
