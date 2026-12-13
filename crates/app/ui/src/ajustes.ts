// Panel de personalización: tema, color de acento, superficie, redondeo, densidad y comportamiento.
import { bus, estado, guardarAjustes, PREDETERMINADOS, type Ajustes } from './estado';
import { api } from './api';
import type { Config } from './tipos';
import { aviso } from './ui';
import { $, $$, escapar } from './util';

const ACENTOS = ['#6c7bff', '#8b5cf6', '#ec4899', '#ef4444', '#f97316', '#eab308', '#10b981', '#06b6d4', '#3b82f6', '#64748b'];
const SEGMENTOS: [string, keyof Ajustes][] = [['s-tema', 'tema'], ['s-superficie', 'superficie'], ['s-densidad', 'densidad']];
const INTERRUPTORES: [string, keyof Ajustes][] = [['s-anim', 'anim'], ['s-tamanos', 'tamanosCarpetas'], ['s-miniaturas', 'miniaturas'], ['s-ocultos', 'ocultos']];

const temaOscuro = matchMedia('(prefers-color-scheme: dark)');

export function aplicarAjustes(): void {
  const a = estado.ajustes, r = document.documentElement;
  r.dataset.tema = a.tema === 'auto' ? (temaOscuro.matches ? 'oscuro' : 'claro') : a.tema;
  r.dataset.superficie = a.superficie;
  r.dataset.densidad = a.densidad;
  r.dataset.anim = a.anim ? 'on' : 'off';
  r.style.setProperty('--acento', a.acento);
  r.style.setProperty('--radio', `${a.radio}px`);
  $('#o-radio').textContent = `${a.radio}px`;
  $<HTMLInputElement>('#s-radio').value = String(a.radio);
  $<HTMLInputElement>('#s-acento-libre').value = a.acento;
  for (const [id, k] of SEGMENTOS) $$(`#${id} button`).forEach((b) => b.classList.toggle('on', b.dataset.v === a[k]));
  for (const [id, k] of INTERRUPTORES) $<HTMLInputElement>(`#${id}`).checked = Boolean(a[k]);
  $$('#s-acento button').forEach((b) => b.classList.toggle('on', b.dataset.c === a.acento));
  $('#previa').classList.toggle('cerrado', !a.previa);
  $('#b-previa').classList.toggle('on', a.previa);
}

function cambiar<K extends keyof Ajustes>(k: K, v: Ajustes[K]): void {
  estado.ajustes[k] = v;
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
    estado.ajustes = { ...PREDETERMINADOS, previa: estado.ajustes.previa };
    guardarAjustes();
  };
  $('#b-ajustes').onclick = () => {
    $('#ajustes').classList.toggle('cerrado');
    $('#b-ajustes').classList.toggle('on', !$('#ajustes').classList.contains('cerrado'));
  };
  $('#b-previa').onclick = () => cambiar('previa', !estado.ajustes.previa);
  temaOscuro.addEventListener('change', aplicarAjustes);
  bus.on('ajustes', aplicarAjustes);
  aplicarAjustes();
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
  const editores = await api.editores().catch(() => []);
  const sel = $<HTMLSelectElement>('#s-editor'), otro = $<HTMLInputElement>('#s-editor-otro');
  const args = $<HTMLInputElement>('#s-editor-args'), term = $<HTMLInputElement>('#s-terminal'), seguir = $<HTMLInputElement>('#s-seguir');
  const h = config.herramientas;
  const conocido = !h.editor || editores.some((e) => e.programa === h.editor);
  sel.innerHTML =
    `<option value="">Automático${editores[0] ? ` (${escapar(editores[0].nombre)})` : ''}</option>` +
    editores.map((e) => `<option value="${escapar(e.programa)}" title="${escapar(e.ruta)}">${escapar(e.nombre)}</option>`).join('') +
    '<option value="*">Otro…</option>';
  sel.value = conocido ? h.editor : '*';
  otro.value = conocido ? '' : h.editor;
  otro.classList.toggle('oculto', conocido);
  args.value = unirArgumentos(h.argumentos);
  term.value = h.terminal;
  seguir.checked = h.seguir_carpeta;

  const guardar = async () => {
    const c = await api.leerConfig();
    c.herramientas = {
      editor: sel.value === '*' ? otro.value.trim() : sel.value,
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
  sel.onchange = () => {
    otro.classList.toggle('oculto', sel.value !== '*');
    if (sel.value === '*') otro.focus();
    void guardar();
  };
  for (const i of [otro, args, term]) i.onchange = () => void guardar();
  seguir.onchange = () => void guardar();
}
