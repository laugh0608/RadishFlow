// Injected only by a debug host with native-smoke and RADISHFLOW_NATIVE_SMOKE=1.
// Drive the actual React controls, including the native close/return path.
;(async () => {
  const waitFor = async selector => {
    for (let n = 0; n < 180; n++) {
      const node = document.querySelector(selector)
      if (node) return node
      if (document.querySelector('[role=alert], .connecting button')) break
      await new Promise(resolve => setTimeout(resolve, 50))
    }
    throw Error('missing ' + selector + ' ' + document.body.innerText.slice(0, 220))
  }
  const click = async id => (await waitFor('#' + id + ':enabled')).click()
  const result = async () => {
    const node = await waitFor('.studio[data-phase=idle][data-result]')
    const diagram = node.querySelector('.process-diagram').textContent
    if (!['S-04', 'S-05', '4.8785', '5.1215'].every(text => diagram.includes(text))) {
      throw Error('unexpected outlet readings')
    }
    return node.dataset
  }
  const before = JSON.parse(sessionStorage.getItem('rf-smoke'))
  if (!before) {
    const denied = await window.__TAURI_INTERNALS__
      .invoke('plugin:window|set_title', { label: 'main', value: 'unexpected permission' })
      .then(() => false, error => /not allowed|denied|forbidden/i.test(String(error)))
    if (!denied) throw Error('missing permission rejection')
    document.title = 'rf-smoke:denied'
    await click('package')
    await click('select')
    await click('confirm')
    const { view, session, result: id, dirty } = await result()
    if (dirty !== 'true') throw Error('missing project change')
    await click('project')
    await click('save')
    await waitFor('.studio[data-phase=idle][data-dirty=false]')
    sessionStorage.setItem('rf-smoke', JSON.stringify({ view, session, id }))
    document.title = 'rf-smoke:saved'
    await new Promise(resolve => setTimeout(resolve, 150))
    location.reload()
    return
  }
  const now = await result()
  if (now.session !== before.session || now.view === before.view || now.result !== before.id || now.dirty !== 'false') {
    throw Error('unexpected state after reload')
  }
  document.title = 'rf-smoke:reconnected'
  await new Promise(resolve => setTimeout(resolve, 150))

  // Use the same input and command buttons as the ordinary WebView.
  const stage = '__CANCEL_PHASE__'
  await click('tree')
  await waitFor('#finder:focus')
  const heater = await waitFor('#results [data-object="u-heater"]')
  heater.click()
  const target = await waitFor('[data-field=heaterDuty][aria-pressed=true]:focus')
  if (document.querySelector('.card, #spec-value')) throw Error('search opened a card')
  target.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
  const input = await waitFor('#spec-value:focus')
  if (input.value !== '35000') throw Error('expected the original duty in W')
  const apply = async watts => {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set
    set.call(input, String(watts))
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await click('apply')
    await waitFor('.studio:not([data-result]) #apply:disabled')
  }
  const draining = async () => {
    await click('status')
    await waitFor('.studio[data-phase=draining]:not([data-result]) #sync:enabled')
    if (document.querySelector('#resume-auto')) throw Error('resume offered before draining completed')
    await click('status')
    await click('project')
    await waitFor('#save:disabled')
    if (document.querySelector('#cancel-run, #resume-auto, #save:enabled') ||
        !document.querySelector('#status').textContent.includes('正在取消')) {
      throw Error('draining did not retire the previous run')
    }
    await click('project')
  }
  await apply(39000)
  const oldButton = await waitFor('.studio[data-phase=' + stage + '] #cancel-run:enabled')
  oldButton.click()
  await draining()
  await apply(30000)
  await draining()
  await apply(40000)
  await waitFor('.studio[data-phase=idle]:not([data-result]) #resume-auto:enabled')
  if (oldButton.isConnected) throw Error('old cancellation still attached')
  await click('resume-auto')
  const fresh = await waitFor('.studio[data-phase=idle][data-result]')
  const diagram = fresh.querySelector('.process-diagram').textContent
  if (fresh.dataset.result === before.id || !['40 kW', '5.0713', '4.9287'].every(v => diagram.includes(v))) {
    throw Error('restarted with stale input or result')
  }
  document.title = 'rf-smoke:resumed'
  await new Promise(resolve => setTimeout(resolve, 150))
  input.focus()
  const accepted = fresh.dataset.result
  document.title = 'rf-smoke:close'
  await waitFor('dialog #return:focus')
  await click('return')
  // The native reply dismisses the dialog. Do not programmatically click
  // through the still-modal WebView while resolve_close is in flight.
  const restored = await waitFor('.studio:not(:has(dialog))[aria-busy=false] #spec-value:focus')
  if (restored !== input || restored.value !== '40000' || fresh.dataset.result !== accepted) {
    throw Error('close cancelled without restoring the editor and its current result')
  }
  await click('status')
  await waitFor('.studio:not(:has(dialog)) #sync:enabled')
  await click('status')
  document.title = 'rf-smoke:returned'
  await new Promise(resolve => setTimeout(resolve, 150))
  document.title = 'rf-smoke:close'
  await click('discard')
})().catch(error => { document.title = 'rf-smoke:error ' + error })
