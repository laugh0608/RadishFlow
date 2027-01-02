// The second host must recover both cases using only the local library.
;(async () => {
  const blank = 'M02 空白流程'
  const example = 'M02 四组分示例'
  const find = selector => document.querySelector(selector)
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const wait = async selector => {
    for (let i = 0; i < 200; ++i) {
      const item = find(selector)
      if (item) return item
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    throw Error(selector + ' · ' + (find('[role=alert]') ?? document.body).innerText.slice(0, 220))
  }
  const click = async selector => (await wait(selector + ':enabled')).click()
  const idle = '.studio[aria-busy=false][data-phase=idle][data-dirty=false]'

  async function create(name) {
    await click('#new-case')
    const field = await wait('#case-name')
    assert(document.activeElement === field && find('#start-example:checked'), 'default creation focus or type')
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(field, name)
    field.dispatchEvent(new Event('input', { bubbles: true }))
    if (name === blank) {
      await click('#start-blank')
      await wait('#start-blank:checked')
      const guide = find('#start-guide').textContent
      assert(guide.includes('v4') && guide.includes('V0') && field.value === name, 'first save disclosure or name')
    }
    await click('#create-case')
    await wait(idle)
    assert(find('#project .project-name')?.textContent === name, 'wrong active case')
  }

  async function checkBlank(reopened) {
    const studio = await wait(idle + '[data-authoring=true]' + (reopened ? '[data-reviewing=true]' : ''))
    const state = (await wait('.overview-empty')).textContent
    assert(state.includes('空白流程') && state.includes('待补全'), 'missing empty canvas guidance')
    assert(find('svg.process-diagram') && find('#add-unit:enabled') && studio.dataset.layoutDirty === 'false',
      'blank case needs a clean editable drawing')
    assert(!studio.dataset.result && !find('[data-pfd-unit], [data-pfd-stream], .feed-spec'), 'template leaked')
    assert(find('#undo:disabled') && studio.dataset.session, 'unexpected undo history or missing session')
    assert(find('#wire-tool:disabled') && find('#redo:disabled'), 'empty graph offered a port or redo')
    assert(find('#package:enabled') && studio.dataset.packageBound === 'false' && find('#project .project-name')?.textContent === blank, 'wrong case or package')
    assert(find('#primary-action:enabled')?.textContent.includes('检查'), 'blank model must expose checks only')
    await click('#status')
    await wait('#sync')
    assert(studio.dataset.preflight === 'missing' && studio.dataset.mode === (reopened ? 'paused' : 'auto'),
      'empty model must remain incomplete, paused only after reopen')
    assert(!find('#resume-auto, #cancel-run') && !!find('#pause-auto:enabled') === !reopened,
      'unexpected calculation controls')
    await click('#project')
    await wait('#close-case:enabled')
    assert(find('#save:disabled') && find('#version-history:enabled') &&
      !find('#preview-export, #preview-fork'), 'incorrect initial history or export access')
    await click('#save-version')
    await wait('dialog[open] #confirm-version:disabled')
    await wait(idle)
    assert(find('.version-footer [role=status]')?.textContent.includes('与 V0 相同'), 'duplicate V0 not detected')
    await click('#cancel-version')
    await click('#project')
    await wait('#close-case:enabled')
    return studio.dataset.session
  }

  let original
  if ('__CASE__' === 'blank') {
    await create(blank)
    original = await checkBlank(false)
    await click('#close-case')
    await create(example)
    await wait(idle + '[data-authoring=false] [data-pfd-unit=u-heater]')
    assert(find('#add-unit:disabled'), 'example must keep its fixed drawing')
    assert(find('#wire-tool:disabled') && find('#redo:disabled'), 'example offered a topology operation')
    await click('#project')
    await click('#close-case')
  }

  await click('.case-item[aria-label="' + example + '"][data-authoring=false]')
  await wait('.case-preview[data-authoring=false] #open-case:enabled')
  assert(find('#preview-fork:enabled') && find('#preview-export:enabled'), 'example lost its preview actions')
  await click('.case-item[aria-label="' + blank + '"][data-authoring=true]')
  await wait('.case-preview[data-authoring=true] #open-case:enabled')
  assert(!find('#preview-fork, #preview-export') && document.querySelectorAll('.case-item').length === 2,
    'unexpected blank preview actions or library contents')
  await click('#open-case')
  const reopened = await checkBlank(true)
  assert(reopened && reopened !== original, 'old session reused')
  document.title = 'rf-smoke:close'
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error ' + error })
