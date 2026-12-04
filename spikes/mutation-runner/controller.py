"""Manual hosted entry. Refuse ordinary hosts before external operations.

No new third-party executable is invoked on this VPS. Reports are bounded
first-party exec-export data and are preserved in native job logs, not a new upload action.
"""
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import selectors
import socket
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib
import urllib.request
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parent))
import protocol as p
import runtime_profile as profile
import artifacts
import report_transport
from worker import CHECKS, DIAGNOSTIC_STAGES


def run(args, cwd=None, env=None, timeout=120, binary=False):
    result = subprocess.run(args, cwd=cwd, env=env, capture_output=True, timeout=timeout)
    if result.returncode:
        raise RuntimeError('command failed: ' + args[0] + ' (exit ' + str(result.returncode) + ')')
    return result.stdout if binary else result.stdout.decode().strip()


def read_record(process, timeout):
    deadline = time.monotonic() + timeout
    data = bytearray()
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ)
        selector.register(process.stderr, selectors.EVENT_READ)
        while time.monotonic() < deadline:
            for key, _ in selector.select(min(1, max(0, deadline - time.monotonic()))):
                chunk = os.read(key.fileobj.fileno(), 4096)
                if not chunk:
                    selector.unregister(key.fileobj)
                    if not selector.get_map():
                        raise ValueError('worker exited without a complete record')
                    continue
                if key.fileobj is process.stderr:
                    raise ValueError('unexpected attach stderr')
                data.extend(chunk)
                if len(data) > 65536:
                    raise ValueError('worker record budget exceeded')
                if b'\n' in data:
                    line, trailing = data.split(b'\n', 1)
                    if trailing.strip():
                        raise ValueError('unexpected worker records')
                    return p.loads(line)
    raise TimeoutError('worker record deadline exceeded')


def read_completion(attached, timeout, run_id, receipt):
    finished = read_record(attached, timeout)
    if (not isinstance(finished, dict) or finished.get('phase') != 'finished'
            or finished.get('task') != p.TASK or finished.get('run_id') != run_id):
        response = {'classification': 'unexpected_record', 'bound': False,
                    'canonical_record_sha256': hashlib.sha256(json.dumps(finished, sort_keys=True, allow_nan=False).encode()).hexdigest()}
        if isinstance(finished, dict):
            phase = finished.get('phase')
            response.update(reported_phase=phase if isinstance(phase, str) and phase in {'admission', 'finished', 'refused'} else 'unknown',
                            task_matches=finished.get('task') == p.TASK,
                            run_id_matches=finished.get('run_id') == run_id)
        if (isinstance(finished, dict) and set(finished) == {'status', 'tool_executed', 'reason'}
                and finished['status'] == 'REFUSED' and type(finished['tool_executed']) is bool
                and isinstance(finished['reason'], str)):
            response.update(classification='legacy_unbound_refusal', reason=finished['reason'][:300],
                            reported_tool_executed=finished['tool_executed'])
        refusal_fields = {'schema', 'phase', 'task', 'run_id', 'status', 'stage',
                          'tool_executed', 'error_type', 'errno', 'reason'}
        if (isinstance(finished, dict) and set(finished) == refusal_fields
                and type(finished['schema']) is int and finished['schema'] == 1
                and finished['phase'] == 'refused' and finished['status'] == 'REFUSED'
                and finished['task'] == p.TASK and finished['run_id'] == run_id
                and isinstance(finished['stage'], str) and finished['stage'] in DIAGNOSTIC_STAGES
                and type(finished['tool_executed']) is bool
                and isinstance(finished['error_type'], str) and 0 < len(finished['error_type']) <= 80
                and (finished['errno'] is None or type(finished['errno']) is int)
                and isinstance(finished['reason'], str) and len(finished['reason']) <= 300):
            response.update(classification='bound_refusal', bound=True, stage=finished['stage'],
                            error_type=finished['error_type'], errno=finished['errno'],
                            reason=finished['reason'], reported_tool_executed=finished['tool_executed'])
        receipt['worker_response'] = response
        raise ValueError('missing bound completion record')
    return finished


def unpack_source(raw, destination):
    if len(raw) > 64 * 1024**2 or destination.exists():
        raise ValueError('source size or destination refused')
    files = {}
    names = set()
    with tarfile.open(fileobj=io.BytesIO(raw), mode='r:') as archive:
        for i, member in enumerate(archive):
            name = member.name.rstrip('/')
            path = PurePosixPath(name)
            if (i >= 8192 or not name or path.is_absolute() or '..' in path.parts or '\\' in name
                    or name in names or '.git' in path.parts
                    or any(x == '.env' or x.endswith(('.pem', '.key')) for x in path.parts)
                    or name in {'.cargo/config', '.cargo/config.toml', '.cargo/mutants.toml', 'mutants.toml'}):
                raise ValueError('source path/configuration refused')
            names.add(name)
            if member.isdir():
                continue
            if not member.isfile() or member.issparse() or member.size < 0 or member.size > 16 * 1024**2:
                raise ValueError('source member refused')
            stream = archive.extractfile(member)
            if stream is None:
                raise ValueError('source stream missing')
            files[name] = (stream.read(member.size + 1), member.mode)
            if len(files[name][0]) != member.size:
                raise ValueError('source truncated')
    destination.mkdir(mode=0o755)
    for name, (content, mode) in files.items():
        target = destination / name
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open('xb') as stream:
            stream.write(content)
        target.chmod(0o755 if mode & 0o111 else 0o644)
    return {name: hashlib.sha256(content).hexdigest() for name, (content, _) in files.items()}


def tool_bytes(raw):
    if len(raw) != p.TOOL_SIZE or hashlib.sha256(raw).hexdigest() != p.TOOL_SHA:
        raise ValueError('tool archive identity refused')
    with tarfile.open(fileobj=io.BytesIO(raw), mode='r:gz') as archive:
        members = archive.getmembers()
        if len(members) != 1 or members[0].name != 'cargo-mutants' or not members[0].isfile() or members[0].size != p.ELF_SIZE:
            raise ValueError('tool archive shape refused')
        stream = archive.extractfile(members[0])
        if stream is None:
            raise ValueError('missing executable bytes')
        executable = stream.read(p.ELF_SIZE + 1)
    if len(executable) != p.ELF_SIZE or hashlib.sha256(executable).hexdigest() != p.ELF_SHA:
        raise ValueError('tool ELF identity refused')
    return executable


def copy_reports(container, destination):
    with destination.open('xb') as output:
        process = subprocess.Popen(['docker', 'exec', container, '/usr/bin/python3', '-I', '-B', '/probe/worker.py', '--export'], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        deadline = time.monotonic() + 90
        try:
            with selectors.DefaultSelector() as selector:
                selector.register(process.stdout, selectors.EVENT_READ)
                size = 0
                while time.monotonic() < deadline:
                    events = selector.select(min(1, max(0, deadline - time.monotonic())))
                    if not events:
                        continue
                    chunk = os.read(process.stdout.fileno(), 65536)
                    if not chunk:
                        break
                    size += len(chunk)
                    if size > artifacts.MAX_ARCHIVE:
                        raise ValueError('report archive budget exceeded')
                    output.write(chunk)
                else:
                    raise TimeoutError('report copy deadline exceeded')
            if process.wait(timeout=5):
                raise ValueError('report copy failed')
        finally:
            if process.poll() is None:
                process.kill(); process.wait(timeout=10)
            process.stdout.close(); process.stderr.close()
    return destination.read_bytes()


def validate_scenario_logs(out, result):
    outcomes = result.get('outcomes')
    if not isinstance(outcomes, list) or not outcomes:
        raise ValueError('missing scenario log declarations')
    for outcome in outcomes:
        name = outcome.get('log_path')
        if not isinstance(name, str):
            raise ValueError('missing scenario log path')
        relative = PurePosixPath(name)
        if relative.is_absolute() or '..' in relative.parts or relative.parts[:1] != ('log',):
            raise ValueError('unsafe or wrong-version scenario log path')
        log = out / name
        if not log.is_file():
            raise ValueError('missing declared scenario log')
        text = log.read_text(errors='replace').lower()
        if any(phrase in text for phrase in ('no space left on device', 'disk quota exceeded', 'os error 28', 'resource temporarily unavailable')):
            raise ValueError('resource failure in mutation logs')


def grant_execution(attached, run_id, receipt):
    # Delivery can become ambiguous on any write failure; record before I/O.
    receipt['tool_started'] = None
    receipt['execution_grant_attempted'] = True
    attached.stdin.write((json.dumps({'command': 'execute', 'task': p.TASK, 'run_id': run_id}) + '\n').encode())
    attached.stdin.flush()


def finalize(container, attached, receipt, reports):
    """Preserve data even if exact-owned cleanup fails; always close every pipe."""
    try:
        if reports is not None:
            for line in report_transport.encode(reports):
                print(line, flush=True)
    finally:
        try:
            if container and re.fullmatch(r'[0-9a-f]{64}', container):
                run(['docker', 'rm', '--force', container], timeout=60)
                missing = subprocess.run(['docker', 'inspect', container], capture_output=True, timeout=30)
                receipt['cleanup_verified'] = missing.returncode != 0 and ('No such object: ' + container).encode() in missing.stderr
        finally:
            if attached is not None:
                try:
                    try:
                        attached.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        attached.kill()
                        attached.wait(timeout=5)
                finally:
                    for stream in (attached.stdin, attached.stdout, attached.stderr):
                        if stream is not None:
                            try:
                                stream.close()
                            except OSError as error:
                                receipt.setdefault('wire_close_errors', []).append(type(error).__name__)


def execute(repo, run_id, receipt):
    checkout = run(['git', 'rev-parse', 'HEAD'], cwd=repo)
    if checkout != os.environ['GITHUB_SHA'] or run(['git', 'status', '--porcelain'], cwd=repo):
        raise ValueError('checkout identity or cleanliness refused')
    pr = p.loads(run(['gh', 'pr', 'view', '58', '--repo', 'rikuripi/Rikuri-PI', '--json', 'state,isDraft,headRefOid,baseRefOid,baseRefName,mergeCommit']))
    p.validate_pr(pr)
    remote = run(['git', 'remote', 'get-url', 'origin'], cwd=repo)
    if remote not in {'https://github.com/rikuripi/Rikuri-PI', 'https://github.com/rikuripi/Rikuri-PI.git'}:
        raise ValueError('public source origin refused')
    public = p.loads(run(['gh', 'repo', 'view', 'rikuripi/Rikuri-PI', '--json', 'isPrivate'])).get('isPrivate') is False
    memory = {line.split(':', 1)[0]: int(line.split()[1]) * 1024
              for line in Path('/proc/meminfo').read_text().splitlines()
              if line.startswith(('MemTotal:', 'MemAvailable:'))}
    capacity = {'total': memory['MemTotal'], 'available': memory['MemAvailable'], 'cpus': os.cpu_count(), 'public': public}
    p.validate_capacity(**capacity)
    receipt['host_capacity'] = capacity
    # Public data fetch only. No package build scripts or new installer runs.
    run(['git', 'fetch', '--no-tags', 'origin', p.TARGET], cwd=repo)
    run(['git', 'merge-base', '--is-ancestor', p.MERGE, checkout], cwd=repo)
    if run(['git', 'merge-base', p.BASE, p.TARGET], cwd=repo) != p.BASE:
        raise ValueError('frozen diff base refused')
    diff = run(['git', 'diff', '--binary', p.BASE, p.TARGET], cwd=repo, binary=True)
    changed = set(run(['git', 'diff', '--name-only', p.BASE, p.TARGET, '--', '*.rs'], cwd=repo).splitlines())
    if not changed:
        raise ValueError('empty Rust mutation scope')
    raw_source = run(['git', 'archive', '--format=tar', p.TARGET], cwd=repo, binary=True)
    receipt.update(workflow_sha=checkout, target=p.TARGET, base=p.BASE, pr_live_base=pr['baseRefOid'], diff_sha256=hashlib.sha256(diff).hexdigest())
    container = None; attached = None; reports = None
    deadline = time.monotonic() + 6900
    with tempfile.TemporaryDirectory(prefix='mutation-', dir=os.environ['RUNNER_TEMP']) as td:
        root = Path(td)
        source = root / 'source'; source_hashes = unpack_source(raw_source, source)
        lock = tomllib.loads((source / 'Cargo.lock').read_text())
        if any(x.get('source') not in (None, 'registry+https://github.com/rust-lang/crates.io-index') for x in lock['package']):
            raise ValueError('non-public-registry dependency refused')
        seed = root / 'seed'; seed.mkdir()
        home = root / 'home'; home.mkdir()
        # Use an existing hosted toolchain only, and bypass rustup auto-install.
        cargo = Path(run(['rustup', 'which', '--toolchain', 'stable', 'cargo'], cwd=root))
        if not cargo.is_absolute() or not cargo.is_file():
            raise ValueError('existing hosted cargo unavailable')
        fetch_env = {'PATH': str(cargo.parent) + ':/usr/bin:/bin', 'HOME': str(home), 'CARGO_HOME': str(seed),
                     'RUSTC': str(cargo.parent / 'rustc'), 'CARGO_NET_RETRY': '0', 'LANG': 'C.UTF-8'}
        run([str(cargo), 'fetch', '--locked', '--manifest-path', str(source / 'Cargo.toml')], cwd=source, env=fetch_env, timeout=600)
        if any(hashlib.sha256((source / name).read_bytes()).hexdigest() != sha for name, sha in source_hashes.items()):
            raise ValueError('prefetch changed frozen source')
        (root / 'tool').mkdir()
        with urllib.request.urlopen(p.TOOL_URL, timeout=60) as response:
            executable = tool_bytes(response.read(p.TOOL_SIZE + 1))
        (root / 'tool/cargo-mutants').write_bytes(executable)
        (root / 'tool/cargo-mutants').chmod(0o555)
        (root / 'input').mkdir(); (root / 'input/change.diff').write_bytes(diff)
        identity = {'base': p.BASE, 'target': p.TARGET, 'diff_sha256': hashlib.sha256(diff).hexdigest(),
                    'source_archive_sha256': hashlib.sha256(raw_source).hexdigest(),
                    'lock_sha256': hashlib.sha256((source / 'Cargo.lock').read_bytes()).hexdigest()}
        (root / 'input/identity.json').write_text(json.dumps(identity))
        canary = root / 'host-canary.txt'; canary.write_text('synthetic-host-positive-control')
        sources = {'/probe': Path(__file__).resolve().parent, '/common': repo / 'spikes/e2-runner',
                   '/source': source, '/seed': seed, '/tool': root / 'tool', '/input': root / 'input'}
        hashes = {str(path.relative_to(repo)): hashlib.sha256(path.read_bytes()).hexdigest()
                  for path in sorted((repo / 'spikes/mutation-runner').glob('*.py'))}
        hashes['spikes/e2-runner/payload.py'] = hashlib.sha256((repo / 'spikes/e2-runner/payload.py').read_bytes()).hexdigest()
        receipt['mounted_source_hashes'] = hashes
        host_env = {f'E2_HOST_{ns.upper()}_NS': os.readlink('/proc/self/ns/' + ns) for ns in ('net', 'mnt', 'pid')}
        host_env.update(E2_HOST_CANARY=str(canary), MUTATION_TASK=p.TASK, MUTATION_RUN_ID=run_id)
        with socket.socket() as server:
            server.bind(('127.0.0.1', 0)); server.listen(1)
            host_env['E2_HOST_PORT'] = str(server.getsockname()[1])
            if not canary.is_file():
                raise ValueError('host canary positive control absent')
            with socket.create_connection(server.getsockname(), timeout=1):
                connection, _ = server.accept(); connection.close()
            run(['docker', 'pull', '--platform=linux/amd64', p.IMAGE], timeout=600)
            try:
                container = run(['docker', *profile.container_command('mutation-' + uuid.uuid4().hex, sources, host_env)], timeout=60)
                if not re.fullmatch(r'[0-9a-f]{64}', container):
                    raise ValueError('invalid owned container identity')
                inspected = p.loads(run(['docker', 'inspect', container]))[0]
                profile.validate_container(inspected, sources, host_env)
                if inspected['State']['Running']:
                    raise ValueError('container unexpectedly already running')
                attached = subprocess.Popen(['docker', 'start', '--attach', '--interactive', container], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                admission = read_record(attached, 45)
                if (admission.get('phase') != 'admission' or admission.get('task') != p.TASK or admission.get('run_id') != run_id
                        or admission.get('tool_started') is not False or admission.get('identity') != identity
                        or any(set(admission.get(role, {})) != CHECKS or any(v is not True for v in admission[role].values()) for role in ('parent', 'child'))):
                    raise ValueError('parent/child admission refused; no execution grant')
                receipt['admission'] = admission
                grant_execution(attached, run_id, receipt)
                finished = read_completion(attached, min(6420, max(1, deadline - time.monotonic() - 120)), run_id, receipt)
                # Docker documents that cp cannot export tmpfs. Stop init only;
                # the first-party exec exporter verifies T state and no other PIDs.
                run(['docker', 'kill', '--signal=SIGSTOP', container], timeout=30)
                reports = copy_reports(container, root / 'reports.tar')
                artifacts.export_reports(reports, root / 'reports')
                worker = p.loads((root / 'reports/worker.json').read_text())
                if worker['identity'] != identity or worker['run_id'] != run_id or worker['task'] != p.TASK or worker['tool_started'] is not True or worker['tool_exit_code'] != finished['tool_exit_code']:
                    raise ValueError('worker receipt binding mismatch')
                receipt['worker'] = worker; receipt['tool_started'] = True
                p.validate_resources(worker)
                out = root / 'reports/mutants.out'
                result = p.loads((out / 'outcomes.json').read_text())
                mutants = p.loads((out / 'mutants.json').read_text())
                receipt['mutation'] = p.validate_outcomes(result, mutants, worker['tool_exit_code'], changed)
                validate_scenario_logs(out, result)
                for outcome in result['outcomes']:
                    for field in ('log_path', 'diff_path'):
                        name = outcome.get(field)
                        if name is None and field == 'diff_path' and outcome['scenario'] == 'Baseline':
                            continue
                        path = PurePosixPath(name)
                        if path.is_absolute() or '..' in path.parts or not (out / name).is_file():
                            raise ValueError('missing or unsafe per-outcome evidence')
                receipt['status'] = 'COMPLETED_REQUIRES_INDEPENDENT_REVIEW'
            finally:
                finalize(container, attached, receipt, reports)
    if not receipt.get('cleanup_verified') or not receipt['mutation']['usable_for_review']:
        raise ValueError('cleanup or viable-mutant evidence incomplete')
    return 0 if receipt['worker']['tool_exit_code'] == 0 else 1


def main():
    receipt = {'schema': 1, 'task': p.TASK, 'status': 'REFUSED', 'tool_started': False, 'cleanup_verified': False, 'automatic_approval': False}
    try:
        if sys.argv[1:] != ['--run']:
            raise ValueError('explicit --run required')
        run_id = p.approved_context(os.environ)
        receipt['run_id'] = run_id
        result = execute(Path(__file__).resolve().parents[2], run_id, receipt)
    except (RuntimeError, OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError) as error:
        receipt['status'] = 'REFUSED'; receipt['reason'] = str(error)[:300]; result = 1
    print(json.dumps(receipt, sort_keys=True, allow_nan=False), flush=True)
    return result


if __name__ == '__main__':
    sys.exit(main())
