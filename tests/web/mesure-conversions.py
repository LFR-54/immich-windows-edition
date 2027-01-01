"""Observe seulement l'hôte d'essai et ses enfants, sans conserver leurs lignes de commande."""
import contextlib
import io
import json
import os
from pathlib import Path
import re
import runpy
import sys
import time

# Réutiliser la lecture des compteurs Windows, en ignorant l'affichage du script autonome.
host = int(sys.argv[1])
with contextlib.redirect_stdout(io.StringIO()):
    probe = runpy.run_path(str(Path(__file__).resolve().parents[1] / 'hote/processus.py'))
processes = probe['everything']
command = probe['command']
conversions = {}
roles = {}
prior = {}
previous = time.monotonic()
started = previous


def emit(data):
    print(json.dumps(data), flush=True)


while time.monotonic() - started < 3600:
    snapshot = list(processes())
    now = time.monotonic()
    family = [p for p in snapshot if p['id'] == host and p['name'].lower() == 'immichwindowsedition.exe']
    if not family:
        break
    group = set()
    live = set()
    for parent in family:
        for p in snapshot:
            if p['parent'] != parent['id'] or p['born'] < parent['born'] or not p['id']:
                continue
            family.append(p)
            key = p['id'], p['born']
            if key not in roles and p['name'].lower() in ('node.exe', 'ffmpeg.exe'):
                args = command(p['id'])
                if args:
                    roles[key] = 'heavy' if 'launch.mjs microservices' in args else 'other'
                    output = re.search(r'encoded-video[\\/].*?([a-f0-9-]{36})\.mp4\b', args, re.I)
                    if p['name'].lower() == 'ffmpeg.exe' and output:
                        conversions[key] = dict(asset=output[1], start=now, cpu=0, peak=0, group=0, stack=0, samples=0)
            if roles.get(key) == 'heavy' or parent['id'] in group:
                group.add(p['id'])
            if key in conversions:
                live.add(key)
    memory = sum(p['memory'] for p in family)
    cpu = {(p['id'], p['born']): p['cpu'] for p in family if p['id'] in group}
    used = sum(value - prior.get(key, 0) for key, value in cpu.items())
    for key, record in list(conversions.items()):
        if key in live:
            proc = next(p for p in family if p['id'] == key[0])
            record['peak'] = max(record['peak'], proc['peak'])
            record['stack'] = max(record['stack'], memory)
            record['cpu'] = proc['cpu']
            record['samples'] += 1
            if record['samples'] > 1:
                record['group'] += used
        else:
            seconds = now - record['start']
            record.update(seconds=round(seconds, 3), peakMiB=round(record['peak'], 1),
                          stackMiB=round(record['stack'], 1),
                          ffmpegPercent=round(record['cpu'] * 100 / seconds / os.cpu_count(), 2),
                          groupPercent=round(record['group'] * 100 / seconds / os.cpu_count(), 2))
            emit({k: v for k, v in record.items() if k not in ('start', 'cpu', 'peak', 'group', 'stack')})
            del conversions[key]
    prior = cpu
    if previous == started:
        emit({'ready': True})
    previous = now
    time.sleep(0.25)
