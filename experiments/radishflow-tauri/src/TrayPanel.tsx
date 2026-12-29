import { send } from './connection'
import type { FieldKey, Snapshot } from './protocol'
import { workbenchStatus } from './workbenchStatus'
import type { Tray } from './workbenchLayout'
import { Icon } from './Icon'

function PackagePanel({ snapshot, pending, confirmation }: {
  snapshot: Snapshot, pending?: boolean, confirmation: string
}) {
  const { graph, controls, package: { bound, candidate, candidateId } } = snapshot
  const info = candidate ?? bound
  const feed = graph?.streams.find(s => s.feed)?.feed
  return <>
    <h2>物性方法 <span className={candidate || !bound ? 'badge' : 'badge ready'}>
      {candidate ? '待确认' : bound ? '已绑定' : '待选择'}
    </span></h2>
    <section>
      <h3>Peng–Robinson <span>PR76</span></h3>
      {info ? <>
        <strong className="pkg">{info.packageId}</strong>
        <dl>
          <dt>版本</dt><dd>{info.version}</dd>
          <dt>来源</dt><dd>{info.source === 'local-bundled' ? '本地合成样例' : info.source}</dd>
          <dt>焓模型</dt><dd>{info.hasEnthalpy ? '已提供' : '未提供'}</dd>
        </dl>
        <details><summary>载荷指纹</summary><code>{info.fingerprint}</code></details>
      </> : <p>在工作副本目录内按住 ⌘，同时选择 <b>full-manifest.json</b> 和 <b>full-payload.json</b>。</p>}
      {controls.reviewingSaved && <p className="review-note">
        已创建独立工作副本，原文件保持不变。{bound && !candidate ? '物性包已确认。' : '请重新确认物性包。'}
        点击「恢复自动计算」才会复算。
      </p>}
      {candidateId && <button id="confirm" className="primary"
        disabled={pending || !controls.canSelectPackage}
        onClick={() => send({ command: 'confirm_package', payload: { candidateId } })}>
        {confirmation}
      </button>}
      <button id="select" className={info ? '' : 'primary'} disabled={pending || !controls.canSelectPackage}
        onClick={() => send({ command: 'select_package' })}>{info ? '重新选择物性包' : '选择物性包'}</button>
    </section>
    {feed && <section>
      <h3>进料条件</h3>
      <dl>
        <dt>温度</dt><dd>{feed.temperatureK} K</dd>
        <dt>绝压</dt><dd>{feed.pressurePa / 1000} kPa</dd>
        <dt>摩尔流量</dt><dd>{feed.totalMolarFlowMolS} mol/s</dd>
      </dl>
    </section>}
    {graph && <section>
      <h3>进料组成 <span>摩尔分率</span></h3>
      <table><thead><tr><th>组分</th><th>ID 匹配</th><th>占比</th></tr></thead>
        <tbody>{graph.components.map(component => {
          const x = feed?.overallMoleFractions[component.id]
          return <tr key={component.id}>
            <td>{component.name}</td>
            <td className="match">{info ? (info.componentIds.includes(component.id) ? '已匹配' : '缺失') : '—'}</td>
            <td>{x == null ? '—' : (100 * x).toFixed(1) + '%'}</td>
          </tr>
        })}</tbody>
      </table>
    </section>}
  </>
}

type Props = {
  tray: Tray
  snapshot: Snapshot
  pending?: boolean
  select: (field: FieldKey) => void
  showTable: () => void
  showPackage: () => void
  close: () => void
}

export function TrayPanel({ tray, snapshot, pending, select, showTable, showPackage, close }: Props) {
  const { graph, controls: c } = snapshot
  const { confirmation, status } = workbenchStatus(snapshot)
  return <aside className="panel tray" id="tray" data-obstacle="left" aria-label={
    { package: '物性方法', tree: '工程浏览器', assist: '建模助手', help: '使用帮助' }[tray]}>
    <button className="bare dismiss" onClick={close} aria-label="关闭面板"><Icon name="x" /></button>
    <div className="tray-body">
      {tray === 'package' && <PackagePanel snapshot={snapshot} pending={pending} confirmation={confirmation} />}
      {tray === 'tree' && <>
        <h2><Icon name="tree" />工程浏览器</h2>
        <section>
          <h3>四组分闪蒸 <span>修订 {graph?.revision}</span></h3>
          <p>{graph?.units.length} 个单元 · {graph?.streams.length} 股物流</p>
          <button id="details" onClick={() => select('heaterDuty')}>E-101　加热器规格</button>
          <button onClick={() => select('feedTemperature')}>F-101　进料条件</button>
          <button onClick={showTable}>流股表</button>
          <button onClick={showPackage}>物性方法与组分</button>
        </section>
      </>}
      {tray === 'assist' && <>
        <h2><Icon name="spark" />建模助手 <span className="badge ready">本地提示</span></h2>
        <section>
          <h3>当前工作台</h3>
          <p>{status}</p>
          {snapshot.issue && <p>{snapshot.issue.message}</p>}
          {c.pendingDrafts > 0 && <p>有 {c.pendingDrafts} 项草稿。保存副本只写入已应用的规格。</p>}
          <button onClick={showPackage}>核对物性包</button>
          {snapshot.result && <button onClick={showTable}>查看已应用规格的结果</button>}
        </section>
      </>}
      {tray === 'help' && <>
        <h2><Icon name="help" />使用帮助</h2>
        <section>
          <h3>四组分闪蒸</h3>
          <p>在左下角 PR76 选择并确认本地物性包。点 E-101 更改热负荷，点 F-101 更改进料温度。</p>
          <p>在左上角工程菜单保存或打开副本。查阅已保存副本时，确认物性包后再恢复自动计算。</p>
          <h3>快捷键</h3>
          <dl>
            <dt>选择 / 平移</dt><dd>V / H</dd>
            <dt>临时平移</dt><dd>按住空格拖动</dd>
            <dt>缩放 / 适配全图</dt><dd>+ − / 0</dd>
            <dt>专注模式</dt><dd>F</dd>
            <dt>工程浏览器 / 流股表</dt><dd>B / R</dd>
            <dt>查找命令</dt><dd>⌘ K</dd>
            <dt>撤销已应用的修改</dt><dd>⌘ Z</dd>
            <dt>关闭当前层</dt><dd>Esc</dd>
          </dl>
        </section>
      </>}
    </div>
  </aside>
}
