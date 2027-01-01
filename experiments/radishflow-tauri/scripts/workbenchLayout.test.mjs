import test from 'node:test'
import { sample as drawing } from './diagramSample.mjs'
import assert from 'node:assert/strict'
import { commandChoices, initialNavigation, phaseLabel, placedUnit, primaryAction, suggestions } from '../src/workbenchLayout.ts'
import { unsaved } from '../src/workbenchStatus.ts'
import { navigate, reconcile } from '../src/streamNavigation.ts'

function sample() {
  return {
    sessionId: '3', viewId: '2',
    snapshot: {
      controls: { phase: 'idle', mode: 'auto', pendingDrafts: 0, canResume: false },
      ...drawing().snapshot,
      package: { bound: {}, candidate: null },
      result: { resultId: '12', readings: { streams: [{ id: 's-vap' }] } },
    },
  }
}

test('only open the sample heater on a wide, tall first view, without stealing text focus', () => {
  const frame = sample()
  for (const [width, height, open] of [
    [980, 650, false], [1119, 680, false], [1120, 679, false],
    [1120, 680, true], [1280, 768, true], [1536, 960, true],
  ]) {
    const nav = initialNavigation(frame, width, height)
    assert.equal(nav.target?.device, open ? 'u-heater' : undefined)
    assert.equal(nav.focus, undefined)
  }
  frame.snapshot.graph.units = []
  assert.equal(initialNavigation(frame, 1280, 800).target, undefined)
  frame.snapshot.graph = null
  assert.equal(initialNavigation(frame, 1280, 800).target, undefined)
})

test('a table cell stays in the table, while choosing a device or opening details exposes its panel', () => {
  const frame = sample()
  const start = initialNavigation(frame, 1280, 768)
  for (const mode of ['bottom', 'expanded']) {
    const table = navigate(start, frame, { type: 'table', mode })
    const row = navigate(table, frame, { type: 'cell', id: 's-vap' })
    assert.equal(row.mode, mode)
    const details = navigate(row, frame, { type: 'details', id: 's-vap' })
    assert.equal(details.mode, undefined)
    assert.equal(details.focus.at, 'card')
    const editor = navigate(row, frame, { type: 'device', device: 'u-feed' })
    assert.equal(editor.mode, undefined)
    assert.equal(editor.focus.at, 'editor')
    const closed = navigate(editor, frame, { type: 'device', device: null })
    assert.equal(reconcile(closed, frame).target, undefined)
  }
})

test('the only run action while solving or verifying is cancel, even with draft and issue', () => {
  const s = sample().snapshot
  s.issue = { code: 'problem' }
  Object.assign(s.controls, { pendingDrafts: 1, runId: '9', canResume: true })
  for (const phase of ['solving', 'verifying']) {
    s.controls.phase = phase
    assert.equal(primaryAction(s), 'cancel')
  }
  Object.assign(s.controls, { phase: 'draining', mode: 'paused', runId: null })
  assert.equal(primaryAction(s), 'busy')
  assert.equal(phaseLabel(s), '正在取消')
  s.controls.phase = 'idle'
  assert.equal(primaryAction(s), 'draft')
  s.controls.pendingDrafts = 0
  assert.equal(primaryAction(s), 'problem')
  s.issue = null
  assert.equal(phaseLabel(s), '已暂停')
  assert.equal(primaryAction(s), 'result')
  s.result = null
  assert.equal(primaryAction(s), 'resume')
})

test('review does not offer resume before the imported copy is bound and ready', () => {
  const s = sample().snapshot
  Object.assign(s.controls, { reviewingSaved: true, mode: 'paused' })
  s.result = null
  s.package.bound = null
  s.issue = { code: 'studio.pr76.basis_required' }
  assert.equal(phaseLabel(s), '查阅中')
  assert.equal(primaryAction(s), 'check')
  s.issue = null
  s.package.candidate = {}
  assert.equal(primaryAction(s), 'check')
  s.package = { candidate: null, bound: {} }
  assert.equal(primaryAction(s), 'wait')
  s.controls.canResume = true
  assert.equal(primaryAction(s), 'resume')
  s.controls.phase = 'saving'
  assert.equal(primaryAction(s), 'busy')
})

test('blank sessions show incomplete work, retain draft access and never offer the package command', () => {
  const frame = sample()
  const s = frame.snapshot
  s.library = { active: { authoring: true }, history: null }
  s.graph = { documentId: 'blank', units: [], streams: [], components: [] }
  s.package = { bound: null, candidate: null }
  s.result = null
  assert.equal(initialNavigation(frame, 1480, 800).target, undefined)
  assert.equal(primaryAction(s), 'authoring')
  assert.equal(phaseLabel(s), '待补全')
  s.controls.reviewingSaved = true
  assert.equal(phaseLabel(s), '查阅中')
  assert.equal(primaryAction(s), 'authoring')
  s.controls.pendingDrafts = 1
  assert.equal(primaryAction(s), 'draft')
  assert.deepEqual(commandChoices(s.graph, '', true).items.map(item => item.action), ['table', 'tree', 'help'])
  for (const query of ['物性', 'PR76']) {
    assert.deepEqual(commandChoices(s.graph, query, true).items, [])
    assert.equal(commandChoices(s.graph, query, true).match, undefined)
    assert.equal(commandChoices(s.graph, query, false).match.action, 'package')
  }
})

test('the command field only resolves local views, never instructions to edit a specification', () => {
  assert.deepEqual(suggestions(' ').map(x => x.action), ['table', 'tree', 'package', 'help'])
  assert.equal(suggestions('流股')[0].action, 'table')
  assert.equal(suggestions(' pr76 ')[0].action, 'package')
  assert.equal(suggestions('b')[0].action, 'tree')
  for (const value of ['S-04', 'E-101 40 kW', '保存', '撤销', '计算']) {
    assert.deepEqual(suggestions(value), [])
  }
})

test('selection follows a single newly issued ID in the same authoring case only', () => {
  function view(revision, ids, caseId = 'a') {
    return {
      sessionId: 'case', viewId: 'v',
      snapshot: {
        library: { active: { caseId, authoring: true } },
        controls: { layout: { placeId: 'p' + revision } },
        graph: { documentId: 'doc', revision, units: ids.map(id => ({ id })) },
      },
    }
  }
  const first = view(4, ['A', 'B'])
  const next = view(5, ['B', 'new', 'A'])
  assert.equal(placedUnit(first, next), 'new')
  for (const frame of [
    { ...next, viewId: 'v2' }, { ...next, sessionId: 'other' }, view(5, ['A', 'B', 'N'], 'b'),
    view(4, ['A', 'B', 'N']), view(5, ['B', 'N']), view(5, ['B', 'N', 'M']), view(5, ['B', 'A', 'N', 'M']),
  ]) assert.equal(placedUnit(first, frame), undefined)
})

test('layout-only changes and document edits are distinguished in project and departure messages', () => {
  const controls = { dirty: false, layout: { dirty: false } }
  assert.equal(unsaved(controls), undefined)
  assert.equal(unsaved(controls, true), '布局未保存')
  assert.equal(unsaved({ dirty: true }), '有未保存修改')
  controls.layout.dirty = true
  assert.equal(unsaved(controls), '布局未保存')
  controls.dirty = true
  assert.equal(unsaved(controls), '工程和布局未保存')
})
