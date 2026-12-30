#!/usr/bin/env python3
"""Synthetic preparation controls and CI wiring, not native capture evidence."""
import importlib.util
from pathlib import Path
import re
import subprocess
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent
SPEC = importlib.util.spec_from_file_location('frozen_history', ROOT / 'scripts/prepare-frozen-history.py')
if SPEC is None or SPEC.loader is None:
    raise RuntimeError('Cannot load frozen history preparation')
HISTORY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(HISTORY)


class FrozenHistoryPreparation(unittest.TestCase):
    def test_preparation_fails_closed_and_precedes_every_affected_gate(self):
        # Derive the active frozen readers' Git inputs, not historical metadata
        # from unused captures. This guards the preparer's hand-written list.
        texts = (path.read_text() for path in ROOT.glob('crates/*/tests/support/frozen_*.rs'))
        readers = [text for text in texts if '"git"' in text]
        self.assertTrue(readers)
        required = set().union(*(set(re.findall(r'"([0-9a-f]{40})"', text)) for text in readers))
        stdio = re.findall(r'^SOURCE_REVISION = "([0-9a-f]{40})"$',
                           (ROOT / 'rust-tests/parity/oracle/mcp-stdio-mutations/generate.py').read_text(),
                           re.MULTILINE)
        self.assertEqual(len(stdio), 1)
        # Keep the historical producer available after readers select a refresh.
        historical = {
            '13ddc6a43036d6b34706db2b82bbb5a13c40d6de',
            '968e1a2dda9c621ba880e7b618dc49daa31970b3',
            'ac0b3b4b5c5729c9cbcf1ffbd5c7efce59440a33',
            'e61132f85b89580c96d95d098289f7238e810255',
            'e2cf176337f6f90e64f76b5f39d3a859e87774ea',
            '433622f6e6c884694a304f483ae481f93069b455',
            'fc446060e4346a5896b2c80f5788a5a92be58992',
            '2a7a5c1fe6ca1fcf7ffa73ad659eaacba1e7b5ca',
            'a8eda4f77ce938c32d18dbad7d45de148b7d0482',
            '17c7d69658eeb22c4ac96a3c0d4facfb6a372274',
            '09d8269371cbd3111c8b6584a402caa8ff6ce6df',
            'e0a4c294542b09f53ef8e8b7cd1585c574a8c365',
            'f5d1c740e71727e855fd34aee645d673c96a07ab',
            '4bfe4efc11bd7e45c83707463302ba95f0d1da77',
            'ca2932aca9dffaceda4aeaf2b70b60e82a92dc18',
            'fb48b22b640c120037f8cf688f5ec49f91dee910',
            '16c49f3ecae7ecb233265be77eeb376449c6f930',
            '0ae903afd4e23ecac34f4af4dac5bcffc43b6813',
            'c116cabf4a41c71cd28048dd940f9ac422073ecf',
            'b3c3b01e94e3beec53213adc78c02dc6afae0f42',
            '68ea247af36d61f6356242feb6ee7590ebbfeafc',
            '36aad37729890573e780b82590e78ced5855b9d3',
        }
        self.assertEqual(set(HISTORY.REVISIONS), required | set(stdio) | historical)
        self.assertEqual(len(HISTORY.REVISIONS), 26)
        self.assertEqual(len(HISTORY.REVISIONS), len(set(HISTORY.REVISIONS)))
        for revision in HISTORY.REVISIONS:
            self.assertRegex(revision, r'^[0-9a-f]{40}$')
        self.assertEqual(HISTORY.REPOSITORY, 'https://github.com/danieljustus/symaira-eraseme.git')

        # Simulated Git replies: prove read-only default, explicit fetch,
        # failed fetch propagation, post-fetch verification and offline reuse.
        for present, fetch, fetch_error, still_missing in (
            (False, False, False, False),
            (False, True, False, False),
            (False, True, True, False),
            (False, True, False, True),
            (True, False, False, False),
            (True, True, False, False),
        ):
            with self.subTest(present=present, fetch=fetch, fetch_error=fetch_error,
                              still_missing=still_missing):
                calls = []
                available = present

                def run(command, **kwargs):
                    nonlocal available
                    calls.append(command)
                    self.assertEqual(kwargs['cwd'], ROOT)
                    self.assertGreater(kwargs['timeout'], 0)
                    if 'fetch' in command:
                        self.assertTrue(kwargs['check'])
                        self.assertEqual(command, [
                            'git', '--no-replace-objects', '-c', 'fetch.fsckObjects=true',
                            'fetch', '--no-tags', '--no-write-fetch-head', '--no-recurse-submodules',
                            HISTORY.REPOSITORY, *HISTORY.REVISIONS,
                        ])
                        if fetch_error:
                            raise subprocess.CalledProcessError(1, command)
                        available = not still_missing
                        return subprocess.CompletedProcess(command, 0)
                    self.assertEqual(command[:4], ['git', '--no-replace-objects', 'cat-file', '-e'])
                    return subprocess.CompletedProcess(command, 0 if available else 1)

                with patch.object(HISTORY.subprocess, 'run', side_effect=run):
                    if fetch_error:
                        with self.assertRaises(subprocess.CalledProcessError):
                            HISTORY.prepare(ROOT, fetch)
                    elif not present and (not fetch or still_missing):
                        with self.assertRaisesRegex(RuntimeError, 'Missing frozen producer objects'):
                            HISTORY.prepare(ROOT, fetch)
                    else:
                        HISTORY.prepare(ROOT, fetch)
                self.assertEqual(sum('fetch' in call for call in calls), int(fetch and not present))
                self.assertEqual(sum('cat-file' in call for call in calls),
                                 len(HISTORY.REVISIONS) * (2 if fetch and not present and not fetch_error else 1))

        # Fixed owning-job inventory. This is structural protection; the real
        # clean-clone/native gates must still execute all original comparisons.
        jobs = {
            'ci.yml': {'test': 'make test'},
            'go-ci.yml': {'go-test': 'make test'},
            'rust-ci.yml': {
                'rust-pr': 'nextest run --workspace',
                'rust-native': 'tests/test_mcp_stdio_oracle_check.py',
            },
            'rust-no-go.yml': {'frozen-neutral': 'Execute default suite with Go absent'},
            'mcp-http-native.yml': {'native-mcp': 'Complete response headers'},
            'campaign-smtp-native.yml': {'native-smtp': 'Actual SMTP transport'},
            'triage-native.yml': {'native-triage': 'Every retained CLI triage input'},
            'mcp-tools-native.yml': {'native-tools': 'Compiled native agent'},
            'backup-restore-native.yml': {'native': 'Execute migration CLI'},
            'frozen-http-wire-capture.yml': {'capture': 'Read interruption controls'},
            'frozen-http-aux-capture.yml': {'capture': 'Replay every auxiliary comparison'},
        }
        for workflow, targets in jobs.items():
            text = (ROOT / '.github/workflows' / workflow).read_text()
            for job, gate in targets.items():
                with self.subTest(workflow=workflow, job=job):
                    match = re.search(r'^  ' + re.escape(job) + r':\n(.*?)(?=^  [\w-]+:\n|\Z)',
                                      text, re.MULTILINE | re.DOTALL)
                    if match is None:
                        raise AssertionError(f'Missing workflow job: {workflow}/{job}')
                    body = match.group(1)
                    command = 'python3 scripts/prepare-frozen-history.py --fetch'
                    self.assertEqual(body.count(command), 1)
                    self.assertLess(body.index(command), body.index(gate))
            triggers = text.split('\njobs:', 1)[0]
            if 'paths:' in triggers:
                self.assertIn('scripts/prepare-frozen-history.py', triggers)
                self.assertIn('tests/test_prepare_frozen_history.py', triggers)


if __name__ == '__main__':
    unittest.main()
