// Panel de personalización: tema, color de acento, superficie, redondeo, densidad y comportamiento.
import { bus, estado, guardarAjustes, PREDETERMINADOS, type Ajustes } from './estado';
import { api } from './api';
import type { Config, Editor } from './tipos';
import { aviso } from './ui';
import { $, $$, escapar } from './util';
import { aplicarTema, exportarTema, temaActivo, TEMAS, validarTema, VARIABLES } from './temas';
import { abrirAtajos } from './componentes/Atajos';
import { abrirPlugins } from './componentes/Plugins';
import { abrirAjustesIa } from './componentes/IA';

const ACENTOS = ['#6c7bff', '#8b5cf6', '#ec4899', '#ef4444', '#f97316', '#eab308', '#10b981', '#06b6d4', '#3b82f6', '#64748b'];
const SEGMENTOS: [string, keyof Ajustes][] = [['s-tema', 'tema'], ['s-superficie', 'superficie'], ['s-densidad', 'densidad']];
const INTERRUPTORES: [string, keyof Ajustes][] = [['s-anim', 'anim'], ['s-tamanos', 'tamanosCarpetas'], ['s-miniaturas', 'miniaturas'], ['s-ocultos', 'ocultos'], ['s-vim', 'vim']];

const temaOscuro = matchMedia('(prefers-color-scheme: dark)');

export function aplicarAjustes(): void {
  const a = estado.ajustes, r = document.documentElement;
  r.dataset.tema = a.tema === 'auto' ? (temaOscuro.matches ? 'oscuro' : 'claro') : a.tema;
  r.dataset.superficie = a.superficie;
  r.dataset.densidad = a.densidad;
  r.dataset.anim = a.anim ? 'on' : 'off';
  r.style.setProperty('--acento', a.acento);
  r.style.setProperty('--radio', `${a.radio}px`);
  r.style.setProperty('--sobre-acento', claro(a.acento) ? '#141414' : '#fff');
  // Colores propios de un tema (ya validados como hexadecimales en temas.ts).
  for (const v of VARIABLES) {
    const c = a.colores?.[v];
    if (c) r.style.setProperty(`--${v}`, c);
    else r.style.removeProperty(`--${v}`);
  }
  const activo = temaActivo();
  $$('#s-temas button').forEach((b) => b.classList.toggle('on', b.dataset.t === activo));
  $('#o-radio').textContent = `${a.radio}px`;
  $<HTMLInputElement>('#s-radio').value = String(a.radio);
  $<HTMLInputElement>('#s-acento-libre').value = a.acento;
  for (const [id, k] of SEGMENTOS) $$(`#${id} button`).forEach((b) => b.classList.toggle('on', b.dataset.v === a[k]));
  for (const [id, k] of INTERRUPTORES) $<HTMLInputElement>(`#${id}`).checked = Boolean(a[k]);
  $$('#s-acento button').forEach((b) => b.classList.toggle('on', b.dataset.c === a.acento));
  $('#previa').classList.toggle('cerrado', !a.previa);
  $('#b-previa').classList.toggle('on', a.previa);
}

/** ¿Es un color claro? (luminancia relativa de WCAG; con acentos claros el texto encima va oscuro). */
function claro(hex: string): boolean {
  const h = hex.replace('#', '');
  const v = h.length === 3 ? [...h].map((c) => c + c) : [h.slice(0, 2), h.slice(2, 4), h.slice(4, 6)];
  const [r, g, b] = v.map((x) => {
    const c = parseInt(x, 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.4;
}

function cambiar<K extends keyof Ajustes>(k: K, v: Ajustes[K]): void {
  estado.ajustes[k] = v;
  // Elegir a mano la base o la superficie quita los colores propios del tema importado.
  if (k === 'tema' || k === 'superficie') estado.ajustes.colores = null;
  guardarAjustes();
}

export function iniciarAjustes(): void {
  $('#s-acento').innerHTML = ACENTOS.map((c) => `<button data-c="${c}" style="--c:${c}" title="${c}"></button>`).join('');
  $('#s-acento').onclick = (e) => {
    const c = (e.target as HTMLElement).dataset.c;
    if (c) cambiar('acento', c);
  };
  $<HTMLInputElement>('#s-acento-libre').oninput = (e) => cambiar('acento', (e.target as HTMLInputElement).value);
  for (const [id, k] of SEGMENTOS)
    $(`#${id}`).onclick = (e) => {
      const v = (e.target as HTMLElement).dataset.v;
      if (v) cambiar(k, v as never);
    };
  for (const [id, k] of INTERRUPTORES) $<HTMLInputElement>(`#${id}`).onchange = (e) => cambiar(k, (e.target as HTMLInputElement).checked as never);
  $<HTMLInputElement>('#s-radio').oninput = (e) => cambiar('radio', Number((e.target as HTMLInputElement).value));
  $('#s-reset').onclick = () => {
    estado.ajustes = { ...PREDETERMINADOS, previa: estado.ajustes.previa, vim: estado.ajustes.vim };
    guardarAjustes();
  };
  $('#b-ajustes').onclick = () => {
    $('#ajustes').classList.toggle('cerrado');
    $('#b-ajustes').classList.toggle('on', !$('#ajustes').classList.contains('cerrado'));
  };
  $('#b-previa').onclick = () => cambiar('previa', !estado.ajustes.previa);
  $('#s-atajos').onclick = () => abrirAtajos();
  $('#s-plugins').onclick = () => abrirPlugins();
  $('#s-ia').onclick = () => void abrirAjustesIa();
  iniciarTemas();
  temaOscuro.addEventListener('change', aplicarAjustes);
  bus.on('ajustes', aplicarAjustes);
  aplicarAjustes();
}

// ---------------------------------------------------------------- temas
function iniciarTemas(): void {
  $('#s-temas').innerHTML = TEMAS.map((t) => {
    const fondo = t.colores?.sup ?? (t.base === 'oscuro' ? '#1b1c23' : '#ffffff');
    return `<button data-t="${escapar(t.nombre)}" style="--f:${fondo};--c:${t.acento}" title="${escapar(t.nombre)}"><i></i>${escapar(t.nombre)}</button>`;
  }).join('');
  $('#s-temas').onclick = (e) => {
    const n = (e.target as HTMLElement).closest<HTMLElement>('button')?.dataset.t;
    const t = TEMAS.find((x) => x.nombre === n);
    if (t) aplicarTema(t);
  };
  $('#s-exportar').onclick = () => {
    const json = exportarTema(temaActivo() ?? 'Mi tema');
    void navigator.clipboard?.writeText(json).catch(() => {});
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
    a.download = 'tema-hialo.json';
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    aviso('Tema exportado (también se copió al portapapeles)');
  };
  const archivo = $<HTMLInputElement>('#s-archivo-tema');
  $('#s-importar').onclick = () => archivo.click();
  archivo.onchange = async () => {
    const f = archivo.files?.[0];
    archivo.value = '';
    if (!f) return;
    try {
      if (f.size > 64 * 1024) throw 'El archivo es demasiado grande para ser un tema';
      const t = validarTema(JSON.parse(await f.text()));
      aplicarTema(t);
      aviso(`Tema «${t.nombre}» aplicado`);
    } catch (e) {
      aviso(e instanceof SyntaxError ? 'El archivo no es JSON válido' : String(e), true);
    }
  };
}

// ---------------------------------------------------------------- herramientas (config.toml, en Rust)
/** Separa argumentos respetando comillas dobles: `--goto "{ruta}:1"` → ['--goto', '{ruta}:1']. */
export function partirArgumentos(t: string): string[] {
  return [...t.matchAll(/"([^"]*)"|(\S+)/g)].map((m) => m[1] ?? m[2]);
}
const unirArgumentos = (a: string[]): string => a.map((x) => (/\s/.test(x) ? `"${x}"` : x)).join(' ');

export async function iniciarHerramientas(): Promise<void> {
  let config: Config;
  try {
    config = await api.leerConfig();
  } catch {
    return;
  }
  const editores = await api.editores().catch(() => [] as Editor[]);
  const cont = $('#s-editores'), otro = $<HTMLInputElement>('#s-editor-otro');
  const args = $<HTMLInputElement>('#s-editor-args'), term = $<HTMLInputElement>('#s-terminal'), seguir = $<HTMLInputElement>('#s-seguir');
  const h = config.herramientas;
  // Elegido: '' = automático, '*' = otro programa, o el programa de un editor detectado.
  let elegido = !h.editor ? '' : editores.some((e) => e.programa === h.editor) ? h.editor : '*';
  otro.value = elegido === '*' ? h.editor : '';
  args.value = unirArgumentos(h.argumentos);
  term.value = h.terminal;
  seguir.checked = h.seguir_carpeta;

  const tarjeta = (valor: string, nombre: string, inicial: string, color: string, detalle: string, titulo = '') =>
    `<button type="button" role="radio" data-v="${escapar(valor)}" title="${escapar(titulo)}"><i style="--c:${color}">${escapar(inicial)}</i><span>${escapar(nombre)}<small>${escapar(detalle)}</small></span></button>`;
  const pintarEditores = () => {
    cont.innerHTML =
      tarjeta('', 'Automático', '✦', 'var(--acento)', editores[0] ? editores[0].nombre : 'Ninguno detectado') +
      editores.map((e) => tarjeta(e.programa, e.nombre, inicialEditor(e.nombre), colorEditor(e.programa), 'Instalado', e.ruta)).join('') +
      tarjeta('*', 'Otro…', '⋯', '#6b7280', 'Elegir programa');
    cont.querySelectorAll<HTMLElement>('button').forEach((b) => {
      const on = b.dataset.v === elegido;
      b.classList.toggle('on', on);
      b.setAttribute('aria-checked', String(on));
    });
    otro.classList.toggle('oculto', elegido !== '*');
  };
  pintarEditores();

  const guardar = async () => {
    const c = await api.leerConfig();
    c.herramientas = {
      editor: elegido === '*' ? otro.value.trim() : elegido,
      argumentos: partirArgumentos(args.value.trim() || '{ruta}'),
      terminal: term.value.trim(),
      seguir_carpeta: seguir.checked,
    };
    try {
      await api.guardarConfig(c);
    } catch (e) {
      aviso(String(e), true);
    }
  };
  cont.onclick = (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>('button[data-v]');
    if (!b) return;
    elegido = b.dataset.v ?? '';
    pintarEditores();
    if (elegido === '*') otro.focus();
    if (elegido !== '*' || otro.value.trim()) void guardar();
  };
  for (const i of [otro, args, term]) i.onchange = () => void guardar();
  seguir.onchange = () => void guardar();
}

/** Colores de marca de los editores conocidos, para la inicial de su tarjeta. */
const COLORES_EDITOR: Record<string, string> = {
  code: '#2f80ed', 'code-insiders': '#24bfa5', antigravity: '#4285f4', 'antigravity-ide': '#7b61ff', cursor: '#3a3a3a', windsurf: '#09b6a2',
  trae: '#ff4b4b', codium: '#2f8fd8', zed: '#5b8def', subl: '#ff9800', 'notepad++': '#7cb342', idea64: '#fe2857', idea: '#fe2857', notepad: '#5a7fa8',
};
const colorEditor = (programa: string): string => COLORES_EDITOR[programa] ?? '#6b7280';
/** «Visual Studio Code» → «VS»; «Antigravity IDE» → «AI»; «Zed» → «Ze». */
function inicialEditor(nombre: string): string {
  const p = nombre.replace(/[^\p{L}\p{N} ]/gu, '').split(' ').filter(Boolean);
  if (nombre.startsWith('Visual Studio')) return 'VS';
  return p.length > 1 ? (p[0][0] + p[1][0]).toUpperCase() : (p[0] ?? '?').slice(0, 2);
}
