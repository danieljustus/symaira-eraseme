#!/usr/bin/env python3
"""Explicit Git-object preparation for offline frozen-observation tests."""
import argparse
from pathlib import Path
import subprocess

# Deleted feature branches are not included by checkout's fetch-depth: 0.
# Keep the original capture identities; never substitute a squash revision.
REVISIONS = (
    '0bc6b051890340822448fa3846c96f70022b79ad',  # MCP stdio producer
    '13ddc6a43036d6b34706db2b82bbb5a13c40d6de',  # HTTP/SMTP/plan/triage/agent-error producers
    '735ae51ed9c49ca6df88f78c108df8b83f928877',  # Native Windows HTTP producer
    'a3db5a02f9a9aa08d172228caf709c621af3c0bb',  # Native token/consent ACL producer
    '968e1a2dda9c621ba880e7b618dc49daa31970b3',  # Rustls/Yoke native dependency refresh
    'ac0b3b4b5c5729c9cbcf1ffbd5c7efce59440a33',  # MiniJinja/minor native dependency refresh
    'e61132f85b89580c96d95d098289f7238e810255',  # webpki distrusted-roots native dependency refresh
    'e2cf176337f6f90e64f76b5f39d3a859e87774ea',  # ctutils/tokio RUSTSEC native dependency refresh
    '433622f6e6c884694a304f483ae481f93069b455',  # minor-patch group native dependency refresh
    'fc446060e4346a5896b2c80f5788a5a92be58992',  # supported-target rusqlite 0.41.1 native refresh
    '2a7a5c1fe6ca1fcf7ffa73ad659eaacba1e7b5ca',  # minor-patch group native dependency refresh
    'a8eda4f77ce938c32d18dbad7d45de148b7d0482',  # quinn/url RUSTSEC native dependency refresh
    '17c7d69658eeb22c4ac96a3c0d4facfb6a372274',  # CoreKit v0.27.1 native dependency refresh
    '09d8269371cbd3111c8b6584a402caa8ff6ce6df',  # CoreKit v0.28.0 and keyring 4.2.0 native dependency refresh
    'e0a4c294542b09f53ef8e8b7cd1585c574a8c365',  # chrono replaced with time; #1335 comparator override refresh
    'f5d1c740e71727e855fd34aee645d673c96a07ab',  # CoreKit 0.28.2 native dependency refresh
    '4bfe4efc11bd7e45c83707463302ba95f0d1da77',  # http/rustls/sha2 minor-patch native dependency refresh
    'ca2932aca9dffaceda4aeaf2b70b60e82a92dc18',  # CoreKit 0.29.0 and nix 0.32.0 native dependency refresh
    'fb48b22b640c120037f8cf688f5ec49f91dee910',  # rustls 0.23.48 and serde_json 1.0.157 native dependency refresh
    '16c49f3ecae7ecb233265be77eeb376449c6f930',  # CoreKit 0.31.0 and rcgen 0.14.11 native dependency refresh
    '0ae903afd4e23ecac34f4af4dac5bcffc43b6813',  # hyper 1.13.1 and rcgen 0.14.12 native dependency refresh
    'c116cabf4a41c71cd28048dd940f9ac422073ecf',  # CoreKit v0.31.2 and serde 1.0.230 native dependency refresh
    'b3c3b01e94e3beec53213adc78c02dc6afae0f42',  # CoreKit v0.31.3, minor-patch group and pin-project-lite 0.2.19 native dependency refresh
    '68ea247af36d61f6356242feb6ee7590ebbfeafc',  # CoreKit v0.31.4 native dependency refresh
    '36aad37729890573e780b82590e78ced5855b9d3',  # zbus 5.19.1 RUSTSEC native dependency refresh
    '890150305a623a952473243782b2fdc41b816e70',  # zbus 5.19.2, zvariant 5.15.2 and minor-patch native dependency refresh
)
REPOSITORY = 'https://github.com/danieljustus/symaira-eraseme.git'


def prepare(root, fetch=False):
    def missing():
        return [revision for revision in REVISIONS if subprocess.run(
            ['git', '--no-replace-objects', 'cat-file', '-e', revision + '^{commit}'],
            cwd=root, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            timeout=30,
        ).returncode != 0]

    absent = missing()
    if absent and fetch:
        # Public, immutable objects only. Do not change checkout, refs, index,
        # FETCH_HEAD or shallow boundaries; tests themselves never fetch.
        subprocess.run(
            ['git', '--no-replace-objects', '-c', 'fetch.fsckObjects=true',
             'fetch', '--no-tags', '--no-write-fetch-head', '--no-recurse-submodules',
             REPOSITORY, *absent],
            cwd=root, check=True, timeout=120,
        )
        absent = missing()
    if absent:
        raise RuntimeError('Missing frozen producer objects: ' + ', '.join(absent)
                           + '. Run python3 scripts/prepare-frozen-history.py --fetch first.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fetch', action='store_true',
                        help='download missing pinned objects; without this flag, only check')
    args = parser.parse_args()
    try:
        prepare(Path(__file__).resolve().parent.parent, args.fetch)
    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, str(error) + '\n')
    print(f'Frozen producer history available: {len(REVISIONS)} immutable revisions')
