import { spawn } from 'node:child_process'
import { once } from 'node:events'
import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'

if (process.platform !== 'darwin') throw Error('macOS required')
const binary = fileURLToPath(new URL('../src-tauri/target/debug/radishflow-tauri', import.meta.url))

function verifyCancellation(log, stage) {
  const rows = [...log.matchAll(/^\[native-run\] (.+)$/gm)].map(m => JSON.parse(m[1]))
  const running = rows.filter(r => r.run)
  const ids = [...new Set(running.map(r => r.run))]
  assert.equal(ids.length, 3, 'initial, cancelled, latest')
  for (const [i, watts] of [35000, 39000, 40000].entries()) {
    const seen = running.filter(r => r.run === ids[i])
    assert.ok(seen.every(r => r.watts === watts && r.bound && !r.result && !r.canResume))
    const phases = i === 1 && stage === 'solving' ? ['solving'] : ['solving', 'verifying']
    assert.deepEqual(seen.map(r => r.phase), phases)
  }
  const start = rows.findIndex(r => r.run === ids[1])
  const finish = rows.findIndex(r => r.run === ids[2])
  assert.ok(start > 0 && finish > start)
  const old = rows.slice(start, finish)
  assert.ok(old.every(r => !r.result && r.bound))
  const draining = old.filter(r => r.phase === 'draining')
  assert.deepEqual([...new Set(draining.map(r => r.watts))], [39000, 30000, 40000])
  assert.ok(draining.every(r => !r.run && !r.canResume && r.mode === 'paused'))
  const collected = old.filter(r => r.phase === 'idle')
  assert.equal(collected.length, 1)
  assert.equal(collected[0].outcome, 'cancelled')
  assert.equal(collected[0].mode, 'paused')
  assert.ok(collected[0].canResume && !collected[0].run)
  assert.equal(collected[0].watts, 40000)
  assert.equal(new Set(rows.filter(r => r.result).map(r => r.result)).size, 2)
  console.log(stage, 'cancelled and collected, latest 40 kW resumed once')
}

for (const stage of ['solving', 'verifying']) {
  const child = spawn(binary, [], {
    env: { ...process.env, RADISHFLOW_NATIVE_SMOKE: '1', RADISHFLOW_SMOKE_STAGE: stage },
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
  assert.deepEqual(steps, ['denied', 'saved', 'reconnected', 'resumed', 'close', 'returned', 'close', 'drained'])
  verifyCancellation(log, stage)
}
