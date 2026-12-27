import { spawn } from 'node:child_process'
import { once } from 'node:events'
import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'

if (process.platform !== 'darwin') throw Error('macOS required')
const binary = fileURLToPath(new URL('../src-tauri/target/debug/radishflow-tauri', import.meta.url))
const child = spawn(binary, [], {
  env: { ...process.env, RADISHFLOW_NATIVE_SMOKE: '1' },
  stdio: ['ignore', 'inherit', 'pipe'],
  timeout: 45_000,
  killSignal: 'SIGKILL',
})
let log = ''
child.stderr.setEncoding('utf8').on('data', data => {
  log += data
  process.stderr.write(data)
})
const [code, signal] = await once(child, 'close')
assert.equal(code, 0, 'native host failed or timed out: ' + signal)
assert.doesNotMatch(log, /rf-smoke:error|Rejected/)
const steps = [...log.matchAll(/^\[native-smoke\] (?:rf-smoke:)?(\w+)$/gm)].map(m => m[1])
assert.deepEqual(steps, ['denied', 'saved', 'reconnected', 'close', 'returned', 'close', 'drained'])
