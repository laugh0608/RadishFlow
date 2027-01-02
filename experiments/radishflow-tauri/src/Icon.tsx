// Workbench 03 paths from the approved detail study.
const paths = {
  box: 'M3 7l9-5 9 5v10l-9 5-9-5z M3 7l9 5 9-5M12 12v10M7.5 4.5l9 5',
  flow: 'M2 12h20m-6-6 6 6-6 6',
  fit: 'M3 9V4h5m8 0h5v5M3 15v5h5m8 0h5v-5M9 9h6v6H9z',
  focus: 'M3 9V3h6m6 0h6v6M3 15v6h6m6 0h6v-6',
  minus: 'M5 12h14',
  plus: 'M12 5v14M5 12h14',
  exit: 'M3 9h6V3m6 0v6h6M3 15h6v6m6 0v-6h6',
  pointer: 'M4 3l17 8-7 2.5-3 7.5z',
  hand: 'M7 12V6a1.7 1.7 0 0 1 3.4 0v4-6a1.7 1.7 0 0 1 3.4 0v6-4.5a1.7 1.7 0 0 1 3.4 0V11 8a1.7 1.7 0 0 1 3.4 0v6c0 4-2 7-6 7h-2q-3 0-5-2L3 13c-1.5-2 1-4 2.5-2z',
  down: 'M6 9l6 6 6-6',
  add: 'M12 22l-9-5V7l9-5 9 5v5M3 7l9 5 9-5M12 12v10M7.5 4.5l9 5M16 18h6M19 15v6',
  link: 'M8 6h6q2 0 2 2v8M13 13l3 3 3-3M3 4h5v5H3zM13 17h6v5h-6z',
  text: 'M4 7V4h16v3M12 4v16M8 20h8',
  undo: 'M9 5L3 11l6 6M4 11h10q7 0 7 8',
  redo: 'M15 5l6 6-6 6m5-6H10q-7 0-7 8',
  table: 'M3 4h18v16H3zM3 9h18M3 14.5h18M10 9v11',
  tree: 'M4 4h5v5H4zM13 15h7v5h-7zM13 5h7v5h-7zM6.5 9v8.5H13M9 7h4',
  settings: 'M3 6h10m4 0h4M3 12h4m4 0h10M3 18h10m4 0h4M13 4h4v4h-4zM7 10h4v4H7zM13 16h4v4h-4z',
  lab: 'M9 3h6M10 3v7l-6 9q-1 2 2 2h12q3 0 2-2l-6-9V3M8 14h8',
  layers: 'M2 7l10-5 10 5-10 5zM2 12l10 5 10-5M2 17l10 5 10-5',
  help: 'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M9 9a3 3 0 1 1 5 2.2q-2 1-2 3M12 17h.01',
  spark: 'M10 4c1.6 7 2.4 7.6 8 9-5.6 1.4-6.4 2-8 9-1.6-7-2.4-7.6-8-9 5.6-1.4 6.4-2 8-9z M19 2v6m-3-3h6',
  send: 'M12 20V4M5 11l7-7 7 7',
  x: 'M6 6l12 12M6 18L18 6',
  folder: 'M3 5h7l3 3h8v12H3z',
  save: 'M4 3h13l4 4v14H3V3zM8 3v6h8V3M7 21v-8h10v8',
  grid: 'M5 5h.1M12 5h.1M19 5h.1M5 12h.1M12 12h.1M19 12h.1M5 19h.1M12 19h.1M19 19h.1',
  refresh: 'M3 11a9 9 0 0 1 16-5l2 3V3m0 6h-6M21 13a9 9 0 0 1-16 5l-2-3v6m0-6h6',
  play: 'M6 3l14 9-14 9z',
  pause: 'M8 5v14M16 5v14',
  stop: 'M5 5h14v14H5z',
  check: 'M4 13l5 5L20 6',
  edit: 'M4 15L17 2l5 5L9 20l-6 1zM14 5l5 5',
  warn: 'M12 3l10 17H2zM12 9v4m0 3v.1',
  heat: 'M5 20c-2-3-2-7 1-10 0 3 1 4 2 4C8 9 13 7 12 2c6 4 9 10 7 15a8 8 0 0 1-14 3z M10 21q-3-4 3-9 0 3 2 5t-2 5',
  file: 'M5 3h9l5 5v13H5z M14 3v6h5 M9 13h6 M9 17h4',
}

export function Icon({ name }: { name: keyof typeof paths }) {
  return <svg className="ic" aria-hidden="true" viewBox="0 0 24 24">
    <path d={paths[name]} fill={name === 'play' || name === 'stop' ? 'currentColor' : 'none'} />
  </svg>
}
