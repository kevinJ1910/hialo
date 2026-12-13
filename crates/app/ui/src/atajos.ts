// Atajos de teclado configurables y modo Vim opcional.
//
// Cada acción con atajo es un `Comando` con un id estable. Las teclas por defecto viven en el
// código; las que el usuario cambia se guardan aparte (localStorage «atajos») y solo guardan las
// diferencias, así una versión nueva puede añadir atajos sin pisar los personalizados.
import type { Panel } from './panel';

export interface Comando {
  id: string;
  nombre: string;
  grupo: string;
  /** Teclas por defecto, p. ej. «Ctrl+Shift+K». */
  teclas: string[];
  /** Funciona aunque el foco esté en un campo de texto. */
  enCampos?: boolean;
  ejecutar: (p: Panel, e: KeyboardEvent) => void;
}

const comandos = new Map<string, Comando>();
let personalizados: Record<string, string[]> = leerPersonalizados();
/** combinación → id del comando (recalculado al cambiar algo). */
let mapa = new Map<string, string>();
const oyentes: (() => void)[] = [];

function leerPersonalizados(): Record<string, string[]> {
  try {
    const v = JSON.parse(localStorage.getItem('atajos') ?? '{}') as unknown;
    if (!v || typeof v !== 'object' || Array.isArray(v)) return {};
    const r: Record<string, string[]> = {};
    for (const [k, t] of Object.entries(v)) if (Array.isArray(t) && t.every((x) => typeof x === 'string')) r[k] = t;
    return r;
  } catch {
    return {};
  }
}

function reconstruir(): void {
  mapa = new Map();
  for (const c of comandos.values()) for (const t of teclasDe(c.id)) if (!mapa.has(t)) mapa.set(t, c.id);
  oyentes.forEach((f) => f());
}

export function registrarComandos(lista: Comando[]): void {
  for (const c of lista) comandos.set(c.id, c);
  reconstruir();
}

export function listaComandos(): Comando[] {
  return [...comandos.values()];
}

export function teclasDe(id: string): string[] {
  return personalizados[id] ?? comandos.get(id)?.teclas ?? [];
}

/** Primer atajo de un comando, para mostrarlo en menús y en la paleta. */
export function atajoDe(id: string): string | undefined {
  return teclasDe(id)[0];
}

export function personalizado(id: string): boolean {
  return id in personalizados;
}

/** Avisa cuando cambian los atajos. Devuelve cómo dejar de escuchar. */
export function alCambiarAtajos(f: () => void): () => void {
  oyentes.push(f);
  return () => {
    const i = oyentes.indexOf(f);
    if (i >= 0) oyentes.splice(i, 1);
  };
}

function guardar(): void {
  localStorage.setItem('atajos', JSON.stringify(personalizados));
  reconstruir();
}

/** Asigna `teclas` a `id`. Si otra acción usaba alguna, se la quita y devuelve su nombre. */
export function asignar(id: string, teclas: string[]): string[] {
  const quitadas: string[] = [];
  for (const c of comandos.values()) {
    if (c.id === id) continue;
    const actuales = teclasDe(c.id);
    const restantes = actuales.filter((t) => !teclas.includes(t));
    if (restantes.length !== actuales.length) {
      personalizados[c.id] = restantes;
      quitadas.push(c.nombre);
    }
  }
  personalizados[id] = [...new Set(teclas)];
  guardar();
  return quitadas;
}

export function restablecer(id?: string): void {
  if (id) delete personalizados[id];
  else personalizados = {};
  guardar();
}

window.addEventListener('storage', (e) => {
  if (e.key === 'atajos') {
    personalizados = leerPersonalizados();
    reconstruir();
  }
});

// ---------------------------------------------------------------- combinaciones

const MODIFICADORES = new Set(['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', 'CapsLock']);
const POR_CODIGO: Record<string, string> = { Backquote: '`', Backslash: '\\', Minus: '-', Equal: '=', Comma: ',', Period: '.', Slash: '/', Semicolon: ';', BracketLeft: '[', BracketRight: ']' };
const NOMBRES: Record<string, string> = { ' ': 'Espacio', Delete: 'Supr', Escape: 'Esc', Enter: 'Intro' };

/** «Ctrl+Shift+K» a partir de un evento; null si solo se pulsó un modificador. */
export function combinacion(e: KeyboardEvent): string | null {
  if (MODIFICADORES.has(e.key)) return null;
  let k: string;
  if (/^[a-zñ]$/i.test(e.key)) k = e.key.toUpperCase();
  else if (/^Digit\d$/.test(e.code)) k = e.code.slice(5);
  else if (POR_CODIGO[e.code]) k = POR_CODIGO[e.code];
  else if (e.key.length === 1 && /^Key[A-Z]$/.test(e.code)) k = e.code.slice(3);
  else k = NOMBRES[e.key] ?? e.key;
  const partes: string[] = [];
  if (e.ctrlKey || e.metaKey) partes.push('Ctrl');
  if (e.altKey) partes.push('Alt');
  if (e.shiftKey) partes.push('Shift');
  partes.push(k);
  return partes.join('+');
}

export function comandoDe(e: KeyboardEvent): Comando | undefined {
  const c = combinacion(e);
  const id = c ? mapa.get(c) : undefined;
  return id ? comandos.get(id) : undefined;
}

// ---------------------------------------------------------------- modo Vim

export interface AccionesVim {
  mover: (tecla: string, ampliar: boolean) => void;
  abrir: (nuevaPestana: boolean) => void;
  arriba: () => void;
  pestana: (delta: number) => void;
  buscar: () => void;
  paleta: () => void;
  copiar: () => void;
  cortar: () => void;
  pegar: () => void;
  eliminar: () => void;
  renombrar: () => void;
  marcar: () => void;
  deshacer: () => void;
  rehacer: () => void;
  limpiar: () => void;
}

/** Secuencias de dos teclas («gg», «yy»…) y de una tecla, como en Vim y en ranger. */
const SECUENCIAS: Record<string, (a: AccionesVim) => void> = {
  j: (a) => a.mover('ArrowDown', false),
  k: (a) => a.mover('ArrowUp', false),
  J: (a) => a.mover('ArrowDown', true),
  K: (a) => a.mover('ArrowUp', true),
  h: (a) => a.arriba(),
  l: (a) => a.abrir(false),
  o: (a) => a.abrir(true),
  gg: (a) => a.mover('Home', false),
  G: (a) => a.mover('End', false),
  'Ctrl+D': (a) => a.mover('PageDown', false),
  'Ctrl+U': (a) => a.mover('PageUp', false),
  gt: (a) => a.pestana(1),
  gT: (a) => a.pestana(-1),
  '/': (a) => a.buscar(),
  ':': (a) => a.paleta(),
  yy: (a) => a.copiar(),
  dd: (a) => a.cortar(),
  p: (a) => a.pegar(),
  x: (a) => a.eliminar(),
  r: (a) => a.renombrar(),
  v: (a) => a.marcar(),
  u: (a) => a.deshacer(),
  'Ctrl+R': (a) => a.rehacer(),
};
const PREFIJOS = new Set(Object.keys(SECUENCIAS).filter((s) => s.length > 1 && !s.includes('+')).map((s) => s[0]));

/** Ayuda que se muestra en los ajustes. */
export const AYUDA_VIM: [string, string][] = [
  ['j / k', 'bajar / subir (J / K amplían la selección)'],
  ['h / l', 'carpeta superior / abrir'],
  ['o', 'abrir en una pestaña nueva'],
  ['gg / G', 'ir al principio / al final'],
  ['Ctrl+D / Ctrl+U', 'media página abajo / arriba'],
  ['gt / gT', 'pestaña siguiente / anterior'],
  ['/ y :', 'buscar / paleta de comandos'],
  ['yy / dd / p', 'copiar / cortar / pegar'],
  ['x', 'enviar a la papelera'],
  ['r', 'renombrar'],
  ['v', 'marcar o desmarcar el elemento'],
  ['u / Ctrl+R', 'deshacer / rehacer'],
  ['Esc', 'cancelar y quitar la selección'],
];

let pendiente = '';
let tPendiente = 0;
const avisos: ((pendiente: string) => void)[] = [];

export function alCambiarVim(f: (pendiente: string) => void): void {
  avisos.push(f);
}
function fijarPendiente(v: string): void {
  pendiente = v;
  clearTimeout(tPendiente);
  if (v) tPendiente = window.setTimeout(() => fijarPendiente(''), 1200);
  avisos.forEach((f) => f(v));
}

/** Procesa una tecla en modo Vim. Devuelve true si la consumió. */
export function teclaVim(e: KeyboardEvent, a: AccionesVim): boolean {
  if (e.altKey) return false;
  const ctrl = e.ctrlKey || e.metaKey;
  if (ctrl) {
    const f = SECUENCIAS[`Ctrl+${e.key.toUpperCase()}`];
    if (!f) return false;
    fijarPendiente('');
    f(a);
    return true;
  }
  if (e.key === 'Escape') {
    fijarPendiente('');
    a.limpiar();
    return true;
  }
  if (e.key.length !== 1) return false;
  const sec = pendiente + e.key;
  const f = SECUENCIAS[sec];
  if (f) {
    fijarPendiente('');
    f(a);
    return true;
  }
  if (!pendiente && PREFIJOS.has(e.key)) {
    fijarPendiente(e.key);
    return true;
  }
  // Una secuencia que no existe se descarta, como en Vim. Las letras sueltas no hacen nada.
  fijarPendiente('');
  return /^[\x21-\x7e]$/.test(e.key);
}
