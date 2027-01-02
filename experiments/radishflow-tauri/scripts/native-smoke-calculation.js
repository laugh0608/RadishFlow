// Build the same SI inputs as the four-component fixture using fresh IDs.
// The driver checks the worker sequence and the saved inputs independently.
;(async () => {
  const stage = '__CASE__'
  const history = ['heater_history', 'heater_reopen', 'vapor_history', 'vapor_reopen'].includes(stage)
  const vapor = stage === 'vapor' || stage === 'vapor_history' || stage === 'vapor_reopen'
  const blankLayout = stage === 'blank_layout'
  const name = blankLayout ? '空白布局对照' : history ? (vapor ? 'DS1-P 气量分支' : 'DS1-L 负荷分支') :
    vapor ? 'DS1-O 气量反算' : stage === 'heater' ? 'DS1-K 加热器反算' : 'M07 自动计算'
  const entry = '.case-item[data-authoring=true][aria-label="' + name + '"]'
  const find = selector => document.querySelector(selector)
  const all = selector => [...document.querySelectorAll(selector)]
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const state = () => find('.studio[data-authoring=true][aria-busy=false]')?.dataset
  const idle = () => state()?.phase === 'idle' && state()
  const clean = () => idle()?.dirty === 'false' && idle().layoutDirty === 'false'
  const wait = async (what, check = () => find(what)) => {
    for (let i = 0; i < 200; i++) {
      const value = check()
      if (value) return value
      if (find('.connecting button')) break
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    const context = find('[role=alert], dialog[open], #tray, .card') ?? document.body
    throw Error(what + ' · ' + JSON.stringify(state()) + ' · ' + context.innerText.slice(0, 300))
  }
  const click = async selector => (await wait(selector + ':enabled')).click()
  const fill = (input, text) => {
    assert(!input.disabled && !input.readOnly, 'read-only ' + input.id)
    input.focus()
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, text)
    input.dispatchEvent(new Event('input', { bubbles: true }))
  }
  const device = kind => find('svg [data-unit-kind="' + kind + '"]')
  const id = kind => device(kind).dataset.pfdUnit
  const port = (kind, key) => device(kind).querySelector('[data-port="' + key + '"]')
  const stream = (kind, key = 'outlet') => port(kind, key).dataset.portStream
  const applies = () => idle() && find('#apply:disabled') && find('#discard-draft:disabled')

  async function select(kind) {
    const node = await wait(kind, () => idle() && device(kind))
    node.focus({ preventScroll: true })
    node.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    await wait('selected ' + kind, () => device(kind)?.getAttribute('aria-pressed') === 'true' &&
      (kind === 'feed' ? find('.feed-spec') : find('.equipment-spec')?.dataset.unitId === id(kind)))
  }

  async function edit(selector, text) {
    fill(await wait(selector + ':read-write'), text)
    await new Promise(resolve => requestAnimationFrame(resolve))
    await wait(selector + '=' + text, () => state() && find(selector)?.value === text && find('#discard-draft:enabled'))
  }

  async function connect(source, outlet, sink) {
    const choose = async (kind, key, selector) => {
      port(kind, key).dispatchEvent(new MouseEvent('click', { detail: 1, bubbles: true, cancelable: true }))
      await wait(kind + '/' + key, () => find(selector)?.value === JSON.stringify([id(kind), key]))
    }
    if (source === 'feed') {
      await click('#preflight')
      await click('#model-preflight [data-check-code][data-unit="' + id(source) + '"][data-port=outlet]')
      await wait('locate unbound port', () => find('#wire-source')?.value === JSON.stringify([id(source), outlet]))
    } else {
      await click('#wire-tool')
      await wait('#wire-panel')
      await choose(source, outlet, '#wire-source')
    }
    if (sink) await choose(sink, 'inlet', '#wire-sink')
    else await click('#wire-export')
    await click('#wire-preview')
    await click('#confirm-topology')
    await wait('connected ' + outlet, () => idle() && !find('#wire-panel, dialog') && stream(source, outlet))
    if (sink) assert(stream(source, outlet) === stream(sink, 'inlet'), 'incorrect target')
  }

  async function bind() {
    await click('#package')
    await click('#select')
    await wait('#confirm:enabled')
    assert(all('[data-component] input:checked').length === 4, 'missing package components')
    await click('#confirm')
    await wait('runtime binding', () => idle()?.packageBound === 'true' && !find('#confirm'))
    await click('#tray .dismiss')
    await wait('closed selection', () => !find('#tray'))
  }

  // Only classify interactions on the empty drawing. No deltas, pointer
  // coordinates, key values or editable fields are included in diagnostics.
  function watchBlank() {
    const events = new AbortController()
    let sequence = 0
    const report = event => {
      if (!event.target.closest?.('svg.process-diagram, .pfd-zoom') || find('[data-pfd-unit]')) return
      const origin = event.isTrusted ? 'trusted' : 'script'
      document.title = 'rf-smoke:canvas ' + (++sequence) + ' ' + origin + ' ' + event.type
    }
    for (const type of ['wheel', 'pointerdown', 'keydown', 'click']) {
      document.addEventListener(type, report, { capture: true, passive: true, signal: events.signal })
    }
    return () => events.abort()
  }

  async function createBlank() {
    await click('#new-case')
    fill(await wait('#case-name'), name)
    await click('#start-blank')
    await wait('#start-blank:checked')
    await click('#create-case')
    await wait('blank case', () => {
      if (idle()?.layoutDirty === 'true') {
        const svg = find('svg.process-diagram')
        throw Error('layout changed before first placement · ' + JSON.stringify({ ...idle(), zoom: svg?.dataset.zoom }))
      }
      return clean() && idle().mode === 'auto' && idle().preflight === 'missing'
    })
  }

  async function checkBlankLayout() {
    const stop = watchBlank()
    await createBlank()
    const svg = await wait('svg.process-diagram')
    const zoom = () => Number(svg.dataset.zoom)
    const untouched = () => clean() && zoom() === 1 && !idle().result && find('#undo:disabled') &&
      !find('[data-pfd-unit], [data-pfd-stream]') && idle().baseVersion === '0'
    await wait('initial fit', untouched)
    await new Promise(resolve => setTimeout(resolve, 1000))
    assert(untouched(), 'idle startup changed the empty canvas')
    const box = svg.getBoundingClientRect()
    function wheel(deltaY) {
      const event = new WheelEvent('wheel', {
        bubbles: true, cancelable: true, deltaMode: 0, deltaY,
        clientX: box.left + box.width / 2, clientY: box.top + box.height / 2,
      })
      assert(!svg.dispatchEvent(event), 'canvas did not handle wheel')
    }
    wheel(0)
    await new Promise(resolve => setTimeout(resolve, 250))
    assert(untouched(), 'zero wheel changed layout')
    wheel(-550)
    await wait('manual 300% only', () => idle()?.layoutDirty === 'true' && idle().dirty === 'false' && zoom() === 3)
    await click('.pfd-zoom [aria-label="适配全图"]')
    await wait('fit restored the original layout', untouched)
    stop()
    await click('#project')
    assert(find('#save:disabled'), 'fit left a pending save')
    await click('#close-case')
    await wait(entry)
    document.title = 'rf-smoke:close'
    await click('#discard')
  }

  async function build() {
    const stop = stage === 'vapor_history' || stage === 'compare' ? watchBlank() : undefined
    await createBlank()
    for (const [i, kind] of ['feed', 'heater', 'valve', 'flash_drum'].entries()) {
      await click('#add-unit')
      await click('[data-add-kind="' + kind + '"]')
      await wait('[data-model-preview="' + kind + '"]')
      const svg = find('svg.process-diagram')
      const box = svg.getBoundingClientRect()
      svg.dispatchEvent(new MouseEvent('click', {
        bubbles: true, cancelable: true, detail: 1,
        clientX: box.left + (i + 1) * box.width / 5, clientY: box.top + box.height / 2,
      }))
      await wait('placed ' + kind, () => idle() && device(kind))
      if (i === 0) stop?.()
    }
    await connect('feed', 'outlet', 'heater')
    await connect('heater', 'outlet', 'valve')
    await connect('valve', 'outlet', 'flash_drum')
    await connect('flash_drum', 'vapor')
    await connect('flash_drum', 'liquid')
    await bind()
    await select('feed')
    assert(find('#feed-composition-unit').value === 'mol%' && find('#feed-pressure-unit').value === 'MPa',
      'unexpected feed units')
    await edit('#spec-value', '330')
    await edit('#feed-pressure', '5')
    await edit('#feed-flow', '10')
    for (const [key, percent] of [['a', '22'], ['b', '18'], ['c', '25'], ['d', '35']]) {
      await edit('#feed-fraction-comp-' + key, percent)
    }
    await click('#apply')
    await wait('feed applied', applies)
    for (const kind of ['valve', 'flash_drum']) {
      await select(kind)
      if (kind === 'flash_drum') await click('[data-equipment-mode=adiabatic]')
      await edit('#equipment-pressure', '2 MPa')
      await click('#apply')
      await wait(kind + ' applied', applies)
      if (kind === 'valve') {
        assert(find('#effective-pressure').textContent === '2000000 Pa', 'incorrect applied valve pressure')
      } else {
        const unit = await wait('#equipment-pressure-unit:enabled')
        if (unit.value !== 'Pa') {
          unit.value = 'Pa'
          unit.dispatchEvent(new Event('change', { bubbles: true }))
        }
        await wait('applied flash pressure', () => applies() &&
          find('.equipment-spec').dataset.appliedMode === 'adiabatic' &&
          find('#equipment-pressure-unit').value === 'Pa' && Number(find('#equipment-pressure').value) === 2000000)
      }
    }
    assert(idle().preflight === 'missing' && idle().mode === 'auto' && !idle().result, 'missing heat specification')
    await locate('heater')
    await click('[data-equipment-mode=duty]')
    await edit('#equipment-duty', '35 kW')
    assert(idle().mode === 'auto' && !idle().result, 'draft launched a run')
    await click('#apply')
  }

  async function locate(kind, field) {
    await click('#preflight')
    await wait('#model-preflight')
    const dimensions = all('#model-preflight [data-check] dd')
    assert(dimensions.length === 4 && dimensions.every(item => item.textContent === '就绪'), 'wrong basis qualification')
    const issue = '#model-preflight [data-check-code][data-unit="' + id(kind) + '"]'
    await click(issue + (field ? '[data-field="' + field + '"]' : ''))
    await wait('located ' + kind, () => find('.equipment-spec')?.dataset.unitId === id(kind))
  }

  async function result(old, raised = false) {
    const accepted = await wait('accepted result', () => idle()?.result && idle().result !== old &&
      idle().mode === 'auto' && idle().preflight === 'ready' && idle().result)
    assert(find('#primary-action')?.textContent.includes('查看结果'), 'result action unavailable')
    await click('#primary-action')
    await wait('.stream-table [data-row] [data-column=totalMolarFlowMolS]')
    assert(all('.stream-table [data-row]').length === 5, 'wrong stream count')
    const read = (kind, key, column) => Number(find('[data-row="' + stream(kind, key) + '"] [data-column=' + column + ']').title)
    const gas = read('flash_drum', 'vapor', 'totalMolarFlowMolS')
    const liquid = read('flash_drum', 'liquid', 'totalMolarFlowMolS')
    assert(gas.toFixed(4) === (raised ? '5.0713' : '4.8785') && liquid.toFixed(4) === (raised ? '4.9287' : '5.1215')
      && Math.abs(gas + liquid - 10) < 1e-8, 'wrong outlet readings ' + gas + '/' + liquid)
    assert(read('feed', 'outlet', 'temperatureK') === 330 && read('valve', 'outlet', 'pressurePa') === 2000000,
      'unexpected temperature or pressure')
    await click('.stream-table button[aria-label=关闭流股表]')
    await wait('table closed', () => !find('.stream-table'))
    return accepted
  }

  async function resume(old, raised = false) {
    await wait('#resume-auto:enabled')
    assert(idle()?.mode === 'paused' && idle().preflight === 'ready' && !idle().result, 'implicit resume')
    await click('#resume-auto')
    return result(old, raised)
  }

  async function repair(previous) {
    await click('#status')
    await click('#pause-auto')
    await wait('paused with results', () => idle()?.mode === 'paused' && idle().result === previous)
    await click('#status')
    await click('#resume-auto')
    await wait('resume without input changes', () => idle()?.mode === 'auto' && idle().result === previous)
    await select('feed')
    await edit('#feed-pressure', '1.8')
    assert(idle().result === previous && idle().preflight === 'draft' && find('[data-applied-result]'),
      'draft lost or relabelled the accepted readings')
    await click('#apply')
    await wait('inherited pressure conflict', () => idle()?.preflight === 'conflict' && idle().mode === 'paused')
    assert(!idle().result && !find('#resume-auto:enabled'), 'conflict offered a result or resume')
    await locate('valve', 'pressure')
    assert(find('#equipment-pressure-error'), 'missing valve pressure error')
    await select('feed')
    await edit('#feed-pressure', '5')
    await click('#apply')
    const recovered = await resume(previous)
    await select('feed')
    await edit('#spec-value', '299')
    await click('#apply')
    await wait('Cp failure', () => idle()?.mode === 'paused' && !idle().result &&
      find('[role=alert]')?.textContent.includes('thermo.pr76.temperature_outside_cp_domain'))
    assert(!find('#resume-auto:enabled'), 'solver failure can retry before correction')
    await edit('#spec-value', '330')
    await click('#apply')
    return resume(recovered)
  }

  async function cancel(previous) {
    await select('heater')
    await edit('#equipment-duty', '39 kW')
    await click('#apply')
    await wait('.studio[data-phase=verifying]:not([data-result]) #cancel-run:enabled')
    assert(find('#wire-tool:disabled') && find('#undo:disabled'), 'verification allowed topology or undo')
    await click('#cancel-run')
    await wait('revoked', () => state()?.phase === 'draining' && state().mode === 'paused')
    assert(!state().result && !find('#resume-auto:enabled'), 'revoked reply retained authority')
    await edit('#equipment-duty', '40 kW')
    await click('#apply')
    return resume(previous, true)
  }

  async function checkTarget() {
    const inputs = vapor ? [['target', '18 kmol/h'], ['lower', '35 kW'], ['upper', '40000 W']] :
      [['target', '357 K'], ['lower', '0 W'], ['upper', '50 kW']]
    for (const [field, value] of inputs) {
      const input = await wait('#heater-' + field + ':read-write')
      fill(input, value)
      await new Promise(resolve => requestAnimationFrame(resolve))
      assert(input.value === value, 'lost ' + field)
    }
    await click('#heater-check')
  }

  async function heaterTask() {
    const deviceKind = vapor ? 'flash_drum' : 'heater'
    const entryId = vapor ? '#vapor' : '#heater'
    const saved = JSON.parse(sessionStorage.getItem('rf-heater'))
    if (saved) {
      const now = await wait('reattached authoring case', () => idle() && idle().view !== saved.view && idle())
      assert(now.session === saved.session && now.result === saved.result && now.mode === 'auto' &&
        now.dirty === 'true' && now.packageBound === 'true', 'reconnect replaced the formal working case')
      assert(!find('#heater-task, #heater-adopt, dialog[open]'), 'stale design task after reconnect')
      document.title = 'rf-smoke:reconnected'
      await select(deviceKind)
      await click(entryId + '-design')
      await wait('#heater-task')
      assert(find('#heater-target')?.value === '' && !find('#heater-observed, #heater-adopt:enabled'),
        'reopened task reused prior observation or preview')
      await click('#heater-close')
      await wait('closed fresh task', () => idle() && !find('#heater-task'))
      document.title = 'rf-smoke:close'
      await click('#discard')
      return
    }

    await build()
    const first = await result()
    await select(deviceKind)
    await click(entryId + '-design')
    const dialog = await wait('dialog#heater-task[open]')
    const key = (node, key, shiftKey = false) => node.dispatchEvent(
      new KeyboardEvent('keydown', { key, shiftKey, bubbles: true, cancelable: true }))
    const fields = dialog.querySelectorAll(
      'input:enabled, textarea:enabled, select:enabled, summary, button:enabled:not([tabindex="-1"]), [tabindex="0"]:not(:disabled)')
    assert(fields.length >= 3, 'missing keyboard controls')
    fields[0].focus()
    assert(!key(fields[0], 'Tab', true) && document.activeElement === fields[fields.length - 1],
      'Shift+Tab escaped the dialog')
    assert(!key(document.activeElement, 'Tab') && document.activeElement === fields[0], 'Tab escaped the dialog')
    await checkTarget()
    await click('#heater-trial')
    await wait('trial in progress', () => state()?.phase === 'solving' && find('#heater-cancel:enabled'))
    assert(state().result === first && state().mode === 'paused', 'trial replaced formal result or did not pause')
    await click('#heater-cancel')
    await wait('first trial collected', () => idle()?.mode === 'paused' && idle().result === first)
    assert(!find('#heater-preview:enabled, #heater-adopt:enabled'), 'cancelled trial produced a candidate')
    await click('#heater-trial')
    if (vapor) {
      await wait('bounded search', () => idle()?.result === first && find('#heater-preview:enabled'))
      assert(Math.abs(parseFloat(find('.heater-watts').textContent) - 38160.353089) < 0.001, 'wrong vapor duty')
    }
    await click('#heater-preview')
    const dismiss = await wait('#heater-dismiss:focus')
    assert(idle()?.result === first, 'preview changed the formal result')
    // A synthetic keydown cannot trigger WebKit's built-in Escape default.
    // Deliver the same native cancel event that the modal receives on Escape.
    dismiss.closest('dialog').dispatchEvent(new Event('cancel', { cancelable: true }))
    await wait('dismissed preview', () => idle()?.result === first && !find('#heater-dismiss'))
    await click('#heater-preview')
    await wait('#heater-dismiss:focus')
    await click('#heater-adopt')
    await wait('adopted without solving', () => idle()?.mode === 'paused' && !idle().result &&
      find('#heater-forward:enabled'))
    assert(!find('#heater-adopt:enabled'), 'candidate available twice')
    await click('#heater-forward')
    const fresh = await wait('fresh formal result at target', () => idle()?.mode === 'paused' &&
      idle().result && idle().result !== first && find('#heater-verdict[data-met=true]') && idle().result)
    await click('#heater-close')
    await wait('closed task', () => idle() && !find('#heater-task'))
    await click('#status')
    await click('#resume-auto')
    await wait('explicit resume', () => idle()?.mode === 'auto' && idle().result === fresh)
    await select(deviceKind)
    const tab = await wait('#card-tab-0')
    tab.focus()
    key(tab, 'ArrowRight')
    await wait('#card-tab-1[aria-selected=true]:focus')
    await click(entryId + '-from-result')
    const observed = await wait('#heater-observed')
    const match = vapor ? Math.abs(Number(observed.dataset.flowMolS) - 5) <= 1e-8 :
      Math.abs(Number(observed.dataset.temperatureK) - 357) <= 1e-4
    assert(match && find('#heater-target')?.value === '',
      'observation lost or silently used as a target')
    const { view, session } = await wait('result draft', idle)
    sessionStorage.setItem('rf-heater', JSON.stringify({ view, session, result: fresh }))
    location.reload()
  }

  async function heaterHistory() {
    const at = (number, count) => clean() && !find('dialog[open]') && idle().caseSchema === '7' &&
      Number(idle().baseVersion) === number && Number(idle().versionCount) === count
    async function freeze(number, label) {
      const { result, session } = idle()
      await click('#project')
      await click('#save-version')
      fill(await wait('#version-name:read-write'), label)
      await wait('version name', () => idle() && find('#version-name')?.value === label)
      if (number === 1) {
        assert(idle().caseSchema === '5' && find('#confirm-version:disabled'), 'upgrade consent not required')
        await click('#upgrade-model-version')
      } else assert(!find('#upgrade-model-version'), 'unexpected second upgrade')
      await click('#confirm-version')
      await wait('frozen V' + number, () => at(number, number + 1))
      assert(result && idle().result === result && idle().session === session, 'freeze replaced current result')
    }

    async function readings(label, candidate = null) {
      const accepted = idle().result
      assert(accepted && !find('#heater-task'), label + ' missing formal readings')
      await click('#primary-action')
      await wait('.stream-table [data-row] [data-column=totalMolarFlowMolS]')
      const rows = all('.stream-table [data-row]').map(row => {
        const values = ['temperatureK', 'pressurePa', 'totalMolarFlowMolS', 'overallMolarEnthalpyJPerMol']
          .map(key => Number(row.querySelector('[data-column=' + key + ']').getAttribute('title') ?? NaN))
        assert(values.every(Number.isFinite), 'missing stream property')
        return [row.dataset.row, values]
      })
      const byId = new Map(rows)
      assert(byId.size === 5 && rows.length === 5, 'wrong number of formal streams')
      const [actual, pressure, flow] = byId.get(stream('heater'))
      const gas = byId.get(stream('flash_drum', 'vapor'))[2]
      const liquid = byId.get(stream('flash_drum', 'liquid'))[2]
      const manual = ['manual', 'undone', 'baseline'].includes(label)
      const sibling = label === 'sibling'
      const kelvin = manual ? 354.382482 : sibling ? 357.577817 : 357
      const atTarget = vapor && !manual && !sibling ? Math.abs(gas - 5) <= 1e-8 :
        Math.abs(actual - kelvin) <= 1e-4
      assert(atTarget && pressure === 5000000 && flow === 10 && Math.abs(gas + liquid - flow) < 1e-8,
        'wrong formal state ' + label)
      document.title = 'rf-smoke:heater ' + JSON.stringify({ label, candidate, result: accepted, rows })
      await click('.stream-table button[aria-label=关闭流股表]')
      await wait('table closed', () => !find('.stream-table') && idle()?.result === accepted)
      return accepted
    }

    async function restart(prior, rebind = false) {
      if (rebind) {
        assert(idle().reviewing === 'true' && idle().packageBound === 'false' && !idle().result &&
          idle().mode === 'paused' && find('#undo:disabled') && !find('#resume-auto:enabled, #heater-task'),
        'reused binding, task, history or result')
        await bind()
      }
      await wait('explicit resume available', () => idle()?.mode === 'paused' && idle().packageBound === 'true' &&
        !idle().result && idle().preflight === 'ready' && find('#resume-auto:enabled'))
      await click('#resume-auto')
      await wait('fresh formal result', () => idle()?.mode === 'auto' && idle().result && idle().result !== prior)
      if (rebind) assert(clean(), 'rebind changed saved inputs')
    }

    async function branch(number, count, currentWatts) {
      const { session, result } = idle()
      await click('#project')
      await click('#version-history')
      const button = '.version-tree button[data-version="' + number + '"]'
      await wait('history ready', () => idle() && find(button))
      await click(button)
      const row = await wait('one changed heater', () => {
        const changed = all('.version-diff tbody tr.changed')
        return idle() && find(button + '[aria-pressed=true]') && changed.length === 1 && changed[0]
      })
      const before = Number(row.cells[1].textContent.replace(/ W$/, ''))
      const after = Number(row.cells[2].textContent.replace(/ W$/, ''))
      const adopted = w => w > 35000 && w < 40000 && !Number.isInteger(w)
      assert(row.dataset.unitId === id('heater') && (number === 1 ? before === 35000 : adopted(before)) &&
        (currentWatts === null ? adopted(after) : after === currentWatts) && idle().result === result,
      'version difference not limited to the selected duty')
      await click('#continue-version')
      await click('#confirm-continue')
      await wait('continue V' + number, () => at(number, count) && idle().session !== session)
      await restart(result, true)
    }

    if (stage === 'heater_history' || stage === 'vapor_history') {
      await build()
      const original = await result()
      await freeze(1, '手动 35 kW')
      await readings('manual')
      await select(vapor ? 'flash_drum' : 'heater')
      await click(vapor ? '#vapor-design' : '#heater-design')
      await checkTarget()
      await click('#heater-trial')
      await wait('trial ready', () => idle()?.result === original && find('#heater-preview:enabled'))
      await click('#heater-preview')
      await wait('#heater-dismiss:focus')
      const candidate = Number(find('.heater-watts').textContent.replace(/ W$/, ''))
      assert(idle().result === original && candidate > 35000 && candidate < 40000 && !Number.isInteger(candidate),
        'trial changed formal result or rounded its duty')
      await click('#heater-adopt')
      await wait('held adopted plan', () => idle()?.mode === 'paused' && !idle().result && find('#heater-forward:enabled'))
      await click('#heater-forward')
      await wait('verified forward', () => idle()?.mode === 'paused' && idle().result && idle().result !== original &&
        find('#heater-verdict[data-met=true]'))
      await click('#heater-close')
      await wait('closed task', () => idle() && !find('#heater-task'))
      const adopted = await readings('adopted', candidate)
      await click('#project')
      await click('#save')
      await wait('ordinary save leaves base and result', () => at(1, 2) && idle().result === adopted)
      await click('#undo')
      await wait('one undo', () => idle()?.dirty === 'true' && find('#redo:enabled'))
      await restart(adopted)
      const undone = await readings('undone')
      await click('#status')
      await click('#pause-auto')
      await wait('pause before redo', () => idle()?.mode === 'paused' && idle().result === undone)
      await click('#redo')
      await restart(undone)
      await readings('redone')
      await freeze(2, vapor ? '气量反算' : '反算 357 K')
    } else {
      await click(entry)
      await wait('selected saved case', () => find('#case-title')?.textContent === name)
      await click('.case-preview[data-authoring=true] #open-case')
      await wait('cold V2', () => at(2, 3) && device('heater'))
      await restart(undefined, true)
      await readings('cold')
      await branch(1, 3, null)
      const baseline = await readings('baseline')
      await select('heater')
      await edit('#equipment-duty', '40 kW')
      await click('#apply')
      await wait('manual branch', () => idle()?.result && idle().result !== baseline && idle().dirty === 'true')
      await readings('sibling')
      await freeze(3, '手动 40 kW')
      await branch(2, 4, 40000)
      await readings('returned')
    }
    assert(clean(), 'unsaved case on exit')
    await click('#project')
    await click('#close-case')
    await wait(entry)
    document.title = 'rf-smoke:close'
    await click('#discard')
  }

  async function variables() {
    const open = async () => {
      await click('#tree')
      await click('#browse-variables')
      await wait('#finder[aria-label="搜索变量"]:focus')
    }
    const key = value => find('#finder').dispatchEvent(
      new KeyboardEvent('keydown', { key: value, bubbles: true, cancelable: true }))
    await build()
    const first = await result()
    const liquid = stream('flash_drum', 'liquid')
    const row = (object, field) => '#variables [data-object="' + object + '"][data-field="' + field + '"]'
    await open()
    fill(find('#finder'), '进料 绝压')
    await wait('find feed pressure', () => all('#variables button').length === 1)
    key('ArrowDown')
    await wait(row(id('feed'), 'feed-pressure') + '[aria-selected=true]')
    key('Enter')
    await wait('#feed-pressure:focus')
    await open()
    await click('.variable-filter button')
    await wait('only selected feed', () => all('#variables button').length === 7 &&
      all('#variables button').every(el => el.dataset.object === id('feed')))
    await click('.variable-filter button')
    await click(row(id('heater'), 'heatDutyW'))
    await wait('#balance-heatDutyW:focus')
    assert(find('#balance-heatDutyW').textContent === '35000.000000', 'actual duty')
    await open()
    await click(row(liquid, 'totalMolarFlowMolS'))
    await wait('[data-row="' + liquid + '"] [data-column=totalMolarFlowMolS]:focus')
    await click('.stream-table button[aria-label=关闭流股表]')
    assert(idle().result === first, 'navigation changed the result')
    await click('#status')
    await click('#pause-auto')
    await wait('paused', () => idle()?.mode === 'paused')
    await open()
    const duty = row(id('heater'), 'equipment-duty')
    await click(duty)
    await wait('#equipment-duty:focus')
    await edit('#equipment-duty', '180 kW')
    await open()
    assert(find(duty).textContent.includes('35000.000000') && find('.variable-origin').textContent.includes('不含草稿'),
      'draft leaked into applied duty')
    await click(duty)
    await click('#apply')
    await wait('withdrawn', () => idle()?.mode === 'paused' && !idle().result && !find('#discard-draft:enabled'))
    await open()
    const fraction = row(liquid, 'component:comp-a')
    assert(find(fraction).textContent.includes('暂无当前结果') && !find(fraction).textContent.includes('无定义'),
      'withdrawn result was mistaken for an empty product')
    await click('#tree')
    await click('#status')
    await click('#resume-auto')
    await wait('single phase run', () => idle()?.result && idle().result !== first)
    await open()
    assert(find(fraction).textContent.includes('零流量，组成无定义'), 'fallback composition exposed')
    await click(fraction)
    const cell = await wait('[data-row="' + liquid + '"] [data-column="component:comp-a"]:focus')
    const line = cell.closest('tr')
    assert(cell.textContent === '—' && line.querySelector('[data-column=total]').textContent.includes('无定义'),
      'placeholder composition or total')
    cell.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    await wait('located outlet', () => !find('.stream-table') && find('[data-pfd-stream="' + liquid + '"][aria-pressed=true]'))
    await click('.quick button:first-child')
    await click('#card-tab-1')
    await wait('empty outlet card', () => find('.phase-table')?.textContent.includes('零流量，组成无定义'))

    // Scale feed and duty together while paused. No intermediate state is run.
    await click('#status')
    await click('#pause-auto')
    await wait('pause before scaling', () => idle()?.mode === 'paused')
    await select('heater')
    await edit('#equipment-duty', '0.035 W')
    await click('#apply')
    await wait('scaled duty', applies)
    await select('feed')
    await edit('#feed-flow', '0.00001')
    await click('#apply')
    await wait('scaled flow', applies)
    await click('#status')
    await click('#resume-auto')
    await wait('scaled result', () => idle()?.mode === 'auto' && idle().result)
    await click('#tree')
    const input = stream('feed')
    const item = await wait('#results [data-object="' + input + '"] small')
    assert(item.textContent === '1.000e-5 mol/s', 'rounded small flow ' + item.textContent)
    await click('#browse-variables')
    await click(row(input, 'totalMolarFlowMolS'))
    const tiny = await wait('[data-row="' + input + '"] [data-column=totalMolarFlowMolS]:focus')
    assert(tiny.textContent === '0.000010' && Number(tiny.title) === 1e-5, 'lost small flow')
    document.title = 'rf-smoke:close'
    await click('#discard')
  }

  async function compare() {
    await build()
    const first = await result()
    const gas = stream('flash_drum', 'vapor')
    const liquid = stream('flash_drum', 'liquid')
    const feed = stream('feed')
    const current = (a, b) => find('#compare-reference')?.value === a && find('#compare-other')?.value === b
    const cells = key => all('[data-property="' + key + '"] td')
    const flows = () => cells('totalMolarFlowMolS').map(td => Number(td.title))
    const closeTable = async () => {
      await click('.stream-table button[aria-label=关闭流股表]')
      await wait('closed', () => !find('.stream-table'))
    }
    await click('#show-streams')
    await click('#compare-streams')
    const picker = await wait('#compare-reference:focus')
    assert(current(gas, liquid) && picker.options.length === 5 &&
      [...picker.options].find(o => o.value === liquid)?.disabled, 'physical outlets or duplicate selection')
    const [x, y, delta] = flows()
    assert(x.toFixed(4) === '4.8785' && y.toFixed(4) === '5.1215' && delta === y - x, 'outlet delta')
    await click('#swap-streams')
    await wait('swapped', () => current(liquid, gas) && flows()[2] === -delta)
    picker.value = feed
    picker.dispatchEvent(new Event('change', { bubbles: true }))
    await wait('compare feed', () => current(feed, gas) && flows()[0] === 10 && flows()[2] === x - 10)
    await click('.stream-table button[title=收起]')
    const box = await wait('.stream-table.bottom .pair-table .grid-scroll')
    assert(box.clientHeight > 45 && box.scrollHeight > box.clientHeight, 'no room for comparison')
    box.scrollTop = 112
    const top = box.scrollTop
    assert(top > 0, 'no scrolling')
    for (const [side, id] of [['reference', feed], ['other', gas]]) {
      await click('#locate-' + side)
      const selected = await wait('[data-pfd-stream="' + id + '"][aria-pressed=true]')
      assert(!find('.stream-table'), 'table still covers diagram')
      if (side === 'reference') await click('#back-to-table')
      else selected.dispatchEvent(new KeyboardEvent('keydown', { key: 'r', bubbles: true, cancelable: true }))
      await wait('#locate-' + side + ':focus')
      assert(current(feed, gas) && find('.stream-table.bottom .pair-table .grid-scroll')?.scrollTop === top,
        'lost the pair or scroll position')
    }
    await closeTable()
    assert(idle().result === first, 'comparison changed the accepted result')
    await click('#status')
    await click('#pause-auto')
    await wait('paused', () => idle()?.mode === 'paused')
    await select('heater')
    await edit('#equipment-duty', '180 kW')
    await click('#apply')
    await wait('withdrawn', () => idle()?.mode === 'paused' && !idle().result && !find('#discard-draft:enabled'))
    await click('#show-streams')
    await wait('#compare-streams:disabled')
    assert(find('.pair-blocked')?.textContent.includes('当前结果') && !find('.pair-table'), 'old comparison available')
    await closeTable()
    await click('#status')
    await click('#resume-auto')
    await wait('single phase', () => idle()?.result && idle().result !== first)
    await click('#show-streams')
    await click('#compare-streams')
    await wait('new pair', () => current(gas, liquid))
    const [v, l, d] = flows()
    assert(Math.abs(v - 10) < 1e-8 && l === 0 && d === -v, 'lost zero flow')
    assert(find('.pair-controls').textContent.includes('零流量，组成无定义'), 'missing empty stream explanation')
    for (const key of ['component:comp-a', 'overallMolarEnthalpyJPerMol', 'liquid:fraction']) {
      const row = cells(key)
      assert(row.length === 3 && row[1].textContent === '—' && row[2].textContent === '—', 'placeholder in ' + key)
    }
    await click('#status')
    await click('#pause-auto')
    await wait('paused in comparison', () => idle()?.mode === 'paused' && current(gas, liquid))
    await click('#undo')
    await wait('live comparison withdrawn', () => idle()?.mode === 'paused' && !idle().result &&
      find('#redo:enabled') && find('#compare-streams:disabled') && !find('.pair-table'))
    assert(find('.nav-notice')?.textContent.includes('已清除双股对照') && !find('#back-to-table'), 'stale comparison')
    document.title = 'rf-smoke:close'
    await click('#discard')
  }

  if (stage === 'compare') return compare()
  if (stage === 'variables') return variables()
  if (blankLayout) return checkBlankLayout()
  if (history) return heaterHistory()
  if (stage === 'heater' || vapor) return heaterTask()
  if (stage === 'calculation') {
    await build()
    const first = await result()
    const recovered = await repair(first)
    const latest = await cancel(recovered)
    await click('#project')
    assert(find('#save-version:enabled') && find('#version-history:enabled') &&
      !find('#preview-export, #preview-fork'), 'model history or delivery boundary changed')
    await click('#save')
    await click('#confirm-upgrade')
    await wait('saved current result', () => clean() && idle().caseSchema === '6' && idle().result === latest)
  } else {
    await click(entry)
    await wait('selected case', () => find('#case-title')?.textContent === name)
    await click('.case-preview[data-authoring=true] #open-case')
    await wait('reopened model', () => clean() && idle().reviewing === 'true')
    assert(idle().mode === 'paused' && idle().packageBound === 'false' && !idle().result &&
      !find('#resume-auto:enabled'), 'automatic rebind or solve')
    await bind()
    await resume(undefined, true)
    assert(clean(), 'rebind or calculation changed the saved model')
  }
  await click('#project')
  await click('#close-case')
  await wait(entry)
  document.title = 'rf-smoke:close'
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error __CASE__ ' + error })
