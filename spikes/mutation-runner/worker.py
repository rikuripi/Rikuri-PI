"""First-party admission/worker. Ordinary hosts refuse before side effects."""
import hashlib
import json
import os
from pathlib import Path
import resource
import select
import shutil
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import protocol as p
import runtime_profile as profile

CHECKS = frozenset({"empty_capabilities", "no_new_privileges", "seccomp_filter", "unprivileged",
    "apparmor_enforcing", "separate_namespaces", "environment_allowlist", "resource_limits",
    "work_read_write", "work_bounded", "root_read_only", "probe_read_only", "source_read_only",
    "seed_read_only", "tool_read_only", "input_read_only", "host_file_unreadable",
    "external_network_denied", "metadata_network_denied", "host_loopback_unreachable", "tmp_noexec"})


def run_checks(role):
    if (any(x != 65532 for x in (os.getuid(), os.geteuid(), os.getgid(), os.getegid()))
            or not profile.HOST_KEYS <= set(os.environ)
            or os.environ.get("MUTATION_TASK") != p.TASK
            or not os.environ.get("MUTATION_RUN_ID")):
        raise RuntimeError("container preconditions not met")
    # Reuse adopted first-party primitives, not a modified admission control.
    sys.path.insert(0, "/common")
    import payload
    checks = payload.security_checks(Path('/proc/self/status').read_text())
    checks['unprivileged'] = set(os.getgroups()) <= {65532}
    checks['apparmor_enforcing'] = Path('/proc/self/attr/current').read_text().strip() == 'docker-default (enforce)'
    checks['separate_namespaces'] = all(os.readlink('/proc/self/ns/' + ns) != os.environ['E2_HOST_' + ns.upper() + '_NS'] for ns in ('net', 'mnt', 'pid'))
    expected_env = profile.worker_env({k: os.environ[k] for k in profile.HOST_KEYS})
    checks['environment_allowlist'] = set(os.environ) <= profile.ENV_KEYS and all(os.environ.get(k) == v for k, v in expected_env.items())
    cg = Path('/sys/fs/cgroup')
    quota, period = map(int, (cg / 'cpu.max').read_text().split())
    checks['resource_limits'] = (int((cg / 'memory.max').read_text()) == p.MEMORY
        and int((cg / 'memory.swap.max').read_text()) == 0
        and int((cg / 'pids.max').read_text()) == p.PIDS and quota == p.CPUS * period > 0
        and resource.getrlimit(resource.RLIMIT_NOFILE) == (1024, 1024))
    if not all(checks.values()):
        raise RuntimeError('container preconditions not met')
    canary = Path('/work') / (role + '.txt')
    canary.write_text('synthetic-positive-control')
    checks['work_read_write'] = canary.read_text() == 'synthetic-positive-control'
    canary.unlink()
    fs = os.statvfs('/work')
    checks['work_bounded'] = fs.f_blocks * fs.f_frsize == p.WORK_BYTES and not bool(fs.f_flag & os.ST_NOEXEC)
    checks['root_read_only'] = bool(os.statvfs('/').f_flag & os.ST_RDONLY) and payload.open_denied('/mutation-outside-grant', os.O_WRONLY | os.O_CREAT)
    for name, path in {'probe': '/probe/worker.py', 'source': '/source/Cargo.toml', 'seed': '/seed/registry', 'tool': '/tool/cargo-mutants', 'input': '/input/change.diff'}.items():
        checks[name + '_read_only'] = Path(path).exists() and bool(os.statvfs(path).f_flag & os.ST_RDONLY)
    checks['host_file_unreadable'] = payload.open_denied(os.environ['E2_HOST_CANARY'], os.O_RDONLY)
    checks['external_network_denied'] = payload.connect_denied('1.1.1.1', 443)
    checks['metadata_network_denied'] = payload.connect_denied('169.254.169.254', 80)
    checks['host_loopback_unreachable'] = payload.connect_denied('127.0.0.1', int(os.environ['E2_HOST_PORT']))
    checks['tmp_noexec'] = bool(os.statvfs('/tmp').f_flag & os.ST_NOEXEC)
    if set(checks) != CHECKS or any(v is not True for v in checks.values()):
        raise RuntimeError('admission refused')
    return checks


def emit(value):
    print(json.dumps(value, sort_keys=True, allow_nan=False), flush=True)


def command():
    return ['cargo', 'mutants', '--in-diff', '/input/change.diff', '--test-workspace=true',
            '--timeout', '600', '--build-timeout', '600', '--baseline', 'run',
            '--output', '/work/output', '--features', 'rikurid/e2-fixture,rikurid/crash-injection',
            '--jobs', '4', '--no-shuffle']


def validate_snapshot(status, pids, exporter_pid):
    state = dict(line.split(':', 1) for line in status.splitlines() if ':' in line).get('State', '').split()
    if state[:1] != ['T'] or {int(pid) for pid in pids.split()} != {1, exporter_pid}:
        raise ValueError('snapshot requires stopped init and no other descendants')


DIAGNOSTIC_STAGES = frozenset({
    'entry', 'parent_admission', 'child_admission', 'identity', 'grant_wait',
    'prepare_work', 'copy_source', 'copy_seed', 'prepare_output', 'spawn_tool',
    'wait_tool', 'collect_result', 'write_result', 'completion_wait',
    'export_admission', 'export_snapshot', 'export_tar', 'unknown',
})


def failure_record(error, stage, started, run_id):
    number = getattr(error, 'errno', None)
    return {'schema': 1, 'phase': 'refused', 'task': p.TASK,
            'run_id': run_id if isinstance(run_id, str) and len(run_id) <= 80 else None,
            'status': 'REFUSED', 'stage': stage if stage in DIAGNOSTIC_STAGES else 'unknown',
            'tool_executed': started is True, 'error_type': type(error).__name__[:80],
            'errno': number if type(number) is int else None, 'reason': str(error)[:300]}


def prepare_workspace(source, seed, work, state):
    # Only called by main after unchanged admission and explicit execution grant.
    # Tests pass fresh, task-owned data paths; this helper never spawns a tool.
    state['stage'] = 'prepare_work'
    (work / 't').mkdir()
    (work / 'home').mkdir()
    state['stage'] = 'copy_source'
    shutil.copytree(source, work / 'repo')
    state['stage'] = 'copy_seed'
    shutil.copytree(seed, work / 'cargo')
    state['stage'] = 'prepare_output'
    output = work / 'output'
    output.mkdir()
    return output


def main():
    started = False
    state = {'stage': 'entry'}
    try:
        if sys.argv[1:] == ['--export']:
            state['stage'] = 'export_admission'
            run_checks('exporter')
            state['stage'] = 'export_snapshot'
            validate_snapshot(Path('/proc/1/status').read_text(), Path('/sys/fs/cgroup/cgroup.procs').read_text(), os.getpid())
            state['stage'] = 'export_tar'
            os.execv('/bin/tar', ['tar', '--format=pax', '-C', '/work', '-cf', '-', 'output'])
        if sys.argv[1:] == ['--child']:
            state['stage'] = 'child_admission'
            emit(run_checks('child'))
            return 0
        if sys.argv[1:]:
            raise RuntimeError('invalid arguments')
        state['stage'] = 'parent_admission'
        parent = run_checks('parent')
        state['stage'] = 'child_admission'
        child = subprocess.run([sys.executable, '-I', '-B', __file__, '--child'], capture_output=True, text=True, timeout=20, check=False)
        if child.returncode or child.stderr or len(child.stdout) > 32768:
            raise RuntimeError('child admission refused')
        child_checks = p.loads(child.stdout)
        if set(child_checks) != CHECKS or any(v is not True for v in child_checks.values()):
            raise RuntimeError('child admission refused')
        state['stage'] = 'identity'
        identity = p.loads(Path('/input/identity.json').read_text())
        if (identity['target'] != p.TARGET or identity['base'] != p.BASE
                or hashlib.sha256(Path('/source/Cargo.lock').read_bytes()).hexdigest() != identity['lock_sha256']
                or hashlib.sha256(Path('/input/change.diff').read_bytes()).hexdigest() != identity['diff_sha256']
                or hashlib.sha256(Path('/tool/cargo-mutants').read_bytes()).hexdigest() != p.ELF_SHA):
            raise RuntimeError('input identity refused')
        emit({'phase': 'admission', 'task': p.TASK, 'run_id': os.environ['MUTATION_RUN_ID'], 'parent': parent, 'child': child_checks, 'identity': identity, 'tool_started': False})
        state['stage'] = 'grant_wait'
        if not select.select([sys.stdin], [], [], 45)[0]:
            raise RuntimeError('execution grant timed out')
        grant = p.loads(sys.stdin.buffer.readline(1025))
        if grant != {'command': 'execute', 'task': p.TASK, 'run_id': os.environ['MUTATION_RUN_ID']}:
            raise RuntimeError('execution grant refused')
        output = prepare_workspace(Path('/source'), Path('/seed'), Path('/work'), state)
        env = {**os.environ, 'CARGO_NET_OFFLINE': 'true', 'CARGO_BUILD_JOBS': '1', 'CARGO_INCREMENTAL': '0',
               'RUSTC': profile.RUST_BIN + '/rustc', 'TMPDIR': '/work/t', 'TERM': 'dumb',
               'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': '/dev/null', 'GIT_CONFIG_SYSTEM': '/dev/null'}
        before = os.statvfs('/work').f_bavail * os.statvfs('/work').f_frsize
        args = command()
        state['stage'] = 'spawn_tool'
        with (output / 'tool.log').open('wb') as log:
            process = subprocess.Popen(args, cwd='/work/repo', env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
            started = True
            state['stage'] = 'wait_tool'
            try:
                code = process.wait(timeout=6300)
            except subprocess.TimeoutExpired:
                code = -1
                process.kill(); process.wait(timeout=10)
        state['stage'] = 'collect_result'
        cg = Path('/sys/fs/cgroup')
        receipt = {'task': p.TASK, 'run_id': os.environ['MUTATION_RUN_ID'], 'identity': identity,
                   'argv': args, 'tool_exit_code': code, 'tool_started': started,
                   'work_free_before': before, 'work_free_after': os.statvfs('/work').f_bavail * os.statvfs('/work').f_frsize,
                   'memory_events': (cg / 'memory.events').read_text(), 'memory_peak': (cg / 'memory.peak').read_text(),
                   'pids_events': (cg / 'pids.events').read_text()}
        state['stage'] = 'write_result'
        (output / 'worker.json').write_text(json.dumps(receipt, sort_keys=True) + '\n')
        emit({'phase': 'finished', 'task': p.TASK, 'run_id': os.environ['MUTATION_RUN_ID'], 'tool_exit_code': code})
        # Keep bounded tmpfs evidence alive until the host freezes/copies/removes us.
        state['stage'] = 'completion_wait'
        if select.select([sys.stdin], [], [], 120)[0]:
            sys.stdin.buffer.readline(1025)
        return 0 if code == 0 else 1
    except (RuntimeError, OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        emit(failure_record(error, state['stage'], started, os.environ.get('MUTATION_RUN_ID')))
        return 1


if __name__ == '__main__':
    sys.exit(main())
