import assert from 'node:assert/strict'
import test from 'node:test'
import { draftComposition } from '../src/draftComposition.ts'

const enter = { key: 'Enter' }

function field(t) {
  const edits = []
  const previews = []
  let cancelled = 0
  const ime = draftComposition(text => previews.push(text), text => edits.push(text), () => cancelled++)
  t.after(() => ime.dispose())
  return { ime, edits, previews, cancelled: () => cancelled }
}

test('IME confirming Enter before or just after compositionend cannot apply a valid duty', t => {
  const { ime, edits, previews, cancelled } = field(t)
  ime.start('44')
  ime.input('4e4', true)
  assert.equal(cancelled(), 1)
  assert.equal(ime.enter(enter), false)
  assert.deepEqual(edits, [])
  ime.end('4e4', 'e')
  assert.equal(ime.enter(enter), false)
  ime.input('4e4', false)
  ime.keyUp()
  assert.deepEqual(edits, ['4e4'])
  assert.equal(previews.at(-1), null)
  assert.equal(ime.enter(enter), true)
})

test('only the final text reaches Rust and mouse completion cannot swallow the next Enter', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const { ime, edits } = field(t)
  ime.input('n', true)
  ime.input('ni', true)
  ime.end('ni', '你')
  ime.input('你', false)
  t.mock.timers.tick(1)
  assert.deepEqual(edits, ['你'])
  assert.equal(ime.enter(enter), true)
})

test('cancel, interrupted focus and unmount never leak intermediate text into another field', t => {
  const { ime, edits, previews } = field(t)
  ime.start('35000')
  ime.input('ni', true)
  ime.end('ni', '')
  ime.keyUp()
  assert.equal(previews.at(-1), null)
  ime.start('35000')
  ime.input('n', true)
  ime.blur()
  ime.end('你', '你')
  assert.equal(previews.at(-1), null)
  ime.start('35000')
  ime.end('你', '你')
  ime.dispose()
  ime.keyUp()
  assert.deepEqual(edits, [])
})

test('a committed composition survives immediate blur, modifiers and auto-repeat cannot apply', t => {
  const { ime, edits } = field(t)
  ime.start('35000')
  ime.end('40000', '40000')
  ime.blur()
  assert.deepEqual(edits, ['40000'])
  for (const key of ['isComposing','altKey','metaKey','ctrlKey','shiftKey','repeat']) {
    assert.equal(ime.enter({ ...enter, [key]: true }), false)
  }
  assert.equal(ime.enter({ ...enter, keyCode: 229 }), false)
  assert.equal(ime.enter(enter), true)
})
