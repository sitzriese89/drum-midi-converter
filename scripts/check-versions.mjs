// Checks that everything a release carries has the same version: the Cargo workspace (core,
// CLI, desktop app), Cargo.lock, the Tauri config, app/package.json and, when given, the tag.
//
//   node scripts/check-versions.mjs           # the files agree with each other
//   node scripts/check-versions.mjs v0.2.0    # ... and with this tag
//
// Prints the version on stdout. On a mismatch it lists every version and exits with 1.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const readJson = (path) => JSON.parse(readFileSync(path, 'utf8'));
const tag = process.argv[2];

/** Where a version is written, and which version it is. */
const found = [];

const metadata = JSON.parse(
  execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1'], {
    cwd: root,
    encoding: 'utf8',
  }),
);
for (const { name, version } of metadata.packages) found.push([`Cargo package ${name}`, version]);

// The lock file is only updated by the next cargo command, so a version bump can miss it.
const lock = readFileSync(resolve(root, 'Cargo.lock'), 'utf8');
for (const { name } of metadata.packages) {
  const entry = lock.match(new RegExp(`^name = "${name}"\\r?\\nversion = "([^"]+)"`, 'm'));
  found.push([`Cargo.lock ${name}`, entry?.[1] ?? '(missing)']);
}

found.push(['app/package.json', readJson(resolve(root, 'app/package.json')).version]);

// Without a version of its own, the Tauri config takes the one from its Cargo.toml (checked
// above). It can also name a package.json to read the version from.
const tauriDir = resolve(root, 'app/src-tauri');
const { version: tauriVersion } = readJson(resolve(tauriDir, 'tauri.conf.json'));
if (tauriVersion !== undefined) {
  found.push([
    'app/src-tauri/tauri.conf.json',
    tauriVersion.endsWith('.json')
      ? readJson(resolve(tauriDir, tauriVersion)).version
      : tauriVersion,
  ]);
}

// The tag is the reference when there is one, otherwise the first Cargo package.
const expected = tag === undefined ? found[0][1] : tag.replace(/^v/, '');
if (tag !== undefined && !/^v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(tag)) {
  console.error(`error: the tag "${tag}" is not of the form v1.2.3 or v1.2.3-rc.1`);
  process.exit(1);
}
if (found.some(([, version]) => version !== expected)) {
  console.error(
    `error: the versions don't agree (expected ${expected}${tag ? `, from the tag ${tag}` : ''}):`,
  );
  for (const [where, version] of found) {
    console.error(`  ${version === expected ? 'ok      ' : 'MISMATCH'} ${where}: ${version}`);
  }
  console.error('Set the version in Cargo.toml and app/package.json, then run `cargo check`.');
  process.exit(1);
}
console.log(expected);
