#!/usr/bin/env node
// Release helper for Click Trading and Click Widget. The build scripts on every OS and
// .github/workflows/release.yml all call it, so the version check, the release file names and
// SHA256SUMS.txt have exactly one implementation. Node.js built-ins only.
//
//   node scripts/release.mjs version
//       Print the release version. Fails unless every version field agrees: Cargo.toml
//       [workspace.package], the workspace members in Cargo.lock, the root and app package.json
//       files and both tauri.conf.json files.
//   node scripts/release.mjs build <windows|macos|linux> [args...]
//       Run scripts/build-<platform>.ps1 or .sh with the right shell for this OS.
//   node scripts/release.mjs collect <windows|macos|linux> [--app trading|widget] [--bundle-dir DIR] [--out DIR]
//       Copy the installers `tauri build` produced to their release names.
//       Defaults: both apps, the Cargo target directory's bundle folder, release/<version>/<platform>.
//       Run it with --app right after each app's build: both apps share the target directory, and
//       Tauri's AppImage and DMG bundlers empty their output folder before they start.
//   node scripts/release.mjs checksums [DIR] [--require-all]
//       Write DIR/SHA256SUMS.txt over the release files in DIR and its subfolders
//       (default DIR: release/<version>). --require-all fails unless every release file is there.

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  copyFileSync,
  createReadStream,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { basename, dirname, isAbsolute, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');

// Tauri directories of the two apps. The release name of an app is its productName with the
// spaces replaced by hyphens: "Click Widget" -> "Click-Widget".
const APP_DIRS = ['apps/trading/src-tauri', 'apps/widget/src-tauri'];

// Per platform: the folder under the bundle directory, the file name Tauri writes and the name it
// is published under. p = productName, n = release name, v = version.
const ARTIFACTS = {
  windows: [
    {
      dir: 'nsis',
      tauri: (p, v) => `${p}_${v}_x64-setup.exe`,
      release: (n, v) => `${n}_${v}_windows_x64-setup.exe`,
    },
  ],
  macos: [
    {
      dir: 'dmg',
      tauri: (p, v) => `${p}_${v}_universal.dmg`,
      release: (n, v) => `${n}_${v}_macos_universal.dmg`,
    },
  ],
  linux: [
    {
      dir: 'deb',
      tauri: (p, v) => `${p}_${v}_amd64.deb`,
      release: (n, v) => `${n}_${v}_linux_amd64.deb`,
    },
    {
      dir: 'rpm',
      tauri: (p, v) => `${p}-${v}-1.x86_64.rpm`,
      release: (n, v) => `${n}_${v}_linux_x86_64.rpm`,
    },
    {
      dir: 'appimage',
      tauri: (p, v) => `${p}_${v}_amd64.AppImage`,
      release: (n, v) => `${n}_${v}_linux_x86_64.AppImage`,
    },
  ],
};

// Where `tauri build` leaves the bundles, relative to the Cargo target directory.
const BUNDLE_DIRS = {
  windows: 'release/bundle',
  macos: 'universal-apple-darwin/release/bundle',
  linux: 'release/bundle',
};

const PLATFORMS = Object.keys(ARTIFACTS);
const SUMS_FILE = 'SHA256SUMS.txt';
const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;

class ReleaseError extends Error {}

function readText(file) {
  try {
    return readFileSync(join(ROOT, file), 'utf8');
  } catch (error) {
    throw new ReleaseError(`cannot read ${file}: ${error.message}`);
  }
}

function readJson(file) {
  try {
    return JSON.parse(readText(file));
  } catch (error) {
    if (error instanceof ReleaseError) throw error;
    throw new ReleaseError(`${file} is not valid JSON: ${error.message}`);
  }
}

function cargoWorkspaceVersion() {
  const section = readText('Cargo.toml')
    .split(/^\[/m)
    .find((part) => part.startsWith('workspace.package]'));
  return section?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
}

// Workspace members are the Cargo.lock packages without a `source` (registry or git) line.
function cargoLockMembers() {
  return readText('Cargo.lock')
    .split('[[package]]')
    .slice(1)
    .filter((block) => !/^source\s*=/m.test(block))
    .map((block) => ({
      name: block.match(/^name\s*=\s*"([^"]+)"/m)?.[1] ?? '(unnamed)',
      version: block.match(/^version\s*=\s*"([^"]+)"/m)?.[1],
    }));
}

function releaseVersion() {
  const reference = 'apps/widget/src-tauri/tauri.conf.json';
  const version = readJson(reference).version;
  if (typeof version !== 'string' || !SEMVER.test(version)) {
    throw new ReleaseError(`${reference} has no valid version (found ${JSON.stringify(version)})`);
  }
  const fields = [
    ['Cargo.toml [workspace.package]', cargoWorkspaceVersion()],
    ['package.json', readJson('package.json').version],
    ['apps/trading/package.json', readJson('apps/trading/package.json').version],
    ['apps/widget/package.json', readJson('apps/widget/package.json').version],
    ['apps/trading/src-tauri/tauri.conf.json', readJson('apps/trading/src-tauri/tauri.conf.json').version],
    ...cargoLockMembers().map(({ name, version: v }) => [`Cargo.lock (${name})`, v]),
  ];
  const mismatched = fields.filter(([, v]) => v !== version);
  if (mismatched.length > 0) {
    throw new ReleaseError(
      [
        `version mismatch: ${reference} says ${version}, but`,
        ...mismatched.map(([field, v]) => `  ${field}: ${v ?? '(missing)'}`),
        'Set the same version in every file listed in docs/release.md, then run',
        '`cargo update --workspace` to refresh Cargo.lock.',
      ].join('\n'),
    );
  }
  return version;
}

/** The apps (or the one whose id, "trading" or "widget", is given), with their names. */
function apps(only) {
  const all = APP_DIRS.map((dir) => {
    const product = readJson(`${dir}/tauri.conf.json`).productName;
    if (typeof product !== 'string' || product.trim() === '') {
      throw new ReleaseError(`${dir}/tauri.conf.json has no productName`);
    }
    return { id: dir.split('/')[1], product, name: product.trim().replace(/\s+/g, '-') };
  });
  if (only === undefined) return all;
  const app = all.find((a) => a.id === only);
  if (!app) throw new ReleaseError(`--app must be one of ${all.map((a) => a.id).join(', ')} (got ${only})`);
  return [app];
}

/** Every release file name of a version, in SHA256SUMS.txt order. */
function releaseNames(version) {
  const names = [];
  for (const platform of PLATFORMS) {
    for (const app of apps()) {
      for (const artifact of ARTIFACTS[platform]) names.push(artifact.release(app.name, version));
    }
  }
  return names.sort();
}

/** A path relative to the working directory when it is inside it, otherwise absolute. */
function display(path) {
  const rel = relative(process.cwd(), path);
  if (rel === '') return '.';
  return rel.startsWith('..') || isAbsolute(rel) ? path : rel;
}

function megabytes(bytes) {
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

function parseOptions(args, flags, valued) {
  const options = { positional: [] };
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (valued.includes(arg)) {
      if (i + 1 >= args.length) throw new ReleaseError(`${arg} needs a value`);
      options[arg] = args[(i += 1)];
    } else if (flags.includes(arg)) {
      options[arg] = true;
    } else if (arg.startsWith('--')) {
      throw new ReleaseError(`unknown option ${arg}`);
    } else {
      options.positional.push(arg);
    }
  }
  return options;
}

function platformArg(value) {
  if (!PLATFORMS.includes(value)) {
    throw new ReleaseError(`platform must be one of ${PLATFORMS.join(', ')} (got ${value ?? 'nothing'})`);
  }
  return value;
}

function collect(args) {
  const options = parseOptions(args, [], ['--app', '--bundle-dir', '--out']);
  if (options.positional.length > 1) throw new ReleaseError('collect takes one platform');
  const platform = platformArg(options.positional[0]);
  const selected = apps(options['--app']);
  const version = releaseVersion();
  const targetDir = resolve(process.env.CARGO_TARGET_DIR || join(ROOT, 'target'));
  const from = resolve(options['--bundle-dir'] ?? join(targetDir, BUNDLE_DIRS[platform]));
  const to = resolve(options['--out'] ?? join(ROOT, 'release', version, platform));

  const copies = [];
  const missing = [];
  for (const app of selected) {
    for (const artifact of ARTIFACTS[platform]) {
      const source = join(from, artifact.dir, artifact.tauri(app.product, version));
      if (existsSync(source)) {
        copies.push([source, join(to, artifact.release(app.name, version))]);
      } else {
        const folder = join(from, artifact.dir);
        const present = existsSync(folder) ? readdirSync(folder).join(', ') || 'empty' : 'no such folder';
        missing.push(`  ${display(source)}\n    (${display(folder)}: ${present})`);
      }
    }
  }
  if (missing.length > 0) {
    throw new ReleaseError(
      [
        `${platform} installers for ${version} not found. Did \`tauri build\` finish? The AppImage and`,
        'DMG bundlers empty their output folder, so collect each app (--app) right after its build.',
        ...missing,
      ].join('\n'),
    );
  }

  mkdirSync(to, { recursive: true });
  for (const [source, destination] of copies) {
    copyFileSync(source, destination);
    console.log(`${display(destination)}  (${megabytes(statSync(destination).size)})`);
  }
}

function* walk(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) yield* walk(path);
    else if (entry.isFile()) yield path;
  }
}

function sha256(file) {
  return new Promise((done, failed) => {
    const hash = createHash('sha256');
    createReadStream(file)
      .on('error', failed)
      .on('data', (chunk) => hash.update(chunk))
      .on('end', () => done(hash.digest('hex')));
  });
}

async function checksums(args) {
  const options = parseOptions(args, ['--require-all'], []);
  if (options.positional.length > 1) throw new ReleaseError('checksums takes at most one folder');
  const version = releaseVersion();
  const dir = resolve(options.positional[0] ?? join(ROOT, 'release', version));
  if (!existsSync(dir) || !statSync(dir).isDirectory()) {
    throw new ReleaseError(`${display(dir)} is not a folder; build the installers first`);
  }

  const wanted = releaseNames(version);
  const found = new Map();
  for (const file of walk(dir)) {
    const name = basename(file);
    if (!wanted.includes(name)) continue;
    if (found.has(name)) {
      throw new ReleaseError(`${name} is there twice: ${display(found.get(name))} and ${display(file)}`);
    }
    found.set(name, file);
  }
  const missing = wanted.filter((name) => !found.has(name));
  if (found.size === 0) throw new ReleaseError(`no release files for ${version} in ${display(dir)}`);
  if (missing.length > 0 && options['--require-all']) {
    throw new ReleaseError(`release files missing from ${display(dir)}:\n${missing.map((n) => `  ${n}`).join('\n')}`);
  }

  const lines = [];
  for (const name of wanted.filter((n) => found.has(n))) {
    lines.push(`${await sha256(found.get(name))}  ${name}`);
  }
  const sumsPath = join(dir, SUMS_FILE);
  writeFileSync(sumsPath, `${lines.join('\n')}\n`);
  console.log(`${display(sumsPath)} (${lines.length} files):`);
  for (const line of lines) console.log(`  ${line}`);
  if (missing.length > 0) {
    console.warn(`Not built yet, so not listed:\n${missing.map((n) => `  ${n}`).join('\n')}`);
  }
}

function build(args) {
  const [platformValue, ...rest] = args;
  const platform = platformArg(platformValue);
  const onWindows = process.platform === 'win32';
  if (platform === 'windows' && !onWindows) {
    throw new ReleaseError('the Windows installers are built on Windows (or by the Release workflow)');
  }
  if (platform === 'macos' && process.platform !== 'darwin') {
    throw new ReleaseError('the macOS installers are built on a Mac (or by the Release workflow)');
  }
  const [command, commandArgs] =
    onWindows && platform !== 'macos'
      ? [
          'powershell.exe',
          ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', join(ROOT, 'scripts', `build-${platform}.ps1`), ...rest],
        ]
      : ['bash', [join(ROOT, 'scripts', `build-${platform}.sh`), ...rest]];
  const result = spawnSync(command, commandArgs, { cwd: ROOT, stdio: 'inherit' });
  if (result.error) throw new ReleaseError(`could not start ${command}: ${result.error.message}`);
  process.exitCode = result.status ?? 1;
}

const USAGE = `usage: node scripts/release.mjs <command>
  version                                   print the release version (all version fields must agree)
  build <windows|macos|linux> [args...]     run scripts/build-<platform> for this OS
  collect <windows|macos|linux> [--app trading|widget] [--bundle-dir DIR] [--out DIR]
                                            copy the built installers to their release names
  checksums [DIR] [--require-all]           write SHA256SUMS.txt (default DIR: release/<version>)`;

async function main(argv) {
  const [command, ...args] = argv;
  switch (command) {
    case 'version':
      console.log(releaseVersion());
      break;
    case 'build':
      build(args);
      break;
    case 'collect':
      collect(args);
      break;
    case 'checksums':
      await checksums(args);
      break;
    case undefined:
    case '-h':
    case '--help':
      console.log(USAGE);
      break;
    default:
      throw new ReleaseError(`unknown command ${command}\n${USAGE}`);
  }
}

main(process.argv.slice(2)).catch((error) => {
  console.error(`release: ${error instanceof ReleaseError ? error.message : error.stack}`);
  process.exitCode = 1;
});
