import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import test from 'node:test'

const app = resolve(import.meta.dirname, '..')
const root = resolve(app, '../..')
const host = join(app, 'src-tauri')
const json = path => JSON.parse(readFileSync(join(app, path), 'utf8'))

function metadata(cwd, ...args) {
  return JSON.parse(execFileSync('cargo', ['metadata', '--locked', '--offline', '--format-version=1', ...args], {
    cwd, encoding: 'utf8', maxBuffer: 16 * 1024 * 1024,
  }))
}

test('the macOS prototype has its own Cargo workspace and lock, without Studio desktop', t => {
  const main = metadata(root, '--no-deps')
  const cargo = metadata(host, '--filter-platform', 'aarch64-apple-darwin')
  assert.equal(main.workspace_root, root)
  assert.equal(cargo.workspace_root, host)
  assert.notEqual(cargo.target_directory, main.target_directory)
  assert.deepEqual(cargo.workspace_members, [cargo.resolve.root])
  assert.ok(statSync(join(host, 'Cargo.lock')).isFile())
  for (const pkg of main.packages) {
    assert.notEqual(pkg.name, 'radishflow-tauri')
    assert.ok(!pkg.dependencies.some(d => /^tauri(-|$)/.test(d.name)), pkg.name)
  }

  const packages = new Map(cargo.packages.map(p => [p.id, p]))
  const nodes = new Map(cargo.resolve.nodes.map(n => [n.id, n]))
  const direct = nodes.get(cargo.resolve.root).dependencies.map(id => packages.get(id))
  const deps = packages.get(cargo.resolve.root).dependencies
  const allowed = ['radishflow-studio', 'serde', 'serde_json', 'tauri', 'tauri-build', 'tauri-plugin-dialog']
  assert.deepEqual(deps.map(d => d.name).sort(), allowed)
  for (const dep of deps) {
    const pkg = direct.find(p => p.name === dep.name)
    assert.ok(pkg, dep.name)
    if (dep.name === 'radishflow-studio') {
      assert.ok(main.workspace_members.includes(pkg.id))
      assert.equal(dep.path, join(root, 'apps/radishflow-studio'))
      assert.equal(dep.uses_default_features, false)
      assert.ok(!nodes.get(pkg.id).features.some(f => f === 'desktop' || f === 'default'))
      assert.equal(resolve(dirname(pkg.manifest_path), pkg.license_file), join(root, 'LICENSE'))
    } else {
      assert.equal(dep.req, '=' + pkg.version, dep.name)
      assert.equal(pkg.source, 'registry+https://github.com/rust-lang/crates.io-index')
      assert.match(pkg.license, /^(MIT OR Apache-2\.0|Apache-2\.0 OR MIT)$/, dep.name)
    }
  }
  const mpl = cargo.packages.filter(p => p.license?.includes('MPL-2.0'))
  t.diagnostic('Darwin arm64 Cargo MPL-2.0: ' + mpl.map(p => p.name + '@' + p.version).sort().join(', '))
})

test('npm pins every approved direct dependency and records its license', t => {
  const manifest = json('package.json')
  const { packages } = json('package-lock.json')
  assert.equal(manifest.private, true)
  const allowed = {
    dependencies: ['@tauri-apps/api', 'react', 'react-dom'],
    devDependencies: ['@tauri-apps/cli', '@types/react', '@types/react-dom', '@vitejs/plugin-react', 'typescript', 'vite'],
    optionalDependencies: [], peerDependencies: [],
  }
  for (const [kind, names] of Object.entries(allowed)) {
    assert.deepEqual(Object.keys(manifest[kind] ?? {}).sort(), names)
    assert.deepEqual(packages[''][kind], manifest[kind])
    for (const name of names) {
      const entry = packages['node_modules/' + name]
      assert.match(manifest[kind][name], /^\d+\.\d+\.\d+$/, name)
      assert.equal(entry.version, manifest[kind][name], name)
      assert.match(entry.integrity, /^sha512-/, name)
      assert.match(entry.license, /^(MIT|Apache-2\.0|Apache-2\.0 OR MIT)$/, name)
    }
  }
  const mpl = Object.entries(packages).filter(([, p]) => p.license?.includes('MPL-2.0'))
  const mac = mpl.filter(([, p]) => (!p.os || p.os.includes('darwin')) && (!p.cpu || p.cpu.includes('arm64')))
  t.diagnostic('npm lock MPL-2.0 (' + mpl.length + ' entries, Darwin arm64 subset): ' +
    mac.map(([path, p]) => path.replace('node_modules/', '') + '@' + p.version).join(', '))
})

test('only the local macOS main window has the two workbench permissions', () => {
  const config = json('src-tauri/tauri.conf.json')
  const cap = json('src-tauri/capabilities/main.json')
  assert.deepEqual(config.app.security.capabilities, ['main-workbench'])
  assert.equal(cap.identifier, 'main-workbench')
  assert.deepEqual(cap.platforms, ['macOS'])
  assert.deepEqual(cap.windows, ['main'])
  assert.equal(cap.webviews, undefined)
  assert.equal(cap.remote, undefined)
  assert.equal(cap.local ?? true, true)
  assert.deepEqual(cap.permissions.toSorted(), ['allow-attach-workbench', 'allow-workbench-command'])
})
