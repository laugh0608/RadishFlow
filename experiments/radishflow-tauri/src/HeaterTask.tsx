import { useLayoutEffect, useRef, useState } from 'react'
import { current, send } from './connection'
import { Modal } from './Modal'
import type { Snapshot } from './protocol'
import { allowsHeater, observation, outlet, type Evidence, type HeaterStep, type HeaterView } from './heaterDesign'
import { VaporStatus } from './VaporTask'
import { allowsVapor, products, vaporReading, type VaporEvidence, type VaporView } from './vaporDesign'
import './heaterTask.css'

export function DesignEntry({ snapshot, unitId, fromResult = false }: {
  snapshot: Snapshot, unitId: string, fromResult?: boolean
}) {
  const u = snapshot.graph?.units.find(row => row.id === unitId)
  if (!snapshot.library?.active?.authoring || !u) return null
  const vapor = u.kind === 'flash_drum'
  if (!vapor && u.kind !== 'heater') return null
  const source = fromResult && (vapor ? vaporReading : observation)(snapshot, u)
  if (fromResult && !source) return null
  const reading = source && snapshot.result ? { resultId: snapshot.result.resultId, streamId: source.id } : null
  const op = { kind: 'open', unitId, reading } as const
  const state = current()
  const c = snapshot.controls
  const unavailable = vapor
    ? u.outletTemperatureK !== null || u.outletPressurePa === null ? '请先应用绝热闪蒸规格' :
      !products(u) ? '请先连接气液两股出口' : ''
    : !outlet(u) ? '请先连接物料出口' : u.heatDutyW == null ? '请先应用热负荷规格' : ''
  const reason = unavailable || (c.reviewingSaved ? '请先重绑并恢复自动计算' :
    c.pendingDrafts ? '请先处理规格草稿' :
    state.pending || state.queuedView || !(vapor ? allowsVapor : allowsHeater)(snapshot, op) ? '请等待当前操作完成' : '')
  const name = vapor ? 'vapor' : 'heater'
  const label = vapor ? '按气量反求加热负荷' : '按出口温度反求负荷'
  return <button type="button" className="heater-entry" id={name + (fromResult ? '-from-result' : '-design')}
    title={reason || label} disabled={!!reason}
    onClick={() => send({ command: vapor ? 'vapor_design' : 'heater_design', payload: op })}>
    {fromResult ? (vapor ? '从气相读数反求负荷' : '从出口读数反求负荷') : label}<span aria-hidden="true">↗</span>
  </button>
}

const titles = {
  draft: '设定出口目标', ready: '预检通过', trial: '隔离试算中', candidate: '试算完成',
  preview: '确认负荷变更', adopted: '已采纳负荷', forward: '正式复算中', reviewed: '正式复算完成', blocked: '任务已停止',
}

function value(n: number) {
  return Number(n.toPrecision(10)).toString()
}

function Balance({ evidence: e }: { evidence: Evidence | VaporEvidence }) {
  return <details className="heater-balance">
    <summary>收支复核通过 · 查看最大残差</summary>
    <dl>
      <dt>逐组分物料</dt><dd>{e.componentMolS.toExponential(3)} mol/s</dd>
      <dt>能量</dt><dd>{e.energyW.toExponential(3)} W</dd>
      <dt>缩放能量</dt><dd>{e.scaled.toExponential(3)}</dd>
    </dl>
  </details>
}

function Report({ task: d }: { task: HeaterView | VaporView }) {
  const { check: c, trial: t, forward: f, stage } = d
  if (!c || stage === 'blocked') return null
  const adopted = stage === 'adopted' || stage === 'forward' || stage === 'reviewed'
  const e = f ? f.evidence : !adopted && t?.evidence
  const vapor = 'targetMolS' in c
  const unit = vapor ? ' mol/s' : ' K'
  const actual = e && ('actualMolS' in e ? e.actualMolS : e.actualK)
  const residual = e && ('residualMolS' in e ? e.residualMolS : e.residualK)
  return <>
    <div className="heater-metrics">
      <div><small>{vapor ? '目标气量' : '目标温度'}</small>
        <strong>{vapor ? c.targetMolS : value(c.targetK)}{unit}</strong></div>
      <div><small>{f ? '正式出口' : '试算出口'}</small>
        <strong>{typeof actual === 'number' ? (vapor ? actual : value(actual)) + unit : '—'}</strong></div>
      <div><small>实际值 − 目标</small>
        <strong>{typeof residual === 'number' ? residual.toExponential(3) + unit : '—'}</strong></div>
    </div>
    {f && <p id="heater-verdict" data-met={f.met ?? 'unknown'} role="status">
      {f.met == null ? '已收敛 · 目标待核对' : f.met ? '已收敛 · 达到原目标' : '已收敛 · 未达到原目标'}
      <span>{vapor ? '气量绝对偏差上限 1e−8 mol/s' : '绝对温差上限 0.0001 K'}</span>
    </p>}
    <dl className="heater-values">
      <dt>{adopted ? '采纳前负荷' : '正式负荷'}</dt><dd>{c.beforeW} W</dd>
      {t && <><dt>{adopted ? '已采纳负荷' : '候选负荷'}</dt><dd className="heater-watts">{t.dutyW} W</dd>
        <dt>负荷变化</dt><dd>{t.dutyW > c.beforeW ? '+' : ''}{t.dutyW - c.beforeW} W</dd></>}
      <dt>允许范围</dt><dd>{c.lowerW} 至 {c.upperW} W</dd>
      {t && !adopted && <><dt>下限 / 上限余量</dt>
        <dd>{value(t.dutyW - c.lowerW)} / {value(c.upperW - t.dutyW)} W</dd></>}
      {t && 'samples' in t && <><dt>搜索样点</dt><dd>{t.samples} 个</dd>
        <dt>搜索残差</dt><dd>{t.searchResidualMolS.toExponential(3)} mol/s</dd></>}
      <dt>{vapor ? '加热器出口绝压' : '出口绝压'}</dt><dd>{c.outletPressurePa == null ? '沿用入口压力' : c.outletPressurePa + ' Pa'}</dd>
    </dl>
    {e && <Balance evidence={e} />}
    {t && <small className="heater-source" title={t.fingerprint}>{t.method} · 包指纹 {t.fingerprint.slice(0, 16)}…</small>}
    {stage === 'ready' && <p>试算将暂停自动计算。{vapor
      ? '在给定范围内搜索负荷，逐点核对气液两相。只接受一个候选，随后独立复算。'
      : '先定温求负荷，再用该负荷复核全流程。'}</p>}
    {stage === 'candidate' && <p>候选仅供审阅，正式工况未变。预览前将重新检查物性文件。</p>}
    {stage === 'preview' && t && <p className="heater-confirm">{c.beforeW === t.dutyW
      ? '负荷相同，只消费本次候选。保留原结果和撤销历史。'
      : '只修改这台加热器的计划负荷。原结果将失效，可一次撤销。'}采纳后不自动保存或复算。</p>}
    {stage === 'adopted' && <p>自动计算保持暂停。请按已采纳负荷重新求解，再核对原目标。</p>}
    {stage === 'reviewed' && <p>已核对本次正式运行。关闭后可在计算状态中恢复自动计算。</p>}
  </>
}

type Props = { snapshot: Snapshot, task: HeaterView | VaporView, pending: boolean, error?: string }

export function HeaterTask({ snapshot: s, task: d, pending, error }: Props) {
  const [fields, setFields] = useState(d.fields)
  const [composing, setComposing] = useState(false)
  const { stage, actionId } = d
  const vapor = 'heaterId' in d
  const command = vapor ? 'vapor_design' : 'heater_design'
  const heater = vapor && s.graph?.units.find(u => u.id === d.heaterId)
  const c = s.controls
  const unit = s.graph?.units.find(u => u.id === d.unitId)
  const stream = s.graph?.streams.find(row => row.id === d.streamId)
  const running = stage === 'trial' || stage === 'forward'
  const previous = useRef<string | null>(null)
  const step = (step: HeaterStep) => send({ command, payload: { kind: 'step', step, actionId } })
  function cancel() {
    if (pending || composing) return
    if (running) {
      if (c.runId) send({ command: 'cancel_run', payload: { runId: c.runId } })
    } else step(stage === 'preview' ? 'dismiss' : 'close')
  }
  useLayoutEffect(() => {
    if (pending || previous.current === actionId) return
    const focus = { draft: 'target', ready: 'trial', trial: 'cancel', candidate: 'preview',
      preview: 'dismiss', adopted: 'forward', forward: 'cancel', reviewed: 'close', blocked: 'close' }[stage]
    document.getElementById('heater-' + focus)?.focus()
    previous.current = actionId
  }, [actionId, pending, stage])
  function action(name: HeaterStep, label: string, primary = false) {
    return <button type="button" id={'heater-' + name} className={primary ? 'primary' : undefined}
      disabled={pending || composing} onClick={() => step(name)}>{label}</button>
  }
  return <Modal id="heater-task" titleId="heater-title" cancel={cancel}>
    <div className="heater-head">
      <div><small>设计规格　/　{vapor ? '闪蒸气量反算' : '加热器反算'}</small>
        <h2 id="heater-title">{vapor && stage === 'draft' ? '设定气相出口流量' : titles[stage]}</h2></div>
      <span>{heater && heater.tag + ' → '}{unit?.tag} → {stream?.tag}</span>
    </div>
    <div className="heater-body">
      {stage === 'draft' && <>
        {vapor && d.observedMolS !== null && <p id="heater-observed" data-flow-mol-s={d.observedMolS}>
          正式气量　<b>{d.observedMolS} mol/s</b>　请另填目标。</p>}
        {!vapor && d.observedK !== null && <p id="heater-observed" data-temperature-k={d.observedK}>
          正式出口读数　<b>{value(d.observedK)} K</b>　请另填目标。</p>}
        <p>{vapor ? '反求上游加热器负荷。目标气量须大于零且小于闪蒸罐入口流量。'
          : '给定出口温度，反求这台加热器的热负荷。允许负荷为零或负值。'}</p>
        <form id="heater-form" onSubmit={e => {
          e.preventDefault()
          if (!pending && !composing) send({ command, payload: { kind: 'check', actionId, fields } })
        }}>
          {(['target', 'lower', 'upper'] as const).map(key => <label key={key}>
            {key === 'target' ? (vapor ? '目标气量' : '目标出口温度') : key === 'lower' ? '负荷下限' : '负荷上限'}
            <span className="heater-input">
              <input id={'heater-' + key} type="text" autoComplete="off" spellCheck={false} maxLength={240}
                data-flow={vapor && key === 'target' ? '' : undefined}
                value={fields[key]} readOnly={pending} required aria-describedby="heater-units"
                onCompositionStart={() => setComposing(true)} onCompositionEnd={() => setComposing(false)}
                onKeyDown={e => { if (e.key === 'Enter' && (e.nativeEvent.isComposing || e.keyCode === 229)) e.preventDefault() }}
                onChange={e => setFields({ ...fields, [key]: e.target.value })} />
              {!/[a-z]$/i.test(fields[key].trim()) && <small>{key === 'target' ? (vapor ? 'mol/s' : 'K') : 'W'}</small>}
            </span>
          </label>)}
        </form>
        <small id="heater-units">{vapor
          ? '默认按 mol/s 和 W 读取。可直接填写 18 kmol/h 或 40 kW。'
          : '未写单位时按 K、W 读取。可直接输入 357 K 或 50 kW 等带单位的数值。'}</small>
      </>}
      <Report task={d} />
      {vapor && <VaporStatus task={d} snapshot={s} />}
      {running && <p role="status">{c.phase === 'draining' ? '已撤销接收资格，正在回收后台任务…' :
        c.phase === 'verifying' ? '正在复核物性包与正式结果…' : '正在计算，自动计算已暂停…'}</p>}
      {(d.message || error) && <p role="alert">{d.message || error}</p>}
    </div>
    <div className="heater-actions">
      {!running && stage !== 'preview' && action('close', '关闭')}
      {running && <button id="heater-cancel" disabled={pending || !c.runId} onClick={cancel}>
        {c.phase === 'draining' ? '正在回收…' : stage === 'trial' ? '取消试算' : '取消复算'}</button>}
      {stage === 'draft' && <button id="heater-check" type="submit" form="heater-form"
        className="primary" disabled={pending || composing}>检查工况</button>}
      {(stage === 'ready' || stage === 'candidate') && action('edit', '修改目标与范围')}
      {stage === 'ready' && action('trial', '开始试算', true)}
      {stage === 'candidate' && action('preview', '预览差异', true)}
      {stage === 'preview' && <>{action('dismiss', '取消')}{action('adopt', '确认采纳', true)}</>}
      {stage === 'adopted' && action('forward', '正式复算', true)}
    </div>
  </Modal>
}
