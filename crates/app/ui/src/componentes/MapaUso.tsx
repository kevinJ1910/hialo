// Mapa de uso de disco (treemap). Rust recorre la carpeta en segundo plano y guarda el árbol;
// aquí solo se dibuja la parte visible y se pide otra parte al entrar en una carpeta.
import { createMemo, createSignal, For, onCleanup, onMount, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { api } from '../api';
import { estado } from '../estado';
import { squarify, type Rect } from '../treemap';
import type { AvanceUso, VistaUso } from '../tipos';
import { aviso } from '../ui';
import { fmtTam, padreDe } from '../util';

const TONOS = [212, 158, 32, 282, 340, 96, 192, 52, 252, 8, 128, 310];
const CABECERA = 18;

interface Celda {
  n: VistaUso;
  r: Rect;
  tono: number;
  nivel: 1 | 2;
}

const [abierto, setAbierto] = createSignal(false);
const [raiz, setRaiz] = createSignal('');
const [actual, setActual] = createSignal<VistaUso | null>(null);
const [avance, setAvance] = createSignal<AvanceUso | null>(null);
const [error, setError] = createSignal('');
const [elegido, setElegido] = createSignal<VistaUso | null>(null);
const [encima, setEncima] = createSignal<VistaUso | null>(null);

export const mapaAbierto = (): boolean => abierto();

export async function abrirMapaUso(ruta: string): Promise<void> {
  setAbierto(true);
  setRaiz(ruta);
  setActual(null);
  setElegido(null);
  setError('');
  setAvance({ bytes: 0, archivos: 0 });
  try {
    const v = await api.analizarUso(ruta, setAvance);
    if (v && raiz() === ruta) setActual(v);
  } catch (e) {
    setError(String(e));
  } finally {
    setAvance(null);
  }
}

export function cerrarMapaUso(): void {
  if (avance()) void api.cancelarUso();
  setAbierto(false);
}

async function entrar(ruta: string): Promise<void> {
  try {
    setActual(await api.vistaUso(ruta));
    setElegido(null);
  } catch (e) {
    aviso(String(e), true);
  }
}

/** Atrás: sube un nivel sin salir de la carpeta analizada. */
export function subirMapa(): void {
  const a = actual();
  if (a && a.ruta !== raiz()) void entrar(padreDe(a.ruta));
}

async function aPapelera(n: VistaUso): Promise<void> {
  await api.eliminar([n.ruta]);
  await api.quitarDeUso([n.ruta]);
  aviso(`«${n.nombre}» enviado a la papelera (Ctrl+Z para deshacer)`);
  const a = actual();
  if (a) await entrar(a.ruta);
}

async function mostrarEnCarpeta(n: VistaUso): Promise<void> {
  const p = estado.activo;
  if (!p) return;
  cerrarMapaUso();
  await p.ir(padreDe(n.ruta));
  p.seleccionarRuta(n.ruta);
}

function Mapa() {
  let lienzo!: HTMLDivElement;
  const [tam, setTam] = createSignal({ w: 0, h: 0 });
  onMount(() => {
    const ro = new ResizeObserver(() => setTam({ w: lienzo.clientWidth, h: lienzo.clientHeight }));
    ro.observe(lienzo);
    onCleanup(() => ro.disconnect());
  });

  const celdas = createMemo<Celda[]>(() => {
    const a = actual(), { w, h } = tam();
    if (!a || !w || !h) return [];
    const out: Celda[] = [];
    // «Otros» puede ser el mayor: se ordena todo por tamaño para que el algoritmo lo coloque primero.
    const porTamano = (v: VistaUso[]) => [...v].sort((x, y) => y.tamano - x.tamano);
    const hijos = porTamano(a.hijos);
    const rects = squarify(hijos.map((x) => x.tamano), { x: 0, y: 0, w, h });
    hijos.forEach((n, i) => {
      const r = rects[i], tono = TONOS[i % TONOS.length];
      if (r.w < 1 || r.h < 1) return;
      out.push({ n, r, tono, nivel: 1 });
      // Dentro de las carpetas grandes se dibuja también su contenido.
      if (n.es_dir && n.hijos.length && r.w > 48 && r.h > CABECERA + 24) {
        const dentro = { x: r.x + 3, y: r.y + CABECERA, w: r.w - 6, h: r.h - CABECERA - 3 };
        const nietos = porTamano(n.hijos);
        const sub = squarify(nietos.map((x) => x.tamano), dentro);
        nietos.forEach((m, j) => sub[j].w >= 2 && sub[j].h >= 2 && out.push({ n: m, r: sub[j], tono, nivel: 2 }));
      }
    });
    return out;
  });

  const total = () => actual()?.tamano || 1;
  const migas = createMemo(() => {
    const a = actual(), base = raiz();
    if (!a) return [];
    const r: { nombre: string; ruta: string }[] = [];
    let p = a.ruta;
    while (p && p.length >= base.length) {
      r.unshift({ nombre: p === base ? p : (p.split(/[\\/]/).filter(Boolean).pop() ?? p), ruta: p });
      if (p === base) break;
      const q = padreDe(p);
      if (q === p) break;
      p = q;
    }
    return r;
  });

  const clic = (c: Celda) => {
    if (c.n.agrupado) return;
    if (c.n.es_dir && c.nivel === 1 && elegido() === c.n) return void entrar(c.n.ruta);
    setElegido(c.n);
  };
  const dobleClic = (c: Celda) => !c.n.agrupado && (c.n.es_dir ? void entrar(c.n.ruta) : void api.abrir(c.n.ruta));
  const info = () => encima() ?? elegido() ?? actual();

  return (
    <div class="mapa" onClick={(e) => e.target === e.currentTarget && cerrarMapaUso()}>
      <section class="mapa-hoja">
        <header class="mapa-cab">
          <button class="icono" title="Subir (Retroceso)" disabled={!actual() || actual()?.ruta === raiz()} onClick={subirMapa}>
            ↑
          </button>
          <nav class="mapa-migas">
            <For each={migas()}>{(m) => <button onClick={() => void entrar(m.ruta)}>{m.nombre}</button>}</For>
          </nav>
          <button class="icono" title="Volver a analizar" disabled={!!avance()} onClick={() => void abrirMapaUso(raiz())}>
            ⟳
          </button>
          <button class="icono" title="Cerrar (Esc)" onClick={cerrarMapaUso}>
            ✕
          </button>
        </header>
        <div class="mapa-cuerpo">
          <div class="mapa-lienzo" ref={lienzo} onMouseLeave={() => setEncima(null)}>
            <Show when={avance()}>
              {(a) => (
                <div class="mapa-cargando">
                  <div class="giro" />
                  <b>Analizando…</b>
                  <span>
                    {fmtTam(a().bytes)} · {a().archivos.toLocaleString('es')} archivos
                  </span>
                  <button onClick={() => void api.cancelarUso()}>Cancelar</button>
                </div>
              )}
            </Show>
            <Show when={error()}>
              <div class="mapa-cargando">{error()}</div>
            </Show>
            <For each={celdas()}>
              {(c) => (
                <div
                  class={`celda n${c.nivel}`}
                  classList={{ dir: c.n.es_dir, otros: c.n.agrupado, elegida: elegido() === c.n }}
                  style={{
                    transform: `translate(${c.r.x}px, ${c.r.y}px)`,
                    width: `${c.r.w}px`,
                    height: `${c.r.h}px`,
                    '--tono': c.tono,
                  }}
                  onMouseEnter={() => setEncima(c.n)}
                  onClick={(e) => (e.stopPropagation(), clic(c))}
                  onDblClick={(e) => (e.stopPropagation(), dobleClic(c))}
                  title={`${c.n.nombre} · ${fmtTam(c.n.tamano)}`}
                >
                  <Show when={c.r.w > 54 && c.r.h > 16}>
                    <span class="et">
                      {c.n.nombre}
                      <Show when={c.r.w > 110}>
                        <small> {fmtTam(c.n.tamano)}</small>
                      </Show>
                    </span>
                  </Show>
                </div>
              )}
            </For>
          </div>
          <aside class="mapa-lado">
            <Show when={info()}>
              {(n) => (
                <div class="mapa-info">
                  <h4>{n().nombre}</h4>
                  <div class="mapa-tam">{fmtTam(n().tamano)}</div>
                  <div class="mapa-barra">
                    <i style={{ width: `${Math.min(100, (n().tamano / total()) * 100)}%` }} />
                  </div>
                  <small>
                    {((n().tamano / total()) * 100).toLocaleString('es', { maximumFractionDigits: 1 })} % de esta carpeta ·{' '}
                    {n().archivos.toLocaleString('es')} archivo{n().archivos === 1 ? '' : 's'}
                  </small>
                </div>
              )}
            </Show>
            <Show when={elegido()}>
              {(n) => (
                <div class="mapa-acciones">
                  <Show when={n().es_dir}>
                    <button onClick={() => void entrar(n().ruta)}>⤵ Entrar</button>
                  </Show>
                  <button onClick={() => void mostrarEnCarpeta(n())}>📂 Mostrar en Hialo</button>
                  <button onClick={() => void api.abrir(n().ruta)}>↗ Abrir</button>
                  <button class="peligro" onClick={() => void aPapelera(n())}>
                    🗑 Enviar a la papelera
                  </button>
                </div>
              )}
            </Show>
            <h5>Lo que más ocupa</h5>
            <ol class="mapa-top">
              <For each={actual()?.hijos.slice(0, 12) ?? []}>
                {(n) => (
                  <li classList={{ elegida: elegido() === n }} onClick={() => !n.agrupado && setElegido(n)} onDblClick={() => !n.agrupado && n.es_dir && void entrar(n.ruta)}>
                    <span>
                      {n.es_dir ? '📁' : n.agrupado ? '⋯' : '📄'} {n.nombre}
                    </span>
                    <b>{fmtTam(n.tamano)}</b>
                  </li>
                )}
              </For>
            </ol>
          </aside>
        </div>
      </section>
    </div>
  );
}

export function iniciarMapaUso(destino: HTMLElement): void {
  render(
    () => (
      <Show when={abierto()}>
        <Mapa />
      </Show>
    ),
    destino,
  );
}
