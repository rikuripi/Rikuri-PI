"""Synthetic Docker inspection fixtures; not actual admission evidence."""
from pathlib import Path
import sys
import unittest
sys.path.insert(0, str(Path(__file__).resolve().parent))


class ProfileTests(unittest.TestCase):
    def test_parallel_profile_keeps_the_full_workspace_mutation_scope(self):
        import runtime_profile as p
        import worker
        sources = {name: Path('/synthetic') / name.strip('/') for name in p.MOUNTS}
        command = p.container_command('synthetic', sources, {k: 'synthetic' for k in p.HOST_KEYS})
        self.assertIn('--memory=12g', command)
        self.assertIn('--memory-swap=12g', command)
        self.assertIn('--cpus=4', command)
        self.assertIn('--pids-limit=512', command)
        args = worker.command()
        self.assertEqual(args[args.index('--jobs') + 1], '4')
        self.assertIn('--test-workspace=true', args)
        self.assertEqual(args[args.index('--baseline') + 1], 'run')
        self.assertNotIn('--exclude', args)

    def test_command_requires_offline_readonly_resource_bounded_profile(self):
        import runtime_profile as p
        sources = {name: Path('/synthetic') / name.strip('/') for name in p.MOUNTS}
        env = {k: 'synthetic' for k in p.HOST_KEYS}
        command = p.container_command('synthetic', sources, env)
        for flag in ['--network=none', '--read-only', '--cap-drop=ALL', '--memory=12g', '--memory-swap=12g', '--pids-limit=512', '--cpus=4', '--pull=never']:
            self.assertIn(flag, command)
        self.assertEqual(command[-5:], [p.IMAGE, '/usr/bin/python3', '-I', '-B', '/probe/worker.py'])


    def test_characterize_exact_inspection_and_dangerous_profile_refusals(self):
        import copy
        import runtime_profile as p
        sources = {name: Path('/synthetic') / name.strip('/') for name in p.MOUNTS}
        env = {k: 'synthetic' for k in p.HOST_KEYS}
        data = {'Image': p.IMAGE_CONFIG, 'Config': {'Image': p.IMAGE, 'User': '65532:65532', 'Entrypoint': None,
            'Cmd': ['/usr/bin/python3', '-I', '-B', '/probe/worker.py'], 'WorkingDir': '/work',
            'Env': [k + '=' + v for k,v in p.worker_env(env).items()]},
            'HostConfig': {**copy.deepcopy(p.HOST_EXPECTED), 'SecurityOpt': ['no-new-privileges=true', 'apparmor=docker-default']},
            'Mounts': [{'Destination': dest, 'Source': str(source), 'Type': 'bind', 'RW': False, 'Propagation': 'rprivate'} for dest,source in sources.items()]}
        p.validate_container(data, sources, env)
        for key,value in [('NetworkMode','bridge'), ('ReadonlyRootfs', False), ('MemorySwap', -1), ('CapAdd',['SYS_ADMIN']), ('PidsLimit',-1)]:
            bad = copy.deepcopy(data); bad['HostConfig'][key] = value
            with self.subTest(field=key), self.assertRaises(ValueError): p.validate_container(bad,sources,env)
        for case in ('extra-env','duplicate-env','writable-bind','extra-bind','wrong-image'):
            bad = copy.deepcopy(data)
            if case == 'extra-env': bad['Config']['Env'].append('GH_TOKEN=synthetic-not-a-credential')
            elif case == 'duplicate-env': bad['Config']['Env'].append(bad['Config']['Env'][0])
            elif case == 'writable-bind': bad['Mounts'][0]['RW'] = True
            elif case == 'extra-bind': bad['Mounts'].append({'Destination':'/unexpected'})
            else: bad['Image'] = 'wrong-image'
            with self.subTest(case=case), self.assertRaises(ValueError): p.validate_container(bad,sources,env)

if __name__ == '__main__':
    unittest.main()
