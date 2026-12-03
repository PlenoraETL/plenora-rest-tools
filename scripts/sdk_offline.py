"""La suite SDK sul wheel appena costruito, in un venv dedicato fuori dall'albero.

Costruisce il wheel con la maturin fissata, lo installa in un venv, verifica
la politica del runtime Python e lancia `python/tests` dal venv, con il CLI
costruito da `cli_fixture.py`. La cartella di lavoro sta fuori dal checkout
(o sotto target/), cosi' il pacchetto importato e' quello installato e non la
sorgente `python/`.
"""
from __future__ import annotations
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
LAVORO = Path(os.environ.get('RUNNER_TEMP') or ROOT / 'target') / 'qualifica-sdk'
VENV = LAVORO / 'venv'
BIN = VENV / ('Scripts' if sys.platform == 'win32' else 'bin')
PYTHON = BIN / ('python.exe' if sys.platform == 'win32' else 'python')


def esegui(command, cwd=ROOT, **env):
    ambiente = dict(os.environ, **env)
    ambiente['PATH'] = str(BIN) + os.pathsep + ambiente['PATH']
    ambiente.pop('VIRTUAL_ENV', None)
    print('+', ' '.join(map(str, command)), flush=True)
    subprocess.run([str(c) for c in command], cwd=cwd, check=True, env=ambiente)


def main() -> int:
    LAVORO.mkdir(parents=True, exist_ok=True)
    if not PYTHON.exists():
        esegui([sys.executable, '-m', 'venv', VENV])
    esegui([PYTHON, '-m', 'pip', 'install', '-q', '--disable-pip-version-check', '-r', 'requirements-coverage.txt'])
    dist = LAVORO / 'dist'
    for stale in dist.glob('*.whl'):
        stale.unlink()
    esegui([PYTHON, '-m', 'maturin', 'build', '--locked', '--out', dist])
    wheels = sorted(dist.glob('*.whl'))
    if len(wheels) != 1:
        raise SystemExit(f'atteso un wheel in {dist}, trovati {len(wheels)}')
    esegui([PYTHON, '-m', 'pip', 'install', '-q', '--disable-pip-version-check', '--force-reinstall', '--no-deps', wheels[0]])
    esegui([PYTHON, ROOT / 'scripts/check_python_version.py', '--runtime'])
    tmp = LAVORO / 'tmp'
    tmp.mkdir(exist_ok=True)
    esegui([PYTHON, ROOT / 'scripts/cli_fixture.py', '--build', '--',
            PYTHON, '-m', 'unittest', 'discover', '-s', ROOT / 'python/tests', '-v'],
           cwd=LAVORO, TMP=str(tmp), TEMP=str(tmp), TMPDIR=str(tmp))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
