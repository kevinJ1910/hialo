// Terminal integrada (xterm.js sobre un pseudoterminal de Rust). Se acopla bajo los paneles y, si
// está activado, sigue la carpeta del panel activo: Rust solo escribe el cambio de carpeta cuando
// no hay un programa en marcha y cita la ruta según el intérprete.
import { createSignal, onCleanup, onMount, Show } from 'solid-js';
import { render } from 'solid-js/web';
import type { FitAddon } from '@xterm/addon-fit';
import type { Terminal as XTerm } from '@xterm/xterm';
import { api, escuchar } from '../api';
import { bus, estado } from '../estado';
import type { Panel } from '../panel';
import { aviso } from '../ui';

const [abierta, setAbierta] = createSignal(false);
const [carpeta, setCarpeta] = createSignal('');
const [interprete, setInterprete] = createSignal('');
const [nota, setNota] = createSignal('');
const [terminada, setTerminada] = createSignal(false);
const [seguir, setSeguir] = createSignal(true);
const [alto, setAlto] = createSignal(Number(localStorage.getItem('terminal-alto')) || 260);

let xterm: XTerm | null = null;
let ajuste: FitAddon | null = null;
let id: number | null = null;
let lienzo!: HTMLDivElement;
let arrancando: Promise<void> | null = null;

export const terminalAbierta = (): boolean => abierta();

function colores(): Record<string, string> {
  const css = getComputedStyle(document.documentElement);
  const v = (n: string, def: string) => css.getPropertyValue(n).trim() || def;
  return { background: v('--sup', '#1b1d22'), foreground: v('--texto', '#e6e6e6'), cursor: v('--acento', '#6c7bff'), selectionBackground: `${v('--acento', '#6c7bff').slice(0, 7)}55` };
}

async function crearXterm(): Promise<void> {
  const [{ Terminal }, { FitAddon }] = await Promise.all([import('@xterm/xterm'), import('@xterm/addon-fit'), import('@xterm/xterm/css/xterm.css')]);
  xterm = new Terminal({
    fontFamily: 'Cascadia Mono, Consolas, "DejaVu Sans Mono", monospace',
    fontSize: 13,
    cursorBlink: true,
    allowProposedApi: false,
    theme: colores(),
    scrollback: 5000,
    // En Windows la terminal corre sobre ConPTY, que redibuja él mismo las líneas al cambiar de
    // tamaño. Sin esto xterm.js también las recoloca y el texto escrito se superpone.
    windowsPty: navigator.userAgent.includes('Windows') ? { backend: 'conpty' } : undefined,
  });
  ajuste = new FitAddon();
  xterm.loadAddon(ajuste);
  xterm.open(lienzo);
  xterm.attachCustomKeyEventHandler(teclaPortapapeles);
  xterm.onData((d) => {
    if (terminada()) {
      if (d === '\r') void reiniciar();
      return;
    }
    escribir(d);
  });
  xterm.onResize(({ cols, rows }) => id !== null && void api.redimensionarTerminal(id, cols, rows).catch(() => {}));
  // Clic derecho, como en la consola de Windows: copia la selección o, si no hay, pega.
  lienzo.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    if (xterm?.hasSelection()) copiarSeleccion();
    else void pegarPortapapeles();
  });
  // Ajustar mientras el panel se anima o se arrastra provoca muchos redimensionados seguidos, y
  // ConPTY redibuja con cada uno: se espera a que el tamaño se quede quieto.
  let t = 0;
  new ResizeObserver(() => {
    clearTimeout(t);
    t = window.setTimeout(ajustar, 90);
  }).observe(lienzo);
}

/** Ajusta columnas y filas al hueco, si la terminal está visible y tiene tamaño. */
function ajustar(): void {
  if (!abierta() || lienzo.clientHeight < 30 || lienzo.clientWidth < 60) return;
  ajuste?.fit();
}

// Lo que se escribe se envía en orden y agrupado: con teclas muy seguidas, cada llamada esperaba su
// turno por separado y podían llegar desordenadas.
let porEnviar = '';
let enviando = false;
function escribir(d: string): void {
  porEnviar += d;
  if (enviando) return;
  enviando = true;
  void (async () => {
    while (porEnviar && id !== null) {
      const lote = porEnviar;
      porEnviar = '';
      await api.escribirTerminal(id, lote).catch(() => {});
    }
    porEnviar = '';
    enviando = false;
  })();
}

function copiarSeleccion(): void {
  const t = xterm?.getSelection() ?? '';
  if (!t) return;
  void navigator.clipboard.writeText(t).then(
    () => xterm?.clearSelection(),
    () => aviso('No se pudo copiar al portapapeles', true),
  );
}

async function pegarPortapapeles(): Promise<void> {
  try {
    const t = await navigator.clipboard.readText();
    if (t) xterm?.paste(t);
  } catch {
    aviso('No se pudo leer el portapapeles', true);
  }
}

/**
 * Ctrl+C copia si hay texto seleccionado (si no, interrumpe el programa, como siempre) y Ctrl+V
 * pega. También Ctrl+Mayús+C / Ctrl+Mayús+V, como en Windows Terminal.
 */
function teclaPortapapeles(e: KeyboardEvent): boolean {
  if (!e.ctrlKey || e.altKey || e.metaKey) return true;
  const k = e.key.toLowerCase();
  if (k === 'c' && (e.shiftKey || xterm?.hasSelection())) {
    if (e.type === 'keydown') {
      e.preventDefault();
      copiarSeleccion();
    }
    return false;
  }
  if (k === 'v') {
    // Sin cancelar la tecla: el navegador lanza el evento «pegar» y xterm.js lo envía tal cual
    // (con pegado entre corchetes si el intérprete lo admite).
    return false;
  }
  return true;
}

async function iniciarSesion(ruta: string): Promise<void> {
  if (!xterm) await crearXterm();
  // Recién abierto, el panel aún se está desplegando: se arranca el intérprete con el tamaño final
  // para que no tenga que redibujarlo todo justo después.
  if (lienzo.clientHeight < 60) await new Promise((r) => setTimeout(r, 280));
  ajustar();
  setTerminada(false);
  setNota('');
  const t = await api.abrirTerminal(ruta, xterm!.cols, xterm!.rows, (d) => xterm?.write(d));
  if (t.windows) xterm!.options.windowsPty = { backend: 'conpty', buildNumber: t.windows };
  id = t.id;
  setInterprete(t.interprete);
  setCarpeta(ruta);
}

async function reiniciar(): Promise<void> {
  if (id !== null) void api.cerrarTerminal(id);
  id = null;
  xterm?.reset();
  await iniciarSesion(carpeta() || estado.activo?.ruta || '');
}

/** Abre (o enfoca) la terminal en `ruta`. */
export function abrirTerminal(ruta: string): void {
  if (ruta.startsWith('marca:')) return;
  setAbierta(true);
  arrancando ??= iniciarSesion(ruta).catch((e) => {
    arrancando = null;
    aviso(String(e), true);
  });
  void arrancando.then(async () => {
    if (id !== null && ruta !== carpeta()) await ir(ruta, true);
    ajustar();
    xterm?.focus();
  });
}

export function alternarTerminal(): void {
  if (abierta()) {
    setAbierta(false);
    estado.activo?.enfocarLista();
  } else if (estado.activo) abrirTerminal(estado.activo.ruta);
}

async function ir(ruta: string, pedido: boolean): Promise<void> {
  if (id === null || terminada()) return;
  try {
    const r = await api.terminalIr(id, ruta);
    if (r === 'hecho') {
      setCarpeta(ruta);
      setNota('');
    } else {
      const m = r === 'ocupada' ? 'Programa en marcha: no se cambió de carpeta' : 'Ruta que no se puede escribir con seguridad en este intérprete';
      if (pedido) aviso(m, true);
      setNota(m);
      // Cuando el programa termine, la terminal alcanza la carpeta del panel.
      if (r === 'ocupada' && !pedido) {
        clearTimeout(pendiente);
        pendiente = window.setTimeout(() => seguirPanel(estado.activo), 2000);
      }
    }
  } catch (e) {
    setNota(String(e));
  }
}

let pendiente = 0;
function seguirPanel(p: Panel | null): void {
  if (!p || !abierta() || !seguir() || id === null) return;
  const ruta = p.ruta;
  if (p.tab.busqueda || ruta.startsWith('marca:') || ruta === carpeta()) return;
  clearTimeout(pendiente);
  pendiente = window.setTimeout(() => void ir(ruta, false), 300);
}

function Barra() {
  let tirador!: HTMLDivElement;
  onMount(() => {
    tirador.onpointerdown = (e) => {
      const y0 = e.clientY, a0 = alto();
      tirador.setPointerCapture(e.pointerId);
      tirador.onpointermove = (m) => setAlto(Math.max(120, Math.min(window.innerHeight * 0.75, a0 + y0 - m.clientY)));
      tirador.onpointerup = () => {
        tirador.onpointermove = null;
        localStorage.setItem('terminal-alto', String(alto()));
        ajustar();
      };
    };
  });
  const cambiarSeguir = async () => {
    setSeguir(!seguir());
    try {
      const c = await api.leerConfig();
      c.herramientas.seguir_carpeta = seguir();
      await api.guardarConfig(c);
    } catch {
      /* se queda solo para esta sesión */
    }
    if (seguir()) seguirPanel(estado.activo);
  };
  return (
    <>
      <div class="term-tirador" ref={tirador} />
      <header class="term-cab">
        <b>&gt;_ Terminal</b>
        <span class="term-int">{interprete()}</span>
        <span class="term-ruta" title={carpeta()}><bdi>{carpeta()}</bdi></span>
        <Show when={nota()}><span class="term-nota" title={nota()}>⚠ {nota()}</span></Show>
        <span class="flex" />
        <label class="term-seguir" title="Cambiar de carpeta al navegar (nunca mientras hay un programa en marcha)">
          <input type="checkbox" checked={seguir()} onChange={() => void cambiarSeguir()} /> Seguir carpeta
        </label>
        <button class="icono" title="Ir a la carpeta del panel" onClick={() => estado.activo && void ir(estado.activo.ruta, true)}>⤓</button>
        <button class="icono" title="Reiniciar" onClick={() => void reiniciar()}>⟳</button>
        <button class="icono" title="Ocultar (Ctrl+`)" onClick={() => alternarTerminal()}>▾</button>
        <button class="icono" title="Cerrar la sesión" onClick={() => cerrarSesion()}>✕</button>
      </header>
    </>
  );
}

function cerrarSesion(): void {
  if (id !== null) void api.cerrarTerminal(id);
  id = null;
  arrancando = null;
  xterm?.reset();
  setAbierta(false);
  estado.activo?.enfocarLista();
}

function Dock() {
  onCleanup(() => id !== null && void api.cerrarTerminal(id));
  return (
    <div class="dock-term" classList={{ abierta: abierta() }} style={{ height: abierta() ? `${alto()}px` : '0px' }}>
      <Barra />
      <div class="term-lienzo" ref={lienzo} />
      <Show when={terminada()}><div class="term-fin">El intérprete terminó. Pulsa Intro para abrir otro.</div></Show>
    </div>
  );
}

export function iniciarTerminal(cont: HTMLElement): void {
  render(() => <Dock />, cont);
  void api.leerConfig().then((c) => setSeguir(c.herramientas?.seguir_carpeta ?? true), () => {});
  escuchar('terminal-fin', (t) => {
    if (t !== id) return;
    id = null;
    arrancando = null;
    setTerminada(true);
  });
  bus.on('seleccion', (p) => seguirPanel(p as Panel));
  bus.on('activo', (p) => seguirPanel(p as Panel));
  bus.on('ajustes', () => xterm && (xterm.options.theme = colores()));
  window.addEventListener('beforeunload', () => id !== null && void api.cerrarTerminal(id));
}
