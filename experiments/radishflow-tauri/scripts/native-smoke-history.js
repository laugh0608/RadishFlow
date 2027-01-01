// M08 starts with the exact v6 case produced by the previous two launches.
// Only the UI selects the branch. The driver checks the files after exit.
;(async () => {
  const reopen = '__CASE__' === 'history_reopen'
  const name = 'M07 自动计算'
  const entry = '.case-item[data-authoring=true][aria-label="' + name + '"]'
  const find = selector => document.querySelector(selector)
  const all = selector => [...document.querySelectorAll(selector)]
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const state = () => find('.studio[data-authoring=true]')?.dataset
  const idle = () => find('.studio[data-authoring=true][aria-busy=false][data-phase=idle]')?.dataset
  const clean = () => idle()?.dirty === 'false' && idle().layoutDirty === 'false'
  const heater = () => find('svg [data-unit-kind=heater]')
  const atVersion = (base, count) => Number(idle()?.baseVersion) === base && Number(idle().versionCount) === count
  const at = (base, count) => clean() && atVersion(base, count) && !find('dialog[open]')
  const wait = async (what, check = () => find(what)) => {
    for (let i = 0; i < 200; i++) {
      const value = check()
      if (value) return value
      if (find('.connecting button')) break
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    const context = find('[role=alert], dialog[open], .equipment-spec') ?? document.body
    throw Error(what + ' · ' + JSON.stringify(state()) + ' · ' + context.innerText.slice(0, 350))
  }
  const click = async selector => (await wait(selector + ':enabled')).click()
  const key = (node, key) => {
    node.focus({ preventScroll: true })
    node.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
  }
  const fill = async (selector, text) => {
    const el = await wait(selector + ':read-write')
    el.focus()
    Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), 'value').set.call(el, text)
    el.dispatchEvent(new Event('input', { bubbles: true }))
    await new Promise(resolve => requestAnimationFrame(resolve))
    await wait(selector + '=' + text, () => idle() && find(selector)?.value === text)
  }

  async function rebind(expectedGas) {
    assert(idle().mode === 'paused' && idle().reviewing === 'true' && idle().packageBound === 'false' &&
      !idle().result && find('#undo:disabled') && !find('#resume-auto:enabled'), 'reused prior session')
    await click('#package')
    await click('#select')
    await wait('#confirm:enabled')
    assert(all('[data-component] input:checked').length === 4, 'wrong package declaration')
    await click('#confirm')
    await wait('binding', () => clean() && idle().packageBound === 'true' && !find('#confirm'))
    await click('#tray .dismiss')
    await wait('ready to resume', () => !find('#tray') && idle() && find('#resume-auto:enabled'))
    assert(idle().mode === 'paused' && !idle().result && idle().preflight === 'ready', 'implicit resume')
    await click('#resume-auto')
    await wait('recomputed', () => clean() && idle().result && idle().mode === 'auto')
    await click('#primary-action')
    const vapor = find('svg [data-unit-kind=flash_drum] [data-port=vapor]').dataset.portStream
    const cell = await wait('.stream-table [data-row="' + vapor + '"] [data-column=totalMolarFlowMolS]')
    assert(Number(cell.title).toFixed(4) === expectedGas, 'wrong version outlet ' + cell.title)
    await click('.stream-table button[aria-label=关闭流股表]')
    await wait('table closed', () => !find('.stream-table') && idle())
  }

  async function freeze(number, label) {
    const { result, session } = idle()
    await click('#project')
    await click('#save-version')
    await fill('#version-name', label)
    await fill('#version-note', 'M08 V' + number)
    if (number === 1) {
      assert(find('#confirm-version:disabled'), 'first freeze did not require consent')
      await click('#upgrade-model-version')
    } else assert(!find('#upgrade-model-version'), 'unexpected second upgrade')
    await click('#confirm-version')
    await wait('freeze V' + number, () => at(number, number + 1) && idle().caseSchema === '7')
    assert(result && idle().result === result && idle().session === session, 'freeze changed active computation')
  }

  async function heat(kw) {
    const prior = idle().result
    key(heater(), 'Enter')
    await wait('heater card', () => idle() && find('.equipment-spec')?.dataset.unitId === heater().dataset.pfdUnit)
    await fill('#equipment-duty', kw + ' kW')
    await wait('#discard-draft:enabled')
    assert(prior && idle().result === prior, 'draft replaced the applied result')
    await click('#apply')
    await wait('new result for ' + kw, () => idle()?.result && idle().result !== prior && idle().dirty === 'true')
  }

  async function preview(number) {
    await click('#project')
    await click('#version-history')
    const selector = '.version-tree button[data-version="' + number + '"]'
    await wait('history ready', () => idle() && find(selector))
    await click(selector)
    await wait('selected V' + number, () => idle() && find(selector + '[aria-pressed=true]'))
    assert(!find('#preview-export, #preview-fork'), 'delivery from model version')
  }

  async function compare(target, watts) {
    const selector = '.version-compare button[data-version="' + target + '"]'
    await click(selector)
    await wait('V1 vs ' + target, () => {
      const rows = all('.version-diff tbody tr.changed')
      return idle() && find(selector + '[aria-pressed=true]') && rows.length === 1 &&
        rows[0].dataset.unitId === heater().dataset.pfdUnit &&
        rows[0].cells[1].textContent === '40000 W' && rows[0].cells[2].textContent === watts + ' W'
    })
  }

  async function switchTo(number, count) {
    const previous = idle().session
    await click('#continue-version')
    await click('#confirm-continue')
    await wait('switch to V' + number, () => at(number, count) && idle().session !== previous)
  }

  await click(entry)
  await wait('model selected', () => find('#case-title')?.textContent === name)
  await click('.case-preview[data-authoring=true] #open-case')
  await wait('loaded saved baseline', () => (reopen ? at(2, 6) : at(0, 1)) && heater())
  assert(idle().caseSchema === (reopen ? '7' : '6'), 'wrong manifest profile')
  await rebind(reopen ? '4.8785' : '5.0713')
  if (reopen) {
    const result = idle().result
    await click('#project')
    await click('#version-history')
    key(await wait('V2 baseline', () => idle() && find('.version-tree [data-version="2"][aria-pressed=true]')), 'ArrowUp')
    await wait('keyboard history selection', () => idle() && find('.version-tree [data-version="1"][aria-pressed=true]'))
    await compare(2, 35000)
    await click('.version-diff tr.changed th button')
    await wait('jump to current heater', () => at(2, 6) && heater()?.getAttribute('aria-pressed') === 'true')
    assert(idle().result === result, 'history preview changed result')
  } else {
    await freeze(1, '基准负荷')
    const x = Number(heater().dataset.x)
    key(heater(), 'ArrowRight')
    await wait('moved heater', () => idle()?.layoutDirty === 'true' && Number(heater().dataset.x) === x + 1)
    assert(idle().dirty === 'false', 'movement changed the project')
    await heat(35)
    await freeze(2, '降低负荷')

    await heat(42)
    await click('#project')
    await click('#save')
    await wait('ordinary save without version', () => at(2, 3))
    await heat(43)
    const { session, result } = idle()
    await preview(1)
    await compare('current', 43000)
    await compare('saved', 42000)
    await compare(2, 35000)
    await click('#continue-version')
    await wait('#confirm-continue:enabled')
    const kept = all('.version-kept').map(row => row.textContent)
    assert(kept.length === 2 && kept[0].includes('V3') && kept[1].includes('V4') &&
      find('#discard-continue:enabled'), 'missing saved or applied input protection')
    await click('#cancel-continue')
    await click('#close-model-history')
    await wait('returned to editor', () => idle() && !find('dialog[open]'))
    assert(idle().result === result && idle().session === session && idle().dirty === 'true' &&
      atVersion(2, 3), 'cancel changed the work or result')
    await preview(1)
    await switchTo(1, 5)
    assert(Number(heater().dataset.x) === x, 'wrong V1 layout')
    await rebind('5.0713')
    await heat(45)
    await freeze(5, '从基准继续')
    await preview(2)
    await switchTo(2, 6)
    assert(Number(heater().dataset.x) === x + 1 && !idle().result && idle().packageBound === 'false' &&
      idle().mode === 'paused', 'branch switch retained a result, binding or layout')
  }
  await click('#project')
  await click('#close-case')
  await wait(entry)
  document.title = 'rf-smoke:close'
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error __CASE__ ' + error })
