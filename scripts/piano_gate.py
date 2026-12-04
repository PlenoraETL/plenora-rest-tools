"""Piano eseguibile condiviso da qualifica, CI e gruppi.

I workflow custodiscono provisioning, matrici, fixture e campagne; qui si
dichiarano comandi, ambienti e rinvii. Nessun comando viene indovinato dai
blocchi shell dei workflow.
"""
from __future__ import annotations

from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]

GRUPPI = {
    'rust': {'cargo-fetch', 'fmt', 'clippy', 'clippy-safety', 'workspace', 'doc', 'build-cli'},
    'statici': set(),
}
GRUPPI['windows'] = GRUPPI['rust'] | {'sdk-offline'}

# Lint anti-panic sulle librerie e sul binario: la campagna e' un harness e
# resta fuori, come nel gate Windows che questo piano sostituisce.
ANTI_PANIC = ('unwrap_used', 'expect_used', 'panic', 'indexing_slicing', 'unreachable', 'todo', 'unimplemented')

# Comandi statici: nessuna build, rete o misura sostituita da uno snapshot.
STATIC = [
    ['check_python_version.py'],
    ['check_test_layout.py'],
    ['check_comments.py'],
    ['check_docs.py'],
    ['check_packages.py'],
    ['check_advisory_exemptions.py'],
    ['validate_contracts.py'],
    ['verifica_policy.py'],
    ['generate_frozen_retry.py', '--check'],
    ['release.py', 'current-version'],
]

# Rinvii per ambiente: toolchain nightly, Docker, matrici e campagne restano nei workflow.
AMBIENTI_CI = (
    '.github/workflows/ci.yml:qualifica[0]',
    '.github/workflows/notturno.yml:windows[0]',
    '.github/workflows/notturno.yml:windows-abi3[0]',
    '.github/workflows/ci.yml:docker[0]',
    '.github/workflows/notturno.yml:coverage-rust[0]',
    '.github/workflows/notturno.yml:coverage-python[0]',
    '.github/workflows/notturno.yml:fuzz-check[0]',
    '.github/workflows/notturno.yml:fuzz[0]',
    '.github/workflows/notturno.yml:audit[0]',
    '.github/workflows/notturno.yml:dipendenze[0]',
    '.github/workflows/notturno.yml:campagna[0]',
    '.github/workflows/notturno.yml:segnali[0]',
    '.github/workflows/lunghe.yml:campagna[0]',
    '.github/workflows/lunghe.yml:fuzz[0]',
    '.github/workflows/release.yml:windows-wheel[0]',
    '.github/workflows/release.yml:windows-abi3[0]',
    '.github/workflows/release.yml:github-release[0]',
)


def piano(rigenera=False):
    py = sys.executable
    commands = []

    def add(name, args, env=None, deferred=None):
        commands.append(dict(gate=name, argv=args, ambiente=env or {}, motivo=deferred))

    add('cargo-fetch', ['cargo', 'fetch', '--locked'])
    if rigenera:
        add('rigenera/retry', [py, 'scripts/generate_frozen_retry.py'])
    add('fmt', ['cargo', 'fmt', '--all', '--', '--check'])
    add('clippy', ['cargo', 'clippy', '--workspace', '--all-targets', '--locked', '--', '-D', 'warnings'])
    add('clippy-safety', ['cargo', 'clippy', '--workspace', '--exclude', 'plenora-rest-campaign', '--lib', '--bins',
                         '--locked', '--', *sum((['-D', 'clippy::' + x] for x in ANTI_PANIC), [])])
    add('workspace', ['cargo', 'test', '--workspace', '--locked'])
    add('doc', ['cargo', 'doc', '--workspace', '--no-deps', '--locked'], {'RUSTDOCFLAGS': '-D warnings'})
    add('build-cli', ['cargo', 'build', '--locked', '-p', 'plenora-rest-cli'])
    add('sdk-offline', [py, 'scripts/sdk_offline.py'])
    # Piano piatto: qualifica e' l'unico runner, anche per la discovery. I
    # self-test di scripts/ importano i fratelli per nome e si eseguono come
    # programmi, con la radice sulla via per `from scripts import ...`.
    for path in discover_tests(ROOT):
        name = 'self-test/' + path.relative_to(ROOT).as_posix()
        add(name, [py, path.relative_to(ROOT).as_posix()], {'PYTHONPATH': str(ROOT)})
        GRUPPI['statici'].add(name)
    for command in STATIC:
        name = 'statico/' + command[0]
        add(name, [py, 'scripts/' + command[0], *command[1:]])
        GRUPPI['statici'].add(name)
    add('deny', ['cargo', 'deny', '--locked', 'check', 'advisories', 'licenses', 'sources', 'bans'],
        deferred='Workflow notturno: audit (cargo-deny e pip-audit fissati nel workflow)')
    add('fuzz-check', ['cargo', 'check', '--manifest-path', 'fuzz/Cargo.toml', '--locked', '--all-targets'],
        deferred='Workflow notturno: fuzz-check (toolchain nightly fissata nel workflow)')
    for job in AMBIENTI_CI:
        commands.append(dict(gate='ambiente/' + job, ambiente={},
            motivo='Toolchain, matrice, Docker o campagna: ' + job,
            comando='Workflow: ' + job))
    return commands


def discover_tests(root: Path) -> list[Path]:
    """Discovery di scripts/test_*.py; nessun elenco nominale da aggiornare."""
    return sorted((root / 'scripts').glob('test_*.py'))
