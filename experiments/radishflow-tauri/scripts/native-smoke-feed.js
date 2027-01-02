// Debug-only managed case. Exercise real WebView events, Rust validation,
// scheduling and persistence without touching the normal case library.
;(async () => {
  const find = selector => document.querySelector(selector)
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const wait = async (what, check = () => find(what)) => {
    for (let i = 0; i < 200; ++i) {
      const value = check()
      if (value) return value
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    throw Error(what + ' · ' + (find('[role=alert]') ?? document.body).innerText.slice(0, 220))
  }
  const click = async selector => (await wait(selector + ':enabled')).click()
  const key = (input, key) => input.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
  const fill = (selector, value) => {
    const input = find(selector)
    assert(input && !input.readOnly, 'editable ' + selector)
    input.focus()
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, value)
    input.dispatchEvent(new Event('input', { bubbles: true }))
    return input
  }
  const idle = () => find('.studio[aria-busy=false][data-phase=idle]')
  const result = () => idle()?.dataset.result
  const updated = previous => wait('fresh result', () => result() && previous !== result() && result())
  const feed = async () => {
    const owner = await wait('[data-field=feedTemperature]')
    assert(owner.dataset.pfdUnit === 'u-feed', 'feed identity')
    key(owner, 'Enter')
    await wait('.feed-spec')
    assert(owner.getAttribute('aria-pressed') === 'true', 'wrong active feed')
  }
  const a = '[data-component-id=comp-a] input'
  const b = '[data-component-id=comp-b] input'
  const check = (t, p, f, x, y) => {
    const actual = ['#spec-value', '#feed-pressure', '#feed-flow', a, b].map(id => find(id)?.value)
    assert(actual.join() === [t, p, f, x, y].join(), 'unexpected inputs ' + actual)
  }
  const modify = () => {
    key(fill('#spec-value', '331'), 'Enter')
    assert(document.activeElement === find('#feed-pressure'), 'Enter moves to pressure')
    fill('#feed-pressure', '4.8')
    fill('#feed-flow', '11')
    fill(a, '23')
    fill(b, '17')
    assert(!find('#apply:enabled'), 'unreviewed input reached Apply')
  }

  // Exercise the WebView paste handler without accessing the OS clipboard.
  function paste(selector, text) {
    const input = find(selector)
    input.focus()
    const event = new Event('paste', { bubbles: true, cancelable: true })
    Object.defineProperty(event, 'clipboardData', {
      value: { getData: type => type === 'text/plain' ? text : '' },
    })
    assert(!input.dispatchEvent(event), 'multi-cell paste must prevent native insertion')
  }

  async function previewAndRevert(first) {
    paste('#feed-flow', '10\t11')
    assert(!find('#paste-input') && find('#feed-flow').value === '10', 'flow accepted a table')
    paste(b, '17\r\n26\r\n')
    await wait('#paste-accept:enabled')
    assert(find('[data-source-row="2"][data-source-column="1"] span').textContent === '26', 'vertical anchor')
    assert(first === result() && !find('#apply:enabled'), 'preview changed case')
    await click('#paste-accept')
    await wait('#revert-paste:enabled')
    check(330, 5, 10, 22, 17)
    fill('#feed-flow', '11')
    await click('#revert-paste')
    await wait('restored prior recipe', () => idle() && !find('#revert-paste'))
    check(330, 5, 11, 22, 18)
    await click('#discard-draft')
    await wait('clean after revert', () => idle() && find('#feed-flow').value === '10')
    await click('#paste-feed')
    await wait('#paste-input')
    paste('#paste-input', '0.23\t0.17\t0.25\t0.35')
    await wait('#paste-preview td[aria-invalid=true]')
    assert(!find('#paste-accept:enabled'), 'unit guessed')
    const source = find('#paste-source-unit')
    source.value = 'mol/mol'
    source.dispatchEvent(new Event('change', { bubbles: true }))
    await wait('#paste-accept:enabled')
    assert(find('#feed-composition-unit').value === 'mol%', 'source changed the draft unit')
    await click('#paste-cancel')
    await wait('cancelled preview', () => idle() && !find('#paste-input'))
    assert(first === result() && !find('#apply:enabled'), 'cancel failed')
  }

  async function selectRecipe(previous) {
    const rows = Array.from({ length: 64 }, (_, i) =>
      [(200 + i) / 10, (200 - i) / 10, 25, 35].join('\t')).join('\r\n')
    paste(a, rows.slice(0, -2) + 'bad')
    await wait('td[data-source-row="64"][data-source-column="4"] .paste-error')
    assert(!find('#paste-accept:enabled') && !find('#paste-preview input:enabled'), 'invalid batch selectable')
    await click('#paste-status button')
    paste('#paste-input', rows)
    await wait('#paste-preview input:enabled')
    assert(document.querySelectorAll('#paste-preview tbody tr').length === 64, 'missing recipes')
    assert(!find('#paste-preview input:checked') && !find('#paste-accept:enabled'), 'implicit row choice')
    const dialog = find('dialog.composition-paste')
    assert(dialog.scrollWidth <= dialog.clientWidth && find('#paste-accept').getBoundingClientRect().bottom <= innerHeight,
      'paste preview overflow at minimum size')
    await click('#paste-preview input[value="30"]')
    await click('#paste-accept')
    await wait('#revert-paste:enabled')
    check(331, 4.8, 11, 23, 17)
    assert(previous === result(), 'fill changed accepted readings')
  }

  await click('#new-case')
  await wait('#case-name')
  fill('#case-name', 'F-101 校验')
  await click('#create-case')
  await click('#package')
  await click('#select')
  await click('#confirm')
  const first = await updated()
  await click('#tray .dismiss')
  await feed()
  check(330, 5, 10, 22, 18)
  const panel = find('.feed-spec')
  assert(panel.scrollWidth <= panel.clientWidth && find('#apply').getBoundingClientRect().bottom <= innerHeight,
    'feed editor overflow at minimum window size')
  await previewAndRevert(first)
  fill(a, '23')
  await wait('invalid composition', () => idle() && find('#feed-total .feed-error'))
  assert(!find('#apply:enabled') && first === result(), 'unbalanced recipe')
  fill('#feed-flow', '1e-')
  await wait('#feed-flow[aria-invalid=true]')
  key(find('#feed-flow'), 'Escape')
  await wait('restore flow only', () => idle() && find('#feed-flow').value === '10')
  assert(find(a).value === '23', 'Esc cleared a different cell')
  await click('#discard-draft')
  await wait('clean feed', () => idle() && find(a).value === '22')
  modify()
  await wait('#apply:enabled')
  check(331, 4.8, 11, 23, 17)
  assert(result() === first && find('#feed-total').textContent.includes('100 mol%'), 'draft replaced readings')
  key(await wait('[data-pfd-unit=u-heater]'), 'Enter')
  await wait('.unit-switch')
  const scale = { W: 1, kW: 1000 }[find('.unit-switch [aria-pressed=true]').textContent]
  assert(find('[data-field=heaterDuty][aria-pressed=true]') && Number(find('#spec-value').value) * scale === 35000 &&
    !find('#apply:enabled'), 'heater inherited feed draft')
  key(await wait('[data-pfd-stream=s-feed]'), 'Enter')
  await click('#edit-feed-source')
  await wait('#apply:enabled')
  assert(find('[data-pfd-unit=u-feed][aria-pressed=true]'), 'outlet selected another owner')
  check(331, 4.8, 11, 23, 17)
  await click('#apply')
  const second = await updated(first)
  await click('#undo')
  await updated(second)
  check(330, 5, 10, 22, 18)
  const third = result()
  modify()
  fill(a, '24')
  fill(b, '16')
  await wait('#apply:enabled')
  await selectRecipe(third)
  await click('#apply')
  await updated(third)
  await click('#project')
  await click('#save')
  await wait('saved', () => idle()?.dataset.dirty === 'false')
  await click('#project')
  await click('#close-case')
  await click('#open-case')
  await wait('reopened', idle)
  await feed()
  check(331, 4.8, 11, 23, 17)
  assert(!result() && !find('#apply:enabled'), 'reopen must await explicit resume')
  document.title = 'rf-smoke:close'
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error ' + error })
